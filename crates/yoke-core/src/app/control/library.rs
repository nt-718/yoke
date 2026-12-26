use super::*;

pub(super) fn knowledge_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.knowledge_list(&obj(p))?))
}

pub(super) fn knowledge_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.knowledge_get(req_str(p, "id")?)
}

pub(super) fn playbook_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.playbook_list(&obj(p))?))
}

pub(super) fn playbook_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.playbook_get(&c.resolve_playbook(req_str(p, "playbook")?)?)
}

pub(super) fn tool_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.tool_list(&obj(p))?))
}

pub(super) fn tool_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.tool_get(&c.resolve_tool(req_str(p, "tool")?, false)?)
}

pub(super) fn tool_text<'a>(p: &'a Value, key: &str) -> &'a str {
    p.get(key).and_then(Value::as_str).unwrap_or("")
}

/// ファイルを参照として登録する（写さない・変えない）。登録済みならそれを返す。
pub(super) fn tool_register(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.tool_register(
        std::path::Path::new(req_str(p, "path")?),
        opt_str(p, "name"),
        tool_text(p, "purpose"),
        tool_text(p, "usage"),
    )
}

/// 指定した項目だけを変える（名前・用途・呼び方・場所）。
pub(super) fn tool_update(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.tool_update(&c.resolve_tool(req_str(p, "tool")?, false)?, p)
}

pub(super) fn tool_set_archived(c: &Core, p: &Value, archived: bool) -> Result<Value> {
    let id = c.resolve_tool(req_str(p, "tool")?, !archived)?;
    let t = c.tool_get(&id)?;
    let mut r = c.tool_archive(&id, t["revision"].as_i64().unwrap_or(0), archived)?;
    r["name"] = t["name"].clone();
    Ok(r)
}

pub(super) fn tool_archive(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    tool_set_archived(c, p, true)
}

pub(super) fn tool_restore(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    tool_set_archived(c, p, false)
}

pub(super) fn skill_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.skill_list(&obj(p))?))
}

/// 同梱の yoke-cli スキルをスキルの一覧へ追加する（既にあればそれを返す）。
/// CLIのスキルのフォルダへの配置（~/.claude/skills 等への書き込み）は、差分と配置先を画面で確かめてから行う。
pub(super) fn skill_install_bundled(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    c.skill_install_bundled()
}

pub(super) fn skill_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_get(&c.resolve_skill(req_str(p, "skill")?)?)
}

pub(super) fn skill_file_read(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_file_read(&c.resolve_skill(req_str(p, "skill")?)?, req_str(p, "path")?)
}

pub(super) fn skill_source_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(json!(c.skill_source_list()?))
}

pub(super) fn skill_source_candidates(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.skill_source_candidates(opt_str(p, "projectId"))?))
}

/// スキルのフォルダを登録する（ファイルは移動・変更しない）。CLIの既定の場所（候補）ならその種類で、
/// それ以外のフォルダは「既存のフォルダ」（native_reference）として登録する。画面の「その他のフォルダを選択…」と同じ。
pub(super) fn skill_source_add(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let path = req_str(p, "path")?;
    let dir = std::path::Path::new(path);
    if !dir.is_absolute() {
        return Err(AppError::validation(tr!(
            "フォルダは絶対パスで指定してください",
            "Specify the folder as an absolute path"
        )));
    }
    let project_id = opt_str(p, "projectId");
    let canonical = std::fs::canonicalize(dir).ok();
    let cand = c
        .skill_source_candidates(project_id)?
        .into_iter()
        .find(|x| {
            let cp = x["path"].as_str().unwrap_or("");
            cp == path
                || (canonical.is_some()
                    && std::fs::canonicalize(cp).ok().as_ref() == canonical.as_ref())
        });
    match cand {
        Some(x) => c.skill_source_add_candidate(project_id, x["path"].as_str().unwrap_or(""))?,
        None => {
            let label = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string());
            c.skill_source_add(dir, None, &label, "native_reference", false)?
        }
    };
    let canonical = std::fs::canonicalize(dir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    c.skill_source_list()?
        .into_iter()
        .find(|s| s["canonicalDirectory"] == canonical.as_str())
        .ok_or_else(|| {
            AppError::not_found(tr!(
                "登録したフォルダが見つかりません",
                "The registered folder was not found"
            ))
        })
}

/// 登録の解除（索引から外すだけ。ファイルは削除しない）。
pub(super) fn skill_source_remove(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = req_str(p, "id")?;
    if !c.skill_source_list()?.iter().any(|s| s["id"] == id) {
        return Err(AppError::not_found(tr!(
            "登録したフォルダが見つかりません",
            "The registered folder was not found"
        )));
    }
    c.skill_source_remove(id)?;
    Ok(json!({ "removed": true, "filesKept": true }))
}

pub(super) fn skill_scan(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    c.skill_scan()
}

pub(super) fn skill_create(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_create(
        req_str(p, "name")?,
        req_str(p, "description")?,
        p.get("body").and_then(Value::as_str).unwrap_or(""),
    )
}

