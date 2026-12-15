# Tauri公開コマンドの引数

`npm run docs:generate` で `src-tauri/src/lib.rs` の登録一覧・シグネチャから生成する。直接編集しない。

画面から渡すキーはcamelCase。型はRustの宣言に従い、`?`（Option）は省略可能。AppHandle・Stateはホストが注入するため引数に含めない。Valueの中身・結果・権限は [IPC契約](../14-ipc-contract.md) を参照。

公開コマンド：222件。

| コマンド | JavaScriptから渡す引数（型はRust表記） | 実装 |
| --- | --- | --- |
| `agent_detect` | `—` | [Rust](../../src-tauri/src/lib.rs#L517) |
| `agent_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L518) |
| `agent_probe` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L519) |
| `agent_register_manual` | `adapter: Adapter` | [Rust](../../src-tauri/src/lib.rs#L522) |
| `agent_select` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L520) |
| `agent_usage` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L559) |
| `ai_work_load_shell_env` | `—` | [Rust](../../src-tauri/src/lib.rs#L628) |
| `ai_work_sources` | `—` | [Rust](../../src-tauri/src/lib.rs#L627) |
| `app_hide` | `—` | [Rust](../../src-tauri/src/lib.rs#L345) |
| `app_info` | `—` | [Rust](../../src-tauri/src/lib.rs#L173) |
| `app_quit` | `confirm: bool` | [Rust](../../src-tauri/src/lib.rs#L224) |
| `app_set_mode` | `mode: Mode` | [Rust](../../src-tauri/src/lib.rs#L185) |
| `approval_answer` | `runId: String, id: String, answer: yoke_core::app::approvals::AnswerRequest` | [Rust](../../src-tauri/src/lib.rs#L582) |
| `approval_pending` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L581) |
| `assistant_start` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L889) |
| `assistant_state` | `—` | [Rust](../../src-tauri/src/lib.rs#L888) |
| `attention_dismiss` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L580) |
| `attention_list` | `includeClosed?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L579) |
| `automation_create` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L634) |
| `automation_delete` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L637) |
| `automation_firings` | `filter: Value` | [Rust](../../src-tauri/src/lib.rs#L639) |
| `automation_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L633) |
| `automation_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L632) |
| `automation_run_now` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L638) |
| `automation_set_enabled` | `id: String, enabled: bool` | [Rust](../../src-tauri/src/lib.rs#L636) |
| `automation_update` | `id: String, expectedRevision: i64, request: Value` | [Rust](../../src-tauri/src/lib.rs#L635) |
| `backup_create` | `label?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L912) |
| `backup_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L913) |
| `backup_restore` | `backupId: String` | [Rust](../../src-tauri/src/lib.rs#L914) |
| `cli_link_install` | `—` | [Rust](../../src-tauri/src/lib.rs#L904) |
| `cli_link_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L896) |
| `codex_account_refresh` | `—` | [Rust](../../src-tauri/src/lib.rs#L539) |
| `context_analysis` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L556) |
| `context_check` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L551) |
| `context_fix_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L553) |
| `context_fix_plan` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L552) |
| `context_pack` | `ids: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L711) |
| `context_pack_send` | `runId: String, ids: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L712) |
| `context_recent` | `request?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L560) |
| `control_audit_list` | `limit?: Option<i64>` | [Rust](../../src-tauri/src/lib.rs#L886) |
| `control_confirm_answer` | `id: String, allow: bool, remember: bool` | [Rust](../../src-tauri/src/lib.rs#L885) |
| `control_confirm_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L883) |
| `conversation_agent_read` | `runId: String, agentId: String, knownRev?: Option<u64>` | [Rust](../../src-tauri/src/lib.rs#L721) |
| `conversation_agents` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L720) |
| `conversation_image` | `runId: String, itemId: String, index: u32` | [Rust](../../src-tauri/src/lib.rs#L725) |
| `conversation_read` | `runId: String, knownRev?: Option<u64>` | [Rust](../../src-tauri/src/lib.rs#L718) |
| `dashboard_query` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L674) |
| `deployment_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L709) |
| `deployment_list` | `artifactId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L710) |
| `deployment_plan` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L708) |
| `diagnostics` | `—` | [Rust](../../src-tauri/src/lib.rs#L922) |
| `docs_pick_files` | `—` | [Rust](../../src-tauri/src/lib.rs#L642) |
| `editor_open` | `target: String, rows?: Option<u16>, cols?: Option<u16>, path?: Option<String>, line?: Option<u32>` | [Rust](../../src-tauri/src/lib.rs#L482) |
| `editor_open_file` | `target: String, path: String, line?: Option<u32>` | [Rust](../../src-tauri/src/lib.rs#L483) |
| `editor_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L484) |
| `external_apps` | `—` | [Rust](../../src-tauri/src/lib.rs#L473) |
| `file_ref_exists` | `target: String, references: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L493) |
| `file_ref_resolve` | `target: String, reference: String` | [Rust](../../src-tauri/src/lib.rs#L486) |
| `file_tree` | `target: String, dir?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L491) |
| `file_view` | `target: String, path: String, knownRev?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L488) |
| `file_view_list` | `target: String` | [Rust](../../src-tauri/src/lib.rs#L492) |
| `git_branches` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L503) |
| `git_changes` | `workspaceId: String` | [Rust](../../src-tauri/src/lib.rs#L614) |
| `git_diff` | `workspaceId: String, path: String, kind: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L615) |
| `git_log` | `workspaceId: String, repo?: Option<String>, limit?: Option<usize>` | [Rust](../../src-tauri/src/lib.rs#L502) |
| `git_op` | `workspaceId: String, repo?: Option<String>, op: String, args?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L509) |
| `git_repo_state` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L495) |
| `hotkey_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L356) |
| `integration_diagnose` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L583) |
| `interrupted_dismiss` | `—` | [Rust](../../src-tauri/src/lib.rs#L565) |
| `interrupted_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L563) |
| `interrupted_resume` | `runIds: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L564) |
| `issue_get` | `projectId: String, key: String` | [Rust](../../src-tauri/src/lib.rs#L507) |
| `issue_list` | `projectId: String, request: Value` | [Rust](../../src-tauri/src/lib.rs#L506) |
| `issue_set_backlog_projects` | `projectId: String, keys: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L508) |
| `issue_sources` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L505) |
| `knowledge_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L683) |
| `knowledge_conflict` | `id: String, baseRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L687) |
| `knowledge_copy_to_managed` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L688) |
| `knowledge_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L681) |
| `knowledge_history` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L684) |
| `knowledge_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L680) |
| `knowledge_native_locations` | `projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L689) |
| `knowledge_register_location` | `projectId?: Option<String>, path: String` | [Rust](../../src-tauri/src/lib.rs#L690) |
| `knowledge_register_native` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L692) |
| `knowledge_restore` | `id: String, revision: i64, expectedHash: String` | [Rust](../../src-tauri/src/lib.rs#L686) |
| `knowledge_revision` | `id: String, revision: i64` | [Rust](../../src-tauri/src/lib.rs#L685) |
| `knowledge_save` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L682) |
| `main_test_end` | `workspaceId: String, repo?: Option<String>, forget?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L499) |
| `main_test_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L500) |
| `main_test_repos` | `workspaceId: String` | [Rust](../../src-tauri/src/lib.rs#L501) |
| `main_test_start` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L498) |
| `main_test_status` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L497) |
| `open_external` | `url: String` | [Rust](../../src-tauri/src/lib.rs#L413) |
| `open_in_app` | `target: String, app?: Option<String>, kind?: Option<String>, path?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L474) |
| `playbook_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L825) |
| `playbook_create` | `value: Value` | [Rust](../../src-tauri/src/lib.rs#L823) |
| `playbook_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L822) |
| `playbook_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L821) |
| `playbook_save` | `id: String, value: Value, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L824) |
| `profile_archive` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L876) |
| `profile_check` | `config: ProfileConfig` | [Rust](../../src-tauri/src/lib.rs#L874) |
| `profile_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L873) |
| `profile_list` | `includeArchived?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L872) |
| `profile_restore` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L877) |
| `profile_save` | `id?: Option<String>, name: String, config: ProfileConfig, expectedRevision?: Option<i64>` | [Rust](../../src-tauri/src/lib.rs#L875) |
| `profile_template` | `—` | [Rust](../../src-tauri/src/lib.rs#L878) |
| `project_add_detected` | `id: String, repos: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L456) |
| `project_add_repos` | `id: String, pickId: String, repos: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L455) |
| `project_archive` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L462) |
| `project_create` | `name: String, picks: Value, basePickId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L451) |
| `project_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L460) |
| `project_list` | `includeArchived?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L459) |
| `project_pick_folder` | `title?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L435) |
| `project_places` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L490) |
| `project_plan` | `name: String, picks: Value, basePickId?: Option<String>, request: Value` | [Rust](../../src-tauri/src/lib.rs#L453) |
| `project_remove_repo` | `id: String, repo: String` | [Rust](../../src-tauri/src/lib.rs#L457) |
| `project_repo_branches` | `projectId: String, repo: String` | [Rust](../../src-tauri/src/lib.rs#L617) |
| `project_repos` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L616) |
| `project_restore` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L463) |
| `project_reveal` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L464) |
| `project_set_base` | `id: String, pickId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L458) |
| `project_set_home` | `id: String, unitId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L454) |
| `project_sources` | `—` | [Rust](../../src-tauri/src/lib.rs#L452) |
| `project_update` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/lib.rs#L461) |
| `prompt_suggestion_get` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L717) |
| `proposal_apply` | `id: String, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L891) |
| `proposal_apply_memory` | `id: String, expectedRevision: i64, title: String, body: String, agentIds: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L892) |
| `proposal_edit` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/lib.rs#L894) |
| `proposal_handoff` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L895) |
| `proposal_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L890) |
| `proposal_reject` | `id: String, reason?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L893) |
| `quota_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L676) |
| `retention_run` | `—` | [Rust](../../src-tauri/src/lib.rs#L921) |
| `run_activity` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L714) |
| `run_context` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L555) |
| `run_guidance` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L557) |
| `run_terminate_leftovers` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L578) |
| `screen_reply` | `id: String, ok: bool, data: Value, message?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L884) |
| `session_ack` | `runId: String, bytes: usize` | [Rust](../../src-tauri/src/lib.rs#L576) |
| `session_attach` | `runId: String, onOutput: Channel<InvokeResponseBody>` | [Rust](../../src-tauri/src/lib.rs#L586) |
| `session_attach_data` | `runId: String, data: String, name?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L723) |
| `session_attachment_remove` | `runId: String, id: String` | [Rust](../../src-tauri/src/lib.rs#L724) |
| `session_detach` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L577) |
| `session_fork_draft` | `runId: String, itemId: String` | [Rust](../../src-tauri/src/lib.rs#L549) |
| `session_get` | `sessionId: String` | [Rust](../../src-tauri/src/lib.rs#L546) |
| `session_handoff_draft` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L548) |
| `session_input` | `runId: String, data?: Option<String>, binary?: Option<Vec<u8>>` | [Rust](../../src-tauri/src/lib.rs#L566) |
| `session_launch` | `requestId: String, planId: String` | [Rust](../../src-tauri/src/lib.rs#L544) |
| `session_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L545) |
| `session_mode_get` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L715) |
| `session_mode_set` | `runId: String, mode: String` | [Rust](../../src-tauri/src/lib.rs#L716) |
| `session_now` | `—` | [Rust](../../src-tauri/src/lib.rs#L719) |
| `session_paste_objective` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L713) |
| `session_pick_attachments` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L729) |
| `session_plan_launch` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L543) |
| `session_rename` | `sessionId: String, name: String` | [Rust](../../src-tauri/src/lib.rs#L561) |
| `session_resize` | `runId: String, rows: u16, cols: u16` | [Rust](../../src-tauri/src/lib.rs#L574) |
| `session_send_prompt` | `runId: String, text: String, attachments?: Option<Vec<String>>` | [Rust](../../src-tauri/src/lib.rs#L722) |
| `session_slash_commands` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L762) |
| `session_stop` | `runId: String, mode: StopMode` | [Rust](../../src-tauri/src/lib.rs#L575) |
| `session_subagents` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L763) |
| `settings_get` | `—` | [Rust](../../src-tauri/src/lib.rs#L361) |
| `settings_read_shell_path` | `—` | [Rust](../../src-tauri/src/lib.rs#L376) |
| `settings_update` | `patch: Value` | [Rust](../../src-tauri/src/lib.rs#L363) |
| `shell_close` | `id: String, force?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L479) |
| `shell_find` | `target: String, ids: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L478) |
| `shell_list` | `ids?: Option<Vec<String>>` | [Rust](../../src-tauri/src/lib.rs#L477) |
| `shell_open` | `target: String, rows?: Option<u16>, cols?: Option<u16>` | [Rust](../../src-tauri/src/lib.rs#L476) |
| `shell_terminate_leftovers` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L480) |
| `skill_archive` | `id: String, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L783) |
| `skill_create` | `name: String, description: String, body?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L777) |
| `skill_deploy_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L781) |
| `skill_deploy_plan` | `id: String, adapter: Adapter, target: String, projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L780) |
| `skill_duplicate` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L778) |
| `skill_file_read` | `id: String, path: String` | [Rust](../../src-tauri/src/lib.rs#L775) |
| `skill_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L774) |
| `skill_install_bundled` | `—` | [Rust](../../src-tauri/src/lib.rs#L879) |
| `skill_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L773) |
| `skill_save_file` | `id: String, path: String, content: String, expectedHash?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L779) |
| `skill_scan` | `—` | [Rust](../../src-tauri/src/lib.rs#L772) |
| `skill_source_add_candidate` | `projectId?: Option<String>, path: String` | [Rust](../../src-tauri/src/lib.rs#L769) |
| `skill_source_add_dialog` | `adapter?: Option<Adapter>` | [Rust](../../src-tauri/src/lib.rs#L787) |
| `skill_source_candidates` | `projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L768) |
| `skill_source_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L770) |
| `skill_source_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L771) |
| `skill_toggle_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L785) |
| `skill_toggle_plan` | `id: String, adapter: Adapter, enabled: bool, projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L784) |
| `skill_undeploy` | `deploymentId: String` | [Rust](../../src-tauri/src/lib.rs#L782) |
| `skill_validate` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L776) |
| `task_create` | `projectId: String, title: String, objective?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L510) |
| `task_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L512) |
| `task_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L513) |
| `task_set_favorite` | `id: String, on: bool` | [Rust](../../src-tauri/src/lib.rs#L764) |
| `task_update` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/lib.rs#L511) |
| `tool_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L834) |
| `tool_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L831) |
| `tool_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L830) |
| `tool_read` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L832) |
| `tool_register_dialog` | `—` | [Rust](../../src-tauri/src/lib.rs#L847) |
| `tool_relink_dialog` | `id: String, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L856) |
| `tool_save` | `id: String, patch: Value, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L833) |
| `ui_apply_appearance` | `—` | [Rust](../../src-tauri/src/lib.rs#L327) |
| `ui_set_unsaved_drafts` | `count: usize` | [Rust](../../src-tauri/src/lib.rs#L244) |
| `unit_attach_docs` | `unitId: String, pickIds: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L624) |
| `unit_attach_issues` | `projectId: String, unitId: String, issues: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L629) |
| `unit_check_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L664) |
| `unit_create` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L623) |
| `unit_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L621) |
| `unit_import` | `projectId: String, slug: String` | [Rust](../../src-tauri/src/lib.rs#L663) |
| `unit_list` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L618) |
| `unit_move` | `id: String, projectId: String` | [Rust](../../src-tauri/src/lib.rs#L620) |
| `unit_move_targets` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L619) |
| `unit_plan` | `projectId: String, request: Value` | [Rust](../../src-tauri/src/lib.rs#L622) |
| `unit_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L665) |
| `usage_query` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L675) |
| `window_hide` | `—` | [Rust](../../src-tauri/src/lib.rs#L336) |
| `worktree_check_remove` | `worktreeId: String` | [Rust](../../src-tauri/src/lib.rs#L669) |
| `worktree_create` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L668) |
| `worktree_list` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L666) |
| `worktree_plan` | `projectId: String, name: String, branch: String, base?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L667) |
| `worktree_remove` | `worktreeId: String` | [Rust](../../src-tauri/src/lib.rs#L670) |
