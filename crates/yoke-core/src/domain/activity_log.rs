//! 活動履歴（DEC-20261126-activity-history-per-request）：依頼（プロンプト）ごとのまとまりに、ツール呼出・承認待ち・応答終了を時刻順に並べる。
//!
//! - 依頼文・ツールの要約・応答の1行目は、表示のたびにCLIの会話ログから読む（DBへ保存しない。docs/09）。
//! - 応答終了・セッション開始・プロセスの起動/終了はyokeの観測、承認待ちは注意事項の記録から作る。
//! - 純粋関数。ファイル・DB・プロセスには触れない。

use chrono::{DateTime, Utc};
use serde::Serialize;
use yoke_i18n::{tr, trf};

/// 依頼文の表示上限（全文は会話表示で見られる）
const PROMPT_CHARS: usize = 300;
/// 応答の1行目の表示上限
const REPLY_CHARS: usize = 140;
/// 返す依頼の上限（古いものから省く）
pub const MAX_TURNS: usize = 30;
/// 1つの依頼で返す手順の上限（古いものから省く）
pub const MAX_STEPS: usize = 200;

pub type Ts = DateTime<Utc>;

pub struct Prompt {
    pub ts: Ts,
    pub text: String,
}

pub struct Tool {
    pub call_id: String,
    pub name: String,
    pub title: String,
    pub ts: Option<Ts>,
    pub done_ts: Option<Ts>,
    pub done: bool,
    pub is_error: bool,
    pub rejected: bool,
    pub path: Option<String>,
    pub additions: u32,
    pub deletions: u32,
}

pub struct Reply {
    pub ts: Ts,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Info,
    Warn,
    Error,
}

pub struct Note {
    pub ts: Ts,
    pub text: String,
    pub tone: Tone,
    /// ユーザーが応答を中断した（会話ログの記録）
    pub interrupt: bool,
}

