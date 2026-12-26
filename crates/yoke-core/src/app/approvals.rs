//! チャットからの承認・質問への回答（DEC-20261130-chat-approvals-questions）。計画の承認（DEC-20261202-plan-approval-in-chat）。
//!
//! Claude CodeのPermissionRequest hookを `yoke-bridge permission` が受け、yokeに登録して答えを待つ（短い間隔で問い合わせる）。
//! 端末の承認画面も同時に出ていて、先に答えた方が使われる。yokeが答えなければ端末の画面が残るだけ。
//! - 答えられるのは、アプリの画面（Tauriのコマンド）と、人が登録した端末（`app/remote.rs`。DEC-20261224-phone-remote）だけ。
//!   hook の受信口・制御ソケット（yoke-cli）からは答えられない。
//! - 入力の全文と答えはメモリだけに置く（DBには今までどおり要約だけ）。
//! - 問い合わせが止まった＝CLIがフックを終了した（端末でEscなど）。承認待ちを閉じる。

use super::Core;
use crate::adapters::claude_permission::{self as cp, Answer, Answerable, PlanMode};
use crate::adapters::ingest::Poll;
use crate::domain::activity::{self, PermissionOutcome, Signal};
use crate::domain::types::{EventType, Quality};
use crate::error::{AppError, Result};
use crate::util::{new_id, now, truncate, ts};
use parking_lot::Mutex;
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use yoke_i18n::tr;

const MAX_PER_RUN: usize = 32;
/// 問い合わせがこの間ないと、フックが終了したとみなす（連続2回の見回りで確定する）
const STALE: Duration = Duration::from_secs(4);
/// 渡した答えは、応答が届かなかったときの問い合わせ直しのために少しの間残す
const KEEP_DELIVERED: Duration = Duration::from_secs(10);

pub(crate) struct Pending {
    run_id: String,
    attention: String,
    tool: String,
    input: Value,
    received_at: String,
    order: u64,
    last_poll: Instant,
    suspect: bool,
    decision: Option<(Value, PermissionOutcome)>,
    delivered: Option<Instant>,
}

impl Pending {
    fn waiting(&self) -> bool {
        self.decision.is_none()
    }
}

#[derive(Default)]
pub(crate) struct Approvals {
    map: Mutex<HashMap<String, Pending>>,
    next: std::sync::atomic::AtomicU64,
}

#[derive(Deserialize)]
#[serde(tag = "decision", rename_all = "camelCase")]
pub enum AnswerRequest {
    Allow,
    Deny {
        #[serde(default)]
        reason: Option<String>,
    },
    Answer {
        answers: Vec<Answer>,
    },
    /// 計画を承認し、承認後のモードを選ぶ
    Plan {
        mode: PlanMode,
    },
}

fn closed_error() -> AppError {
    AppError::conflict(tr!(
        "この確認は終わっています（端末で答えたなど）",
        "This request is already closed (for example, answered in the terminal)"
    ))
}

impl Core {
    /// 承認要求を受け取り、答えを待つIDを返す（待てないときはNone）。
    pub(crate) fn permission_register(
        &self,
        run_id: &str,
        seq: Option<i64>,
        body: &Value,
    ) -> Result<Option<String>> {
        if body["hook_event_name"] != "PermissionRequest" {
            return Err(AppError::validation(tr!(
                "承認要求ではありません",
                "Not a permission request"
            )));
        }
        let Some(attention) = self.ingest_hook_request(run_id, seq, body)? else {
            return Ok(None);
        };
        if !self.supervisor.is_live(run_id) {
            return Ok(None);
        }
        let id = new_id("perm");
        {
            let mut m = self.approvals.map.lock();
            if m.values().filter(|p| p.run_id == run_id).count() >= MAX_PER_RUN {
                return Ok(None);
            }
            m.insert(
                id.clone(),
                Pending {
                    run_id: run_id.into(),
                    attention,
                    tool: body["tool_name"].as_str().unwrap_or("").to_string(),
                    input: body["tool_input"].clone(),
                    received_at: ts(&now()),
                    order: self
                        .approvals
                        .next
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    last_poll: Instant::now(),
                    suspect: false,
                    decision: None,
                    delivered: None,
                },
            );
        }
        self.emit("attention", Some(run_id));
        Ok(Some(id))
    }

