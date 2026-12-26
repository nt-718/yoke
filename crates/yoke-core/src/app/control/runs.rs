use super::*;

impl Core {
    /// runの表示名（セッションの名前、なければタスク名）。
    pub(crate) fn run_label(&self, run_id: &str) -> String {
        self.db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT COALESCE(s.title, t.title) FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=?1",
                    [run_id],
                    |r| r.get::<_, String>(0),
                )
                .ok())
            })
            .ok()
            .flatten()
            .unwrap_or_else(|| run_id.to_string())
    }

    /// runを起動したエージェント（起動時snapshotのプロファイルIDと、現在の名前）。
    pub(crate) fn run_agent(&self, run_id: &str) -> Result<(Option<String>, Option<String>)> {
        self.db.with(|c| {
            c.query_row(
                "SELECT json_extract(s.profile_snapshot_json,'$.profileId'), p.name FROM runs r JOIN sessions s ON s.id=r.session_id
                 LEFT JOIN profiles p ON p.id=json_extract(s.profile_snapshot_json,'$.profileId') WHERE r.id=?1",
                [run_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))
        })
    }

    /// 稼働中のCLIのrun（シェル・エディタのペインを除く）。
    pub(super) fn live_cli_runs(&self) -> usize {
        self.supervisor
            .live_runs()
            .iter()
            .filter(|id| !self.is_shell(id))
            .count()
    }

    /// 同時に動かせる上限に達しているときだけ、その数
    pub(crate) fn live_run_limit(&self) -> Option<u64> {
        (self.live_cli_runs() >= MAX_LIVE_RUNS).then_some(MAX_LIVE_RUNS as u64)
    }

    /// runの起動の段数（人が起動したrunが0）。
    pub(super) fn launch_depth(&self, run_id: &str) -> Result<i64> {
        self.db.with(|c| {
            Ok(c.query_row(
                "WITH RECURSIVE chain(id, parent, depth) AS (
                    SELECT id, parent_run_id, 0 FROM runs WHERE id=?1
                    UNION ALL SELECT r.id, r.parent_run_id, chain.depth+1 FROM runs r JOIN chain ON r.id=chain.parent WHERE chain.depth < 16
                 ) SELECT COALESCE(max(depth), 0) FROM chain",
                [run_id],
                |r| r.get(0),
            )?)
        })
    }

    /// run から起動するときの上限（同時稼働数と段数）。管理実行の委任でも同じものを使う
    pub(crate) fn check_run_limits(&self, parent: &str) -> Result<()> {
        if self.live_cli_runs() >= MAX_LIVE_RUNS {
            return Err(AppError::denied(trf!(
                "同時に稼働できるセッションの上限（{MAX_LIVE_RUNS}）に達しています",
                "Reached the limit of simultaneously running sessions ({MAX_LIVE_RUNS})"
            )));
        }
        let depth = self.launch_depth(parent)? + 1;
        if depth > MAX_LAUNCH_DEPTH {
            return Err(AppError::denied(trf!(
                "セッションから起動できるのは{MAX_LAUNCH_DEPTH}段までです",
                "Sessions can launch up to {MAX_LAUNCH_DEPTH} levels deep"
            )));
        }
        Ok(())
    }

    /// 起動（runからは同時稼働数と段数の上限を確かめ、親のrunを記録する）。
    pub(crate) fn control_launch(
        &self,
        caller: &Caller,
        request_id: &str,
        plan_id: &str,
    ) -> Result<Value> {
        if let Caller::Run(parent) = caller {
            self.check_run_limits(parent)?;
        }
        let r = self.session_launch(request_id, plan_id)?;
        if let (Caller::Run(parent), Some(run_id)) = (caller, r["runId"].as_str()) {
            self.db.with(|c| {
                c.execute(
                    "UPDATE runs SET parent_run_id=?2 WHERE id=?1",
                    params![run_id, parent],
                )?;
                Ok(())
            })?;
            self.emit("runs", Some(run_id));
        }
        Ok(with_quota_note(r))
    }

    pub(super) fn hook_seq(&self, run_id: &str) -> Option<i64> {
        self.activity
            .lock()
            .get(run_id)
            .and_then(|a| a.last_hook_seq)
    }

    /// runが状態になるまで待つ。baseline（送信前のhookの連番）があれば、それより後の応答終了だけを数える。
    pub(super) fn wait_run(
        &self,
        run_id: &str,
        until: &str,
        timeout_sec: u64,
        baseline: Option<Option<i64>>,
    ) -> Result<Value> {
        if !matches!(until, "response_finished" | "exited") {
            return Err(AppError::validation(tr!(
                "until は response_finished か exited です",
                "until must be response_finished or exited"
            )));
        }
        let ctx = self.run_ctx(run_id)?;
        if until == "response_finished" && ctx.adapter != Adapter::ClaudeCode {
            return Err(AppError::unsupported(trf!(
                "{}は応答終了を観測できません（--until exited を使ってください）",
                "Finished responses can't be observed with {} (use --until exited)",
                ctx.adapter.label()
            )));
        }
        let started = Instant::now();
        let deadline = started + Duration::from_secs(timeout_sec);
        loop {
            let ctx = self.run_ctx(run_id)?;
            let live = ctx.process_state.is_live();
            let (state, seq) = self
                .activity
                .lock()
                .get(run_id)
                .map(|a| (activity::effective_activity(a), a.last_hook_seq))
                .unwrap_or((ActivityState::Unknown, None));
            let waited = started.elapsed().as_secs_f64();
            if until == "exited" && !live {
                return Ok(
                    json!({ "runId": run_id, "reached": "exited", "processState": ctx.process_state, "waitedSec": waited }),
                );
            }
            if until == "response_finished" {
                if !live {
                    return Err(AppError::conflict(trf!(
                        "応答終了の前にセッションが終了しました（{}）",
                        "The session ended before the response finished ({})",
                        ctx.process_state.as_str()
                    )));
                }
                if state == ActivityState::ResponseFinished && baseline.is_none_or(|b| b != seq) {
                    return Ok(
                        json!({ "runId": run_id, "reached": "response_finished", "waitedSec": waited }),
                    );
                }
            }
            if Instant::now() >= deadline {
                return Err(AppError::conflict(trf!(
                    "{timeout_sec}秒以内に{}になりませんでした（今の状態：{}）",
                    "Not {} within {timeout_sec} seconds (current state: {})",
                    if until == "exited" {
                        tr!("終了", "exited")
                    } else {
                        tr!("応答終了", "response finished")
                    },
                    if live {
                        state.as_str()
                    } else {
                        ctx.process_state.as_str()
                    }
                ))
                .retryable());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    // ---- エージェントのファイル形式 ----
}
