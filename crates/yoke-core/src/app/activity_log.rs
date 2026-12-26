//! 活動履歴（DEC-20261126-activity-history-per-request）：runの会話ログ（表示のたびに読む）、同じセッションのyokeの観測（応答終了・セッション開始・
//! CLIの起動/終了）、注意事項（承認待ち・入力待ち）を集め、依頼ごとのまとまりにする（組み立ては domain::activity_log）。
//! 依頼文・コマンド等の本文はDBへ保存しない（会話ログから読むだけ）。

use super::{Core, query_json};
use crate::adapters::transcript::{Conversation, ItemKind};
use crate::domain::activity::{is_compact_reason, is_stop_failure_reason};
use crate::domain::activity_log::{self as al, Tone};
use crate::domain::types::ProcessState;
use crate::error::Result;
use crate::util::parse_ts;
use serde_json::{Value, json};
use yoke_i18n::{tr, trf};

impl Core {
    pub fn run_activity(&self, run_id: &str) -> Result<Value> {
        let ctx = self.run_ctx(run_id)?;
        let live = matches!(
            ctx.process_state,
            ProcessState::Starting | ProcessState::Running | ProcessState::Stopping
        );
        let mut input = al::Input {
            live,
            ..Default::default()
        };

        let conversation = {
            let mut all = self.conversations.lock();
            match self.refresh_conversation(&mut all, run_id)? {
                None => {
                    json!({ "available": false, "reason": tr!("このCLIの会話ログには対応していません", "Conversation logs of this CLI aren't supported") })
                }
                Some(cache) => {
                    let (ok, located, reason, conv) = cache.view();
                    if ok {
                        from_conversation(&mut input, conv);
                    }
                    json!({ "available": ok, "located": located, "reason": if ok { None } else { Some(reason) } })
                }
            }
        };

        let observations = self.db.with(|c| {
            query_json(
                c,
                "SELECT o.event_type, o.observed_at, o.normalized_json FROM observations o JOIN runs r ON r.id=o.run_id
                 WHERE r.session_id=?1 AND o.event_type IN ('activity.changed','process.started','process.exited')
                 ORDER BY o.observed_at DESC LIMIT 2000",
                [&ctx.session_id],
            )
        })?;
        for o in &observations {
            from_observation(&mut input, o);
        }

        let attentions = self.db.with(|c| {
            query_json(
                c,
                "SELECT a.native_request_id, a.kind, a.state, a.summary, a.created_at, a.resolved_at
                 FROM attention_requests a JOIN runs r ON r.id=a.run_id
                 WHERE r.session_id=?1 AND a.kind IN ('approval','input')
                 ORDER BY a.created_at DESC LIMIT 500",
                [&ctx.session_id],
            )
        })?;
        for a in &attentions {
            let Some(created) = a["createdAt"].as_str().and_then(parse_ts) else {
                continue;
            };
            input.attentions.push(al::Attention {
                call_id: a["nativeRequestId"]
                    .as_str()
                    .and_then(|r| r.strip_prefix("tool:"))
                    .map(str::to_string),
                kind: if a["kind"] == "input" {
                    al::AttentionKind::Input
                } else {
                    al::AttentionKind::Approval
                },
                summary: a["summary"].as_str().unwrap_or("").to_string(),
                created,
                resolved: a["resolvedAt"].as_str().and_then(parse_ts),
                state: a["state"].as_str().unwrap_or("open").to_string(),
            });
        }

        Ok(json!({ "live": live, "conversation": conversation, "timeline": al::build(input) }))
    }
}

/// 会話ログの項目を、依頼・ツール呼出・応答・注記へ分ける（時刻のない依頼・応答・注記は並べられないので捨てる）
fn from_conversation(input: &mut al::Input, conv: &Conversation) {
    for it in &conv.items {
        let ts = it.ts.as_deref().and_then(parse_ts);
        let text = it.text.clone().unwrap_or_default();
        match (it.kind, ts) {
            (ItemKind::Tool, _) => {
                if let Some(t) = &it.tool {
                    input.tools.push(al::Tool {
                        call_id: t.call_id.clone(),
                        name: t.name.clone(),
                        title: t.title.clone(),
                        ts,
                        done_ts: t.done_ts.as_deref().and_then(parse_ts),
                        done: t.done,
                        is_error: t.is_error,
                        rejected: t.rejected,
                        path: t.path.clone(),
                        additions: t.additions,
                        deletions: t.deletions,
                    });
                }
            }
            (ItemKind::User, Some(ts)) => input.prompts.push(al::Prompt { ts, text }),
            (ItemKind::Assistant, Some(ts)) => input.replies.push(al::Reply { ts, text }),
            (ItemKind::System, Some(ts)) => {
                let interrupt = crate::adapters::transcript::is_interrupted(&text);
                let tone = if interrupt {
                    Tone::Warn
                } else if text.starts_with("API Error") {
                    Tone::Error
                } else {
                    Tone::Info
                };
                input.notes.push(al::Note {
                    ts,
                    text,
                    tone,
                    interrupt,
                });
            }
            _ => {}
        }
    }
}

/// yokeの観測から、応答終了と、セッション・CLIの節目を取り出す（ツール・依頼の状態変化は会話ログで表す）
fn from_observation(input: &mut al::Input, o: &Value) {
    let Some(ts) = o["observedAt"].as_str().and_then(parse_ts) else {
        return;
    };
    let p = &o["normalized"]["payload"];
    let note = |text: String, tone: Tone| al::Note {
        ts,
        text,
        tone,
        interrupt: false,
    };
    match o["eventType"].as_str() {
        Some("process.started") => input
            .notes
            .push(note(tr!("CLIを起動", "CLI started").into(), Tone::Info)),
        Some("process.exited") => {
            let code = p["exitCode"].as_i64();
            let (text, tone) = if p["expected"] == true {
                match code {
                    Some(0) => (
                        tr!("CLIが終了（終了コード0）", "CLI exited (code 0)").to_string(),
                        Tone::Info,
                    ),
                    _ => (
                        tr!("停止操作でCLIを終了", "CLI stopped").to_string(),
                        Tone::Info,
                    ),
                }
            } else {
                match (code, p["signal"].as_str()) {
                    (Some(c), _) => (
                        trf!("CLIが異常終了（終了コード{c}）", "CLI crashed (code {c})"),
                        Tone::Error,
                    ),
                    (None, Some(s)) => (
                        trf!("CLIがシグナル{s}で終了", "CLI ended by signal {s}"),
                        Tone::Error,
                    ),
                    _ => (
                        tr!("CLIが終了（終了コード不明）", "CLI exited (unknown code)").to_string(),
                        Tone::Error,
                    ),
                }
            };
            input.notes.push(note(text, tone));
        }
        Some("activity.changed") => {
            let reason = p["reason"].as_str().unwrap_or("");
            match p["state"].as_str() {
                Some("response_finished") => input.ends.push(al::TurnEnd {
                    ts,
                    failed: is_stop_failure_reason(reason),
                }),
                // SessionStart・SessionEndだけがunknownへ遷移する。括弧内の補足は省く
                Some("unknown") if !is_compact_reason(reason) => {
                    let head = reason.split(['（', '(']).next().unwrap_or(reason).trim();
                    if !head.is_empty() {
                        input.notes.push(note(head.to_string(), Tone::Info));
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}
