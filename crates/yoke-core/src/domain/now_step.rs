//! いまの動き（DEC-20261202-live-activity-in-overview）：稼働中のセッションが今していること。会話ログの末尾と活動状態から作る。純粋関数。
//!
//! - 実行中のツール（会話ログに呼出があり、結果がまだない）を優先して出す。
//! - それがなく、公式シグナル（hooks）で作業中と分かっているときだけ「考え中」を出す。
//!   作業中かどうか分からない（Codex・hooks なし）ときは、考え中を推測しない。
//! - 応答終了・入力待ちのときは出さない（状態の表示で足りる）。
//! - ツールの要約は表示のたびに会話ログから作り、DBへ保存しない（docs/09）。

use super::types::ActivityState;
use serde::Serialize;

/// ツールの要約の表示上限
const TITLE_CHARS: usize = 120;
/// 末尾から遡る項目の上限（直近の依頼より前は見ない）
const LOOKBACK: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    User,
    Assistant,
    Thinking,
    Tool,
    System,
}

pub struct ToolIn<'a> {
    pub name: &'a str,
    pub title: &'a str,
    pub done: bool,
    pub done_ts: Option<&'a str>,
}

pub struct Item<'a> {
    pub kind: Kind,
    pub ts: Option<&'a str>,
    pub tool: Option<ToolIn<'a>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NowStep {
    /// ツールを実行中（承認待ちを含む）
    #[serde(rename_all = "camelCase")]
    Tool {
        name: String,
        title: String,
        /// 呼出の時刻
        since: Option<String>,
        /// 同時に実行中のほかのツールの数
        others: u32,
    },
    /// 応答を作っている（ツールの実行中ではない）
    #[serde(rename_all = "camelCase")]
    Thinking {
        /// 最後に会話ログが進んだ時刻
        since: Option<String>,
    },
}

pub fn now_step(items: &[Item], activity: ActivityState) -> Option<NowStep> {
    if matches!(
        activity,
        ActivityState::ResponseFinished | ActivityState::AwaitingInput
    ) {
        return None;
    }
    // 直近の依頼より後の、結果のないツール（新しい順）
    let mut running: Vec<(&ToolIn, Option<&str>)> = vec![];
    for it in items.iter().rev().take(LOOKBACK) {
        match it.kind {
            Kind::User => break,
            Kind::Tool => {
                if let Some(t) = &it.tool
                    && !t.done
                {
                    running.push((t, it.ts));
                }
            }
            _ => {}
        }
    }
    if let Some((t, ts)) = running.first() {
        return Some(NowStep::Tool {
            name: t.name.to_string(),
            title: clip_line(t.title, TITLE_CHARS),
            since: ts.map(str::to_string),
            others: (running.len() - 1) as u32,
        });
    }
    if activity != ActivityState::Working {
        return None;
    }
    let since = items
        .iter()
        .rev()
        .find(|it| it.kind != Kind::System)
        .and_then(|it| match &it.tool {
            Some(t) if t.done => t.done_ts.or(it.ts),
            _ => it.ts,
        })
        .map(str::to_string);
    Some(NowStep::Thinking { since })
}

/// 1行目だけを、上限の文字数で切る（切ったら「…」）
fn clip_line(s: &str, max: usize) -> String {
    let line = s
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    if line.chars().count() <= max {
        return line.to_string();
    }
    let mut out: String = line.chars().take(max).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(ts: &'static str) -> Item<'static> {
        Item {
            kind: Kind::User,
            ts: Some(ts),
            tool: None,
        }
    }
    fn text(kind: Kind, ts: &'static str) -> Item<'static> {
        Item {
            kind,
            ts: Some(ts),
            tool: None,
        }
    }
    fn tool(
        name: &'static str,
        title: &'static str,
        ts: &'static str,
        done_ts: Option<&'static str>,
    ) -> Item<'static> {
        Item {
            kind: Kind::Tool,
            ts: Some(ts),
            tool: Some(ToolIn {
                name,
                title,
                done: done_ts.is_some(),
                done_ts,
            }),
        }
    }

    #[test]
    fn a_tool_without_a_result_is_the_current_step() {
        let items = [
            user("t1"),
            tool("Read", "src/a.ts", "t2", Some("t3")),
            tool("Bash", "npm test\n--watch", "t4", None),
        ];
        assert_eq!(
            now_step(&items, ActivityState::Working),
            Some(NowStep::Tool {
                name: "Bash".into(),
                title: "npm test".into(),
                since: Some("t4".into()),
                others: 0
            })
        );
        // 承認待ちでも、待っているツールを出す
        assert!(matches!(
            now_step(&items, ActivityState::AwaitingApproval),
            Some(NowStep::Tool { .. })
        ));
        // 作業中か分からない（Codex 等）でも、会話ログで実行中と分かるツールは出す
        assert!(matches!(
            now_step(&items, ActivityState::Unknown),
            Some(NowStep::Tool { .. })
        ));
    }

    #[test]
    fn parallel_tools_show_the_newest_and_count_the_rest() {
        let items = [
            user("t1"),
            tool("Read", "a", "t2", None),
            tool("Read", "b", "t3", None),
            tool("Grep", "c", "t4", None),
        ];
        match now_step(&items, ActivityState::Working) {
            Some(NowStep::Tool { title, others, .. }) => {
                assert_eq!(title, "c");
                assert_eq!(others, 2);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn working_without_a_running_tool_is_thinking_since_the_last_progress() {
        let after_tool = [user("t1"), tool("Read", "a", "t2", Some("t3"))];
        assert_eq!(
            now_step(&after_tool, ActivityState::Working),
            Some(NowStep::Thinking {
                since: Some("t3".into())
            })
        );
        let after_prompt = [
            text(Kind::Assistant, "t0"),
            user("t1"),
            text(Kind::System, "t9"),
        ];
        assert_eq!(
            now_step(&after_prompt, ActivityState::Working),
            Some(NowStep::Thinking {
                since: Some("t1".into())
            })
        );
    }

    #[test]
    fn nothing_when_not_known_to_be_working() {
        let items = [user("t1"), text(Kind::Thinking, "t2")];
        assert_eq!(now_step(&items, ActivityState::Unknown), None);
        assert_eq!(now_step(&items, ActivityState::ResponseFinished), None);
        assert_eq!(now_step(&items, ActivityState::AwaitingInput), None);
        // 応答終了なら、結果のないツール（中断などで残ったもの）も出さない
        let left = [user("t1"), tool("Bash", "x", "t2", None)];
        assert_eq!(now_step(&left, ActivityState::ResponseFinished), None);
    }

    #[test]
    fn tools_before_the_latest_prompt_are_ignored() {
        let items = [
            user("t1"),
            tool("Bash", "old", "t2", None),
            user("t3"),
            text(Kind::Assistant, "t4"),
        ];
        assert_eq!(
            now_step(&items, ActivityState::Working),
            Some(NowStep::Thinking {
                since: Some("t4".into())
            })
        );
        assert_eq!(now_step(&items, ActivityState::Unknown), None);
    }

    #[test]
    fn long_titles_are_clipped() {
        let long = "x".repeat(300);
        let items = [
            user("t1"),
            Item {
                kind: Kind::Tool,
                ts: None,
                tool: Some(ToolIn {
                    name: "Bash",
                    title: &long,
                    done: false,
                    done_ts: None,
                }),
            },
        ];
        match now_step(&items, ActivityState::Working) {
            Some(NowStep::Tool { title, .. }) => assert_eq!(title.chars().count(), TITLE_CHARS + 1),
            other => panic!("{other:?}"),
        }
    }
}
