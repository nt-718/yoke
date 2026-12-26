use super::*;

pub(super) fn issue_sources(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.issue_sources(req_str(p, "projectId")?)
}

/// 課題・PRの一覧。source（github/backlog）・repo・pr・project・state・mine・query は画面と同じ。
pub(super) fn issue_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.issue_list(req_str(p, "projectId")?, &obj(p))
}

pub(super) fn issue_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.issue_get(req_str(p, "projectId")?, req_str(p, "key")?)
}

pub(super) fn work_propose(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.work_propose(caller, p).map(with_quota_note_if_launch)
}

pub(super) fn launch_propose(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.launch_propose(caller, p).map(with_quota_note_if_launch)
}

pub(super) fn memory_propose(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.memory_propose(caller, p)
}

/// 反映すると起動する案には、利用枠を使う旨を添える。
pub(super) fn with_quota_note_if_launch(v: Value) -> Value {
    if v["preview"]["usesCliQuota"] == json!(true) {
        with_quota_note(v)
    } else {
        v
    }
}

/// 一覧。mine=true なら呼び出し元のrunが作ったものだけ。
pub(super) fn proposal_list(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let mut f = obj(p);
    if p.get("mine").and_then(Value::as_bool).unwrap_or(false) {
        match caller {
            Caller::Run(r) => f["callerRunId"] = json!(r),
            Caller::Human => {
                return Err(AppError::validation(tr!(
                    "--mine は yoke が起動したセッションからだけ使えます",
                    "--mine is available only from sessions started by yoke"
                )));
            }
        }
    }
    Ok(json!(c.proposal_list(&f)?))
}

pub(super) fn proposal_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.proposal_get(req_str(p, "id")?)
}

pub(super) fn proposal_wait(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let t = match p.get("timeoutSec") {
        None | Some(Value::Null) => crate::app::proposals::PROPOSAL_WAIT_MAX_SECS,
        Some(v) => v
            .as_u64()
            .filter(|n| (1..=crate::app::proposals::PROPOSAL_WAIT_MAX_SECS).contains(n))
            .ok_or_else(|| {
                AppError::validation(trf!(
                    "timeoutSec は1〜{}秒で指定してください",
                    "timeoutSec must be 1–{} seconds",
                    crate::app::proposals::PROPOSAL_WAIT_MAX_SECS
                ))
            })?,
    };
    c.proposal_wait(req_str(p, "id")?, t)
}
