use super::*;

pub(super) fn session_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let mut filter = obj(p);
    if let Some(agent) = opt_str(p, "agent") {
        filter["profileId"] = json!(c.resolve_agent(&json!({ "name": agent }))?);
    }
    Ok(json!(c.session_list(&filter)?))
}

pub(super) fn session_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.session_get(req_str(p, "sessionId")?)
}

/// 起動のプレビュー（起動しない）。エージェントは名前でも指定できる。
pub(super) fn session_plan(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let mut req = obj(p);
    if let Some(agent) = opt_str(p, "agent") {
        req["profileId"] = json!(c.resolve_agent(&json!({ "name": agent }))?);
    }
    if !req["managed"].is_null() {
        return Err(AppError::denied(tr!(
            "「任せる」は yoke の画面から始めてください",
            "Hand off work from the yoke window"
        )));
    }
    Ok(with_quota_note(c.session_plan_launch(&req)?))
}

/// 指示ファイルの診断の対象（プロジェクトと、任意でエージェント）
pub(super) fn context_target(c: &Core, p: &Value) -> Result<Value> {
    let mut req = json!({ "projectId": req_str(p, "projectId")? });
    if let Some(agent) = opt_str(p, "agent") {
        req["profileId"] = json!(c.resolve_agent(&json!({ "name": agent }))?);
    }
    Ok(req)
}

pub(super) fn context_check(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.context_check(&context_target(c, p)?)
}

pub(super) fn context_fix_plan(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let mut req = context_target(c, p)?;
    req["findingId"] = json!(req_str(p, "findingId")?);
    c.context_fix_plan(&req)
}

pub(super) fn context_fix_apply(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.context_fix_apply(req_str(p, "planId")?)
}

pub(super) fn session_context(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.run_context(req_str(p, "runId")?)
}

pub(super) fn session_context_analysis(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.context_analysis(req_str(p, "runId")?)
}

pub(super) fn context_recent(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.context_recent(p)
}

pub(super) fn session_handoff_draft(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.session_handoff_draft(req_str(p, "runId")?)
}

pub(super) fn session_fork_draft(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.session_fork_draft(req_str(p, "runId")?, req_str(p, "itemId")?)
}

pub(super) fn session_launch(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let request_id = opt_str(p, "requestId")
        .map(str::to_string)
        .unwrap_or_else(|| new_id("cli"));
    c.control_launch(caller, &request_id, req_str(p, "planId")?)
}

/// Claude Code のセッションを、前回の作業フォルダで再開する（plan → launch を1回で）。
pub(super) fn session_resume(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let sid = req_str(p, "sessionId")?;
    let s = c.session_get(sid)?;
    let task_id = s["taskId"].as_str().unwrap_or("").to_string();
    let plan = c.session_plan_launch(&json!({
        "taskId": task_id,
        "resumeSessionId": sid,
        "profilePolicy": opt_str(p, "profilePolicy").unwrap_or("snapshot"),
        "workspace": c.workspace_of_session(sid)?,
    }))?;
    let plan_id = plan["planId"]
        .as_str()
        .ok_or_else(|| {
            AppError::conflict(tr!(
                "再開の計画を作れませんでした",
                "Couldn't plan the resume"
            ))
        })?
        .to_string();
    c.control_launch(caller, &new_id("cli"), &plan_id)
}

pub(super) fn session_interrupted(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(json!(c.interrupted_list()?))
}

pub(super) fn session_resume_interrupted(c: &Core, caller: &Caller, _: &Value) -> Result<Value> {
    Ok(with_quota_note(
        c.interrupted_resume_with(None, |plan_id| {
            c.control_launch(caller, &new_id("cli"), plan_id)
        })?,
    ))
}

pub(super) fn session_rename(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.session_rename(
        req_str(p, "sessionId")?,
        p.get("name").and_then(Value::as_str).unwrap_or(""),
    )
}

