# Tauri公開コマンドの引数

`npm run docs:generate` で `src-tauri/src/lib.rs` の登録一覧と `src-tauri/src/commands/` の宣言から生成する。直接編集しない。

画面から渡すキーはcamelCase。型はRustの宣言に従い、`?`（Option）は省略可能。AppHandle・Stateはホストが注入するため引数に含めない。Valueの中身・結果・権限は [IPC契約](../14-ipc-contract.md) を参照。

## 引数と意味を使い分ける

![画面からコマンドを呼び、結果と変更通知を受け取る](../diagrams/ipc-request.svg)

この一覧は名前・引数・実装位置をコードから照合するための資料です。操作の意味・結果・権限はIPC契約を読み、変更通知の後はsnapshotを再取得します。

## コマンドの一覧

公開コマンド：241件。

| コマンド | JavaScriptから渡す引数（型はRust表記） | 実装 |
| --- | --- | --- |
| `agent_detect` | `—` | [Rust](../../src-tauri/src/commands/agents.rs#L5) |
| `agent_list` | `—` | [Rust](../../src-tauri/src/commands/agents.rs#L6) |
| `agent_probe` | `id: String` | [Rust](../../src-tauri/src/commands/agents.rs#L7) |
| `agent_register_manual` | `adapter: Adapter` | [Rust](../../src-tauri/src/commands/agents.rs#L10) |
| `agent_select` | `id: String` | [Rust](../../src-tauri/src/commands/agents.rs#L8) |
| `agent_usage` | `id: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L20) |
| `ai_work_load_shell_env` | `—` | [Rust](../../src-tauri/src/commands/projects.rs#L96) |
| `ai_work_sources` | `—` | [Rust](../../src-tauri/src/commands/projects.rs#L95) |
| `app_hide` | `—` | [Rust](../../src-tauri/src/commands/windows.rs#L71) |
| `app_info` | `—` | [Rust](../../src-tauri/src/commands/settings.rs#L5) |
| `app_quit` | `confirm: bool` | [Rust](../../src-tauri/src/commands/settings.rs#L57) |
| `app_set_mode` | `mode: Mode` | [Rust](../../src-tauri/src/commands/settings.rs#L17) |
| `approval_answer` | `runId: String, id: String, answer: yoke_core::app::approvals::AnswerRequest` | [Rust](../../src-tauri/src/commands/sessions.rs#L43) |
| `approval_pending` | `runId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L42) |
| `assistant_start` | `request: Value` | [Rust](../../src-tauri/src/commands/control.rs#L11) |
| `assistant_state` | `—` | [Rust](../../src-tauri/src/commands/control.rs#L10) |
| `attention_dismiss` | `id: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L41) |
| `attention_list` | `includeClosed?: Option<bool>` | [Rust](../../src-tauri/src/commands/sessions.rs#L40) |
| `automation_create` | `request: Value` | [Rust](../../src-tauri/src/commands/automation.rs#L6) |
| `automation_delete` | `id: String` | [Rust](../../src-tauri/src/commands/automation.rs#L9) |
| `automation_firings` | `filter: Value` | [Rust](../../src-tauri/src/commands/automation.rs#L11) |
| `automation_get` | `id: String` | [Rust](../../src-tauri/src/commands/automation.rs#L5) |
| `automation_list` | `—` | [Rust](../../src-tauri/src/commands/automation.rs#L4) |
| `automation_run_now` | `id: String` | [Rust](../../src-tauri/src/commands/automation.rs#L10) |
| `automation_set_enabled` | `id: String, enabled: bool` | [Rust](../../src-tauri/src/commands/automation.rs#L8) |
| `automation_update` | `id: String, expectedRevision: i64, request: Value` | [Rust](../../src-tauri/src/commands/automation.rs#L7) |
| `backup_create` | `label?: Option<String>` | [Rust](../../src-tauri/src/commands/settings.rs#L163) |
| `backup_list` | `—` | [Rust](../../src-tauri/src/commands/settings.rs#L164) |
| `backup_restore` | `backupId: String` | [Rust](../../src-tauri/src/commands/settings.rs#L165) |
| `bookmark_add` | `runId: String, itemId: String` | [Rust](../../src-tauri/src/commands/library.rs#L59) |
| `bookmark_list` | `filter: Value` | [Rust](../../src-tauri/src/commands/library.rs#L58) |
| `bookmark_remove` | `id: String` | [Rust](../../src-tauri/src/commands/library.rs#L60) |
| `cli_link_install` | `—` | [Rust](../../src-tauri/src/commands/control.rs#L26) |
| `cli_link_status` | `—` | [Rust](../../src-tauri/src/commands/control.rs#L18) |
| `codex_account_refresh` | `—` | [Rust](../../src-tauri/src/commands/agents.rs#L31) |
| `context_analysis` | `runId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L17) |
| `context_check` | `request: Value` | [Rust](../../src-tauri/src/commands/sessions.rs#L12) |
| `context_fix_apply` | `planId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L14) |
| `context_fix_plan` | `request: Value` | [Rust](../../src-tauri/src/commands/sessions.rs#L13) |
| `context_pack` | `ids: Vec<String>` | [Rust](../../src-tauri/src/commands/knowledge.rs#L39) |
| `context_pack_send` | `runId: String, ids: Vec<String>` | [Rust](../../src-tauri/src/commands/knowledge.rs#L40) |
| `context_recent` | `request?: Option<Value>` | [Rust](../../src-tauri/src/commands/sessions.rs#L21) |
| `control_audit_list` | `limit?: Option<i64>` | [Rust](../../src-tauri/src/commands/control.rs#L8) |
| `control_confirm_answer` | `id: String, allow: bool, remember: bool` | [Rust](../../src-tauri/src/commands/control.rs#L7) |
| `control_confirm_list` | `—` | [Rust](../../src-tauri/src/commands/control.rs#L5) |
| `conversation_agent_read` | `runId: String, agentId: String, knownRev?: Option<u64>` | [Rust](../../src-tauri/src/commands/knowledge.rs#L49) |
| `conversation_agents` | `runId: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L48) |
| `conversation_image` | `runId: String, itemId: String, index: u32` | [Rust](../../src-tauri/src/commands/knowledge.rs#L53) |
| `conversation_read` | `runId: String, knownRev?: Option<u64>` | [Rust](../../src-tauri/src/commands/knowledge.rs#L46) |
| `dashboard_query` | `request: Value` | [Rust](../../src-tauri/src/commands/automation.rs#L46) |
| `deployment_apply` | `planId: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L38) |
| `deployment_plan` | `request: Value` | [Rust](../../src-tauri/src/commands/knowledge.rs#L37) |
| `diagnostics` | `—` | [Rust](../../src-tauri/src/commands/settings.rs#L173) |
| `docs_pick_files` | `—` | [Rust](../../src-tauri/src/commands/automation.rs#L14) |
| `editor_open` | `target: String, rows?: Option<u16>, cols?: Option<u16>, path?: Option<String>, line?: Option<u32>` | [Rust](../../src-tauri/src/commands/projects.rs#L49) |
| `editor_open_file` | `target: String, path: String, line?: Option<u32>` | [Rust](../../src-tauri/src/commands/projects.rs#L50) |
| `editor_status` | `—` | [Rust](../../src-tauri/src/commands/projects.rs#L51) |
| `execution_artifact` | `id: String, artifactId: String, version: i64` | [Rust](../../src-tauri/src/commands/executions.rs#L10) |
| `execution_cancel` | `request: Value` | [Rust](../../src-tauri/src/commands/executions.rs#L14) |
| `execution_decide` | `request: Value` | [Rust](../../src-tauri/src/commands/executions.rs#L15) |
| `execution_events` | `id: String, after: i64` | [Rust](../../src-tauri/src/commands/executions.rs#L9) |
| `execution_for_run` | `runId: String` | [Rust](../../src-tauri/src/commands/executions.rs#L8) |
| `execution_get` | `id: String` | [Rust](../../src-tauri/src/commands/executions.rs#L7) |
| `execution_list` | `taskId: String` | [Rust](../../src-tauri/src/commands/executions.rs#L5) |
| `execution_pause` | `request: Value` | [Rust](../../src-tauri/src/commands/executions.rs#L12) |
| `execution_resume` | `request: Value` | [Rust](../../src-tauri/src/commands/executions.rs#L13) |
| `execution_start` | `requestId: String, planId: String` | [Rust](../../src-tauri/src/commands/executions.rs#L11) |
| `executions_waiting` | `—` | [Rust](../../src-tauri/src/commands/executions.rs#L6) |
| `external_apps` | `—` | [Rust](../../src-tauri/src/commands/projects.rs#L40) |
| `file_ref_exists` | `target: String, references: Vec<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L60) |
| `file_ref_resolve` | `target: String, reference: String` | [Rust](../../src-tauri/src/commands/projects.rs#L53) |
| `file_tree` | `target: String, dir?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L58) |
| `file_view` | `target: String, path: String, knownRev?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L55) |
| `file_view_list` | `target: String` | [Rust](../../src-tauri/src/commands/projects.rs#L59) |
| `git_branches` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L69) |
| `git_changes` | `workspaceId: String` | [Rust](../../src-tauri/src/commands/projects.rs#L83) |
| `git_diff` | `workspaceId: String, path: String, kind: String, repo?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L84) |
| `git_log` | `workspaceId: String, repo?: Option<String>, limit?: Option<usize>` | [Rust](../../src-tauri/src/commands/projects.rs#L68) |
| `git_op` | `workspaceId: String, repo?: Option<String>, op: String, args?: Option<Value>` | [Rust](../../src-tauri/src/commands/projects.rs#L75) |
| `git_repo_state` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L62) |
| `hotkey_status` | `—` | [Rust](../../src-tauri/src/commands/settings.rs#L85) |
| `integration_diagnose` | `runId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L44) |
| `interrupted_dismiss` | `—` | [Rust](../../src-tauri/src/commands/sessions.rs#L26) |
| `interrupted_list` | `—` | [Rust](../../src-tauri/src/commands/sessions.rs#L24) |
| `interrupted_resume` | `runIds: Vec<String>` | [Rust](../../src-tauri/src/commands/sessions.rs#L25) |
| `issue_get` | `projectId: String, key: String` | [Rust](../../src-tauri/src/commands/projects.rs#L73) |
| `issue_list` | `projectId: String, request: Value` | [Rust](../../src-tauri/src/commands/projects.rs#L72) |
| `issue_set_backlog_projects` | `projectId: String, keys: Vec<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L74) |
| `issue_sources` | `projectId: String` | [Rust](../../src-tauri/src/commands/projects.rs#L71) |
| `knowledge_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/commands/knowledge.rs#L8) |
| `knowledge_conflict` | `id: String, baseRevision: i64` | [Rust](../../src-tauri/src/commands/knowledge.rs#L12) |
| `knowledge_copy_to_managed` | `id: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L13) |
| `knowledge_get` | `id: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L6) |
| `knowledge_history` | `id: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L9) |
| `knowledge_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/commands/knowledge.rs#L5) |
| `knowledge_native_locations` | `projectId?: Option<String>` | [Rust](../../src-tauri/src/commands/knowledge.rs#L14) |
| `knowledge_register_location` | `projectId?: Option<String>, path: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L15) |
| `knowledge_register_native` | `request: Value` | [Rust](../../src-tauri/src/commands/knowledge.rs#L17) |
| `knowledge_restore` | `id: String, revision: i64, expectedHash: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L11) |
| `knowledge_revision` | `id: String, revision: i64` | [Rust](../../src-tauri/src/commands/knowledge.rs#L10) |
| `knowledge_save` | `request: Value` | [Rust](../../src-tauri/src/commands/knowledge.rs#L7) |
| `main_test_end` | `workspaceId: String, repo?: Option<String>, forget?: Option<bool>` | [Rust](../../src-tauri/src/commands/projects.rs#L66) |
| `main_test_repos` | `workspaceId: String` | [Rust](../../src-tauri/src/commands/projects.rs#L67) |
| `main_test_start` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L65) |
| `main_test_status` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L64) |
| `open_external` | `url: String` | [Rust](../../src-tauri/src/commands/settings.rs#L142) |
| `open_in_app` | `target: String, app?: Option<String>, kind?: Option<String>, path?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L41) |
| `playbook_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/commands/library.rs#L65) |
| `playbook_create` | `value: Value` | [Rust](../../src-tauri/src/commands/library.rs#L63) |
| `playbook_get` | `id: String` | [Rust](../../src-tauri/src/commands/library.rs#L62) |
| `playbook_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/commands/library.rs#L61) |
| `playbook_save` | `id: String, value: Value, expectedRevision: i64` | [Rust](../../src-tauri/src/commands/library.rs#L64) |
| `profile_archive` | `id: String` | [Rust](../../src-tauri/src/commands/agents.rs#L39) |
| `profile_check` | `config: ProfileConfig` | [Rust](../../src-tauri/src/commands/agents.rs#L37) |
| `profile_get` | `id: String` | [Rust](../../src-tauri/src/commands/agents.rs#L36) |
| `profile_list` | `includeArchived?: Option<bool>` | [Rust](../../src-tauri/src/commands/agents.rs#L35) |
| `profile_restore` | `id: String` | [Rust](../../src-tauri/src/commands/agents.rs#L40) |
| `profile_save` | `id?: Option<String>, name: String, config: ProfileConfig, expectedRevision?: Option<i64>` | [Rust](../../src-tauri/src/commands/agents.rs#L38) |
| `profile_template` | `—` | [Rust](../../src-tauri/src/commands/agents.rs#L41) |
| `project_add_detected` | `id: String, repos: Vec<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L31) |
| `project_add_repos` | `id: String, pickId: String, repos: Vec<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L30) |
| `project_archive` | `id: String` | [Rust](../../src-tauri/src/commands/projects.rs#L37) |
| `project_create` | `name: String, picks: Value, basePickId?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L26) |
| `project_get` | `id: String` | [Rust](../../src-tauri/src/commands/projects.rs#L35) |
| `project_list` | `includeArchived?: Option<bool>` | [Rust](../../src-tauri/src/commands/projects.rs#L34) |
| `project_pick_folder` | `title?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L6) |
| `project_places` | `id: String` | [Rust](../../src-tauri/src/commands/projects.rs#L57) |
| `project_plan` | `name: String, picks: Value, basePickId?: Option<String>, request: Value` | [Rust](../../src-tauri/src/commands/projects.rs#L28) |
| `project_remove_repo` | `id: String, repo: String` | [Rust](../../src-tauri/src/commands/projects.rs#L32) |
| `project_repo_branches` | `projectId: String, repo: String` | [Rust](../../src-tauri/src/commands/projects.rs#L86) |
| `project_repos` | `projectId: String` | [Rust](../../src-tauri/src/commands/projects.rs#L85) |
| `project_restore` | `id: String` | [Rust](../../src-tauri/src/commands/projects.rs#L38) |
| `project_set_base` | `id: String, pickId?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L33) |
| `project_set_home` | `id: String, unitId?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L29) |
| `project_sources` | `—` | [Rust](../../src-tauri/src/commands/projects.rs#L27) |
| `project_update` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/commands/projects.rs#L36) |
| `prompt_suggestion_get` | `runId: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L45) |
| `proposal_apply` | `id: String, expectedRevision: i64` | [Rust](../../src-tauri/src/commands/control.rs#L13) |
| `proposal_apply_memory` | `id: String, expectedRevision: i64, title: String, body: String, agentIds: Vec<String>` | [Rust](../../src-tauri/src/commands/control.rs#L14) |
| `proposal_edit` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/commands/control.rs#L16) |
| `proposal_handoff` | `id: String` | [Rust](../../src-tauri/src/commands/control.rs#L17) |
| `proposal_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/commands/control.rs#L12) |
| `proposal_reject` | `id: String, reason?: Option<String>` | [Rust](../../src-tauri/src/commands/control.rs#L15) |
| `quota_list` | `—` | [Rust](../../src-tauri/src/commands/automation.rs#L48) |
| `remote_device_revoke` | `id: String` | [Rust](../../src-tauri/src/commands/control.rs#L39) |
| `remote_pair_answer` | `id: String, allow: bool` | [Rust](../../src-tauri/src/commands/control.rs#L38) |
| `remote_pair_begin` | `—` | [Rust](../../src-tauri/src/commands/control.rs#L36) |
| `remote_pair_cancel` | `—` | [Rust](../../src-tauri/src/commands/control.rs#L37) |
| `remote_status` | `—` | [Rust](../../src-tauri/src/commands/control.rs#L34) |
| `remote_tailscale` | `—` | [Rust](../../src-tauri/src/commands/control.rs#L35) |
| `retention_run` | `—` | [Rust](../../src-tauri/src/commands/settings.rs#L172) |
| `run_activity` | `runId: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L42) |
| `run_context` | `runId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L16) |
| `run_guidance` | `runId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L18) |
| `run_terminate_leftovers` | `runId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L39) |
| `screen_reply` | `id: String, ok: bool, data: Value, message?: Option<String>` | [Rust](../../src-tauri/src/commands/control.rs#L6) |
| `session_ack` | `runId: String, bytes: usize` | [Rust](../../src-tauri/src/commands/sessions.rs#L37) |
| `session_attach` | `runId: String, onOutput: Channel<InvokeResponseBody>` | [Rust](../../src-tauri/src/commands/sessions.rs#L47) |
| `session_attach_data` | `runId: String, data: String, name?: Option<String>` | [Rust](../../src-tauri/src/commands/knowledge.rs#L51) |
| `session_attachment_remove` | `runId: String, id: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L52) |
| `session_detach` | `runId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L38) |
| `session_fork_draft` | `runId: String, itemId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L10) |
| `session_handoff_draft` | `runId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L9) |
| `session_input` | `runId: String, data?: Option<String>, binary?: Option<Vec<u8>>` | [Rust](../../src-tauri/src/commands/sessions.rs#L27) |
| `session_launch` | `requestId: String, planId: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L6) |
| `session_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/commands/sessions.rs#L7) |
| `session_mode_get` | `runId: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L43) |
| `session_mode_set` | `runId: String, mode: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L44) |
| `session_now` | `—` | [Rust](../../src-tauri/src/commands/knowledge.rs#L47) |
| `session_paste_objective` | `runId: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L41) |
| `session_pick_attachments` | `runId: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L57) |
| `session_plan_launch` | `request: Value` | [Rust](../../src-tauri/src/commands/sessions.rs#L5) |
| `session_rename` | `sessionId: String, name: String` | [Rust](../../src-tauri/src/commands/sessions.rs#L22) |
| `session_resize` | `runId: String, rows: u16, cols: u16` | [Rust](../../src-tauri/src/commands/sessions.rs#L35) |
| `session_send_prompt` | `runId: String, text: String, attachments?: Option<Vec<String>>` | [Rust](../../src-tauri/src/commands/knowledge.rs#L50) |
| `session_slash_commands` | `runId: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L94) |
| `session_stop` | `runId: String, mode: StopMode` | [Rust](../../src-tauri/src/commands/sessions.rs#L36) |
| `session_subagents` | `runId: String` | [Rust](../../src-tauri/src/commands/knowledge.rs#L95) |
| `settings_get` | `—` | [Rust](../../src-tauri/src/commands/settings.rs#L90) |
| `settings_read_shell_path` | `—` | [Rust](../../src-tauri/src/commands/settings.rs#L105) |
| `settings_update` | `patch: Value` | [Rust](../../src-tauri/src/commands/settings.rs#L92) |
| `shell_close` | `id: String, force?: Option<bool>` | [Rust](../../src-tauri/src/commands/projects.rs#L46) |
| `shell_find` | `target: String, ids: Vec<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L45) |
| `shell_list` | `ids?: Option<Vec<String>>` | [Rust](../../src-tauri/src/commands/projects.rs#L44) |
| `shell_open` | `target: String, rows?: Option<u16>, cols?: Option<u16>` | [Rust](../../src-tauri/src/commands/projects.rs#L43) |
| `shell_terminate_leftovers` | `id: String` | [Rust](../../src-tauri/src/commands/projects.rs#L47) |
| `skill_archive` | `id: String, archived: bool` | [Rust](../../src-tauri/src/commands/library.rs#L19) |
| `skill_create` | `name: String, description: String, body?: Option<String>` | [Rust](../../src-tauri/src/commands/library.rs#L13) |
| `skill_deploy_apply` | `planId: String` | [Rust](../../src-tauri/src/commands/library.rs#L17) |
| `skill_deploy_plan` | `id: String, adapter: Adapter, target: String, projectId?: Option<String>` | [Rust](../../src-tauri/src/commands/library.rs#L16) |
| `skill_duplicate` | `id: String` | [Rust](../../src-tauri/src/commands/library.rs#L14) |
| `skill_file_read` | `id: String, path: String` | [Rust](../../src-tauri/src/commands/library.rs#L11) |
| `skill_get` | `id: String` | [Rust](../../src-tauri/src/commands/library.rs#L10) |
| `skill_install_bundled` | `—` | [Rust](../../src-tauri/src/commands/agents.rs#L42) |
| `skill_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/commands/library.rs#L9) |
| `skill_save_file` | `id: String, path: String, content: String, expectedHash?: Option<String>` | [Rust](../../src-tauri/src/commands/library.rs#L15) |
| `skill_scan` | `—` | [Rust](../../src-tauri/src/commands/library.rs#L8) |
| `skill_source_add_candidate` | `projectId?: Option<String>, path: String` | [Rust](../../src-tauri/src/commands/library.rs#L6) |
| `skill_source_add_dialog` | `adapter?: Option<Adapter>` | [Rust](../../src-tauri/src/commands/library.rs#L23) |
| `skill_source_candidates` | `projectId?: Option<String>` | [Rust](../../src-tauri/src/commands/library.rs#L5) |
| `skill_source_list` | `—` | [Rust](../../src-tauri/src/commands/library.rs#L7) |
| `skill_toggle_apply` | `planId: String` | [Rust](../../src-tauri/src/commands/library.rs#L21) |
| `skill_toggle_plan` | `id: String, adapter: Adapter, enabled: bool, projectId?: Option<String>` | [Rust](../../src-tauri/src/commands/library.rs#L20) |
| `skill_undeploy` | `deploymentId: String` | [Rust](../../src-tauri/src/commands/library.rs#L18) |
| `skill_validate` | `id: String` | [Rust](../../src-tauri/src/commands/library.rs#L12) |
| `tab_window_close` | `id: String` | [Rust](../../src-tauri/src/commands/windows.rs#L44) |
| `tab_window_open` | `id: String, title: String, tabs: Value, bounds?: Option<Value>, focus?: Option<Value>` | [Rust](../../src-tauri/src/commands/windows.rs#L7) |
| `tab_window_return` | `id: String, tab: Value` | [Rust](../../src-tauri/src/commands/windows.rs#L38) |
| `tab_window_state` | `id: String` | [Rust](../../src-tauri/src/commands/windows.rs#L20) |
| `tab_window_sync` | `id: String, tabs: Value, active?: Option<String>` | [Rust](../../src-tauri/src/commands/windows.rs#L26) |
| `task_create` | `projectId: String, title: String, objective?: Option<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L76) |
| `task_get` | `id: String` | [Rust](../../src-tauri/src/commands/projects.rs#L78) |
| `task_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/commands/projects.rs#L79) |
| `task_set_favorite` | `id: String, on: bool` | [Rust](../../src-tauri/src/commands/knowledge.rs#L96) |
| `task_update` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/commands/projects.rs#L77) |
| `tool_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/commands/library.rs#L74) |
| `tool_get` | `id: String` | [Rust](../../src-tauri/src/commands/library.rs#L71) |
| `tool_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/commands/library.rs#L70) |
| `tool_read` | `id: String` | [Rust](../../src-tauri/src/commands/library.rs#L72) |
| `tool_register_dialog` | `—` | [Rust](../../src-tauri/src/commands/library.rs#L87) |
| `tool_relink_dialog` | `id: String, expectedRevision: i64` | [Rust](../../src-tauri/src/commands/library.rs#L96) |
| `tool_save` | `id: String, patch: Value, expectedRevision: i64` | [Rust](../../src-tauri/src/commands/library.rs#L73) |
| `ui_apply_appearance` | `—` | [Rust](../../src-tauri/src/commands/windows.rs#L50) |
| `ui_set_unsaved_drafts` | `count: usize` | [Rust](../../src-tauri/src/commands/settings.rs#L77) |
| `unit_attach_docs` | `unitId: String, pickIds: Vec<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L92) |
| `unit_attach_issues` | `projectId: String, unitId: String, issues: Vec<String>` | [Rust](../../src-tauri/src/commands/projects.rs#L97) |
| `unit_check_remove` | `id: String` | [Rust](../../src-tauri/src/commands/automation.rs#L36) |
| `unit_create` | `planId: String` | [Rust](../../src-tauri/src/commands/projects.rs#L91) |
| `unit_import` | `projectId: String, slug: String` | [Rust](../../src-tauri/src/commands/automation.rs#L35) |
| `unit_list` | `projectId: String` | [Rust](../../src-tauri/src/commands/projects.rs#L87) |
| `unit_move` | `id: String, projectId: String` | [Rust](../../src-tauri/src/commands/projects.rs#L89) |
| `unit_move_targets` | `id: String` | [Rust](../../src-tauri/src/commands/projects.rs#L88) |
| `unit_plan` | `projectId: String, request: Value` | [Rust](../../src-tauri/src/commands/projects.rs#L90) |
| `unit_remove` | `id: String` | [Rust](../../src-tauri/src/commands/automation.rs#L37) |
| `usage_query` | `request: Value` | [Rust](../../src-tauri/src/commands/automation.rs#L47) |
| `window_hide` | `—` | [Rust](../../src-tauri/src/commands/windows.rs#L62) |
| `worktree_check_remove` | `worktreeId: String` | [Rust](../../src-tauri/src/commands/automation.rs#L41) |
| `worktree_create` | `planId: String` | [Rust](../../src-tauri/src/commands/automation.rs#L40) |
| `worktree_list` | `projectId: String` | [Rust](../../src-tauri/src/commands/automation.rs#L38) |
| `worktree_plan` | `projectId: String, name: String, branch: String, base?: Option<String>` | [Rust](../../src-tauri/src/commands/automation.rs#L39) |
| `worktree_remove` | `worktreeId: String` | [Rust](../../src-tauri/src/commands/automation.rs#L42) |
