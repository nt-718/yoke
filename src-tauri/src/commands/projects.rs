use crate::*;

// ---- プロジェクト・タスク ----

/// プロジェクトに入れるフォルダをネイティブのダイアログで選ぶ（rendererからパスを受け取らない。返すのは選択IDと候補のリポジトリ名）。
#[tauri::command(async)]
pub(crate) fn project_pick_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    title: Option<String>,
) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(title.as_deref().unwrap_or(tr!(
            "リポジトリ、またはリポジトリをまとめたフォルダを選択",
            "Choose a repository or a folder containing repositories"
        )))
        .blocking_pick_folder();
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.folder_pick(&p)))
}
command!(project_create(name: String, picks: Value, base_pick_id: Option<String>) |core| core.project_create(&name, &picks, base_pick_id.as_deref()));
command!(project_sources() | core | core.project_sources());
command!(project_plan(name: String, picks: Value, base_pick_id: Option<String>, request: Value) |core| core.project_plan(&name, &picks, base_pick_id.as_deref(), &request));
command!(project_set_home(id: String, unit_id: Option<String>) |core| core.project_set_home(&id, unit_id.as_deref()));
command!(project_add_repos(id: String, pick_id: String, repos: Vec<String>) |core| core.project_add_repos(&id, &pick_id, &repos));
command!(project_add_detected(id: String, repos: Vec<String>) |core| core.project_add_detected(&id, &repos));
command!(project_remove_repo(id: String, repo: String) |core| core.project_remove_repo(&id, &repo));
command!(project_set_base(id: String, pick_id: Option<String>) |core| core.project_set_base(&id, pick_id.as_deref()));
command!(project_list(include_archived: Option<bool>) |core| core.project_list(include_archived.unwrap_or(false)));
command!(project_get(id: String) |core| core.project_get(&id));
command!(project_update(id: String, expected_revision: i64, patch: Value) |core| core.project_update(&id, expected_revision, &patch));
command!(project_archive(id: String) |core| core.project_archive(&id));
command!(project_restore(id: String) |core| core.project_restore(&id));
// 外部アプリ（許可リストのエディタ・ターミナル・Finder）で作業フォルダ/変更ファイルを開く
command!(external_apps() | core | core.external_apps());
command!(open_in_app(target: String, app: Option<String>, kind: Option<String>, path: Option<String>) |core| core.open_in_app(&target, app.as_deref(), kind.as_deref(), path.as_deref()));
// シェルペイン：登録済みの作業フォルダでログインシェルを開く（コマンド文字列・パスは受け取らない）
command!(shell_open(target: String, rows: Option<u16>, cols: Option<u16>) |core| core.shell_open(&target, rows.unwrap_or(24), cols.unwrap_or(80)));
command!(shell_list(ids: Option<Vec<String>>) |core| Ok(json!(core.shell_list(ids.as_deref()))));
command!(shell_find(target: String, ids: Vec<String>) |core| core.shell_find(&target, &ids));
command!(shell_close(id: String, force: Option<bool>) |core| core.shell_close(&id, force.unwrap_or(false)));
command!(shell_terminate_leftovers(id: String) |core| core.shell_terminate_leftovers(&id));
// エディタペイン（DEC-20261127-editor-pane）：ユーザーのnvim/vimを登録済みの作業フォルダで開く。ファイルは作業フォルダからの相対パスだけ受け取る
command!(editor_open(target: String, rows: Option<u16>, cols: Option<u16>, path: Option<String>, line: Option<u32>) |core| core.editor_open(&target, rows.unwrap_or(24), cols.unwrap_or(80), path.as_deref(), line));
command!(editor_open_file(target: String, path: String, line: Option<u32>) |core| core.editor_open_file(&target, &path, line));
command!(editor_status() | core | core.editor_status());
// チャットのファイル参照（DEC-20261127-open-chat-file-refs）：登録済みの作業フォルダ内で実在するファイルの相対パスだけ返す
command!(file_ref_resolve(target: String, reference: String) |core| core.file_ref_resolve(&target, &reference));
// ファイル表示（DEC-20261129-file-viewers）：作業フォルダの中の Markdown・CSV・PDF・画像だけを読み取り専用で返す
command!(file_view(target: String, path: String, known_rev: Option<String>) |core| core.file_view(&target, &path, known_rev.as_deref()));
// プロジェクトの「ファイル」タブ（DEC-20261129-project-files-tab）：設定されている場所と、フォルダの直下の名前だけを返す
command!(project_places(id: String) |core| core.project_places(&id));
command!(file_tree(target: String, dir: Option<String>) |core| core.file_tree(&target, dir.as_deref()));
command!(file_view_list(target: String) |core| core.file_view_list(&target));
command!(file_ref_exists(target: String, references: Vec<String>) |core| core.file_ref_exists(&target, &references));
// Git操作（DEC-20261127-git-in-app）：対象は登録済みの作業フォルダ＋リポジトリ名。操作は git_op の op で限定する
command!(git_repo_state(workspace_id: String, repo: Option<String>) |core| core.git_repo_state(&workspace_id, repo.as_deref()));
// 本線で試す（DEC-20261203-try-on-main-clone）
command!(main_test_status(workspace_id: String, repo: Option<String>) |core| core.main_test_status(&workspace_id, repo.as_deref()));
command!(main_test_start(workspace_id: String, repo: Option<String>) |core| core.main_test_start(&workspace_id, repo.as_deref()));
command!(main_test_end(workspace_id: String, repo: Option<String>, forget: Option<bool>) |core| core.main_test_end(&workspace_id, repo.as_deref(), forget.unwrap_or(false)));
command!(main_test_repos(workspace_id: String) |core| core.main_test_repos(&workspace_id));
command!(git_log(workspace_id: String, repo: Option<String>, limit: Option<usize>) |core| core.git_log(&workspace_id, repo.as_deref(), limit.unwrap_or(50)));
command!(git_branches(workspace_id: String, repo: Option<String>) |core| core.git_branches(&workspace_id, repo.as_deref()));
// 課題をyoke内で読む（DEC-20261127-issues-in-app）：取得だけ。課題の更新はしない
command!(issue_sources(project_id: String) |core| core.issue_sources(&project_id));
command!(issue_list(project_id: String, request: Value) |core| core.issue_list(&project_id, &request));
command!(issue_get(project_id: String, key: String) |core| core.issue_get(&project_id, &key));
command!(issue_set_backlog_projects(project_id: String, keys: Vec<String>) |core| core.issue_set_backlog_projects(&project_id, &keys));
command!(git_op(workspace_id: String, repo: Option<String>, op: String, args: Option<Value>) |core| core.git_op(&workspace_id, repo.as_deref(), &op, &args.unwrap_or(Value::Null)));
command!(task_create(project_id: String, title: String, objective: Option<String>) |core| core.task_create(&project_id, &title, objective.as_deref().unwrap_or("")));
command!(task_update(id: String, expected_revision: i64, patch: Value) |core| core.task_update(&id, expected_revision, &patch));
command!(task_get(id: String) |core| core.task_get(&id));
command!(task_list(filter: Option<Value>) |core| core.task_list(&filter.unwrap_or(json!({}))));

