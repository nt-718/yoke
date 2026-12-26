//! サブエージェントと裏の作業の状態・呼出との対応（DEC-20261210-show-subagents-and-background）。純粋関数だけ。
//!
//! - 状態は会話ログの記録だけで決める：呼出の結果が書かれたか、裏の作業の終わりの知らせ（`<task-notification>`）が届いたか。
//!   端末の出力から推測しない。
//! - メインのプロセスが終わった後も知らせのない裏の作業は「不明」にする（終わったかどうかを記録から確かめられないため）。
//! - 呼出とサブエージェントの会話ログの対応は、CLI の付けたID → 会話ログの属性の呼出ID → 依頼文の一致、の順に決める。

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkState {
    Running,
    Done,
    Failed,
    /// 拒否・中断・停止された
    Stopped,
    Unknown,
}

/// 呼出1件の記録
pub struct CallIn<'a> {
    /// 呼出の結果が書かれた
    pub done: bool,
    pub is_error: bool,
    /// ユーザーが実行を拒否した
    pub rejected: bool,
    /// 裏で動かした（結果は「始めた」という知らせで、終わりは後から届く）
    pub background: bool,
    /// 終わりの知らせの状態（CLI の値）。まだ届いていなければ None
    pub bg_status: Option<&'a str>,
}

/// live：メインのプロセスが動いている
pub fn work_state(c: &CallIn, live: bool) -> WorkState {
    if c.done && c.is_error {
        return if c.rejected {
            WorkState::Stopped
        } else {
            WorkState::Failed
        };
    }
    if !c.done {
        // 結果のないままプロセスが終わった呼出は、止まったもの
        return if live {
            WorkState::Running
        } else {
            WorkState::Stopped
        };
    }
    if !c.background {
        return WorkState::Done;
    }
    match c.bg_status.map(str::to_ascii_lowercase).as_deref() {
        None => {
            if live {
                WorkState::Running
            } else {
                WorkState::Unknown
            }
        }
        Some("completed" | "success" | "succeeded" | "done") => WorkState::Done,
        Some("failed" | "error") => WorkState::Failed,
        Some("killed" | "stopped" | "cancelled" | "canceled" | "interrupted" | "aborted") => {
            WorkState::Stopped
        }
        Some(_) => WorkState::Unknown,
    }
}

/// サブエージェントの呼出（どの会話の中か・ID・依頼文）
pub struct CallRef<'a> {
    pub call_id: &'a str,
    /// 結果に書かれた CLI のID（前面の呼出は終わるまでない）
    pub agent_id: Option<&'a str>,
    pub prompt: &'a str,
}

/// サブエージェントの会話ログ1つ
pub struct LogRef<'a> {
    pub agent_id: &'a str,
    /// 会話ログの属性に書かれた呼出のID（属性ファイルがなければ None）
    pub tool_use_id: Option<&'a str>,
    /// 会話ログの最初の依頼文
    pub first_prompt: Option<&'a str>,
}

/// 依頼文の一致を見る長さ（呼出の入力は表示用に省略されていることがある）
const PROMPT_PREFIX: usize = 200;

fn prompt_key(s: &str) -> String {
    s.trim().chars().take(PROMPT_PREFIX).collect()
}

/// 呼出ごとに、対応する会話ログの番号を返す。1つの会話ログは1つの呼出にだけ対応させる
pub fn link(calls: &[CallRef], logs: &[LogRef]) -> Vec<Option<usize>> {
    let mut out: Vec<Option<usize>> = vec![None; calls.len()];
    let mut used = vec![false; logs.len()];
    let mut pass = |m: &dyn Fn(&CallRef, &LogRef) -> bool| {
        for (ci, c) in calls.iter().enumerate() {
            if out[ci].is_some() {
                continue;
            }
            if let Some(li) = (0..logs.len()).find(|&li| !used[li] && m(c, &logs[li])) {
                out[ci] = Some(li);
                used[li] = true;
            }
        }
    };
    pass(&|c, l| c.agent_id == Some(l.agent_id));
    pass(&|c, l| l.tool_use_id == Some(c.call_id));
    pass(&|c, l| {
        let p = prompt_key(c.prompt);
        !p.is_empty() && l.first_prompt.is_some_and(|f| prompt_key(f) == p)
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(done: bool, bg: bool, status: Option<&str>) -> CallIn<'_> {
        CallIn {
            done,
            is_error: false,
            rejected: false,
            background: bg,
            bg_status: status,
        }
    }

    #[test]
    fn foreground_state_follows_the_result() {
        assert_eq!(
            work_state(&call(false, false, None), true),
            WorkState::Running
        );
        assert_eq!(work_state(&call(true, false, None), true), WorkState::Done);
        // 結果のないままプロセスが終わった
        assert_eq!(
            work_state(&call(false, false, None), false),
            WorkState::Stopped
        );
        let mut c = call(true, false, None);
        c.is_error = true;
        assert_eq!(work_state(&c, true), WorkState::Failed);
        c.rejected = true;
        assert_eq!(work_state(&c, true), WorkState::Stopped);
    }

    #[test]
    fn background_state_waits_for_the_notification() {
        // 「始めた」という結果だけでは終わっていない
        assert_eq!(
            work_state(&call(true, true, None), true),
            WorkState::Running
        );
        assert_eq!(
            work_state(&call(true, true, Some("completed")), true),
            WorkState::Done
        );
        assert_eq!(
            work_state(&call(true, true, Some("failed")), false),
            WorkState::Failed
        );
        assert_eq!(
            work_state(&call(true, true, Some("killed")), true),
            WorkState::Stopped
        );
        assert_eq!(
            work_state(&call(true, true, Some("weird")), true),
            WorkState::Unknown
        );
        // メインが終わって知らせがない
        assert_eq!(
            work_state(&call(true, true, None), false),
            WorkState::Unknown
        );
    }

    #[test]
    fn link_prefers_ids_then_prompt() {
        let calls = [
            CallRef {
                call_id: "t1",
                agent_id: Some("a1"),
                prompt: "x",
            },
            CallRef {
                call_id: "t2",
                agent_id: None,
                prompt: "調べて",
            },
            CallRef {
                call_id: "t3",
                agent_id: None,
                prompt: "直して",
            },
            CallRef {
                call_id: "t4",
                agent_id: None,
                prompt: "",
            },
        ];
        let logs = [
            LogRef {
                agent_id: "a3",
                tool_use_id: None,
                first_prompt: Some("  直して\n"),
            },
            LogRef {
                agent_id: "a2",
                tool_use_id: Some("t2"),
                first_prompt: Some("直して"),
            },
            LogRef {
                agent_id: "a1",
                tool_use_id: None,
                first_prompt: None,
            },
            LogRef {
                agent_id: "a4",
                tool_use_id: None,
                first_prompt: Some(""),
            },
        ];
        assert_eq!(link(&calls, &logs), vec![Some(2), Some(1), Some(0), None]);
    }
}
