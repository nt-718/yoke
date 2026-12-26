//! runの活動状態と注意事項（承認待ち等）のreducer。純粋関数。
//!
//! - 公式シグナル（hooks等）のみで遷移し、無出力時間やPTY出力の正規表現では遷移しない。
//! - Stopは応答終了（response_finished）であり、タスク完了やプロセス終了ではない。
//! - プロセス終了は活動状態より優先し、実効活動状態をunknownにする。
//! - 古いシグナル（同一チャネルでsequenceが小さい）で状態を巻き戻さない。

use super::types::{ActivityState, AttentionKind, AttentionState, ProcessState};
use serde::{Deserialize, Serialize};
use yoke_i18n::{tr, trf};

/// StopFailure（応答がエラーで終了）の理由。活動履歴で応答終了の失敗を見分けるのに使う
pub fn reason_stop_failure() -> &'static str {
    tr!(
        "応答がエラーで終了（StopFailure）",
        "Response ended with an error (StopFailure)"
    )
}

// 理由はDBに残る。言語を切り替えた後も読めるよう、どちらの言語で書いたものも判定する
pub fn is_stop_failure_reason(reason: &str) -> bool {
    reason == "応答がエラーで終了（StopFailure）" // i18n-ignore
        || reason == "Response ended with an error (StopFailure)"
}

