use crate::*;

// ---- yoke-cli（制御ソケット） ----

command!(control_confirm_list() | core | Ok::<_, AppError>(core.control_confirm_list()));
command!(screen_reply(id: String, ok: bool, data: Value, message: Option<String>) |core| core.screen_reply(&id, ok, data, message.as_deref()));
command!(control_confirm_answer(id: String, allow: bool, remember: bool) |core| core.control_confirm_answer(&id, allow, remember));
command!(control_audit_list(limit: Option<i64>) |core| core.control_audit_list(limit.unwrap_or(100)));
// アシスタントと変更案（DEC-20261128-hide-window-buttons）。反映・却下は画面からだけ（制御ソケットには出さない）
command!(assistant_state() | core | core.assistant_state());
command!(assistant_start(request: Value) |core| core.assistant_start(&request));
command!(proposal_list(filter: Option<Value>) |core| Ok::<_, AppError>(json!(core.proposal_list(&filter.unwrap_or(json!({})))?)));
command!(proposal_apply(id: String, expected_revision: i64) |core| core.proposal_apply(&id, expected_revision));
command!(proposal_apply_memory(id: String, expected_revision: i64, title: String, body: String, agent_ids: Vec<String>) |core| core.proposal_apply_memory(&id, expected_revision, &title, &body, &agent_ids));
command!(proposal_reject(id: String, reason: Option<String>) |core| core.proposal_reject(&id, reason.as_deref()));
command!(proposal_edit(id: String, expected_revision: i64, patch: Value) |core| core.proposal_edit(&id, expected_revision, &patch));
command!(proposal_handoff(id: String) |core| core.proposal_handoff(&id));
command!(
    cli_link_status()
        | _core
        | Ok::<_, AppError>(yoke_core::adapters::cli_link::status(
            &cli_path()?,
            &cli_link_path()?
        ))
);
command!(
    cli_link_install()
        | _core
        | yoke_core::adapters::cli_link::install(&cli_path()?, &cli_link_path()?)
);

// ---- スマホの画面（DEC-20261224-phone-remote）。登録・許可・解除はこの画面の操作だけ（yoke-cli・スマホの口には作らない） ----

command!(remote_status() | core | core.remote_status());
command!(remote_tailscale() | core | core.remote_tailscale());
command!(remote_pair_begin() | core | core.remote_pair_begin());
command!(remote_pair_cancel() | core | core.remote_pair_cancel());
command!(remote_pair_answer(id: String, allow: bool) |core| core.remote_pair_answer(&id, allow));
command!(remote_device_revoke(id: String) |core| core.remote_device_revoke(&id));