pub(super) fn skill_duplicate(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_duplicate(&c.resolve_skill(req_str(p, "skill")?)?)
}

/// 構造チェック（スクリプトは実行しない）。
pub(super) fn skill_validate(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_validate(&c.resolve_skill(req_str(p, "skill")?)?)
}

pub(super) fn adapter_param(p: &Value) -> Result<Adapter> {
    Adapter::parse(req_str(p, "adapter")?).ok_or_else(|| {
        AppError::validation(tr!(
            "adapter は claude_code か codex を指定してください",
            "adapter must be claude_code or codex"
        ))
    })
}

/// 配置のプレビュー（書き込まない）。表示された計画IDで skill_deploy_apply する。
pub(super) fn skill_deploy_plan(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let target = req_str(p, "target")?;
    let project_id = opt_str(p, "projectId");
    if target == "project" && project_id.is_none() {
        return Err(AppError::validation(tr!(
            "プロジェクトへ配置するときは projectId を指定してください",
            "Specify projectId to deploy to a project"
        )));
    }
    c.skill_deploy_plan(
        &c.resolve_skill(req_str(p, "skill")?)?,
        adapter_param(p)?,
        target,
        project_id,
    )
}

pub(super) fn skill_deploy_apply(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_deploy_apply(req_str(p, "planId")?)
}

/// 配置コピーを外す（削除ではなくyokeの管理領域へ移す。外部で変更されていれば外さない）。
pub(super) fn skill_undeploy(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_undeploy(req_str(p, "deploymentId")?)
}

pub(super) fn skill_archive(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_archive(&c.resolve_skill_in(req_str(p, "skill")?, false)?, true)
}

pub(super) fn skill_restore(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_archive(&c.resolve_skill_in(req_str(p, "skill")?, true)?, false)
}

/// CLIの設定による有効/無効のプレビュー（書き込まない）。
pub(super) fn skill_toggle_plan(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let enabled = p.get("enabled").and_then(Value::as_bool).ok_or_else(|| {
        AppError::validation(tr!(
            "enabled（true/false）を指定してください",
            "Specify enabled (true/false)"
        ))
    })?;
    c.skill_toggle_plan(
        &c.resolve_skill(req_str(p, "skill")?)?,
        adapter_param(p)?,
        enabled,
        opt_str(p, "projectId"),
    )
}

pub(super) fn skill_toggle_apply(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_toggle_apply(req_str(p, "planId")?)
}

/// スキルのファイルを保存する（「yokeで作成」は新しい版、「既存のフォルダ」は原本へ。読み込んだときのhashが必要）。
pub(super) fn skill_save_file(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let content = p.get("content").and_then(Value::as_str).ok_or_else(|| {
        AppError::validation(tr!("content を指定してください", "Specify content"))
    })?;
    c.skill_save_file(
        &c.resolve_skill(req_str(p, "skill")?)?,
        req_str(p, "path")?,
        content,
        opt_str(p, "expectedHash"),
    )
}

pub(super) fn default_models(c: &Core) -> Value {
    let get = |a: Adapter| c.default_model(a).map_or(Value::Null, Value::from);
    json!({ "claudeCode": get(Adapter::ClaudeCode), "codex": get(Adapter::Codex) })
}

/// モデルの既定（null はCLIの既定）。
pub(super) fn default_model_get(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(default_models(c))
}

/// モデルの既定を変える（"" でCLIの既定に戻す）。設定画面と同じ検証。
pub(super) fn default_model_set(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let adapter = adapter_param(p)?;
    let model = p.get("model").and_then(Value::as_str).ok_or_else(|| {
        AppError::validation(tr!(
            "model を指定してください（\"\" でCLIの既定）",
            "Specify model (\"\" for the CLI default)"
        ))
    })?;
    c.update_settings(&json!({ crate::app::default_model_key(adapter): model.trim() }))?;
    Ok(default_models(c))
}

/// 新しい知識として登録する（既存の知識の上書きはしない。編集は画面で行う）。
/// エージェントからのメモリは、人の承認を通す（変更案。DEC-20261129-memory-proposals）。ルールの登録と、人の操作は今までどおり。
/// runからのメモリの直接の保存は受け付けない（DEC-20261129-memory-proposals）
pub(super) fn deny_memory_from_run(caller: &Caller, p: &Value) -> Result<()> {
    if matches!(caller, Caller::Run(_))
        && p.get("kind").and_then(Value::as_str).unwrap_or("memory") == "memory"
    {
        return Err(AppError::denied(tr!(
            "セッションからメモリを直接は保存できません。`yoke-cli propose memory` で変更案を出してください（人が画面で確かめて保存します）",
            "Sessions can't save memories directly. Propose one with `yoke-cli propose memory` (a person reviews and saves it on screen)"
        )));
    }
    Ok(())
}

pub(super) fn knowledge_import(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    deny_memory_from_run(caller, p)?;
    let mut req = obj(p);
    if let Some(m) = req.as_object_mut() {
        m.remove("id");
        m.remove("expectedHash");
    }
    c.knowledge_save(&req)
}
