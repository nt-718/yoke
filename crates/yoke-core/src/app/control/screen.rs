use super::*;

pub(super) fn workspace_open(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let run_id = req_str(p, "runId")?;
    c.screen_open(caller, &json!({ "screen": "session", "id": run_id }))?;
    Ok(json!({ "runId": run_id, "opened": true }))
}

pub(super) fn workspace_arrange(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_arrange(caller, p)
}

// 画面の操作（DEC-20261129-assistant-screen-control）。確かめる内容は app/screen.rs
pub(super) fn screen_get(c: &Core, caller: &Caller, _: &Value) -> Result<Value> {
    c.screen_get(caller)
}

pub(super) fn screen_open(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_open(caller, p)
}

pub(super) fn screen_file(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_file(caller, p)
}

pub(super) fn screen_changes(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_changes(caller, p)
}

pub(super) fn screen_issue(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_issue(caller, p)
}

pub(super) fn screen_new_work(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_new_work(caller, p)
}

pub(super) fn screen_launch(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_launch(caller, p)
}

pub(super) fn screen_pane(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_pane(caller, p)
}