// ---- Git ----

command!(git_changes(workspace_id: String) |core| core.git_changes(&workspace_id));
command!(git_diff(workspace_id: String, path: String, kind: String, repo: Option<String>) |core| core.git_diff(&workspace_id, &path, &kind, repo.as_deref()));
command!(project_repos(project_id: String) |core| core.project_repos(&project_id));
command!(project_repo_branches(project_id: String, repo: String) |core| core.project_repo_branches(&project_id, &repo));
command!(unit_list(project_id: String) |core| core.unit_list(&project_id));
command!(unit_move_targets(id: String) |core| core.unit_move_targets(&id));
command!(unit_move(id: String, project_id: String) |core| core.unit_move(&id, &project_id));
command!(unit_plan(project_id: String, request: Value) |core| core.unit_plan(&project_id, &request));
command!(unit_create(plan_id: String) |core| core.unit_create(&plan_id));
command!(unit_attach_docs(unit_id: String, pick_ids: Vec<String>) |core| core.unit_attach_docs(&unit_id, &pick_ids));

// ---- 課題から作業を始める（DEC-20261127-start-from-issue）。AIはユーザーのClaude Code（非対話モード）、課題はgh・Backlog API ----
command!(ai_work_sources() | core | core.ai_work_sources());
command!(ai_work_load_shell_env() | core | core.ai_work_load_shell_env());
command!(unit_attach_issues(project_id: String, unit_id: String, issues: Vec<String>) |core| core.unit_attach_issues(&project_id, &unit_id, &issues));
