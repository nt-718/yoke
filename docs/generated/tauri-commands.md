# Tauri公開コマンドの引数

`npm run docs:generate` で `src-tauri/src/lib.rs` の登録一覧・シグネチャから生成する。直接編集しない。

画面から渡すキーはcamelCase。型はRustの宣言に従い、`?`（Option）は省略可能。AppHandle・Stateはホストが注入するため引数に含めない。Valueの中身・結果・権限は [IPC契約](../14-ipc-contract.md) を参照。

## 引数と意味を使い分ける

![画面からコマンドを呼び、結果と変更通知を受け取る](../diagrams/ipc-request.svg)

この一覧は名前・引数・実装位置をコードから照合するための資料です。操作の意味・結果・権限はIPC契約を読み、変更通知の後はsnapshotを再取得します。

## コマンドの一覧

公開コマンド：230件。

| コマンド | JavaScriptから渡す引数（型はRust表記） | 実装 |
| --- | --- | --- |
| `agent_detect` | `—` | [Rust](../../src-tauri/src/lib.rs#L567) |
| `agent_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L568) |
| `agent_probe` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L569) |
| `agent_register_manual` | `adapter: Adapter` | [Rust](../../src-tauri/src/lib.rs#L572) |
| `agent_select` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L570) |
| `agent_usage` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L609) |
| `ai_work_load_shell_env` | `—` | [Rust](../../src-tauri/src/lib.rs#L678) |
| `ai_work_sources` | `—` | [Rust](../../src-tauri/src/lib.rs#L677) |
| `app_hide` | `—` | [Rust](../../src-tauri/src/lib.rs#L395) |
| `app_info` | `—` | [Rust](../../src-tauri/src/lib.rs#L174) |
| `app_quit` | `confirm: bool` | [Rust](../../src-tauri/src/lib.rs#L225) |
| `app_set_mode` | `mode: Mode` | [Rust](../../src-tauri/src/lib.rs#L186) |
| `approval_answer` | `runId: String, id: String, answer: yoke_core::app::approvals::AnswerRequest` | [Rust](../../src-tauri/src/lib.rs#L632) |
| `approval_pending` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L631) |
| `assistant_start` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L943) |
| `assistant_state` | `—` | [Rust](../../src-tauri/src/lib.rs#L942) |
| `attention_dismiss` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L630) |
| `attention_list` | `includeClosed?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L629) |
| `automation_create` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L684) |
| `automation_delete` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L687) |
| `automation_firings` | `filter: Value` | [Rust](../../src-tauri/src/lib.rs#L689) |
| `automation_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L683) |
| `automation_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L682) |
| `automation_run_now` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L688) |
| `automation_set_enabled` | `id: String, enabled: bool` | [Rust](../../src-tauri/src/lib.rs#L686) |
| `automation_update` | `id: String, expectedRevision: i64, request: Value` | [Rust](../../src-tauri/src/lib.rs#L685) |
| `backup_create` | `label?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L966) |
| `backup_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L967) |
| `backup_restore` | `backupId: String` | [Rust](../../src-tauri/src/lib.rs#L968) |
| `bookmark_add` | `runId: String, itemId: String` | [Rust](../../src-tauri/src/lib.rs#L873) |
| `bookmark_list` | `filter: Value` | [Rust](../../src-tauri/src/lib.rs#L872) |
| `bookmark_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L874) |
| `cli_link_install` | `—` | [Rust](../../src-tauri/src/lib.rs#L958) |
| `cli_link_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L950) |
| `codex_account_refresh` | `—` | [Rust](../../src-tauri/src/lib.rs#L589) |
| `context_analysis` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L606) |
| `context_check` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L601) |
| `context_fix_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L603) |
| `context_fix_plan` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L602) |
| `context_pack` | `ids: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L761) |
| `context_pack_send` | `runId: String, ids: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L762) |
| `context_recent` | `request?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L610) |
| `control_audit_list` | `limit?: Option<i64>` | [Rust](../../src-tauri/src/lib.rs#L940) |
| `control_confirm_answer` | `id: String, allow: bool, remember: bool` | [Rust](../../src-tauri/src/lib.rs#L939) |
| `control_confirm_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L937) |
| `conversation_agent_read` | `runId: String, agentId: String, knownRev?: Option<u64>` | [Rust](../../src-tauri/src/lib.rs#L771) |
| `conversation_agents` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L770) |
| `conversation_image` | `runId: String, itemId: String, index: u32` | [Rust](../../src-tauri/src/lib.rs#L775) |
| `conversation_read` | `runId: String, knownRev?: Option<u64>` | [Rust](../../src-tauri/src/lib.rs#L768) |
| `dashboard_query` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L724) |
| `deployment_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L759) |
| `deployment_list` | `artifactId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L760) |
| `deployment_plan` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L758) |
| `diagnostics` | `—` | [Rust](../../src-tauri/src/lib.rs#L976) |
| `docs_pick_files` | `—` | [Rust](../../src-tauri/src/lib.rs#L692) |
| `editor_open` | `target: String, rows?: Option<u16>, cols?: Option<u16>, path?: Option<String>, line?: Option<u32>` | [Rust](../../src-tauri/src/lib.rs#L532) |
| `editor_open_file` | `target: String, path: String, line?: Option<u32>` | [Rust](../../src-tauri/src/lib.rs#L533) |
| `editor_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L534) |
| `external_apps` | `—` | [Rust](../../src-tauri/src/lib.rs#L523) |
| `file_ref_exists` | `target: String, references: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L543) |
| `file_ref_resolve` | `target: String, reference: String` | [Rust](../../src-tauri/src/lib.rs#L536) |
| `file_tree` | `target: String, dir?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L541) |
| `file_view` | `target: String, path: String, knownRev?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L538) |
| `file_view_list` | `target: String` | [Rust](../../src-tauri/src/lib.rs#L542) |
| `git_branches` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L553) |
| `git_changes` | `workspaceId: String` | [Rust](../../src-tauri/src/lib.rs#L664) |
| `git_diff` | `workspaceId: String, path: String, kind: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L665) |
| `git_log` | `workspaceId: String, repo?: Option<String>, limit?: Option<usize>` | [Rust](../../src-tauri/src/lib.rs#L552) |
| `git_op` | `workspaceId: String, repo?: Option<String>, op: String, args?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L559) |
| `git_repo_state` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L545) |
| `hotkey_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L406) |
| `integration_diagnose` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L633) |
| `interrupted_dismiss` | `—` | [Rust](../../src-tauri/src/lib.rs#L615) |
| `interrupted_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L613) |
| `interrupted_resume` | `runIds: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L614) |
| `issue_get` | `projectId: String, key: String` | [Rust](../../src-tauri/src/lib.rs#L557) |
| `issue_list` | `projectId: String, request: Value` | [Rust](../../src-tauri/src/lib.rs#L556) |
| `issue_set_backlog_projects` | `projectId: String, keys: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L558) |
| `issue_sources` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L555) |
| `knowledge_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L733) |
| `knowledge_conflict` | `id: String, baseRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L737) |
| `knowledge_copy_to_managed` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L738) |
| `knowledge_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L731) |
| `knowledge_history` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L734) |
| `knowledge_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L730) |
| `knowledge_native_locations` | `projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L739) |
| `knowledge_register_location` | `projectId?: Option<String>, path: String` | [Rust](../../src-tauri/src/lib.rs#L740) |
| `knowledge_register_native` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L742) |
| `knowledge_restore` | `id: String, revision: i64, expectedHash: String` | [Rust](../../src-tauri/src/lib.rs#L736) |
| `knowledge_revision` | `id: String, revision: i64` | [Rust](../../src-tauri/src/lib.rs#L735) |
| `knowledge_save` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L732) |
| `main_test_end` | `workspaceId: String, repo?: Option<String>, forget?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L549) |
| `main_test_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L550) |
| `main_test_repos` | `workspaceId: String` | [Rust](../../src-tauri/src/lib.rs#L551) |
| `main_test_start` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L548) |
| `main_test_status` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L547) |
| `open_external` | `url: String` | [Rust](../../src-tauri/src/lib.rs#L463) |
| `open_in_app` | `target: String, app?: Option<String>, kind?: Option<String>, path?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L524) |
| `playbook_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L879) |
| `playbook_create` | `value: Value` | [Rust](../../src-tauri/src/lib.rs#L877) |
| `playbook_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L876) |
| `playbook_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L875) |
| `playbook_save` | `id: String, value: Value, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L878) |
| `profile_archive` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L930) |
| `profile_check` | `config: ProfileConfig` | [Rust](../../src-tauri/src/lib.rs#L928) |
| `profile_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L927) |
| `profile_list` | `includeArchived?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L926) |
| `profile_restore` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L931) |
| `profile_save` | `id?: Option<String>, name: String, config: ProfileConfig, expectedRevision?: Option<i64>` | [Rust](../../src-tauri/src/lib.rs#L929) |
| `profile_template` | `—` | [Rust](../../src-tauri/src/lib.rs#L932) |
| `project_add_detected` | `id: String, repos: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L506) |
| `project_add_repos` | `id: String, pickId: String, repos: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L505) |
| `project_archive` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L512) |
| `project_create` | `name: String, picks: Value, basePickId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L501) |
| `project_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L510) |
| `project_list` | `includeArchived?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L509) |
| `project_pick_folder` | `title?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L485) |
| `project_places` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L540) |
| `project_plan` | `name: String, picks: Value, basePickId?: Option<String>, request: Value` | [Rust](../../src-tauri/src/lib.rs#L503) |
| `project_remove_repo` | `id: String, repo: String` | [Rust](../../src-tauri/src/lib.rs#L507) |
| `project_repo_branches` | `projectId: String, repo: String` | [Rust](../../src-tauri/src/lib.rs#L667) |
| `project_repos` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L666) |
| `project_restore` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L513) |
| `project_reveal` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L514) |
| `project_set_base` | `id: String, pickId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L508) |
| `project_set_home` | `id: String, unitId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L504) |
| `project_sources` | `—` | [Rust](../../src-tauri/src/lib.rs#L502) |
| `project_update` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/lib.rs#L511) |
| `prompt_suggestion_get` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L767) |
| `proposal_apply` | `id: String, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L945) |
| `proposal_apply_memory` | `id: String, expectedRevision: i64, title: String, body: String, agentIds: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L946) |
| `proposal_edit` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/lib.rs#L948) |
| `proposal_handoff` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L949) |
| `proposal_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L944) |
| `proposal_reject` | `id: String, reason?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L947) |
| `quota_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L726) |
| `retention_run` | `—` | [Rust](../../src-tauri/src/lib.rs#L975) |
| `run_activity` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L764) |
| `run_context` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L605) |
| `run_guidance` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L607) |
| `run_terminate_leftovers` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L628) |
| `screen_reply` | `id: String, ok: bool, data: Value, message?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L938) |
| `session_ack` | `runId: String, bytes: usize` | [Rust](../../src-tauri/src/lib.rs#L626) |
| `session_attach` | `runId: String, onOutput: Channel<InvokeResponseBody>` | [Rust](../../src-tauri/src/lib.rs#L636) |
| `session_attach_data` | `runId: String, data: String, name?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L773) |
| `session_attachment_remove` | `runId: String, id: String` | [Rust](../../src-tauri/src/lib.rs#L774) |
| `session_detach` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L627) |
| `session_fork_draft` | `runId: String, itemId: String` | [Rust](../../src-tauri/src/lib.rs#L599) |
| `session_get` | `sessionId: String` | [Rust](../../src-tauri/src/lib.rs#L596) |
| `session_handoff_draft` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L598) |
| `session_input` | `runId: String, data?: Option<String>, binary?: Option<Vec<u8>>` | [Rust](../../src-tauri/src/lib.rs#L616) |
| `session_launch` | `requestId: String, planId: String` | [Rust](../../src-tauri/src/lib.rs#L594) |
| `session_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L595) |
| `session_mode_get` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L765) |
| `session_mode_set` | `runId: String, mode: String` | [Rust](../../src-tauri/src/lib.rs#L766) |
| `session_now` | `—` | [Rust](../../src-tauri/src/lib.rs#L769) |
| `session_paste_objective` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L763) |
| `session_pick_attachments` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L779) |
| `session_plan_launch` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L593) |
| `session_rename` | `sessionId: String, name: String` | [Rust](../../src-tauri/src/lib.rs#L611) |
| `session_resize` | `runId: String, rows: u16, cols: u16` | [Rust](../../src-tauri/src/lib.rs#L624) |
| `session_send_prompt` | `runId: String, text: String, attachments?: Option<Vec<String>>` | [Rust](../../src-tauri/src/lib.rs#L772) |
| `session_slash_commands` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L812) |
| `session_stop` | `runId: String, mode: StopMode` | [Rust](../../src-tauri/src/lib.rs#L625) |
| `session_subagents` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L813) |
| `settings_get` | `—` | [Rust](../../src-tauri/src/lib.rs#L411) |
| `settings_read_shell_path` | `—` | [Rust](../../src-tauri/src/lib.rs#L426) |
| `settings_update` | `patch: Value` | [Rust](../../src-tauri/src/lib.rs#L413) |
| `shell_close` | `id: String, force?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L529) |
| `shell_find` | `target: String, ids: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L528) |
| `shell_list` | `ids?: Option<Vec<String>>` | [Rust](../../src-tauri/src/lib.rs#L527) |
| `shell_open` | `target: String, rows?: Option<u16>, cols?: Option<u16>` | [Rust](../../src-tauri/src/lib.rs#L526) |
| `shell_terminate_leftovers` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L530) |
| `skill_archive` | `id: String, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L833) |
| `skill_create` | `name: String, description: String, body?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L827) |
| `skill_deploy_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L831) |
| `skill_deploy_plan` | `id: String, adapter: Adapter, target: String, projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L830) |
| `skill_duplicate` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L828) |
| `skill_file_read` | `id: String, path: String` | [Rust](../../src-tauri/src/lib.rs#L825) |
| `skill_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L824) |
| `skill_install_bundled` | `—` | [Rust](../../src-tauri/src/lib.rs#L933) |
| `skill_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L823) |
| `skill_save_file` | `id: String, path: String, content: String, expectedHash?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L829) |
| `skill_scan` | `—` | [Rust](../../src-tauri/src/lib.rs#L822) |
| `skill_source_add_candidate` | `projectId?: Option<String>, path: String` | [Rust](../../src-tauri/src/lib.rs#L819) |
| `skill_source_add_dialog` | `adapter?: Option<Adapter>` | [Rust](../../src-tauri/src/lib.rs#L837) |
| `skill_source_candidates` | `projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L818) |
| `skill_source_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L820) |
| `skill_source_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L821) |
| `skill_toggle_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L835) |
| `skill_toggle_plan` | `id: String, adapter: Adapter, enabled: bool, projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L834) |
| `skill_undeploy` | `deploymentId: String` | [Rust](../../src-tauri/src/lib.rs#L832) |
| `skill_validate` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L826) |
| `tab_window_close` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L368) |
| `tab_window_open` | `id: String, title: String, tabs: Value, bounds?: Option<Value>, focus?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L331) |
| `tab_window_return` | `id: String, tab: Value` | [Rust](../../src-tauri/src/lib.rs#L362) |
| `tab_window_state` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L344) |
| `tab_window_sync` | `id: String, tabs: Value, active?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L350) |
| `task_create` | `projectId: String, title: String, objective?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L560) |
| `task_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L562) |
| `task_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L563) |
| `task_set_favorite` | `id: String, on: bool` | [Rust](../../src-tauri/src/lib.rs#L814) |
| `task_update` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/lib.rs#L561) |
| `tool_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L888) |
| `tool_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L885) |
| `tool_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L884) |
| `tool_read` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L886) |
| `tool_register_dialog` | `—` | [Rust](../../src-tauri/src/lib.rs#L901) |
| `tool_relink_dialog` | `id: String, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L910) |
| `tool_save` | `id: String, patch: Value, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L887) |
| `ui_apply_appearance` | `—` | [Rust](../../src-tauri/src/lib.rs#L374) |
| `ui_set_unsaved_drafts` | `count: usize` | [Rust](../../src-tauri/src/lib.rs#L245) |
| `unit_attach_docs` | `unitId: String, pickIds: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L674) |
| `unit_attach_issues` | `projectId: String, unitId: String, issues: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L679) |
| `unit_check_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L714) |
| `unit_create` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L673) |
| `unit_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L671) |
| `unit_import` | `projectId: String, slug: String` | [Rust](../../src-tauri/src/lib.rs#L713) |
| `unit_list` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L668) |
| `unit_move` | `id: String, projectId: String` | [Rust](../../src-tauri/src/lib.rs#L670) |
| `unit_move_targets` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L669) |
| `unit_plan` | `projectId: String, request: Value` | [Rust](../../src-tauri/src/lib.rs#L672) |
| `unit_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L715) |
| `usage_query` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L725) |
| `window_hide` | `—` | [Rust](../../src-tauri/src/lib.rs#L386) |
| `worktree_check_remove` | `worktreeId: String` | [Rust](../../src-tauri/src/lib.rs#L719) |
| `worktree_create` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L718) |
| `worktree_list` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L716) |
| `worktree_plan` | `projectId: String, name: String, branch: String, base?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L717) |
| `worktree_remove` | `worktreeId: String` | [Rust](../../src-tauri/src/lib.rs#L720) |
