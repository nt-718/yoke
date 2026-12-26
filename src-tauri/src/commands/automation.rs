use crate::*;

// ---- 自動化（DEC-20261127-automations） ----
command!(automation_list() | core | core.automation_list());
command!(automation_get(id: String) |core| core.automation_get(&id));
command!(automation_create(request: Value) |core| core.automation_create(&request));
command!(automation_update(id: String, expected_revision: i64, request: Value) |core| core.automation_update(&id, expected_revision, &request));
command!(automation_set_enabled(id: String, enabled: bool) |core| core.automation_set_enabled(&id, enabled));
command!(automation_delete(id: String) |core| core.automation_delete(&id));
command!(automation_run_now(id: String) |core| core.automation_run_now(&id));
command!(automation_firings(filter: Value) |core| core.automation_firings(&filter));

/// 作業の資料を選ぶ（複数可）。rendererには選択IDと名前だけを返す（DEC-20261126-new-work）
#[tauri::command(async)]
pub(crate) fn docs_pick_files(app: AppHandle, state: State<'_, AppState>) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(tr!(
            "作業の資料を選択（仕様・設計メモなど）",
            "Choose documents for the work (specs, design notes, etc.)"
        ))
        .blocking_pick_files();
    let paths: Vec<PathBuf> = picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.into_path().ok())
        .collect();
    if paths.is_empty() {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    }
    Ok(wrap(core.docs_pick(&paths)))
}
command!(unit_import(project_id: String, slug: String) |core| core.unit_import(&project_id, &slug));
command!(unit_check_remove(id: String) |core| core.unit_check_remove(&id));
command!(unit_remove(id: String) |core| core.unit_remove(&id));
command!(worktree_list(project_id: String) |core| core.worktree_list(&project_id));
command!(worktree_plan(project_id: String, name: String, branch: String, base: Option<String>) |core| core.worktree_plan(&project_id, &name, &branch, base.as_deref()));
command!(worktree_create(plan_id: String) |core| core.worktree_create(&plan_id));
command!(worktree_check_remove(worktree_id: String) |core| core.worktree_check_remove(&worktree_id));
command!(worktree_remove(worktree_id: String) |core| core.worktree_remove(&worktree_id));

// ---- Usage ----

command!(dashboard_query(request: Value) |core| core.dashboard_query(&request));
command!(usage_query(request: Value) |core| core.usage_query(&request));
command!(quota_list() | core | core.quota_cards());
