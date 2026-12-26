use crate::*;

// ---- スキル ----

command!(skill_source_candidates(project_id: Option<String>) |core| core.skill_source_candidates(project_id.as_deref()));
command!(skill_source_add_candidate(project_id: Option<String>, path: String) |core| core.skill_source_add_candidate(project_id.as_deref(), &path));
command!(skill_source_list() | core | core.skill_source_list());
command!(skill_scan() | core | core.skill_scan());
command!(skill_list(filter: Option<Value>) |core| core.skill_list(&filter.unwrap_or(json!({}))));
command!(skill_get(id: String) |core| core.skill_get(&id));
command!(skill_file_read(id: String, path: String) |core| core.skill_file_read(&id, &path));
command!(skill_validate(id: String) |core| core.skill_validate(&id));
command!(skill_create(name: String, description: String, body: Option<String>) |core| core.skill_create(&name, &description, body.as_deref().unwrap_or("")));
command!(skill_duplicate(id: String) |core| core.skill_duplicate(&id));
command!(skill_save_file(id: String, path: String, content: String, expected_hash: Option<String>) |core| core.skill_save_file(&id, &path, &content, expected_hash.as_deref()));
command!(skill_deploy_plan(id: String, adapter: Adapter, target: String, project_id: Option<String>) |core| core.skill_deploy_plan(&id, adapter, &target, project_id.as_deref()));
command!(skill_deploy_apply(plan_id: String) |core| core.skill_deploy_apply(&plan_id));
command!(skill_undeploy(deployment_id: String) |core| core.skill_undeploy(&deployment_id));
command!(skill_archive(id: String, archived: bool) |core| core.skill_archive(&id, archived));
command!(skill_toggle_plan(id: String, adapter: Adapter, enabled: bool, project_id: Option<String>) |core| core.skill_toggle_plan(&id, adapter, enabled, project_id.as_deref()));
command!(skill_toggle_apply(plan_id: String) |core| core.skill_toggle_apply(&plan_id));

#[tauri::command(async)]
pub(crate) fn skill_source_add_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
    adapter: Option<Adapter>,
) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(tr!(
            "スキルのフォルダ（SKILL.mdを含むフォルダの親）を選択",
            "Choose a skills folder (the parent of folders containing SKILL.md)"
        ))
        .blocking_pick_folder();
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    let label = trf!(
        "手動登録: {}",
        "Added manually: {}",
        yoke_core::util::display_path(&p)
    );
    Ok(wrap(core.skill_source_add(
        &p,
        adapter,
        &label,
        "native_reference",
        false,
    )))
}

// ---- プレイブック（DEC-20261216-playbooks） ----

// チャットのブックマーク（DEC-20261218-chat-bookmarks）
command!(bookmark_list(filter: Value) |core| core.bookmark_list(&filter));
command!(bookmark_add(run_id: String, item_id: String) |core| core.bookmark_add(&run_id, &item_id));
command!(bookmark_remove(id: String) |core| core.bookmark_remove(&id));
command!(playbook_list(filter: Option<Value>) |core| core.playbook_list(&filter.unwrap_or(json!({}))));
command!(playbook_get(id: String) |core| core.playbook_get(&id));
command!(playbook_create(value: Value) |core| core.playbook_create(&value));
command!(playbook_save(id: String, value: Value, expected_revision: i64) |core| core.playbook_save(&id, &value, expected_revision));
command!(playbook_archive(id: String, expected_revision: i64, archived: bool) |core| core.playbook_archive(&id, expected_revision, archived));

// ---- ツール（DEC-20261202-tools-and-library） ----
// パスはネイティブのファイル選択から受け取り、画面からは受け取らない。

command!(tool_list(filter: Option<Value>) |core| core.tool_list(&filter.unwrap_or(json!({}))));
command!(tool_get(id: String) |core| core.tool_get(&id));
command!(tool_read(id: String) |core| core.tool_read(&id));
command!(tool_save(id: String, patch: Value, expected_revision: i64) |core| core.tool_save(&id, &patch, expected_revision));
command!(tool_archive(id: String, expected_revision: i64, archived: bool) |core| core.tool_archive(&id, expected_revision, archived));

fn pick_tool_file(app: &AppHandle) -> Option<PathBuf> {
    app.dialog()
        .file()
        .set_title(tr!(
            "スクリプトか OpenAPI のファイルを選択",
            "Choose a script or OpenAPI file"
        ))
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
}

#[tauri::command(async)]
pub(crate) fn tool_register_dialog(app: AppHandle, state: State<'_, AppState>) -> Cmd {
    let core = state.core();
    let Some(p) = pick_tool_file(&app) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.tool_register(&p, None, "", "")))
}

#[tauri::command(async)]
pub(crate) fn tool_relink_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    expected_revision: i64,
) -> Cmd {
    let core = state.core();
    let Some(p) = pick_tool_file(&app) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.tool_relink(&id, &p, expected_revision)))
}
