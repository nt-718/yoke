use super::*;

pub(super) fn task_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.task_list(&obj(p))?))
}

pub(super) fn task_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.task_get(req_str(p, "id")?)
}

pub(super) fn task_create(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.task_create(
        req_str(p, "projectId")?,
        req_str(p, "title")?,
        p.get("objective").and_then(Value::as_str).unwrap_or(""),
    )
}

pub(super) fn task_update(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let rev = p
        .get("expectedRevision")
        .and_then(Value::as_i64)
        .ok_or_else(|| {
            AppError::validation(tr!(
                "expectedRevision（今の版）を指定してください",
                "Specify expectedRevision (the current revision)"
            ))
        })?;
    let id = req_str(p, "id")?;
    let mut patch = obj(p.get("patch").unwrap_or(&Value::Null));
    // 起動の設定（DEC-20261205-task-agent-model-mode）：指定した項目だけを今の値に重ねる。エージェントは名前でもよく、"" は既定
    if let Some(l) = patch.get("launch").and_then(Value::as_object).cloned() {
        let mut cur = c.task_get(id)?["launch"].clone();
        if !cur.is_object() {
            cur = json!({});
        }
        for (k, v) in l {
            match k.as_str() {
                "agent" => {
                    cur["profileId"] = match v.as_str() {
                        Some(a) if !a.trim().is_empty() => {
                            json!(c.resolve_agent(&json!({ "name": a }))?)
                        }
                        _ => Value::Null,
                    }
                }
                "model" | "permissionMode" | "effort" | "profileId" => cur[k.as_str()] = v,
                _ => {}
            }
        }
        patch["launch"] = cur;
    }
    c.task_update(id, rev, &patch)
}

pub(super) fn bookmark_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.bookmark_list(&obj(p))?))
}

pub(super) fn bookmark_add(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.bookmark_add(req_str(p, "runId")?, req_str(p, "itemId")?)
}

pub(super) fn bookmark_remove(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.bookmark_remove(req_str(p, "id")?)
}

/// お気に入りの付け外し（DEC-20261205-favorite-tasks）。on を省くと付ける
pub(super) fn task_set_favorite(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let on = p.get("on").and_then(Value::as_bool).unwrap_or(true);
    c.task_set_favorite(req_str(p, "id")?, on)
}

pub(super) fn task_archive(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = req_str(p, "id")?;
    let rev = c.task_get(id)?["revision"].as_i64().unwrap_or(0);
    c.task_update(id, rev, &json!({ "archived": true }))
}