/// 応答終了（Stop / StopFailure）
pub struct TurnEnd {
    pub ts: Ts,
    pub failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttentionKind {
    Approval,
    Input,
}

/// 承認待ち・入力待ち（注意事項の記録）。ツール呼出のIDが分かるものはその行に付ける
pub struct Attention {
    pub call_id: Option<String>,
    pub kind: AttentionKind,
    pub summary: String,
    pub created: Ts,
    pub resolved: Option<Ts>,
    /// open / resolved / dismissed / stale
    pub state: String,
}

#[derive(Default)]
pub struct Input {
    pub prompts: Vec<Prompt>,
    pub tools: Vec<Tool>,
    pub replies: Vec<Reply>,
    pub notes: Vec<Note>,
    pub ends: Vec<TurnEnd>,
    pub attentions: Vec<Attention>,
    /// CLIが稼働中か（最後の依頼の未完了ツールを「実行中」と表示してよいか）
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalOut {
    /// 承認を待った秒数（まだ待っているならnull）
    pub waited_sec: Option<i64>,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Step {
    #[serde(rename_all = "camelCase")]
    Tool {
        ts: Option<String>,
        name: String,
        title: String,
        /// ok / error / rejected / waiting / running / unknown
        status: &'static str,
        duration_sec: Option<i64>,
        additions: u32,
        deletions: u32,
        approval: Option<ApprovalOut>,
    },
    #[serde(rename_all = "camelCase")]
    Note {
        ts: String,
        text: String,
        tone: Tone,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnOut {
    /// 1から数えた依頼の番号（省略した古い依頼も数える）
    pub index: usize,
    pub started_at: String,
    pub prompt: String,
    pub ended_at: Option<String>,
    /// finished / failed / interrupted / working / unknown
    pub outcome: &'static str,
    pub duration_sec: Option<i64>,
    pub tool_count: usize,
    pub failed_count: usize,
    pub edited_files: usize,
    pub additions: u32,
    pub deletions: u32,
    pub reply: Option<String>,
    pub steps: Vec<Step>,
    pub steps_omitted: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    /// 最初の依頼より前（セッション開始・CLIの起動など）
    pub before: Vec<Step>,
    /// 古い順
    pub turns: Vec<TurnOut>,
    pub turns_omitted: usize,
}

fn rfc(t: &Ts) -> String {
    super::event::rfc3339(t)
}

fn secs(from: &Ts, to: &Ts) -> i64 {
    (*to - *from).num_seconds().max(0)
}

fn one_line(s: &str, max: usize) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    clip(&joined, max)
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

fn first_line(s: &str, max: usize) -> Option<String> {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| clip(l, max))
}

/// 時刻tが属する依頼の位置（最初の依頼より前ならNone）
fn turn_of(starts: &[Ts], t: &Ts) -> Option<usize> {
    match starts.partition_point(|s| s <= t) {
        0 => None,
        n => Some(n - 1),
    }
}

struct Building {
    start: Ts,
    prompt: String,
    end: Option<(Ts, bool)>,
    interrupted: bool,
    reply: Option<(Ts, String)>,
    /// (並べ替えの時刻, 手順)。時刻のないツールは依頼の最後に置く
    steps: Vec<(Option<Ts>, Step)>,
    tool_count: usize,
    failed_count: usize,
    edited: std::collections::BTreeSet<String>,
    additions: u32,
    deletions: u32,
}

fn attention_note(a: &Attention) -> Step {
    let (label, tone) = match a.kind {
        AttentionKind::Approval => (
            tr!("承認を求められました", "Asked for approval"),
            Tone::Warn,
        ),
        AttentionKind::Input => (tr!("入力を求められました", "Asked for input"), Tone::Warn),
    };
    let after = match (a.state.as_str(), &a.resolved) {
        ("open", _) => tr!("（対応待ち）", " (waiting)").to_string(),
        (_, Some(r)) => trf!(
            "（{}秒後に解消）",
            " (resolved after {}s)",
            secs(&a.created, r)
        ),
        _ => String::new(),
    };
    let summary = one_line(&a.summary, 160);
    Step::Note {
        ts: rfc(&a.created),
        text: if summary.is_empty() {
            format!("{label}{after}")
        } else {
            format!("{label}: {summary}{after}")
        },
        tone,
    }
}

pub fn build(mut input: Input) -> Timeline {
    input.prompts.sort_by_key(|p| p.ts);
    let starts: Vec<Ts> = input.prompts.iter().map(|p| p.ts).collect();
    let mut turns: Vec<Building> = input
        .prompts
        .iter()
        .map(|p| Building {
            start: p.ts,
            prompt: one_line(&p.text, PROMPT_CHARS),
            end: None,
            interrupted: false,
            reply: None,
            steps: vec![],
            tool_count: 0,
            failed_count: 0,
            edited: Default::default(),
            additions: 0,
            deletions: 0,
        })
        .collect();
    let mut before: Vec<(Ts, Step)> = vec![];

    // 応答終了：各依頼の最初のものだけを使う。依頼がなければ（会話ログなし）注記として出す
    input.ends.sort_by_key(|e| e.ts);
    for e in &input.ends {
        match turn_of(&starts, &e.ts) {
            Some(i) if turns[i].end.is_none() => turns[i].end = Some((e.ts, e.failed)),
            Some(_) => {}
            None => before.push((
                e.ts,
                Step::Note {
                    ts: rfc(&e.ts),
                    text: if e.failed {
                        tr!("応答がエラーで終了", "Response ended with an error").into()
                    } else {
                        tr!("応答終了", "Response finished").into()
                    },
                    tone: if e.failed { Tone::Error } else { Tone::Info },
                },
            )),
        }
    }

    for r in &input.replies {
        if let Some(i) = turn_of(&starts, &r.ts)
            && turns[i].reply.as_ref().is_none_or(|(t, _)| *t <= r.ts)
            && let Some(line) = first_line(&r.text, REPLY_CHARS)
        {
            turns[i].reply = Some((r.ts, line));
        }
    }

    for n in &input.notes {
        let step = Step::Note {
            ts: rfc(&n.ts),
            text: one_line(&n.text, 200),
            tone: n.tone,
        };
        match turn_of(&starts, &n.ts) {
            Some(i) => {
                turns[i].interrupted |= n.interrupt;
                turns[i].steps.push((Some(n.ts), step));
            }
            None => before.push((n.ts, step)),
        }
    }

    // ツール行に付けた承認待ちは注記にしない
    let mut linked = std::collections::HashSet::new();
    let last = turns.len().checked_sub(1);
    for t in &input.tools {
        let i = match t.ts {
            Some(ts) => turn_of(&starts, &ts),
            None => last,
        };
        let Some(i) = i else { continue };
        let approval = input.attentions.iter().find(|a| {
            a.kind == AttentionKind::Approval && a.call_id.as_deref() == Some(&t.call_id)
        });
        if approval.is_some() {
            linked.insert(t.call_id.clone());
        }
        let still_running = input.live && Some(i) == last && turns[i].end.is_none();
        let status = if t.rejected {
            "rejected"
        } else if t.done && t.is_error {
            "error"
        } else if t.done {
            "ok"
        } else if approval.is_some_and(|a| a.state == "open") && still_running {
            "waiting"
        } else if still_running {
            "running"
        } else {
            "unknown"
        };
        let b = &mut turns[i];
        b.tool_count += 1;
        if matches!(status, "error" | "rejected") {
            b.failed_count += 1;
        }
        if status == "ok"
            && t.additions + t.deletions > 0
            && let Some(p) = &t.path
        {
            b.edited.insert(p.clone());
            b.additions += t.additions;
            b.deletions += t.deletions;
        }
        b.steps.push((
            t.ts,
            Step::Tool {
                ts: t.ts.as_ref().map(rfc),
                name: t.name.clone(),
                title: one_line(&t.title, 200),
                status,
                duration_sec: match (&t.ts, &t.done_ts) {
                    (Some(a), Some(b)) => Some(secs(a, b)),
                    _ => None,
                },
                additions: t.additions,
                deletions: t.deletions,
                approval: approval.map(|a| ApprovalOut {
                    waited_sec: a.resolved.as_ref().map(|r| secs(&a.created, r)),
                    state: a.state.clone(),
                }),
            },
        ));
    }

    for a in &input.attentions {
        if a.call_id.as_ref().is_some_and(|c| linked.contains(c)) {
            continue;
        }
        let step = attention_note(a);
        match turn_of(&starts, &a.created) {
            Some(i) => turns[i].steps.push((Some(a.created), step)),
            None => before.push((a.created, step)),
        }
    }

    before.sort_by_key(|(t, _)| *t);
    let total = turns.len();
    let turns_omitted = total.saturating_sub(MAX_TURNS);
    let out: Vec<TurnOut> = turns
        .into_iter()
        .enumerate()
        .skip(turns_omitted)
        .map(|(i, mut b)| {
            // 時刻のない手順は最後に（安定ソート）
            b.steps.sort_by_key(|(t, _)| (t.is_none(), *t));
            let steps_omitted = b.steps.len().saturating_sub(MAX_STEPS);
            let is_last = i + 1 == total;
            let outcome = match b.end {
                Some((_, true)) => "failed",
                Some((_, false)) => "finished",
                None if b.interrupted => "interrupted",
                None if is_last && input.live => "working",
                None => "unknown",
            };
            TurnOut {
                index: i + 1,
                started_at: rfc(&b.start),
                prompt: b.prompt,
                ended_at: b.end.as_ref().map(|(t, _)| rfc(t)),
                outcome,
                duration_sec: b.end.as_ref().map(|(t, _)| secs(&b.start, t)),
                tool_count: b.tool_count,
                failed_count: b.failed_count,
                edited_files: b.edited.len(),
                additions: b.additions,
                deletions: b.deletions,
                reply: b.reply.map(|(_, r)| r),
                steps: b
                    .steps
                    .into_iter()
                    .skip(steps_omitted)
                    .map(|(_, s)| s)
                    .collect(),
                steps_omitted,
            }
        })
        .collect();
    Timeline {
        before: before.into_iter().map(|(_, s)| s).collect(),
        turns: out,
        turns_omitted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn t(min: u32, sec: u32) -> Ts {
        Utc.with_ymd_and_hms(2026, 11, 26, 13, min, sec).unwrap()
    }

    fn tool(id: &str, name: &str, title: &str, at: Ts, done: Option<Ts>) -> Tool {
        Tool {
            call_id: id.into(),
            name: name.into(),
            title: title.into(),
            ts: Some(at),
            done_ts: done,
            done: done.is_some(),
            is_error: false,
            rejected: false,
            path: None,
            additions: 0,
            deletions: 0,
        }
    }

    fn note(at: Ts, text: &str) -> Note {
        Note {
            ts: at,
            text: text.into(),
            tone: Tone::Info,
            interrupt: false,
        }
    }

    fn tools_of(turn: &TurnOut) -> Vec<(String, String, &'static str, Option<i64>)> {
        turn.steps
            .iter()
            .filter_map(|s| match s {
                Step::Tool {
                    name,
                    title,
                    status,
                    duration_sec,
                    ..
                } => Some((name.clone(), title.clone(), *status, *duration_sec)),
                _ => None,
            })
            .collect()
    }

    /// スクリーンショットの状況：開始→依頼1（承認1件・応答終了）→依頼2（ツール4回、稼働中）
    fn sample(live: bool) -> Input {
        let mut edit = tool("e1", "Edit", "src/api/chart.ts", t(29, 40), Some(t(29, 41)));
        edit.path = Some("src/api/chart.ts".into());
        edit.additions = 12;
        edit.deletions = 3;
        let mut test = tool("b2", "Bash", "npm test", t(29, 50), Some(t(30, 5)));
        test.is_error = true;
        Input {
            prompts: vec![
                Prompt {
                    ts: t(29, 0),
                    text: "テストを直して\n  ください".into(),
                },
                Prompt {
                    ts: t(27, 10),
                    text: "start".into(),
                },
            ],
            tools: vec![
                tool(
                    "b1",
                    "Bash",
                    "ls /Users/me/.claude/projects",
                    t(27, 12),
                    Some(t(27, 30)),
                ),
                tool("r1", "Read", "src/api/chart.ts", t(29, 10), Some(t(29, 10))),
                edit,
                test,
                tool("b3", "Bash", "npm test -- --watch=false", t(30, 20), None),
            ],
            replies: vec![
                Reply {
                    ts: t(27, 40),
                    text: "\n「start」だけだと分かりませんでした。\n次のどれをしますか".into(),
                },
                Reply {
                    ts: t(27, 35),
                    text: "途中経過".into(),
                },
            ],
            notes: vec![note(t(27, 0), "セッション開始")],
            ends: vec![
                TurnEnd {
                    ts: t(27, 45),
                    failed: false,
                },
                TurnEnd {
                    ts: t(27, 46),
                    failed: false,
                },
            ],
            attentions: vec![Attention {
                call_id: Some("b1".into()),
                kind: AttentionKind::Approval,
                summary: "Bash: ls".into(),
                created: t(27, 13),
                resolved: Some(t(27, 21)),
                state: "resolved".into(),
            }],
            live,
        }
    }

    #[test]
    fn groups_tools_under_each_prompt_in_time_order() {
        let tl = build(sample(true));
        assert_eq!(tl.turns.len(), 2);
        assert_eq!(
            tl.before,
            vec![Step::Note {
                ts: rfc(&t(27, 0)),
                text: "セッション開始".into(),
                tone: Tone::Info
            }]
        );
        let first = &tl.turns[0];
        assert_eq!((first.index, first.prompt.as_str()), (1, "start"));
        assert_eq!(first.outcome, "finished");
        assert_eq!(first.duration_sec, Some(35));
        assert_eq!(
            first.reply.as_deref(),
            Some("「start」だけだと分かりませんでした。"),
            "依頼の最後の応答の1行目"
        );
        let Step::Tool { approval, .. } = &first.steps[0] else {
            panic!()
        };
        assert_eq!(
            approval,
            &Some(ApprovalOut {
                waited_sec: Some(8),
                state: "resolved".into()
            }),
            "承認待ちはツール行に付け、注記を重ねない"
        );
        assert_eq!(first.steps.len(), 1);

        let second = &tl.turns[1];
        assert_eq!(
            second.prompt, "テストを直して ください",
            "改行・連続空白は1つに"
        );
        assert_eq!(second.outcome, "working");
        assert_eq!(second.duration_sec, None);
        assert_eq!(
            tools_of(second),
            vec![
                ("Read".into(), "src/api/chart.ts".into(), "ok", Some(0)),
                ("Edit".into(), "src/api/chart.ts".into(), "ok", Some(1)),
                ("Bash".into(), "npm test".into(), "error", Some(15)),
                (
                    "Bash".into(),
                    "npm test -- --watch=false".into(),
                    "running",
                    None
                ),
            ]
        );
        assert_eq!(
            (second.tool_count, second.failed_count, second.edited_files),
            (4, 1, 1)
        );
        assert_eq!((second.additions, second.deletions), (12, 3));
    }

    #[test]
    fn unfinished_tools_after_exit_are_unknown_not_running() {
        let tl = build(sample(false));
        let second = &tl.turns[1];
        assert_eq!(second.outcome, "unknown");
        assert_eq!(tools_of(second)[3].2, "unknown");
    }

    #[test]
    fn rejected_waiting_and_interrupted() {
        let mut i = sample(true);
        i.tools[0].done = true;
        i.tools[0].is_error = true;
        i.tools[0].rejected = true;
        i.tools
            .push(tool("b4", "Bash", "git push", t(30, 30), None));
        i.attentions.push(Attention {
            call_id: Some("b4".into()),
            kind: AttentionKind::Approval,
            summary: "Bash: git push".into(),
            created: t(30, 31),
            resolved: None,
            state: "open".into(),
        });
        let tl = build(i);
        assert_eq!(tools_of(&tl.turns[0])[0].2, "rejected");
        assert_eq!(tl.turns[0].failed_count, 1);
        let last = tools_of(&tl.turns[1]);
        assert_eq!(last.last().unwrap().2, "waiting");

        let mut j = sample(false);
        j.ends.clear();
        j.notes.push(Note {
            ts: t(29, 55),
            text: "中断しました".into(),
            tone: Tone::Warn,
            interrupt: true,
        });
        let tl = build(j);
        assert_eq!(tl.turns[1].outcome, "interrupted");
        assert_eq!(
            tl.turns[0].outcome, "unknown",
            "Stopがなければ終わり方は不明"
        );
    }

    #[test]
    fn without_conversation_log_shows_lifecycle_and_attention_as_notes() {
        let i = Input {
            notes: vec![note(t(27, 0), "セッション開始")],
            ends: vec![TurnEnd {
                ts: t(28, 0),
                failed: true,
            }],
            attentions: vec![Attention {
                call_id: None,
                kind: AttentionKind::Input,
                summary: "Claude needs your permission".into(),
                created: t(27, 30),
                resolved: None,
                state: "open".into(),
            }],
            live: true,
            ..Default::default()
        };
        let tl = build(i);
        assert!(tl.turns.is_empty());
        let texts: Vec<String> = tl
            .before
            .iter()
            .map(|s| match s {
                Step::Note { text, .. } => text.clone(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(
            texts,
            vec![
                "セッション開始",
                "入力を求められました: Claude needs your permission（対応待ち）",
                "応答がエラーで終了"
            ]
        );
    }

    #[test]
    fn keeps_latest_turns_and_steps_within_limits() {
        let mut i = Input::default();
        for k in 0..(MAX_TURNS as u32 + 5) {
            i.prompts.push(Prompt {
                ts: Utc.with_ymd_and_hms(2026, 11, 26, 0, k, 0).unwrap(),
                text: format!("依頼{k}"),
            });
        }
        let last = i.prompts.last().unwrap().ts;
        for k in 0..(MAX_STEPS + 3) {
            let at = last + chrono::Duration::milliseconds(k as i64 + 1);
            i.tools.push(tool(
                &format!("x{k}"),
                "Read",
                &format!("f{k}"),
                at,
                Some(at),
            ));
        }
        let tl = build(i);
        assert_eq!(tl.turns_omitted, 5);
        assert_eq!(tl.turns.len(), MAX_TURNS);
        assert_eq!(tl.turns[0].index, 6, "番号は省略した依頼も数える");
        let lt = tl.turns.last().unwrap();
        assert_eq!((lt.steps.len(), lt.steps_omitted), (MAX_STEPS, 3));
        assert_eq!(lt.tool_count, MAX_STEPS + 3);
        assert_eq!(tools_of(lt)[0].1, "f3", "古い手順から省く");
    }
}
