use super::*;

impl Core {
    pub fn diagnostics(&self) -> Result<Value> {
        let layers = claude::settings_layers(None);
        let quarantine = self.db.with(|c| query_json(c, "SELECT id, reason, channel, run_id, received_at FROM quarantined_events ORDER BY received_at DESC LIMIT 50", []))?;
        let stats = self.ingest_stats.lock().clone();
        Ok(json!({
            "mode": self.mode,
            "appVersion": self.app_version,
            "dataDir": display_path(&self.paths.root),
            "db": { "path": display_path(self.db.path()), "schemaVersion": self.db.schema_version()?, "fts5": self.db.fts5, "encrypted": false,
                    "note": tr!("DBと管理本文はローカルの平文ファイルです（暗号化していません）。秘密値は保存しません", "The database and managed content are local plain-text files (not encrypted). Secrets aren't saved") },
            "ingest": { "baseUrl": self.ingest_base(), "loopbackOnly": true, "running": self.ingest_base().is_some() },
            "bridge": { "path": self.bridge_path.as_deref().map(display_path), "exists": self.bridge_path.as_ref().is_some_and(|p| p.exists()) },
            "git": self.git.as_ref().map(|g| display_path(&g.exe)),
            "executables": self.agent_list()?,
            "claudeSettingsLayers": layers,
            "codexAccount": self.setting("_codexAccountStatus"),
            "quarantine": quarantine,
            "ingestStats": stats,
            "liveRuns": self.live_run_summaries().len(),
        }))
    }

    pub fn integration_diagnose(&self, run_id: &str) -> Result<Value> {
        let row = self.db.with(|c| {
            crate::app::query_one_json(
                c,
                "SELECT r.id, r.adapter, r.process_state, r.integration_json, r.capability_snapshot_json, r.started_at,
                    (SELECT count(*) FROM observations o WHERE o.run_id=r.id AND o.source_key LIKE '%:hook:%') AS hook_events,
                    (SELECT count(*) FROM observations o WHERE o.run_id=r.id AND o.source_key LIKE '%:statusline:%') AS statusline_events,
                    (SELECT count(*) FROM usage_series s WHERE s.scope_kind='run' AND s.scope_id=r.id) AS usage_series
                 FROM runs r WHERE r.id=?1",
                [run_id],
            )
        })?;
        let mut row = row.ok_or_else(|| {
            AppError::not_found(tr!("セッションが見つかりません", "Session not found"))
        })?;
        let stats = self
            .ingest_stats
            .lock()
            .get(run_id)
            .cloned()
            .unwrap_or(json!({}));
        let mut hints = vec![];
        let integ = row["integration"].clone();
        if row["adapter"] == "claude_code" {
            if integ["hooksRegistered"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
                && stats.get("hook").is_none()
            {
                hints.push(tr!("hooksを1件も受信していません。プロンプトを送信すると届きます。届かない場合はworkspace trustの承認やmanaged設定（disableAllHooks）を確認してください", "No hooks received yet. They arrive after you send a prompt. If not, check workspace trust and managed settings (disableAllHooks)"));
            }
            if integ["telemetry"] == "on" && stats.get("otel").is_none() {
                hints.push(
                    tr!("OpenTelemetryを未受信です。送信間隔は約10秒です。最初の応答後に届きます", "No OpenTelemetry received yet. It is sent about every 10 seconds, after the first response"),
                );
            }
            if integ["statuslineMode"] != "off"
                && integ["statuslineMode"] != "skip"
                && stats.get("statusline").is_none()
            {
                hints.push(tr!(
                    "status lineを未受信です。workspace trustを承認するとstatus lineが動作します",
                    "No status line received yet. It works after workspace trust is accepted"
                ));
            }
        }
        row["ingest"] = stats;
        row["hints"] = json!(hints);
        Ok(row)
    }
}