    /// bridgeからの問い合わせ。
    pub(crate) fn permission_poll(&self, run_id: &str, id: &str) -> Poll {
        let closed = {
            let mut m = self.approvals.map.lock();
            let Some(p) = m.get_mut(id).filter(|p| p.run_id == run_id) else {
                return Poll::Gone;
            };
            p.last_poll = Instant::now();
            p.suspect = false;
            let Some((value, outcome)) = p.decision.clone() else {
                return Poll::Wait;
            };
            if p.delivered.is_some() {
                return Poll::Decided(value);
            }
            p.delivered = Some(Instant::now());
            let (attention, tool) = (p.attention.clone(), p.tool.clone());
            // 同じ承認IDで待っているものが残っていれば、まだ閉じない。
            // MCPの操作は、CLIが改めて画面で確かめることがあるため、実行の結果（hook）を待つ
            let others = m
                .values()
                .any(|o| o.run_id == run_id && o.attention == attention && o.waiting());
            let confirmed = outcome != PermissionOutcome::Answered || !tool.starts_with("mcp__");
            (
                value,
                (!others && confirmed).then_some((attention, outcome)),
            )
        };
        match closed {
            (value, Some((attention, outcome))) => {
                self.permission_close(run_id, &attention, outcome);
                Poll::Decided(value)
            }
            (value, None) => {
                self.emit("attention", Some(run_id));
                Poll::Decided(value)
            }
        }
    }

    /// 画面に出す、答えを待っているもの（届いた順）。
    pub fn approval_pending(&self, run_id: &str) -> Vec<Value> {
        let m = self.approvals.map.lock();
        let mut v: Vec<(&String, &Pending)> = m
            .iter()
            .filter(|(_, p)| p.run_id == run_id && p.delivered.is_none())
            .collect();
        v.sort_by_key(|(_, p)| p.order);
        v.into_iter()
            .map(|(id, p)| {
                json!({
                    "id": id,
                    "attentionId": p.attention,
                    "receivedAt": p.received_at,
                    "answered": !p.waiting(),
                    "preview": cp::preview(&p.tool, &p.input),
                })
            })
            .collect()
    }

    /// 一覧に1行で出す、聞かれていること（質問の文・計画の見出し）。許可を求めているだけなら None
    pub(crate) fn approval_ask(
        &self,
        run_id: &str,
        request_id: &str,
    ) -> Option<(cp::Answerable, String)> {
        let m = self.approvals.map.lock();
        let p = m
            .values()
            .filter(|p| p.run_id == run_id && p.attention == request_id && p.delivered.is_none())
            .min_by_key(|p| p.order)?;
        let v = cp::preview(&p.tool, &p.input);
        let text = match v.answerable {
            cp::Answerable::Question => v.questions.into_iter().next()?.question,
            cp::Answerable::Plan => v
                .plan?
                .lines()
                .map(|l| l.trim_start_matches('#').trim())
                .find(|l| !l.is_empty())?
                .to_string(),
            _ => return None,
        };
        Some((v.answerable, truncate(&text, 200)))
    }

