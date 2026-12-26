use super::*;

impl Core {
    /// アプリ再起動後：所有権を証明できないrunはlostにする。PIDが存在するだけで再接続したと見なさない。他PIDをkillしない。
    pub(crate) fn recover_after_restart(&self) -> Result<()> {
        let rows: Vec<(String, Option<String>)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id, process_identity_json FROM runs WHERE process_state IN ('starting','running','stopping')")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let now_s = now_str();
        for (id, ident) in rows {
            let ident: Option<procinfo::ProcessIdentity> =
                ident.and_then(|s| serde_json::from_str(&s).ok());
            let alive = ident.as_ref().is_some_and(procinfo::same_process_alive);
            self.db.tx(|tx| {
                tx.execute(
                    &format!(
"UPDATE runs SET process_state='lost', activity_state='unknown', activity_reason='{}', activity_updated_at=?2, ended_at=COALESCE(ended_at, ?2) WHERE id=?1",
 tr!("アプリ再起動により管理が途切れました", "Lost track because the app restarted")
),
                    params![id, now_s],
                )?;
                tx.execute("UPDATE attention_requests SET state='stale', resolved_at=?2 WHERE run_id=?1 AND state='open'", params![id, now_s])?;
                crate::app::interrupted::mark_interrupted(tx, &id, crate::app::interrupted::InterruptedBy::Lost)?;
                if alive {
                    tx.execute(
                        "INSERT INTO run_gauges(run_id, kind, value_json, source, observed_at) VALUES(?1,'orphan',?2,'host',?3)
                         ON CONFLICT(run_id, kind) DO UPDATE SET value_json=excluded.value_json",
                        params![id, serde_json::to_string(&vec![ident.clone().unwrap()])?, now_s],
                    )?;
                    tx.execute(
                        "INSERT OR IGNORE INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,'process:orphan','error','open',?3,?4)",
                        params![new_id("att"), id, trf!("前回起動したプロセス（PID {}）がまだ動いています。yokeからは操作できません", "A process started earlier (PID {}) is still running. It can't be controlled from yoke", ident.as_ref().map(|i| i.pid).unwrap_or(0)), now_s],
                    )?;
                }
                Ok(())
            })?;
        }
        // 管理実行の予約・担当・親・検査の途中を突き合わせる（DEC-20261226-task-orchestration）
        self.recover_executions()
    }

    /// 残ったプロセスがすべて消えていたら、その警告を解決済みにする。1つでも残る・確かめられないなら何もしない。
    pub(crate) fn sweep_gone_leftovers(&self) -> Result<()> {
        let rows: Vec<(String, String, String)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT run_id, kind, value_json FROM run_gauges WHERE kind IN ('leftover','orphan')")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        for (run_id, kind, value) in rows {
            let Ok(ids) = serde_json::from_str::<Vec<procinfo::ProcessIdentity>>(&value) else {
                continue;
            };
            if !ids.iter().all(procinfo::confirmed_gone) {
                continue;
            }
            self.db.tx(|tx| {
                tx.execute(
                    "DELETE FROM run_gauges WHERE run_id=?1 AND kind=?2 AND value_json=?3",
                    params![run_id, kind, value],
                )?;
                tx.execute(
                    "UPDATE attention_requests SET state='resolved', resolved_at=?3 WHERE run_id=?1 AND native_request_id=?2 AND state='open'",
                    params![run_id, format!("process:{kind}"), now_str()],
                )?;
                Ok(())
            })?;
            self.emit("attention", Some(&run_id));
        }
        Ok(())
    }

    /// アプリ終了時：稼働中runを停止操作として記録してから、中断→猶予→終了で止める。
    pub fn stop_all_for_quit(&self, timeout: Duration) {
        for id in self.supervisor.live_runs() {
            // シェルは端末を閉じる操作で止める（対話シェルはSIGINT/SIGTERMを無視する）
            if self.is_shell(&id) {
                if let Some(s) = self.shells.lock().get_mut(&id) {
                    s.close_requested = true;
                }
                let _ = self
                    .supervisor
                    .stop(&id, crate::adapters::pty::StopMode::Hangup);
                continue;
            }
            let _ = self.db.with(|c| {
                let n = c.execute("UPDATE runs SET stop_requested=1, process_state='stopping' WHERE id=?1 AND process_state IN ('starting','running')", [&id])?;
                // ユーザーが先に停止していたもの（stopping）には付けない（DEC-20261201-resume-interrupted-sessions）
                if n > 0 {
                    crate::app::interrupted::mark_interrupted(c, &id, crate::app::interrupted::InterruptedBy::Quit)?;
                }
                Ok(())
            });
        }
        self.supervisor.stop_all(timeout);
    }

    /// 稼働中のAIのセッション（シェル・エディタは含めない）。詳細を読めないものも省かない。
    pub fn live_run_summaries(&self) -> Vec<Value> {
        self.supervisor
            .live_runs()
            .into_iter()
            .filter(|id| !self.is_shell(id))
            .map(|id| {
                let ctx = self.run_ctx(&id).ok();
                json!({
                    "runId": id,
                    "label": ctx.as_ref().map(|c| c.task_title.clone()),
                    "adapter": ctx.as_ref().map(|c| c.adapter.as_str()),
                })
            })
            .collect()
    }

    /// 終了すると失われるもの（DEC-20261129-quit-confirmation）：稼働中のAIのセッション、未保存のあるエディタ、コマンド実行中のシェル。
    /// 状態を確かめられないものは含める。待機中のシェル・未保存のないエディタは含めない。
    /// nvimへ問い合わせるため、応答がないと時間がかかる（メインスレッドから呼ばない）。
    pub fn quit_blockers(&self) -> Vec<Value> {
        let mut out: Vec<Value> = self
            .live_run_summaries()
            .into_iter()
            .map(|mut r| {
                r["kind"] = json!("session");
                r["id"] = r["runId"].take();
                r
            })
            .collect();
        out.extend(self.busy_shell_summaries());
        out
    }
}
