use crate::*;

// ---- CLI ----

command!(agent_detect() | core | core.agent_detect());
command!(agent_list() | core | core.agent_list());
command!(agent_probe(id: String) |core| core.agent_probe(&id));
command!(agent_select(id: String) |core| { core.agent_select(&id)?; core.agent_list() });

#[tauri::command(async)]
pub(crate) fn agent_register_manual(
    app: AppHandle,
    state: State<'_, AppState>,
    adapter: Adapter,
) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(trf!(
            "{}の実行ファイルを選択",
            "Choose the {} executable",
            adapter.label()
        ))
        .blocking_pick_file();
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.agent_register_manual(adapter, &p)))
}
command!(codex_account_refresh() | core | core.refresh_codex_account(true));

// ---- プロファイル ----

command!(profile_list(include_archived: Option<bool>) |core| core.profile_list_with(include_archived.unwrap_or(false)));
command!(profile_get(id: String) |core| core.profile_get(&id));
command!(profile_check(config: ProfileConfig) |core| core.profile_check(&config));
command!(profile_save(id: Option<String>, name: String, config: ProfileConfig, expected_revision: Option<i64>) |core| core.profile_save(id.as_deref(), &name, &config, expected_revision));
command!(profile_archive(id: String) |core| core.profile_archive(&id).map(|_| json!({})));
command!(profile_restore(id: String) |core| core.profile_restore(&id));
command!(profile_template() | core | core.profile_template());
command!(skill_install_bundled() | core | core.skill_install_bundled());
