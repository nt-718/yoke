//! JSONL adapter for verification/lean. Calls the production reducer directly.
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use yoke_core::domain::activity::{self, HookKind, PermissionOutcome, RunActivity, Signal};
use yoke_i18n::{Lang, with_lang};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    Answered,
    Denied,
    Stopped,
    Vanished,
}

impl From<Outcome> for PermissionOutcome {
    fn from(value: Outcome) -> Self {
        match value {
            Outcome::Answered => Self::Answered,
            Outcome::Denied => Self::Denied,
            Outcome::Stopped => Self::Stopped,
            Outcome::Vanished => Self::Vanished,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct HookData {
    tool_use_id: Option<String>,
    tool_name: String,
    input_digest: String,
    summary: String,
    message: String,
    source: Option<String>,
    reason: Option<String>,
    notification_type: Option<String>,
}

fn wire_hook(name: String, data: HookData) -> Result<HookKind, String> {
    Ok(match name.as_str() {
        "UserPromptSubmit" => HookKind::UserPromptSubmit,
        "Stop" => HookKind::Stop,
        "SessionStart" => HookKind::SessionStart {
            source: data.source,
        },
        "PreToolUse" => HookKind::PreToolUse {
            tool_use_id: data.tool_use_id,
            tool_name: data.tool_name,
            input_digest: data.input_digest,
        },
        "PermissionRequest" => HookKind::PermissionRequest {
            tool_name: data.tool_name,
            input_digest: data.input_digest,
            summary: data.summary,
        },
        "PostToolUse" => HookKind::PostToolUse {
            tool_use_id: data.tool_use_id,
        },
        "PostToolUseFailure" => HookKind::PostToolUseFailure {
            tool_use_id: data.tool_use_id,
        },
        "PermissionDenied" => HookKind::PermissionDenied {
            tool_use_id: data.tool_use_id,
        },
        "StopFailure" => HookKind::StopFailure {
            message: data.message,
        },
        "SessionEnd" => HookKind::SessionEnd {
            reason: data.reason,
        },
        "idle_prompt"
        | "permission_prompt"
        | "elicitation_dialog"
        | "elicitation_url_dialog"
        | "agent_needs_input" => HookKind::Notification {
            notification_type: Some(name),
            message: data.message,
        },
        "Notification" => {
            if !matches!(
                data.notification_type.as_deref(),
                Some(
                    "idle_prompt"
                        | "permission_prompt"
                        | "elicitation_dialog"
                        | "elicitation_url_dialog"
                        | "agent_needs_input"
                )
            ) {
                return Err(format!(
                    "Notification:{}",
                    data.notification_type.as_deref().unwrap_or("<none>")
                ));
            }
            HookKind::Notification {
                notification_type: data.notification_type,
                message: data.message,
            }
        }
        _ => return Err(name),
    })
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum WireSignal {
    ProcessRunning,
    ProcessExited {
        expected: bool,
        exit_code: Option<i64>,
    },
    ProcessFailed {
        message: String,
    },
    ProcessLost,
    PermissionClosed {
        request_id: String,
        outcome: Outcome,
    },
    Hook {
        seq: Option<i64>,
        prompt_id: Option<String>,
        name: String,
        #[serde(default)]
        data: Box<HookData>,
    },
}

impl WireSignal {
    fn into_domain(self) -> Result<Signal, String> {
        Ok(match self {
            Self::ProcessRunning => Signal::ProcessRunning,
            Self::ProcessExited {
                expected,
                exit_code,
            } => Signal::ProcessExited {
                expected,
                exit_code,
            },
            Self::ProcessFailed { message } => Signal::ProcessFailed { message },
            Self::ProcessLost => Signal::ProcessLost,
            Self::PermissionClosed {
                request_id,
                outcome,
            } => Signal::PermissionClosed {
                request_id,
                outcome: outcome.into(),
            },
            Self::Hook {
                seq,
                prompt_id,
                name,
                data,
            } => Signal::Hook {
                seq,
                prompt_id,
                kind: wire_hook(name, *data)?,
            },
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    lang: String,
    initial: RunActivity,
    signals: Vec<WireSignal>,
}

fn snapshot(state: &RunActivity) -> Value {
    json!({
        "state": state,
        "effectiveActivity": activity::effective_activity(state),
        "waitingForAnswer": activity::is_waiting_for_answer(state),
    })
}

fn run(case: Case) -> Result<Value, String> {
    let lang = Lang::parse(&case.lang).ok_or("lang must be ja or en")?;
    Ok(with_lang(lang, || {
        let mut state = case.initial;
        let initial = snapshot(&state);
        let mut steps = Vec::new();
        let mut unsupported = Value::Null;
        for (index, wire) in case.signals.into_iter().enumerate() {
            let signal = match wire.into_domain() {
                Ok(signal) => signal,
                Err(name) => {
                    unsupported = json!({ "index": index, "name": name });
                    break;
                }
            };
            let fx = activity::reduce(&mut state, signal);
            let mut step = snapshot(&state);
            step["effects"] = json!({
                "permissionRequestId": fx.permission_request_id,
                "activityChanged": fx.activity_changed,
                "opened": fx.opened,
                "closed": fx.closed,
                "ignoredAsStale": fx.ignored_as_stale,
            });
            steps.push(step);
        }
        json!({ "id": case.id, "initial": initial, "steps": steps, "unsupported": unsupported })
    }))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let case: Case = serde_json::from_str(&line)?;
        let result = run(case).map_err(io::Error::other)?;
        serde_json::to_writer(&mut out, &result)?;
        writeln!(out)?;
    }
    out.flush()?;
    Ok(())
}
