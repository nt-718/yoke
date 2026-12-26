use crate::*;

// ---- 知識 ----

command!(knowledge_list(filter: Option<Value>) |core| core.knowledge_list(&filter.unwrap_or(json!({}))));
command!(knowledge_get(id: String) |core| core.knowledge_get(&id));
command!(knowledge_save(request: Value) |core| core.knowledge_save(&request));
command!(knowledge_archive(id: String, expected_revision: i64, archived: bool) |core| core.knowledge_archive(&id, expected_revision, archived));
command!(knowledge_history(id: String) |core| core.knowledge_history(&id));
command!(knowledge_revision(id: String, revision: i64) |core| core.knowledge_revision(&id, revision));
command!(knowledge_restore(id: String, revision: i64, expected_hash: String) |core| core.knowledge_restore(&id, revision, &expected_hash));
command!(knowledge_conflict(id: String, base_revision: i64) |core| core.knowledge_conflict(&id, base_revision));
command!(knowledge_copy_to_managed(id: String) |core| core.knowledge_copy_to_managed(&id));
command!(knowledge_native_locations(project_id: Option<String>) |core| core.knowledge_native_locations(project_id.as_deref()));
command!(knowledge_register_location(project_id: Option<String>, path: String) |core| core.knowledge_register_location(project_id.as_deref(), &path));

#[tauri::command(async)]
pub(crate) fn knowledge_register_native(
    app: AppHandle,
    state: State<'_, AppState>,
    request: Value,
) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(tr!(
            "参照登録する既存ファイル（Markdown等）を選択",
            "Choose an existing file to reference (Markdown, etc.)"
        ))
        .blocking_pick_file();
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.knowledge_register_native(&p, &request)))
}
command!(deployment_plan(request: Value) |core| core.deployment_plan(&request));
command!(deployment_apply(plan_id: String) |core| core.deployment_apply(&plan_id));
command!(context_pack(ids: Vec<String>) |core| core.context_pack(&ids));
command!(context_pack_send(run_id: String, ids: Vec<String>) |core| core.context_pack_send(&run_id, &ids));
command!(session_paste_objective(run_id: String) |core| core.session_paste_objective(&run_id));
command!(run_activity(run_id: String) |core| core.run_activity(&run_id));
command!(session_mode_get(run_id: String) |core| core.session_mode_get(&run_id));
command!(session_mode_set(run_id: String, mode: String) |core| core.session_mode_set(&run_id, &mode));
command!(prompt_suggestion_get(run_id: String) |core| core.prompt_suggestion_get(&run_id));
command!(conversation_read(run_id: String, known_rev: Option<u64>) |core| core.conversation_read(&run_id, known_rev));
command!(session_now() | core | core.session_now());
command!(conversation_agents(run_id: String) |core| core.conversation_agents(&run_id));
command!(conversation_agent_read(run_id: String, agent_id: String, known_rev: Option<u64>) |core| core.conversation_agent_read(&run_id, &agent_id, known_rev));
command!(session_send_prompt(run_id: String, text: String, attachments: Option<Vec<String>>) |core| core.session_send_prompt_with(&run_id, &text, attachments.as_deref().unwrap_or(&[])));
command!(session_attach_data(run_id: String, data: String, name: Option<String>) |core| core.session_attach_data(&run_id, &data, name.as_deref()));
command!(session_attachment_remove(run_id: String, id: String) |core| core.session_attachment_remove(&run_id, &id).map(|_| json!({ "removed": true })));
command!(conversation_image(run_id: String, item_id: String, index: u32) |core| core.conversation_image(&run_id, &item_id, index));

/// 画像・ファイルを選んで添付する（DEC-20261128-chat-image-input・DEC-20261205-chat-file-attachments）。パスはネイティブのダイアログから受け取り、画面からは受け取らない。
/// Claude Code は画像とファイル（CSV・テキスト・PDF など）、Codex は画像だけ。
#[tauri::command(async)]
pub(crate) fn session_pick_attachments(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
) -> Cmd {
    let core = state.core();
    let exts = match core.attachable_exts(&run_id) {
        Ok(e) => e,
        Err(e) => return Ok(wrap::<Value>(Err(e))),
    };
    let picked = app
        .dialog()
        .file()
        .set_title(tr!("添付するファイルを選択", "Choose files to attach"))
        .add_filter(tr!("添付できるファイル", "Attachable files"), &exts)
        .blocking_pick_files();
    let Some(files) = picked else {
        return Ok(wrap(Ok(json!({ "cancelled": true, "attachments": [] }))));
    };
    let mut out = vec![];
    let mut errors = vec![];
    for f in files {
        let Ok(p) = f.into_path() else { continue };
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        match core.session_attach_path(&run_id, &p) {
            Ok(a) => out.push(a),
            Err(e) => errors.push(json!({ "name": name, "message": e.message })),
        }
    }
    Ok(wrap(Ok(
        json!({ "cancelled": false, "attachments": out, "errors": errors }),
    )))
}
command!(session_slash_commands(run_id: String) |core| core.session_slash_commands(&run_id));
command!(session_subagents(run_id: String) |core| core.session_subagents(&run_id));
command!(task_set_favorite(id: String, on: bool) |core| core.task_set_favorite(&id, on));