/// 依頼の送信（貼り付け＋Enter。自動化 DEC-20261127-automations と同じ条件）。承認待ち・入力待ちには送らない。
pub(super) fn session_send(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let run_id = req_str(p, "runId")?;
    let text = p.get("text").and_then(Value::as_str).ok_or_else(|| {
        AppError::validation(tr!(
            "text（送る依頼）を指定してください",
            "Specify text (the request to send)"
        ))
    })?;
    if text.chars().count() > 100_000 {
        return Err(AppError::validation(tr!(
            "長すぎます（10万文字まで）",
            "Too long (up to 100,000 characters)"
        )));
    }
    if let Some(reason) = c.prompt_block_reason(run_id)? {
        return Err(AppError::conflict(reason));
    }
    let before = c.hook_seq(run_id);
    let chars = c.deliver_prompt(run_id, text)?;
    let mut out = with_quota_note(json!({ "runId": run_id, "sent": true, "chars": chars }));
    if let Some(w) = p.get("wait").filter(|w| w.is_object()) {
        let until = w
            .get("until")
            .and_then(Value::as_str)
            .unwrap_or("response_finished");
        out["wait"] = c
            .wait_run(run_id, until, wait_timeout(w)?, Some(before))
            .map_err(|e| AppError {
                message: trf!(
                    "依頼は送りました。{}",
                    "The request was sent. {}",
                    e.message
                ),
                ..e
            })?;
    }
    Ok(out)
}

pub(super) fn session_stop(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let mode = match opt_str(p, "mode").unwrap_or("graceful") {
        "interrupt" => StopMode::Interrupt,
        "graceful" => StopMode::Graceful,
        "force" => StopMode::Force,
        other => {
            return Err(AppError::validation(trf!(
                "mode は interrupt・graceful・force のどれかです（{other}）",
                "mode must be interrupt, graceful, or force ({other})"
            )));
        }
    };
    let run_id = req_str(p, "runId")?;
    // シェル・エディタのペインは止めない（人が閉じる）
    c.run_ctx(run_id)?;
    c.session_stop(run_id, mode)
}

pub(super) fn wait_timeout(p: &Value) -> Result<u64> {
    match p.get("timeoutSec") {
        None | Some(Value::Null) => Ok(WAIT_DEFAULT_SECS),
        Some(v) => v
            .as_u64()
            .filter(|n| (1..=WAIT_MAX_SECS).contains(n))
            .ok_or_else(|| {
                AppError::validation(trf!(
                    "timeoutSec は1〜{WAIT_MAX_SECS}秒で指定してください",
                    "timeoutSec must be 1–{WAIT_MAX_SECS} seconds"
                ))
            }),
    }
}

pub(super) fn session_wait(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let until = opt_str(p, "until").unwrap_or("response_finished");
    c.wait_run(req_str(p, "runId")?, until, wait_timeout(p)?, None)
}

/// 会話ログ（DEC-20261126-chat-view/DEC-20261126-activity-history-per-request）の直近の項目。端末の生出力は返さない。
pub(super) fn session_tail(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let run_id = req_str(p, "runId")?;
    let limit = p
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(20)
        .clamp(1, 200) as usize;
    let conv = c.conversation_read(run_id, None)?;
    if conv["available"] != json!(true) {
        return Ok(
            json!({ "runId": run_id, "available": false, "reason": conv["reason"], "items": [] }),
        );
    }
    let items: Vec<Value> = conv["items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i["kind"] != "thinking")
        .map(|i| {
            let text = match &i["tool"] {
                Value::Object(t) => format!(
                    "{}: {}",
                    t.get("name").and_then(Value::as_str).unwrap_or(""),
                    t.get("title").and_then(Value::as_str).unwrap_or("")
                ),
                _ => i["text"].as_str().unwrap_or("").to_string(),
            };
            // id はブックマーク（DEC-20261218-chat-bookmarks）に使う
            json!({ "id": i["id"], "kind": i["kind"], "ts": i["ts"], "text": truncate(&text, 8000) })
        })
        .collect();
    let skip = items.len().saturating_sub(limit);
    Ok(json!({ "runId": run_id, "available": true, "omitted": skip, "items": items[skip..] }))
}

pub(super) fn attention_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    let mut rows = c.attention_list(false)?;
    // 任せたことの確認待ちも同じ一覧に出す（DEC-20261226-hand-off）。答えるのは人で、ここからは答えられない
    for r in c.executions_waiting()? {
        rows.push(json!({
            "id": r["id"], "runId": r["parentRunId"], "kind": "managed", "state": "open", "waitingFor": r["waitingFor"],
            "summary": r["ask"]["title"], "ask": r["ask"], "createdAt": r["updatedAt"], "adapter": r["adapter"],
            "sessionId": r["parentSessionId"], "taskId": r["taskId"], "taskTitle": r["taskTitle"], "projectName": r["projectName"]
        }));
    }
    Ok(json!(rows))
}

/// 使用量の要約。実測トークン・CLI報告の推定費用・アカウントの利用枠は別々の値のまま返す。
pub(super) fn usage_summary(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.usage_summary(&json!({
        "range": { "from": opt_str(p, "from"), "to": opt_str(p, "to") },
        "filters": { "projectId": opt_str(p, "projectId") },
    }))
}
