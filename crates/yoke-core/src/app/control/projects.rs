use super::*;

pub(super) fn project_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(json!(c.project_list(false)?))
}

pub(super) fn project_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_get(req_str(p, "id")?)
}

pub(super) fn project_places(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_places(req_str(p, "id")?)
}

/// フォルダの確認（登録しない）。
pub(super) fn project_inspect(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_inspect(req_str(p, "path")?)
}

/// フォルダをプロジェクトとして追加する（DEC-20261129-assistant-add-project）。
pub(super) fn project_add(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_add(req_str(p, "path")?, opt_str(p, "name"), &repo_names(p)?)
}

pub(super) fn repo_names(p: &Value) -> Result<Vec<String>> {
    match p.get("repos") {
        None | Some(Value::Null) => Ok(vec![]),
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| {
            AppError::validation(tr!(
                "repos は文字列の配列で指定してください",
                "repos must be an array of strings"
            ))
        }),
    }
}

pub(super) fn project_add_repos(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_add_repos_at(req_str(p, "id")?, req_str(p, "path")?, &repo_names(p)?)
}

/// 名前・既定のエージェント（"" で外す）。版を指定しなければ最新に対して更新する。
pub(super) fn project_update(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = req_str(p, "id")?;
    let cur = c.project_get(id)?;
    if cur["kind"] != "normal" || !cur["archivedAt"].is_null() {
        return Err(AppError::validation(tr!(
            "このプロジェクトは変更できません",
            "This project can't be changed"
        )));
    }
    let mut patch = json!({});
    if let Some(n) = p.get("name").and_then(Value::as_str) {
        crate::app::project_repos::check_visible_name(n)?;
        patch["displayName"] = json!(n);
    }
    if let Some(a) = p.get("agent").and_then(Value::as_str) {
        patch["defaultProfileId"] = if a.trim().is_empty() {
            Value::Null
        } else {
            json!(c.resolve_agent(&json!({ "name": a }))?)
        };
    }
    if patch.as_object().is_none_or(|o| o.is_empty()) {
        return Err(AppError::validation(tr!(
            "name か agent を指定してください",
            "Specify name or agent"
        )));
    }
    let rev = match p.get("expectedRevision").and_then(Value::as_i64) {
        Some(r) => r,
        None => cur["revision"].as_i64().unwrap_or(0),
    };
    c.project_update(id, rev, &patch)
}

pub(super) fn unit_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.unit_list(req_str(p, "projectId")?)
}

pub(super) fn unit_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.unit_get(req_str(p, "id")?)
}

pub(super) fn worktree_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = req_str(p, "projectId")?;
    c.project_get(id)?;
    Ok(json!(c.worktree_list(id)?))
}