pub fn is_compact_reason(reason: &str) -> bool {
    reason.starts_with("コンテキスト圧縮") || reason.starts_with("After context compaction") // i18n-ignore
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttentionRec {
    /// native request/tool IDから作る安定ID。
    pub request_id: String,
    pub kind: AttentionKind,
    pub state: AttentionState,
    pub summary: String,
    pub turn_id: Option<String>,
    /// ネイティブIDで紐付けられていない補完的な注意事項。
    pub weak: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingTool {
    pub tool_use_id: String,
    pub tool_name: String,
    pub input_digest: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunActivity {
    pub process: ProcessState,
    pub activity: ActivityState,
    pub reason: Option<String>,
    pub source: Option<String>,
    pub last_hook_seq: Option<i64>,
    pub current_turn: Option<String>,
    pub permission_request_seen: bool,
    pub pending_tools: Vec<PendingTool>,
    pub attentions: Vec<AttentionRec>,
}

impl Default for RunActivity {
    fn default() -> Self {
        Self {
            process: ProcessState::Starting,
            activity: ActivityState::Unknown,
            reason: None,
            source: None,
            last_hook_seq: None,
            current_turn: None,
            permission_request_seen: false,
            pending_tools: vec![],
            attentions: vec![],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HookKind {
    SessionStart {
        source: Option<String>,
    },
    UserPromptSubmit,
    PreToolUse {
        tool_use_id: Option<String>,
        tool_name: String,
        input_digest: String,
    },
    PermissionRequest {
        tool_name: String,
        input_digest: String,
        summary: String,
    },
    PostToolUse {
        tool_use_id: Option<String>,
    },
    PostToolUseFailure {
        tool_use_id: Option<String>,
    },
    PermissionDenied {
        tool_use_id: Option<String>,
    },
    Notification {
        notification_type: Option<String>,
        message: String,
    },
    Stop,
    StopFailure {
        message: String,
    },
    SessionEnd {
        reason: Option<String>,
    },
    Other {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    ProcessRunning,
    ProcessExited {
        expected: bool,
        exit_code: Option<i64>,
    },
    ProcessFailed {
        message: String,
    },
    ProcessLost,
    /// チャットで答えた・端末で承認の画面が閉じた（フックの中継から分かる。DEC-20261130-chat-approvals-questions）
    PermissionClosed {
        request_id: String,
        outcome: PermissionOutcome,
    },
    Hook {
        seq: Option<i64>,
        prompt_id: Option<String>,
        kind: HookKind,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionOutcome {
    /// 許可・質問への回答をCLIへ渡した
    Answered,
    /// 拒否の理由をCLIへ渡した（CLIは続ける）
    Denied,
    /// 拒否して止めた（CLIは次の入力を待つ）
    Stopped,
    /// 答える前にCLIがフックを終了した（端末でEscなど）。どう終わったかは分からない
    Vanished,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Effects {
    /// PermissionRequestで開いた（既に開いていた）承認のID
    pub permission_request_id: Option<String>,
    pub activity_changed: Option<(ActivityState, String)>,
    pub opened: Vec<AttentionRec>,
    /// (request_id, 新状態)
    pub closed: Vec<(String, AttentionState)>,
    pub ignored_as_stale: bool,
}

/// プロセス状態を考慮した実効活動状態。
pub fn effective_activity(s: &RunActivity) -> ActivityState {
    if !matches!(s.process, ProcessState::Running | ProcessState::Stopping) {
        return ActivityState::Unknown;
    }
    if s.attentions
        .iter()
        .any(|a| a.state == AttentionState::Open && a.kind == AttentionKind::Approval)
    {
        return ActivityState::AwaitingApproval;
    }
    s.activity
}

fn close_where(
    s: &mut RunActivity,
    fx: &mut Effects,
    to: AttentionState,
    pred: impl Fn(&AttentionRec) -> bool,
) {
    for a in s.attentions.iter_mut() {
        if a.state == AttentionState::Open && pred(a) {
            a.state = to;
            fx.closed.push((a.request_id.clone(), to));
        }
    }
}

fn set_activity(
    s: &mut RunActivity,
    fx: &mut Effects,
    state: ActivityState,
    reason: &str,
    source: &str,
) {
    if s.activity != state || s.reason.as_deref() != Some(reason) {
        fx.activity_changed = Some((state, reason.to_string()));
    }
    s.activity = state;
    s.reason = Some(reason.to_string());
    s.source = Some(source.to_string());
}

fn open(s: &mut RunActivity, fx: &mut Effects, rec: AttentionRec) {
    if s.attentions
        .iter()
        .any(|a| a.request_id == rec.request_id && a.state == AttentionState::Open)
    {
        return;
    }
    s.attentions.retain(|a| a.request_id != rec.request_id);
    fx.opened.push(rec.clone());
    s.attentions.push(rec);
    // 履歴の上限（閉じたものから捨てる）
    if s.attentions.len() > 64
        && let Some(pos) = s
            .attentions
            .iter()
            .position(|a| a.state != AttentionState::Open)
    {
        s.attentions.remove(pos);
    }
}

pub fn reduce(s: &mut RunActivity, signal: Signal) -> Effects {
    let mut fx = Effects::default();
    match signal {
        Signal::ProcessRunning => {
            s.process = ProcessState::Running;
        }
        Signal::ProcessExited { .. } | Signal::ProcessLost | Signal::ProcessFailed { .. } => {
            s.process = match signal {
                Signal::ProcessLost => ProcessState::Lost,
                Signal::ProcessFailed { .. } => ProcessState::Failed,
                _ => ProcessState::Exited,
            };
            // 対応先のプロセスが消えた注意事項は「古い」扱い（解決したとは言えない）
            close_where(s, &mut fx, AttentionState::Stale, |a| {
                matches!(a.kind, AttentionKind::Approval | AttentionKind::Input)
            });
            s.pending_tools.clear();
            if let Signal::ProcessFailed { message } = &signal {
                open(
                    s,
                    &mut fx,
                    AttentionRec {
                        request_id: "process:failed".into(),
                        kind: AttentionKind::Error,
                        state: AttentionState::Open,
                        summary: message.clone(),
                        turn_id: None,
                        weak: false,
                    },
                );
            }
            if let Signal::ProcessExited {
                expected: false,
                exit_code,
            } = &signal
                && (exit_code.is_some_and(|c| c != 0) || exit_code.is_none())
            {
                open(
                    s,
                    &mut fx,
                    AttentionRec {
                        request_id: "process:exit".into(),
                        kind: AttentionKind::Error,
                        state: AttentionState::Open,
                        summary: match exit_code {
                            Some(c) => trf!(
                                "プロセスが終了コード{c}で終了しました",
                                "The process exited with code {c}"
                            ),
                            None => tr!(
                                "プロセスがシグナルで終了しました",
                                "The process was ended by a signal"
                            )
                            .into(),
                        },
                        turn_id: None,
                        weak: false,
                    },
                );
            }
        }
        Signal::PermissionClosed {
            request_id,
            outcome,
        } => {
            let was_open = s
                .attentions
                .iter()
                .any(|a| a.request_id == request_id && a.state == AttentionState::Open);
            if !was_open {
                return fx;
            }
            close_where(s, &mut fx, AttentionState::Resolved, |a| {
                a.request_id == request_id
            });
            if has_open_approval(s) {
                return fx;
            }
            let (state, reason) = match outcome {
                PermissionOutcome::Answered => (
                    ActivityState::Working,
                    tr!("チャットで回答", "Answered in chat"),
                ),
                PermissionOutcome::Denied => (
                    ActivityState::Working,
                    tr!("チャットで拒否", "Denied in chat"),
                ),
                PermissionOutcome::Stopped => (
                    ActivityState::AwaitingInput,
                    tr!("チャットで拒否して停止", "Denied and stopped in chat"),
                ),
                PermissionOutcome::Vanished => (
                    ActivityState::Unknown,
                    tr!(
                        "承認の画面が閉じました（端末での中断など）",
                        "The approval screen closed (for example, interrupted in the terminal)"
                    ),
                ),
            };
            set_activity(s, &mut fx, state, reason, "hook");
        }
        Signal::Hook {
            seq,
            prompt_id,
            kind,
        } => {
            if let (Some(last), Some(seq)) = (s.last_hook_seq, seq)
                && seq < last
            {
                fx.ignored_as_stale = true;
                return fx;
            }
            if let Some(seq) = seq {
                s.last_hook_seq = Some(seq);
            }
            if !matches!(s.process, ProcessState::Running | ProcessState::Stopping)
                && s.process != ProcessState::Starting
            {
                // 終了後に遅れて届いたhookは状態を変えない
                fx.ignored_as_stale = true;
                return fx;
            }
            apply_hook(s, &mut fx, prompt_id, kind);
        }
    }
    fx
}

fn apply_hook(s: &mut RunActivity, fx: &mut Effects, prompt_id: Option<String>, kind: HookKind) {
    const SRC: &str = "hook";
    match kind {
        HookKind::SessionStart { source } => {
            s.current_turn = None;
            let reason = match source.as_deref() {
                Some("resume") => tr!(
                    "セッション再開（詳細状態はプロンプト送信後に取得）",
                    "Session resumed (details available after a prompt)"
                ),
                Some("clear") => tr!("会話クリア", "Conversation cleared"),
                Some("compact") => tr!("コンテキスト圧縮後", "After context compaction"),
                _ => tr!(
                    "セッション開始（詳細状態はプロンプト送信後に取得）",
                    "Session started (details available after a prompt)"
                ),
            };
            set_activity(s, fx, ActivityState::Unknown, reason, SRC);
        }
        HookKind::UserPromptSubmit => {
            let prev_turn = s.current_turn.clone();
            s.current_turn = prompt_id.clone();
            // 新しいプロンプトが送られた＝前のターンの承認/入力待ちは処理済み
            close_where(s, fx, AttentionState::Resolved, |a| {
                matches!(a.kind, AttentionKind::Approval | AttentionKind::Input)
                    && (a.turn_id != prompt_id || a.turn_id == prev_turn)
            });
            close_where(s, fx, AttentionState::Resolved, |a| {
                a.kind == AttentionKind::Error && a.request_id.starts_with("stop-failure")
            });
            s.pending_tools.clear();
            set_activity(
                s,
                fx,
                ActivityState::Working,
                tr!("プロンプト送信", "Prompt sent"),
                SRC,
            );
        }
        HookKind::PreToolUse {
            tool_use_id,
            tool_name,
            input_digest,
        } => {
            if let Some(id) = tool_use_id {
                s.pending_tools.push(PendingTool {
                    tool_use_id: id,
                    tool_name,
                    input_digest,
                });
                if s.pending_tools.len() > 32 {
                    s.pending_tools.remove(0);
                }
            }
            // 弱い入力待ち（ID無し）はツール実行開始で解消
            close_where(s, fx, AttentionState::Resolved, |a| {
                a.kind == AttentionKind::Input
            });
            if !has_open_approval(s) {
                set_activity(
                    s,
                    fx,
                    ActivityState::Working,
                    tr!("ツール実行", "Running a tool"),
                    SRC,
                );
            }
        }
        HookKind::PermissionRequest {
            tool_name,
            input_digest,
            summary,
        } => {
            s.permission_request_seen = true;
            // 同じ内容のPreToolUseに紐付けてIDを得る
            let linked = s
                .pending_tools
                .iter()
                .rev()
                .find(|p| p.tool_name == tool_name && p.input_digest == input_digest)
                .map(|p| p.tool_use_id.clone());
            let (request_id, weak) = match linked {
                Some(id) => (format!("tool:{id}"), false),
                None => (
                    format!(
                        "perm:{}:{}",
                        s.current_turn.as_deref().unwrap_or("-"),
                        input_digest
                    ),
                    false,
                ),
            };
            fx.permission_request_id = Some(request_id.clone());
            open(
                s,
                fx,
                AttentionRec {
                    request_id,
                    kind: AttentionKind::Approval,
                    state: AttentionState::Open,
                    summary,
                    turn_id: s.current_turn.clone(),
                    weak,
                },
            );
            set_activity(
                s,
                fx,
                ActivityState::AwaitingApproval,
                tr!(
                    "承認要求（PermissionRequest）",
                    "Approval request (PermissionRequest)"
                ),
                SRC,
            );
        }
        HookKind::PostToolUse { tool_use_id }
        | HookKind::PostToolUseFailure { tool_use_id }
        | HookKind::PermissionDenied { tool_use_id } => {
            if let Some(id) = &tool_use_id {
                let rid = format!("tool:{id}");
                close_where(s, fx, AttentionState::Resolved, |a| a.request_id == rid);
                s.pending_tools.retain(|p| &p.tool_use_id != id);
            }
            // 通知由来の弱い承認待ちは、そのターンで次のツール完了が来たら解消（ID無しのため推定）
            let turn = s.current_turn.clone();
            close_where(s, fx, AttentionState::Resolved, |a| {
                a.weak && a.kind == AttentionKind::Approval && a.turn_id == turn
            });
            if !has_open_approval(s) {
                set_activity(
                    s,
                    fx,
                    ActivityState::Working,
                    tr!("ツール完了", "Tool finished"),
                    SRC,
                );
            }
        }
        HookKind::Notification {
            notification_type,
            message,
        } => match notification_type.as_deref() {
            Some("permission_prompt") => {
                // PermissionRequestを受信しているrunでは補完不要（遅延発火で再オープンしない）
                if !s.permission_request_seen && !has_open_approval(s) {
                    let turn = s.current_turn.clone();
                    open(
                        s,
                        fx,
                        AttentionRec {
                            request_id: format!(
                                "notif:{}:{}",
                                turn.as_deref().unwrap_or("-"),
                                short(&message)
                            ),
                            kind: AttentionKind::Approval,
                            state: AttentionState::Open,
                            summary: message,
                            turn_id: turn,
                            weak: true,
                        },
                    );
                    set_activity(
                        s,
                        fx,
                        ActivityState::AwaitingApproval,
                        tr!(
                            "承認要求（Notification）",
                            "Approval request (Notification)"
                        ),
                        SRC,
                    );
                }
            }
            Some("elicitation_dialog")
            | Some("elicitation_url_dialog")
            | Some("agent_needs_input") => {
                let turn = s.current_turn.clone();
                open(
                    s,
                    fx,
                    AttentionRec {
                        request_id: format!(
                            "input:{}:{}",
                            turn.as_deref().unwrap_or("-"),
                            short(&message)
                        ),
                        kind: AttentionKind::Input,
                        state: AttentionState::Open,
                        summary: message,
                        turn_id: turn,
                        weak: true,
                    },
                );
                if !has_open_approval(s) {
                    set_activity(
                        s,
                        fx,
                        ActivityState::AwaitingInput,
                        tr!("入力要求（Notification）", "Input request (Notification)"),
                        SRC,
                    );
                }
            }
            Some("idle_prompt") => {
                // 無操作通知。完了判定には使わない。状態不明のときだけ入力待ちとみなす。
                if s.activity == ActivityState::Unknown {
                    set_activity(
                        s,
                        fx,
                        ActivityState::AwaitingInput,
                        tr!(
                            "入力待ち（idle通知）",
                            "Waiting for input (idle notification)"
                        ),
                        SRC,
                    );
                }
            }
            _ => {}
        },
        HookKind::Stop => {
            let turn = s.current_turn.clone();
            // ターン終了＝そのターンの承認/入力待ちは終わった
            close_where(s, fx, AttentionState::Resolved, |a| {
                matches!(a.kind, AttentionKind::Approval | AttentionKind::Input)
                    && (a.turn_id == turn || a.weak)
            });
            s.pending_tools.clear();
            set_activity(
                s,
                fx,
                ActivityState::ResponseFinished,
                tr!("応答終了（Stop）", "Response finished (Stop)"),
                SRC,
            );
        }
        HookKind::StopFailure { message } => {
            let turn = s.current_turn.clone();
            close_where(s, fx, AttentionState::Resolved, |a| {
                matches!(a.kind, AttentionKind::Approval | AttentionKind::Input)
                    && a.turn_id == turn
            });
            open(
                s,
                fx,
                AttentionRec {
                    request_id: format!("stop-failure:{}", turn.as_deref().unwrap_or("-")),
                    kind: AttentionKind::Error,
                    state: AttentionState::Open,
                    summary: if message.is_empty() {
                        tr!(
                            "応答がエラーで終了しました",
                            "The response ended with an error"
                        )
                        .into()
                    } else {
                        message
                    },
                    turn_id: turn,
                    weak: false,
                },
            );
            set_activity(
                s,
                fx,
                ActivityState::ResponseFinished,
                reason_stop_failure(),
                SRC,
            );
        }
        HookKind::SessionEnd { reason } => {
            close_where(s, fx, AttentionState::Stale, |a| {
                matches!(a.kind, AttentionKind::Approval | AttentionKind::Input)
            });
            let r = trf!(
                "セッション終了（{}）",
                "Session ended ({})",
                reason.as_deref().unwrap_or("other")
            );
            set_activity(s, fx, ActivityState::Unknown, &r, SRC);
        }
        HookKind::Other { .. } => {}
    }
}

/// CLIが画面で答えを待っているか（承認・質問・入力要求）。この間に貼り付け＋Enterを送ると、
/// 文は無視されEnterだけが選択中の答え（Yes）を確定させうる（DEC-20261130-chat-approvals-questions）。
pub fn is_waiting_for_answer(s: &RunActivity) -> bool {
    s.attentions.iter().any(|a| {
        a.state == AttentionState::Open
            && matches!(a.kind, AttentionKind::Approval | AttentionKind::Input)
    })
}

fn has_open_approval(s: &RunActivity) -> bool {
    s.attentions
        .iter()
        .any(|a| a.state == AttentionState::Open && a.kind == AttentionKind::Approval)
}

fn short(s: &str) -> String {
    let mut h: u64 = 1469598103934665603;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_reasons_are_recognized_in_either_language() {
        // DBに残った理由は、書いたときの言語と違う言語で読まれることがある
        let langs = [yoke_i18n::Lang::Ja, yoke_i18n::Lang::En];
        for w in langs {
            let (fail, compact) = yoke_i18n::with_lang(w, || {
                let mut s = RunActivity::default();
                let mut fx = Effects::default();
                apply_hook(
                    &mut s,
                    &mut fx,
                    None,
                    HookKind::SessionStart {
                        source: Some("compact".into()),
                    },
                );
                (reason_stop_failure(), s.reason.clone().unwrap_or_default())
            });
            for r in langs {
                yoke_i18n::with_lang(r, || {
                    assert!(is_stop_failure_reason(fail), "{fail}");
                    assert!(is_compact_reason(&compact), "{compact}");
                    assert!(!is_compact_reason(fail) && !is_stop_failure_reason(&compact));
                });
            }
        }
    }

    fn running() -> RunActivity {
        let mut s = RunActivity::default();
        reduce(&mut s, Signal::ProcessRunning);
        s
    }
    fn hook(s: &mut RunActivity, seq: i64, prompt: &str, kind: HookKind) -> Effects {
        reduce(
            s,
            Signal::Hook {
                seq: Some(seq),
                prompt_id: Some(prompt.into()),
                kind,
            },
        )
    }

    #[test]
    fn startup_is_unknown_until_official_signal() {
        let s = running();
        assert_eq!(effective_activity(&s), ActivityState::Unknown);
    }

    #[test]
    fn permission_request_is_awaiting_and_stop_is_response_finished() {
        let mut s = running();
        hook(&mut s, 1, "p1", HookKind::UserPromptSubmit);
        assert_eq!(effective_activity(&s), ActivityState::Working);
        hook(
            &mut s,
            2,
            "p1",
            HookKind::PreToolUse {
                tool_use_id: Some("t1".into()),
                tool_name: "Bash".into(),
                input_digest: "d1".into(),
            },
        );
        let fx = hook(
            &mut s,
            3,
            "p1",
            HookKind::PermissionRequest {
                tool_name: "Bash".into(),
                input_digest: "d1".into(),
                summary: "Bash: npm test".into(),
            },
        );
        assert_eq!(fx.opened.len(), 1);
        assert_eq!(fx.opened[0].request_id, "tool:t1");
        assert_eq!(effective_activity(&s), ActivityState::AwaitingApproval);
        hook(
            &mut s,
            4,
            "p1",
            HookKind::PostToolUse {
                tool_use_id: Some("t1".into()),
            },
        );
        assert_eq!(effective_activity(&s), ActivityState::Working);
        hook(&mut s, 5, "p1", HookKind::Stop);
        assert_eq!(effective_activity(&s), ActivityState::ResponseFinished);
    }

    #[test]
    fn post_tool_use_of_other_tool_does_not_clear_approval() {
        let mut s = running();
        hook(&mut s, 1, "p1", HookKind::UserPromptSubmit);
        hook(
            &mut s,
            2,
            "p1",
            HookKind::PreToolUse {
                tool_use_id: Some("t1".into()),
                tool_name: "Bash".into(),
                input_digest: "a".into(),
            },
        );
        hook(
            &mut s,
            3,
            "p1",
            HookKind::PreToolUse {
                tool_use_id: Some("t2".into()),
                tool_name: "Read".into(),
                input_digest: "b".into(),
            },
        );
        hook(
            &mut s,
            4,
            "p1",
            HookKind::PermissionRequest {
                tool_name: "Bash".into(),
                input_digest: "a".into(),
                summary: "x".into(),
            },
        );
        hook(
            &mut s,
            5,
            "p1",
            HookKind::PostToolUse {
                tool_use_id: Some("t2".into()),
            },
        );
        assert_eq!(effective_activity(&s), ActivityState::AwaitingApproval);
    }

    #[test]
    fn stale_hook_does_not_roll_back() {
        let mut s = running();
        hook(&mut s, 10, "p1", HookKind::Stop);
        let fx = hook(&mut s, 5, "p1", HookKind::UserPromptSubmit);
        assert!(fx.ignored_as_stale);
        assert_eq!(effective_activity(&s), ActivityState::ResponseFinished);
    }

    #[test]
    fn process_exit_overrides_activity_and_marks_attention_stale() {
        let mut s = running();
        hook(
            &mut s,
            1,
            "p1",
            HookKind::PermissionRequest {
                tool_name: "Bash".into(),
                input_digest: "a".into(),
                summary: "x".into(),
            },
        );
        let fx = reduce(
            &mut s,
            Signal::ProcessExited {
                expected: true,
                exit_code: Some(0),
            },
        );
        assert_eq!(fx.closed[0].1, AttentionState::Stale);
        assert_eq!(effective_activity(&s), ActivityState::Unknown);
        // 終了後のhookは無視
        let fx = hook(&mut s, 2, "p1", HookKind::UserPromptSubmit);
        assert!(fx.ignored_as_stale);
    }

    #[test]
    fn idle_notification_does_not_mark_completion_or_override_working() {
        let mut s = running();
        hook(&mut s, 1, "p1", HookKind::UserPromptSubmit);
        hook(
            &mut s,
            2,
            "p1",
            HookKind::Notification {
                notification_type: Some("idle_prompt".into()),
                message: "idle".into(),
            },
        );
        assert_eq!(effective_activity(&s), ActivityState::Working);
    }

    #[test]
    fn late_permission_prompt_notification_does_not_reopen() {
        let mut s = running();
        hook(&mut s, 1, "p1", HookKind::UserPromptSubmit);
        hook(
            &mut s,
            2,
            "p1",
            HookKind::PreToolUse {
                tool_use_id: Some("t1".into()),
                tool_name: "Bash".into(),
                input_digest: "a".into(),
            },
        );
        hook(
            &mut s,
            3,
            "p1",
            HookKind::PermissionRequest {
                tool_name: "Bash".into(),
                input_digest: "a".into(),
                summary: "x".into(),
            },
        );
        hook(
            &mut s,
            4,
            "p1",
            HookKind::PostToolUse {
                tool_use_id: Some("t1".into()),
            },
        );
        let fx = hook(
            &mut s,
            5,
            "p1",
            HookKind::Notification {
                notification_type: Some("permission_prompt".into()),
                message: "Claude needs permission".into(),
            },
        );
        assert!(fx.opened.is_empty());
        assert_eq!(effective_activity(&s), ActivityState::Working);
    }

    #[test]
    fn notification_only_versions_get_weak_approval_resolved_at_turn_end() {
        let mut s = running();
        hook(&mut s, 1, "p1", HookKind::UserPromptSubmit);
        let fx = hook(
            &mut s,
            2,
            "p1",
            HookKind::Notification {
                notification_type: Some("permission_prompt".into()),
                message: "needs permission".into(),
            },
        );
        assert!(fx.opened[0].weak);
        assert_eq!(effective_activity(&s), ActivityState::AwaitingApproval);
        hook(&mut s, 3, "p1", HookKind::Stop);
        assert_eq!(effective_activity(&s), ActivityState::ResponseFinished);
    }

    #[test]
    fn unexpected_nonzero_exit_opens_error() {
        let mut s = running();
        let fx = reduce(
            &mut s,
            Signal::ProcessExited {
                expected: false,
                exit_code: Some(1),
            },
        );
        assert_eq!(fx.opened[0].kind, AttentionKind::Error);
        let mut s2 = running();
        let fx = reduce(
            &mut s2,
            Signal::ProcessExited {
                expected: true,
                exit_code: Some(130),
            },
        );
        assert!(fx.opened.is_empty());
    }

    #[test]
    fn permission_closed_resolves_only_that_request() {
        let mut s = running();
        for (id, d) in [("t1", "d1"), ("t2", "d2")] {
            hook(
                &mut s,
                1,
                "p1",
                HookKind::PreToolUse {
                    tool_use_id: Some(id.into()),
                    tool_name: "Bash".into(),
                    input_digest: d.into(),
                },
            );
            let fx = hook(
                &mut s,
                1,
                "p1",
                HookKind::PermissionRequest {
                    tool_name: "Bash".into(),
                    input_digest: d.into(),
                    summary: d.into(),
                },
            );
            assert_eq!(fx.permission_request_id, Some(format!("tool:{id}")));
        }
        assert!(is_waiting_for_answer(&s));
        let close = |id: &str, outcome| Signal::PermissionClosed {
            request_id: id.into(),
            outcome,
        };
        let fx = reduce(&mut s, close("tool:t1", PermissionOutcome::Answered));
        assert_eq!(
            fx.closed,
            vec![("tool:t1".to_string(), AttentionState::Resolved)]
        );
        // もう1件が残っている間は承認待ちのまま
        assert_eq!(effective_activity(&s), ActivityState::AwaitingApproval);
        assert!(is_waiting_for_answer(&s));
        reduce(&mut s, close("tool:t2", PermissionOutcome::Stopped));
        assert!(!is_waiting_for_answer(&s));
        assert_eq!(effective_activity(&s), ActivityState::AwaitingInput);
        // 閉じた後に届いても何も変えない
        let fx = reduce(&mut s, close("tool:t2", PermissionOutcome::Vanished));
        assert_eq!(fx, Effects::default());
    }
}
