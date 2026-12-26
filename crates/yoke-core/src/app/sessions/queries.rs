use super::*;

impl Core {
    pub fn session_list(&self, filter: &Value) -> Result<Vec<Value>> {
        let task = filter.get("taskId").and_then(Value::as_str);
        let project = filter.get("projectId").and_then(Value::as_str);
        let live_only = filter
            .get("liveOnly")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let run = filter.get("runId").and_then(Value::as_str);
        // エージェント（プロファイル）で起動したセッションだけ（エージェントの経歴。DEC-20261127-agent-icon-and-bio）
        let agent = filter.get("profileId").and_then(Value::as_str);
        // アーカイブしたタスクのセッションを除く（サイドメニュー・作業一覧など。DEC-20261127-archive-instead-of-status）
        let hide_archived = filter
            .get("hideArchived")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // お気に入りのタスクのセッションだけ（サイドメニューの「お気に入り」。DEC-20261205-favorite-tasks）
        let favorite_only = filter
            .get("favoriteOnly")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // 表示中のペインなど、複数runをまとめて取得する（最大64件）
        let run_ids: Option<String> = filter.get("runIds").and_then(Value::as_array).map(|a| {
            let ids: Vec<&str> = a.iter().filter_map(Value::as_str).take(64).collect();
            serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into())
        });
        let limit = filter
            .get("limit")
            .and_then(Value::as_i64)
            .unwrap_or(300)
            .clamp(1, 300);
        // アシスタント（DEC-20261128-assistant-and-proposals）のセッションは、対象を指定したとき・includeAssistant のときだけ含める
        let include_assistant = filter
            .get("includeAssistant")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || task.is_some()
            || project.is_some()
            || run.is_some()
            || run_ids.is_some();
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                "SELECT r.id AS run_id, r.session_id, r.worktree_id, r.unit_id, r.adapter, r.executable_path, r.argv_public_json, r.pid, r.cwd, r.base_ref, r.base_commit,
                        r.process_state, r.activity_state, r.activity_reason, r.activity_source, r.activity_updated_at, r.stop_requested,
                        r.started_at, r.ended_at, r.exit_code, r.exit_signal, r.failure_message, r.model_label, r.integration_json,
                        r.ctx_first_tokens, r.ctx_peak_tokens, r.ctx_compactions, r.ctx_estimate_json,
                        r.parent_run_id, EXISTS(SELECT 1 FROM step_attempts a WHERE a.run_id=r.id) AS managed_worker,
                        (SELECT COALESCE(ps.title, pt.title) FROM runs pr JOIN sessions ps ON ps.id=pr.session_id JOIN tasks pt ON pt.id=ps.task_id WHERE pr.id=r.parent_run_id) AS parent_label,
                        s.native_session_id, s.task_id, s.account_id, s.title AS session_title, t.title AS task_title, t.objective AS task_objective, t.archived_at AS task_archived_at, t.favorite_at AS task_favorite_at,
                        sf.source_run_id AS forked_from_run_id, sf.source_item_id AS forked_from_item_id,
                        p.id AS project_id, p.display_name AS project_name, p.kind AS project_kind, w.branch AS worktree_branch,
                        json_extract(s.profile_snapshot_json,'$.profileId') AS agent_id, ag.name AS agent_name,
                        json_extract(ag.config_json,'$.icon') AS agent_icon,
                        (SELECT count(*) FROM attention_requests a WHERE a.run_id=r.id AND a.state='open' AND a.kind='approval') AS open_approvals,
                        (SELECT count(*) FROM attention_requests a WHERE a.run_id=r.id AND a.state='open') AS open_attention,
                        (SELECT value_json FROM run_gauges g WHERE g.run_id=r.id AND g.kind='context') AS context_json,
                        (SELECT observed_at FROM run_gauges g WHERE g.run_id=r.id AND g.kind='context') AS context_observed_at,
                        (SELECT value_json FROM run_gauges g WHERE g.run_id=r.id AND g.kind='cli_cost') AS cli_cost_json,
                        (SELECT value_json FROM run_gauges g WHERE g.run_id=r.id AND g.kind IN ('leftover','orphan') LIMIT 1) AS leftover_json,
                        r.capability_snapshot_json AS run_caps_json
                 FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 LEFT JOIN worktrees w ON w.id=r.worktree_id
                 LEFT JOIN profiles ag ON ag.id=json_extract(s.profile_snapshot_json,'$.profileId')
                 LEFT JOIN session_forks sf ON sf.session_id=s.id
                 WHERE (?1 IS NULL OR s.task_id=?1) AND (?2 IS NULL OR p.id=?2) AND (NOT ?3 OR r.process_state IN ('starting','running','stopping')) AND (?4 IS NULL OR r.id=?4)
                   AND (?5 IS NULL OR r.id IN (SELECT value FROM json_each(?5)))
                   AND (NOT ?7 OR t.archived_at IS NULL)
                   AND (?8 IS NULL OR json_extract(s.profile_snapshot_json,'$.profileId')=?8)
                   AND (?9 OR p.kind='normal')
                   AND (NOT ?10 OR t.favorite_at IS NOT NULL)
                 ORDER BY r.process_state IN ('starting','running','stopping') DESC, open_approvals DESC, r.started_at DESC LIMIT ?6",
                params![task, project, live_only, run, run_ids, limit, hide_archived, agent, include_assistant, favorite_only],
            )
        })?;
        let mut unit_cache: std::collections::HashMap<String, (String, Option<String>)> =
            Default::default();
        let mut unit_now: std::collections::HashMap<String, Option<String>> = Default::default();
        // runを指定した少数の取得（ワークスペースのペイン）
        let few = run.is_some() || run_ids.is_some();
        for r in rows.iter_mut() {
            let rid = r["runId"].as_str().unwrap_or("").to_string();
            r["usage"] = self.run_usage(&rid).unwrap_or(Value::Null);
            r["attached"] = json!(self.supervisor.is_live(&rid));
            // 画面が使える機能。CLI の名前ではなく、起動時に記録した能力で決める（DEC-20261212-feature-based-ui）
            let caps = r
                .as_object_mut()
                .and_then(|m| m.remove("runCaps"))
                .unwrap_or(Value::Null);
            let adapter = r["adapter"]
                .as_str()
                .and_then(Adapter::parse)
                .unwrap_or(Adapter::ClaudeCode);
            r["features"] = json!(crate::domain::run_features::run_features(
                adapter,
                &caps,
                r["nativeSessionId"].as_str().is_some_and(|s| !s.is_empty()),
            ));
            // ブランチは起動後に変わりうる（エージェントや人が git switch する）。稼働中か、表示中のペインに限って
            // 今のブランチを読む（DEC-20261205-show-branch-and-folder）。記録と違えば記録を branchRecorded に入れる。
            // 既存フォルダで起動したrunは記録がないため、今のブランチだけを出す
            let live = matches!(
                r["processState"].as_str(),
                Some("starting" | "running" | "stopping")
            );
            let read_now = live || few;
            let cwd = PathBuf::from(r["cwd"].as_str().unwrap_or(""));
            let (shown, recorded) = if let Some(uid) = r["unitId"].as_str().map(str::to_string) {
                // テーマ：テーマ名と各リポジトリのブランチの要約
                let (slug, summary) = unit_cache
                    .entry(uid.clone())
                    .or_insert_with(|| self.unit_summary(&uid).unwrap_or_default())
                    .clone();
                r["unitSlug"] = json!(slug);
                let now = if read_now {
                    unit_now
                        .entry(uid.clone())
                        .or_insert_with(|| self.unit_branch_now(&uid))
                        .clone()
                } else {
                    None
                };
                crate::domain::workspace_unit::branch_shown(summary.as_deref(), now.as_deref())
            } else {
                let recorded = r["worktreeBranch"].as_str().map(str::to_string);
                let now = match &self.git {
                    Some(g) if read_now => g.branch(&cwd),
                    _ => None,
                };
                crate::domain::workspace_unit::branch_shown(recorded.as_deref(), now.as_deref())
            };
            r["branch"] = json!(shown);
            if let Some(rec) = recorded {
                r["branchRecorded"] = json!(rec);
            }
        }
        Ok(rows)
    }

    /// 1つの run が使える機能（DEC-20261212-feature-based-ui）。起動時に記録した能力と会話の ID から決める
    pub(crate) fn run_features_of(
        &self,
        run_id: &str,
    ) -> Result<crate::domain::run_features::RunFeatures> {
        let (adapter, caps, native): (String, Option<String>, Option<String>) =
            self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT r.adapter, r.capability_snapshot_json, s.native_session_id FROM runs r JOIN sessions s ON s.id=r.session_id WHERE r.id=?1",
                    [run_id],
                    |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?)),
                )?)
            })?;
        let caps: Value = caps
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        Ok(crate::domain::run_features::run_features(
            Adapter::parse(&adapter).unwrap_or(Adapter::ClaudeCode),
            &caps,
            native.is_some_and(|s| !s.is_empty()),
        ))
    }

    /// エージェント（セッション）に名前を付ける。空なら名前を外す（表示はタスク名に戻る）。
    /// 起動中のCLIには何も送らない（yoke内の表示名）。
    pub fn session_rename(&self, session_id: &str, name: &str) -> Result<Value> {
        let name = normalize_session_name(name)?;
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE sessions SET title=?2 WHERE id=?1",
                params![session_id, name],
            )?)
        })?;
        if n == 0 {
            return Err(AppError::not_found(tr!(
                "セッションが見つかりません",
                "Session not found"
            )));
        }
        self.emit("sessions", Some(session_id));
        Ok(json!({ "sessionId": session_id, "title": name }))
    }

    pub fn session_get(&self, session_id: &str) -> Result<Value> {
        let mut s = self
            .db
            .with(|c| {
                query_one_json(
                    c,
                    "SELECT s.id, s.task_id, s.adapter, s.account_id, s.native_session_id, s.profile_snapshot_json, s.title, s.created_at, t.title AS task_title
                     FROM sessions s JOIN tasks t ON t.id=s.task_id WHERE s.id=?1",
                    [session_id],
                )
            })?
            .ok_or_else(|| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))?;
        s["runs"] = json!(
            self.session_list(&json!({ "taskId": s["taskId"] }))?
                .into_iter()
                .filter(|r| r["sessionId"] == session_id)
                .collect::<Vec<_>>()
        );
        s["canResume"] = json!(s["adapter"] == "claude_code" && s["nativeSessionId"].is_string());
        s["activity"] = json!(self.db.with(|c| query_json(
            c,
            "SELECT o.event_type, o.observed_at, o.normalized_json FROM observations o JOIN runs r ON r.id=o.run_id
             WHERE r.session_id=?1 AND o.event_type IN ('activity.changed','process.started','process.exited','skill.invoked') ORDER BY o.observed_at DESC LIMIT 100",
            [session_id]
        ))?);
        Ok(s)
    }
}
