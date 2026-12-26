use super::*;

impl Core {
    pub(super) fn record_process_event(&self, run_id: &str, et: EventType, payload: Value) {
        let Ok(ctx) = self.run_ctx(run_id) else {
            return;
        };
        let t = now();
        let ev = EventBuilder {
            source: EventSource {
                adapter: SourceAdapter::System,
                channel: Channel::Host,
                stream_id: run_id.into(),
                epoch: run_id.into(),
                sequence: None,
            },
            scope: EventScope {
                kind: ScopeKind::Run,
                id: run_id.into(),
                project_id: Some(ctx.project_id),
                task_id: Some(ctx.task_id),
                run_id: Some(run_id.into()),
            },
        }
        .build(
            &new_id("evt"),
            &format!("host:{run_id}:{}", et.as_str()),
            et,
            &t,
            &t,
            Quality::Reported,
            payload,
        );
        let _ = self.ingest_value(&ev, None);
    }

    /// supervisorからの終了通知。
    pub(crate) fn handle_run_exit(&self, run_id: &str, info: ExitInfo) {
        let expected = info.stop_requested || info.exit_code == Some(0);
        let fx = {
            let mut map = self.activity.lock();
            let st = map
                .entry(run_id.to_string())
                .or_insert_with(|| RunActivity {
                    process: ProcessState::Running,
                    ..Default::default()
                });
            let fx = activity::reduce(
                st,
                Signal::ProcessExited {
                    expected,
                    exit_code: info.exit_code,
                },
            );
            (fx, serde_json::to_string(&*st).unwrap_or_default())
        };
        let now_s = now_str();
        let _ = self.db.tx(|tx| {
            tx.execute(
                "UPDATE runs SET process_state='exited', ended_at=?2, exit_code=?3, exit_signal=?4, activity_state='unknown', activity_reason=?5, activity_updated_at=?2, activity_json=?6 WHERE id=?1",
                params![run_id, now_s, info.exit_code, info.signal, tr!("プロセス終了", "Process exited"), fx.1],
            )?;
            for (rid, state) in &fx.0.closed {
                tx.execute(
                    "UPDATE attention_requests SET state=?3, resolved_at=?4 WHERE run_id=?1 AND native_request_id=?2 AND state='open'",
                    params![run_id, rid, state.as_str(), now_s],
                )?;
            }
            for a in &fx.0.opened {
                tx.execute(
                    "INSERT INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,?3,?4,'open',?5,?6)
                     ON CONFLICT(run_id, native_request_id) DO UPDATE SET state='open', summary=excluded.summary",
                    params![new_id("att"), run_id, a.request_id, a.kind.as_str(), a.summary, now_s],
                )?;
            }
            // 終了を見届けたので、「前回起動したプロセスが動いています」は当てはまらない
            tx.execute("DELETE FROM run_gauges WHERE run_id=?1 AND kind='orphan'", [run_id])?;
            tx.execute(
                "UPDATE attention_requests SET state='resolved', resolved_at=?2 WHERE run_id=?1 AND native_request_id='process:orphan' AND state='open'",
                params![run_id, now_s],
            )?;
            if !info.leftover.is_empty() {
                tx.execute(
                    "INSERT INTO run_gauges(run_id, kind, value_json, source, observed_at) VALUES(?1,'leftover',?2,'host',?3)
                     ON CONFLICT(run_id, kind) DO UPDATE SET value_json=excluded.value_json, observed_at=excluded.observed_at",
                    params![run_id, serde_json::to_string(&info.leftover)?, now_s],
                )?;
                tx.execute(
                    "INSERT OR IGNORE INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,'process:leftover','error','open',?3,?4)",
                    params![new_id("att"), run_id, trf!("終了後も子プロセスが{}件残っています（自動では停止しません）", "Child processes remaining after exit: {} (not stopped automatically)", info.leftover.len()), now_s],
                )?;
            }
            Ok(())
        });
        self.record_process_event(
            run_id,
            EventType::ProcessExited,
            json!({ "exitCode": info.exit_code, "signal": info.signal, "expected": expected }),
        );
        self.control_revoke_tokens(run_id);
        // 管理実行の担当・親なら、未提出・未完了のまま止まったことを記録する
        if let Err(e) = self.execution_run_ended(run_id) {
            log::warn!("managed run exit not recorded: {e:?}");
        }
        self.permission_release_run(run_id);
        // 遅れて届くOTelのflushを受けるため、トークンは少し後に失効
        for e in self.tokens.lock().values_mut() {
            if e.run_id == run_id {
                e.expires = Some(Instant::now() + Duration::from_secs(60));
            }
        }
        if !expected && let Ok(ctx) = self.run_ctx(run_id) {
            self.os_notify_if(
                "notifyError",
                &trf!("異常終了: {}", "Crashed: {}", ctx.task_title),
                &trf!("終了コード {:?}", "Exit code {:?}", info.exit_code),
                Some(run_id),
            );
        }
        self.emit("runs", Some(run_id));
        self.emit("attention", Some(run_id));
        self.automation_notify(crate::app::automations::AutoEvent::ProcessExited {
            run_id: run_id.to_string(),
            success: expected,
        });
    }
}