    /// 画面からの答え（人の操作だけ）。次の問い合わせでCLIに渡る。
    pub fn approval_answer(&self, run_id: &str, id: &str, req: AnswerRequest) -> Result<Value> {
        let mut m = self.approvals.map.lock();
        let p = m
            .get_mut(id)
            .filter(|p| p.run_id == run_id && p.waiting())
            .ok_or_else(closed_error)?;
        if p.last_poll.elapsed() > STALE {
            return Err(closed_error());
        }
        let kind = cp::preview(&p.tool, &p.input).answerable;
        let wrong = || {
            AppError::validation(tr!(
                "この確認は端末で答えてください",
                "Answer this request in the terminal"
            ))
        };
        p.decision = Some(match (req, kind) {
            (AnswerRequest::Allow, Answerable::Tool) => (cp::allow(), PermissionOutcome::Answered),
            (AnswerRequest::Deny { reason }, Answerable::Tool) => {
                let stop = reason.as_deref().is_none_or(|r| r.trim().is_empty());
                (
                    cp::deny(reason.as_deref()),
                    if stop {
                        PermissionOutcome::Stopped
                    } else {
                        PermissionOutcome::Denied
                    },
                )
            }
            (AnswerRequest::Answer { answers }, Answerable::Question) => (
                cp::answer(&p.input, &answers).map_err(AppError::validation)?,
                PermissionOutcome::Answered,
            ),
            (AnswerRequest::Plan { mode }, Answerable::Plan) => (
                cp::approve_plan(&p.input, mode),
                PermissionOutcome::Answered,
            ),
            // 計画：伝えることがあれば見直してもらい（計画モードのまま続く）、なければ止める（端末のEscと同じ）
            (AnswerRequest::Deny { reason }, Answerable::Plan) => {
                match reason.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
                    Some(r) => (
                        cp::revise_plan(r).map_err(AppError::validation)?,
                        PermissionOutcome::Denied,
                    ),
                    None => (cp::deny(None), PermissionOutcome::Stopped),
                }
            }
            _ => return Err(wrong()),
        });
        Ok(json!({ "accepted": true }))
    }

    /// 承認待ちが別の経路で閉じた（端末で答えて実行が終わったなど）。待っているbridgeを終わらせる。
    pub(crate) fn permission_release(&self, run_id: &str, attentions: &[String]) {
        self.approvals.map.lock().retain(|_, p| {
            p.run_id != run_id || p.delivered.is_some() || !attentions.contains(&p.attention)
        });
    }

    pub(crate) fn permission_release_run(&self, run_id: &str) {
        self.approvals.map.lock().retain(|_, p| p.run_id != run_id);
    }

    /// 定期の見回り：問い合わせが止まったもの（CLIがフックを終了した）を閉じる。
    pub(crate) fn permission_sweep(&self) {
        let mut gone: Vec<(String, String)> = vec![];
        {
            let mut m = self.approvals.map.lock();
            m.retain(|_, p| {
                if let Some(t) = p.delivered {
                    return t.elapsed() < KEEP_DELIVERED;
                }
                if p.last_poll.elapsed() < STALE {
                    return true;
                }
                // yoke自身が止まっていた直後かもしれないので、1回目は印だけ付ける
                if !p.suspect {
                    p.suspect = true;
                    return true;
                }
                gone.push((p.run_id.clone(), p.attention.clone()));
                false
            });
            gone.retain(|(run, att)| {
                !m.values()
                    .any(|o| &o.run_id == run && &o.attention == att && o.delivered.is_none())
            });
        }
        for (run, att) in gone {
            self.permission_close(&run, &att, PermissionOutcome::Vanished);
        }
    }

    /// テスト用：最後の問い合わせを `STALE` だけ前にする（実時間を待たずに期限切れを確かめる）。
    /// この後に問い合わせが届けば、本番と同じく時刻が戻って閉じない。
    #[cfg(test)]
    pub(crate) fn permission_age_for_test(&self, run_id: &str) {
        for p in self.approvals.map.lock().values_mut() {
            if p.run_id == run_id {
                p.last_poll = p.last_poll.checked_sub(STALE).unwrap();
            }
        }
    }

    fn permission_close(&self, run_id: &str, attention: &str, outcome: PermissionOutcome) {
        if let Err(e) = self.permission_close_inner(run_id, attention, outcome) {
            log::warn!("permission close failed: {e:?}");
        }
        self.emit("runs", Some(run_id));
        self.emit("attention", Some(run_id));
    }

    fn permission_close_inner(
        &self,
        run_id: &str,
        attention: &str,
        outcome: PermissionOutcome,
    ) -> Result<()> {
        let ctx = self.run_ctx(run_id)?;
        let now_t = now();
        let mut map = self.activity.lock();
        let Some(st) = map.get_mut(run_id) else {
            return Ok(());
        };
        let fx = activity::reduce(
            st,
            Signal::PermissionClosed {
                request_id: attention.to_string(),
                outcome,
            },
        );
        if fx.closed.is_empty() {
            return Ok(());
        }
        let effective = activity::effective_activity(st);
        let snapshot = serde_json::to_string(&*st)?;
        let reason = st.reason.clone();
        let tz = self.timezone();
        let builder = self.hook_event_builder(&ctx, run_id);
        self.db.tx(|tx| {
            tx.execute(
                "UPDATE runs SET activity_state=?2, activity_reason=?3, activity_source='hook', activity_updated_at=?4, activity_json=?5 WHERE id=?1",
                params![run_id, effective.as_str(), reason, ts(&now_t), snapshot],
            )?;
            for (rid, state) in &fx.closed {
                tx.execute(
                    "UPDATE attention_requests SET state=?3, resolved_at=?4 WHERE run_id=?1 AND native_request_id=?2 AND state IN ('open','dismissed')",
                    params![run_id, rid, state.as_str(), ts(&now_t)],
                )?;
            }
            if let Some((state, reason)) = &fx.activity_changed {
                let ev = builder.build(
                    &new_id("evt"),
                    &format!("permission:{run_id}:{attention}:{}", now_t.timestamp_nanos_opt().unwrap_or(0)),
                    EventType::ActivityChanged,
                    &now_t,
                    &now_t,
                    Quality::Reported,
                    json!({ "state": state.as_str(), "reason": reason, "requestId": attention, "turnId": null }),
                );
                super::observe::store_if_valid(tx, &ev, tz)?;
            }
            Ok(())
        })
    }

    /// CLIが画面で答えを待っている間は、貼り付け＋Enterを送らない（Enterが「Yes」を確定させうる）。
    pub(crate) fn ensure_not_waiting_for_answer(&self, run_id: &str) -> Result<()> {
        let waiting = self
            .activity
            .lock()
            .get(run_id)
            .is_some_and(activity::is_waiting_for_answer);
        if waiting {
            return Err(AppError::conflict(tr!(
                "承認待ち・入力待ちの間は送れません。先に答えてください（送るとEnterが承認になる恐れがあります）",
                "Can't send while an approval or input is pending. Answer it first (the Enter key could approve it)"
            )));
        }
        Ok(())
    }
}
