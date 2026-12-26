use super::*;

impl Core {
    pub fn session_input(&self, run_id: &str, data: &[u8]) -> Result<()> {
        if !self.supervisor.is_live(run_id) {
            return Err(AppError::conflict(tr!(
                "このセッションは稼働していません",
                "This session isn't running"
            )));
        }
        self.supervisor.write(run_id, data).map_err(|e| {
            AppError::process(trf!(
                "入力を送れませんでした: {e}",
                "Couldn't send the input: {e}"
            ))
        })
    }

    pub fn session_resize(&self, run_id: &str, rows: u16, cols: u16) -> Result<()> {
        if !self.supervisor.is_live(run_id) {
            return Ok(());
        }
        self.supervisor
            .resize(run_id, rows, cols)
            .map_err(|e| AppError::validation(e.to_string()))
    }

    pub fn session_stop(&self, run_id: &str, mode: StopMode) -> Result<Value> {
        if !self.supervisor.is_live(run_id) {
            return Err(AppError::conflict(tr!(
                "このセッションは稼働していません",
                "This session isn't running"
            )));
        }
        if mode != StopMode::Interrupt {
            self.db.with(|c| {
                c.execute("UPDATE runs SET stop_requested=1, process_state='stopping' WHERE id=?1 AND process_state IN ('starting','running')", [run_id])?;
                Ok(())
            })?;
            if let Some(st) = self.activity.lock().get_mut(run_id) {
                st.process = ProcessState::Stopping;
            }
        }
        self.supervisor.stop(run_id, mode).map_err(|e| {
            AppError::process(trf!("停止できませんでした: {e}", "Couldn't stop: {e}"))
        })?;
        self.emit("runs", Some(run_id));
        Ok(json!({ "runId": run_id, "mode": mode }))
    }

    /// 終了後に残ったプロセス・前回起動の残存プロセスを、識別情報が一致する場合だけ停止する（明示操作）。
    pub fn run_terminate_leftovers(&self, run_id: &str) -> Result<Value> {
        let ids: Vec<procinfo::ProcessIdentity> = self.db.with(|c| {
            let mut out = vec![];
            for kind in ["leftover", "orphan"] {
                if let Some(s) = c
                    .query_row(
                        "SELECT value_json FROM run_gauges WHERE run_id=?1 AND kind=?2",
                        params![run_id, kind],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?
                {
                    let v: Vec<procinfo::ProcessIdentity> =
                        serde_json::from_str(&s).unwrap_or_default();
                    out.extend(v);
                }
            }
            Ok(out)
        })?;
        let n = Supervisor::terminate_identities(&ids);
        self.db.with(|c| {
            c.execute("DELETE FROM run_gauges WHERE run_id=?1 AND kind IN ('leftover','orphan')", [run_id])?;
            c.execute("UPDATE attention_requests SET state='resolved', resolved_at=?2 WHERE run_id=?1 AND native_request_id IN ('process:leftover','process:orphan') AND state='open'", params![run_id, now_str()])?;
            Ok(())
        })?;
        self.emit("attention", Some(run_id));
        Ok(json!({ "terminated": n, "skipped": ids.len() - n }))
    }

    /// コンテキストパックを、明示的に選んだ稼働中のrunへbracketed pasteで送る（自動送信しない）。
    /// タスクの目的（依頼文）を端末へ貼り付ける。bracketed pasteで送り、Enterは送らない（送信はユーザーの操作）。
    /// 本文はrendererから受け取らず、DBのタスクから読む。
    pub fn session_paste_objective(&self, run_id: &str) -> Result<Value> {
        let objective: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT t.objective FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=?1",
                [run_id],
                |r| r.get::<_, String>(0),
            )
            .ok())
        })?;
        let objective = objective.ok_or_else(|| {
            AppError::not_found(tr!("セッションが見つかりません", "Session not found"))
        })?;
        let text = paste_safe_text(&objective);
        if text.is_empty() {
            return Err(AppError::validation(tr!(
                "タスクの目的が空です。タスク詳細で入力してください",
                "The task's request is empty. Enter it in the task details"
            )));
        }
        self.send_text_to_run(run_id, &text)?;
        Ok(json!({ "sent": true, "chars": text.chars().count() }))
    }

    pub fn send_text_to_run(&self, run_id: &str, text: &str) -> Result<()> {
        if text.is_empty() {
            return Err(AppError::validation(tr!(
                "送信する内容がありません",
                "Nothing to send"
            )));
        }
        let bytes = text.replace("\x1b[201~", "").into_bytes();
        let mut framed = b"\x1b[200~".to_vec();
        framed.extend_from_slice(&bytes);
        framed.extend_from_slice(b"\x1b[201~");
        for chunk in framed.chunks(crate::adapters::pty::MAX_INPUT_CHUNK) {
            self.session_input(run_id, chunk)?;
        }
        Ok(())
    }
}
