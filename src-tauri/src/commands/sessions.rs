use crate::*;

// ---- セッション ----

command!(session_plan_launch(request: Value) |core| core.session_plan_launch(&request));
command!(session_launch(request_id: String, plan_id: String) |core| core.session_launch(&request_id, &plan_id));
command!(session_list(filter: Option<Value>) |core| core.session_list(&filter.unwrap_or(json!({}))));
// 新しいセッションで続ける（DEC-20261205-continue-in-new-session）：引き継ぎメモ（書き込まない）
command!(session_handoff_draft(run_id: String) |core| core.session_handoff_draft(&run_id));
command!(session_fork_draft(run_id: String, item_id: String) |core| core.session_fork_draft(&run_id, &item_id));
// 指示ファイルの診断と直し方（DEC-20261205-instruction-file-diagnosis）。直すファイルは yoke が診断から決める（画面からパスを受け取らない）
command!(context_check(request: Value) |core| core.context_check(&request));
command!(context_fix_plan(request: Value) |core| core.context_fix_plan(&request));
command!(context_fix_apply(plan_id: String) |core| core.context_fix_apply(&plan_id));
// 振り返り（DEC-20261205-context-review）
command!(run_context(run_id: String) |core| core.run_context(&run_id));
command!(context_analysis(run_id: String) |core| core.context_analysis(&run_id));
command!(run_guidance(run_id: String) |core| core.run_guidance(&run_id));
// 使っていないスキル（DEC-20261205-unused-skill-notice）
command!(agent_usage(id: String) |core| core.agent_usage(&id));
command!(context_recent(request: Option<Value>) |core| core.context_recent(&request.unwrap_or(json!({}))));
command!(session_rename(session_id: String, name: String) |core| core.session_rename(&session_id, &name));
// 途切れたセッションの一括再開（DEC-20261201-resume-interrupted-sessions）
command!(interrupted_list() | core | core.interrupted_list());
command!(interrupted_resume(run_ids: Vec<String>) |core| core.interrupted_resume(Some(&run_ids)));
command!(interrupted_dismiss() | core | core.interrupted_dismiss());
command!(session_input(run_id: String, data: Option<String>, binary: Option<Vec<u8>>) |core| {
    let bytes = match (data, binary) {
        (Some(d), _) => d.into_bytes(),
        (None, Some(b)) => b,
        _ => return Err(AppError::validation(tr!("入力がありません", "No input"))),
    };
    core.session_input(&run_id, &bytes).map(|_| json!({}))
});
command!(session_resize(run_id: String, rows: u16, cols: u16) |core| core.session_resize(&run_id, rows, cols).map(|_| json!({})));
command!(session_stop(run_id: String, mode: StopMode) |core| core.session_stop(&run_id, mode));
command!(session_ack(run_id: String, bytes: usize) |core| { core.supervisor.ack(&run_id, bytes); Ok(json!({})) });
command!(session_detach(run_id: String) |core| { core.supervisor.detach(&run_id); Ok(json!({})) });
command!(run_terminate_leftovers(run_id: String) |core| core.run_terminate_leftovers(&run_id));
command!(attention_list(include_closed: Option<bool>) |core| core.attention_list(include_closed.unwrap_or(false)));
command!(attention_dismiss(id: String) |core| core.attention_dismiss(&id).map(|_| json!({})));
command!(approval_pending(run_id: String) |core| Ok::<_, AppError>(core.approval_pending(&run_id)));
command!(approval_answer(run_id: String, id: String, answer: yoke_core::app::approvals::AnswerRequest) |core| core.approval_answer(&run_id, &id, answer));
command!(integration_diagnose(run_id: String) |core| core.integration_diagnose(&run_id));

/// 端末出力の購読。frameは [seq(8byte BE)][bytes]。購読解除してもCLIは終了しない。
#[tauri::command(async)]
pub(crate) fn session_attach(
    state: State<'_, AppState>,
    run_id: String,
    on_output: Channel<InvokeResponseBody>,
) -> Cmd {
    let core = state.core();
    let ch = on_output.clone();
    let info = core.supervisor.attach(
        &run_id,
        Box::new(move |seq, bytes| {
            let mut frame = Vec::with_capacity(bytes.len() + 8);
            frame.extend_from_slice(&seq.to_be_bytes());
            frame.extend_from_slice(bytes);
            ch.send(InvokeResponseBody::Raw(frame)).is_ok()
        }),
    );
    Ok(wrap(match info {
        Some(i) => Ok(serde_json::to_value(i).unwrap_or_default()),
        None => Err(AppError::not_found(tr!(
            "このセッションの端末はこのアプリの起動中には存在しません（終了済み・再起動前のセッション）",
            "This session's terminal doesn't exist in this app run (it ended or predates a restart)"
        ))),
    }))
}
