# Tauri公開コマンドの引数

`npm run docs:generate` で `src-tauri/src/lib.rs` の登録一覧・シグネチャから生成する。直接編集しない。

画面から渡すキーはcamelCase。型はRustの宣言に従い、`?`（Option）は省略可能。AppHandle・Stateはホストが注入するため引数に含めない。Valueの中身・結果・権限は [IPC契約](../14-ipc-contract.md) を参照。

## 引数と意味を使い分ける

![画面からコマンドを呼び、結果と変更通知を受け取る](../diagrams/ipc-request.svg)

この一覧は名前・引数・実装位置をコードから照合するための資料です。操作の意味・結果・権限はIPC契約を読み、変更通知の後はsnapshotを再取得します。

## コマンドの一覧

公開コマンド：236件。

| コマンド | JavaScriptから渡す引数（型はRust表記） | 実装 |
| --- | --- | --- |
| `agent_detect` | `—` | [Rust](../../src-tauri/src/lib.rs#L579) |
| `agent_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L580) |
| `agent_probe` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L581) |
| `agent_register_manual` | `adapter: Adapter` | [Rust](../../src-tauri/src/lib.rs#L584) |
| `agent_select` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L582) |
| `agent_usage` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L621) |
| `ai_work_load_shell_env` | `—` | [Rust](../../src-tauri/src/lib.rs#L690) |
| `ai_work_sources` | `—` | [Rust](../../src-tauri/src/lib.rs#L689) |
| `app_hide` | `—` | [Rust](../../src-tauri/src/lib.rs#L407) |
| `app_info` | `—` | [Rust](../../src-tauri/src/lib.rs#L185) |
| `app_quit` | `confirm: bool` | [Rust](../../src-tauri/src/lib.rs#L237) |
| `app_set_mode` | `mode: Mode` | [Rust](../../src-tauri/src/lib.rs#L197) |
| `approval_answer` | `runId: String, id: String, answer: yoke_core::app::approvals::AnswerRequest` | [Rust](../../src-tauri/src/lib.rs#L644) |
| `approval_pending` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L643) |
| `assistant_start` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L955) |
| `assistant_state` | `—` | [Rust](../../src-tauri/src/lib.rs#L954) |
| `attention_dismiss` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L642) |
| `attention_list` | `includeClosed?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L641) |
| `automation_create` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L696) |
| `automation_delete` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L699) |
| `automation_firings` | `filter: Value` | [Rust](../../src-tauri/src/lib.rs#L701) |
| `automation_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L695) |
| `automation_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L694) |
| `automation_run_now` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L700) |
| `automation_set_enabled` | `id: String, enabled: bool` | [Rust](../../src-tauri/src/lib.rs#L698) |
| `automation_update` | `id: String, expectedRevision: i64, request: Value` | [Rust](../../src-tauri/src/lib.rs#L697) |
| `backup_create` | `label?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L987) |
| `backup_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L988) |
| `backup_restore` | `backupId: String` | [Rust](../../src-tauri/src/lib.rs#L989) |
| `bookmark_add` | `runId: String, itemId: String` | [Rust](../../src-tauri/src/lib.rs#L885) |
| `bookmark_list` | `filter: Value` | [Rust](../../src-tauri/src/lib.rs#L884) |
| `bookmark_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L886) |
| `cli_link_install` | `—` | [Rust](../../src-tauri/src/lib.rs#L970) |
| `cli_link_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L962) |
| `codex_account_refresh` | `—` | [Rust](../../src-tauri/src/lib.rs#L601) |
| `context_analysis` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L618) |
| `context_check` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L613) |
| `context_fix_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L615) |
| `context_fix_plan` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L614) |
| `context_pack` | `ids: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L773) |
| `context_pack_send` | `runId: String, ids: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L774) |
| `context_recent` | `request?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L622) |
| `control_audit_list` | `limit?: Option<i64>` | [Rust](../../src-tauri/src/lib.rs#L952) |
| `control_confirm_answer` | `id: String, allow: bool, remember: bool` | [Rust](../../src-tauri/src/lib.rs#L951) |
| `control_confirm_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L949) |
| `conversation_agent_read` | `runId: String, agentId: String, knownRev?: Option<u64>` | [Rust](../../src-tauri/src/lib.rs#L783) |
| `conversation_agents` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L782) |
| `conversation_image` | `runId: String, itemId: String, index: u32` | [Rust](../../src-tauri/src/lib.rs#L787) |
| `conversation_read` | `runId: String, knownRev?: Option<u64>` | [Rust](../../src-tauri/src/lib.rs#L780) |
| `dashboard_query` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L736) |
| `deployment_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L771) |
| `deployment_list` | `artifactId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L772) |
| `deployment_plan` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L770) |
| `diagnostics` | `—` | [Rust](../../src-tauri/src/lib.rs#L997) |
| `docs_pick_files` | `—` | [Rust](../../src-tauri/src/lib.rs#L704) |
| `editor_open` | `target: String, rows?: Option<u16>, cols?: Option<u16>, path?: Option<String>, line?: Option<u32>` | [Rust](../../src-tauri/src/lib.rs#L544) |
| `editor_open_file` | `target: String, path: String, line?: Option<u32>` | [Rust](../../src-tauri/src/lib.rs#L545) |
| `editor_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L546) |
| `external_apps` | `—` | [Rust](../../src-tauri/src/lib.rs#L535) |
| `file_ref_exists` | `target: String, references: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L555) |
| `file_ref_resolve` | `target: String, reference: String` | [Rust](../../src-tauri/src/lib.rs#L548) |
| `file_tree` | `target: String, dir?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L553) |
| `file_view` | `target: String, path: String, knownRev?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L550) |
| `file_view_list` | `target: String` | [Rust](../../src-tauri/src/lib.rs#L554) |
| `git_branches` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L565) |
| `git_changes` | `workspaceId: String` | [Rust](../../src-tauri/src/lib.rs#L676) |
| `git_diff` | `workspaceId: String, path: String, kind: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L677) |
| `git_log` | `workspaceId: String, repo?: Option<String>, limit?: Option<usize>` | [Rust](../../src-tauri/src/lib.rs#L564) |
| `git_op` | `workspaceId: String, repo?: Option<String>, op: String, args?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L571) |
| `git_repo_state` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L557) |
| `hotkey_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L418) |
| `integration_diagnose` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L645) |
| `interrupted_dismiss` | `—` | [Rust](../../src-tauri/src/lib.rs#L627) |
| `interrupted_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L625) |
| `interrupted_resume` | `runIds: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L626) |
| `issue_get` | `projectId: String, key: String` | [Rust](../../src-tauri/src/lib.rs#L569) |
| `issue_list` | `projectId: String, request: Value` | [Rust](../../src-tauri/src/lib.rs#L568) |
| `issue_set_backlog_projects` | `projectId: String, keys: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L570) |
| `issue_sources` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L567) |
| `knowledge_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L745) |
| `knowledge_conflict` | `id: String, baseRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L749) |
| `knowledge_copy_to_managed` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L750) |
| `knowledge_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L743) |
| `knowledge_history` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L746) |
| `knowledge_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L742) |
| `knowledge_native_locations` | `projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L751) |
| `knowledge_register_location` | `projectId?: Option<String>, path: String` | [Rust](../../src-tauri/src/lib.rs#L752) |
| `knowledge_register_native` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L754) |
| `knowledge_restore` | `id: String, revision: i64, expectedHash: String` | [Rust](../../src-tauri/src/lib.rs#L748) |
| `knowledge_revision` | `id: String, revision: i64` | [Rust](../../src-tauri/src/lib.rs#L747) |
| `knowledge_save` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L744) |
| `main_test_end` | `workspaceId: String, repo?: Option<String>, forget?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L561) |
| `main_test_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L562) |
| `main_test_repos` | `workspaceId: String` | [Rust](../../src-tauri/src/lib.rs#L563) |
| `main_test_start` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L560) |
| `main_test_status` | `workspaceId: String, repo?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L559) |
| `open_external` | `url: String` | [Rust](../../src-tauri/src/lib.rs#L475) |
| `open_in_app` | `target: String, app?: Option<String>, kind?: Option<String>, path?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L536) |
| `playbook_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L891) |
| `playbook_create` | `value: Value` | [Rust](../../src-tauri/src/lib.rs#L889) |
| `playbook_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L888) |
| `playbook_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L887) |
| `playbook_save` | `id: String, value: Value, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L890) |
| `profile_archive` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L942) |
| `profile_check` | `config: ProfileConfig` | [Rust](../../src-tauri/src/lib.rs#L940) |
| `profile_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L939) |
| `profile_list` | `includeArchived?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L938) |
| `profile_restore` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L943) |
| `profile_save` | `id?: Option<String>, name: String, config: ProfileConfig, expectedRevision?: Option<i64>` | [Rust](../../src-tauri/src/lib.rs#L941) |
| `profile_template` | `—` | [Rust](../../src-tauri/src/lib.rs#L944) |
| `project_add_detected` | `id: String, repos: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L518) |
| `project_add_repos` | `id: String, pickId: String, repos: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L517) |
| `project_archive` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L524) |
| `project_create` | `name: String, picks: Value, basePickId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L513) |
| `project_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L522) |
| `project_list` | `includeArchived?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L521) |
| `project_pick_folder` | `title?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L497) |
| `project_places` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L552) |
| `project_plan` | `name: String, picks: Value, basePickId?: Option<String>, request: Value` | [Rust](../../src-tauri/src/lib.rs#L515) |
| `project_remove_repo` | `id: String, repo: String` | [Rust](../../src-tauri/src/lib.rs#L519) |
| `project_repo_branches` | `projectId: String, repo: String` | [Rust](../../src-tauri/src/lib.rs#L679) |
| `project_repos` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L678) |
| `project_restore` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L525) |
| `project_reveal` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L526) |
| `project_set_base` | `id: String, pickId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L520) |
| `project_set_home` | `id: String, unitId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L516) |
| `project_sources` | `—` | [Rust](../../src-tauri/src/lib.rs#L514) |
| `project_update` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/lib.rs#L523) |
| `prompt_suggestion_get` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L779) |
| `proposal_apply` | `id: String, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L957) |
| `proposal_apply_memory` | `id: String, expectedRevision: i64, title: String, body: String, agentIds: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L958) |
| `proposal_edit` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/lib.rs#L960) |
| `proposal_handoff` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L961) |
| `proposal_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L956) |
| `proposal_reject` | `id: String, reason?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L959) |
| `quota_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L738) |
| `remote_device_revoke` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L983) |
| `remote_pair_answer` | `id: String, allow: bool` | [Rust](../../src-tauri/src/lib.rs#L982) |
| `remote_pair_begin` | `—` | [Rust](../../src-tauri/src/lib.rs#L980) |
| `remote_pair_cancel` | `—` | [Rust](../../src-tauri/src/lib.rs#L981) |
| `remote_status` | `—` | [Rust](../../src-tauri/src/lib.rs#L978) |
| `remote_tailscale` | `—` | [Rust](../../src-tauri/src/lib.rs#L979) |
| `retention_run` | `—` | [Rust](../../src-tauri/src/lib.rs#L996) |
| `run_activity` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L776) |
| `run_context` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L617) |
| `run_guidance` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L619) |
| `run_terminate_leftovers` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L640) |
| `screen_reply` | `id: String, ok: bool, data: Value, message?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L950) |
| `session_ack` | `runId: String, bytes: usize` | [Rust](../../src-tauri/src/lib.rs#L638) |
| `session_attach` | `runId: String, onOutput: Channel<InvokeResponseBody>` | [Rust](../../src-tauri/src/lib.rs#L648) |
| `session_attach_data` | `runId: String, data: String, name?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L785) |
| `session_attachment_remove` | `runId: String, id: String` | [Rust](../../src-tauri/src/lib.rs#L786) |
| `session_detach` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L639) |
| `session_fork_draft` | `runId: String, itemId: String` | [Rust](../../src-tauri/src/lib.rs#L611) |
| `session_get` | `sessionId: String` | [Rust](../../src-tauri/src/lib.rs#L608) |
| `session_handoff_draft` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L610) |
| `session_input` | `runId: String, data?: Option<String>, binary?: Option<Vec<u8>>` | [Rust](../../src-tauri/src/lib.rs#L628) |
| `session_launch` | `requestId: String, planId: String` | [Rust](../../src-tauri/src/lib.rs#L606) |
| `session_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L607) |
| `session_mode_get` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L777) |
| `session_mode_set` | `runId: String, mode: String` | [Rust](../../src-tauri/src/lib.rs#L778) |
| `session_now` | `—` | [Rust](../../src-tauri/src/lib.rs#L781) |
| `session_paste_objective` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L775) |
| `session_pick_attachments` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L791) |
| `session_plan_launch` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L605) |
| `session_rename` | `sessionId: String, name: String` | [Rust](../../src-tauri/src/lib.rs#L623) |
| `session_resize` | `runId: String, rows: u16, cols: u16` | [Rust](../../src-tauri/src/lib.rs#L636) |
| `session_send_prompt` | `runId: String, text: String, attachments?: Option<Vec<String>>` | [Rust](../../src-tauri/src/lib.rs#L784) |
| `session_slash_commands` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L824) |
| `session_stop` | `runId: String, mode: StopMode` | [Rust](../../src-tauri/src/lib.rs#L637) |
| `session_subagents` | `runId: String` | [Rust](../../src-tauri/src/lib.rs#L825) |
| `settings_get` | `—` | [Rust](../../src-tauri/src/lib.rs#L423) |
| `settings_read_shell_path` | `—` | [Rust](../../src-tauri/src/lib.rs#L438) |
| `settings_update` | `patch: Value` | [Rust](../../src-tauri/src/lib.rs#L425) |
| `shell_close` | `id: String, force?: Option<bool>` | [Rust](../../src-tauri/src/lib.rs#L541) |
| `shell_find` | `target: String, ids: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L540) |
| `shell_list` | `ids?: Option<Vec<String>>` | [Rust](../../src-tauri/src/lib.rs#L539) |
| `shell_open` | `target: String, rows?: Option<u16>, cols?: Option<u16>` | [Rust](../../src-tauri/src/lib.rs#L538) |
| `shell_terminate_leftovers` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L542) |
| `skill_archive` | `id: String, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L845) |
| `skill_create` | `name: String, description: String, body?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L839) |
| `skill_deploy_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L843) |
| `skill_deploy_plan` | `id: String, adapter: Adapter, target: String, projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L842) |
| `skill_duplicate` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L840) |
| `skill_file_read` | `id: String, path: String` | [Rust](../../src-tauri/src/lib.rs#L837) |
| `skill_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L836) |
| `skill_install_bundled` | `—` | [Rust](../../src-tauri/src/lib.rs#L945) |
| `skill_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L835) |
| `skill_save_file` | `id: String, path: String, content: String, expectedHash?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L841) |
| `skill_scan` | `—` | [Rust](../../src-tauri/src/lib.rs#L834) |
| `skill_source_add_candidate` | `projectId?: Option<String>, path: String` | [Rust](../../src-tauri/src/lib.rs#L831) |
| `skill_source_add_dialog` | `adapter?: Option<Adapter>` | [Rust](../../src-tauri/src/lib.rs#L849) |
| `skill_source_candidates` | `projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L830) |
| `skill_source_list` | `—` | [Rust](../../src-tauri/src/lib.rs#L832) |
| `skill_source_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L833) |
| `skill_toggle_apply` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L847) |
| `skill_toggle_plan` | `id: String, adapter: Adapter, enabled: bool, projectId?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L846) |
| `skill_undeploy` | `deploymentId: String` | [Rust](../../src-tauri/src/lib.rs#L844) |
| `skill_validate` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L838) |
| `tab_window_close` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L380) |
| `tab_window_open` | `id: String, title: String, tabs: Value, bounds?: Option<Value>, focus?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L343) |
| `tab_window_return` | `id: String, tab: Value` | [Rust](../../src-tauri/src/lib.rs#L374) |
| `tab_window_state` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L356) |
| `tab_window_sync` | `id: String, tabs: Value, active?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L362) |
| `task_create` | `projectId: String, title: String, objective?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L572) |
| `task_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L574) |
| `task_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L575) |
| `task_set_favorite` | `id: String, on: bool` | [Rust](../../src-tauri/src/lib.rs#L826) |
| `task_update` | `id: String, expectedRevision: i64, patch: Value` | [Rust](../../src-tauri/src/lib.rs#L573) |
| `tool_archive` | `id: String, expectedRevision: i64, archived: bool` | [Rust](../../src-tauri/src/lib.rs#L900) |
| `tool_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L897) |
| `tool_list` | `filter?: Option<Value>` | [Rust](../../src-tauri/src/lib.rs#L896) |
| `tool_read` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L898) |
| `tool_register_dialog` | `—` | [Rust](../../src-tauri/src/lib.rs#L913) |
| `tool_relink_dialog` | `id: String, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L922) |
| `tool_save` | `id: String, patch: Value, expectedRevision: i64` | [Rust](../../src-tauri/src/lib.rs#L899) |
| `ui_apply_appearance` | `—` | [Rust](../../src-tauri/src/lib.rs#L386) |
| `ui_set_unsaved_drafts` | `count: usize` | [Rust](../../src-tauri/src/lib.rs#L257) |
| `unit_attach_docs` | `unitId: String, pickIds: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L686) |
| `unit_attach_issues` | `projectId: String, unitId: String, issues: Vec<String>` | [Rust](../../src-tauri/src/lib.rs#L691) |
| `unit_check_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L726) |
| `unit_create` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L685) |
| `unit_get` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L683) |
| `unit_import` | `projectId: String, slug: String` | [Rust](../../src-tauri/src/lib.rs#L725) |
| `unit_list` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L680) |
| `unit_move` | `id: String, projectId: String` | [Rust](../../src-tauri/src/lib.rs#L682) |
| `unit_move_targets` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L681) |
| `unit_plan` | `projectId: String, request: Value` | [Rust](../../src-tauri/src/lib.rs#L684) |
| `unit_remove` | `id: String` | [Rust](../../src-tauri/src/lib.rs#L727) |
| `usage_query` | `request: Value` | [Rust](../../src-tauri/src/lib.rs#L737) |
| `window_hide` | `—` | [Rust](../../src-tauri/src/lib.rs#L398) |
| `worktree_check_remove` | `worktreeId: String` | [Rust](../../src-tauri/src/lib.rs#L731) |
| `worktree_create` | `planId: String` | [Rust](../../src-tauri/src/lib.rs#L730) |
| `worktree_list` | `projectId: String` | [Rust](../../src-tauri/src/lib.rs#L728) |
| `worktree_plan` | `projectId: String, name: String, branch: String, base?: Option<String>` | [Rust](../../src-tauri/src/lib.rs#L729) |
| `worktree_remove` | `worktreeId: String` | [Rust](../../src-tauri/src/lib.rs#L732) |
