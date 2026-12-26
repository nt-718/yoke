//! バックアップ/復元、保持期間、診断。
//! backupはDB（online backup API）と管理本文（knowledge・skills）を同じ世代に揃える。外部原本は含めず、復元で上書きしない。

use super::{Core, query_json};
use crate::adapters::{claude, fsx};
use crate::error::{AppError, Result};
use crate::util::{display_path, now, now_str, sha256_hex, ts};
use rusqlite::params;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use yoke_i18n::tr;

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<u64> {
    let mut n = 0;
    if !src.exists() {
        return Ok(0);
    }
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let meta = std::fs::symlink_metadata(e.path())?;
        let to = dst.join(e.file_name());
        if meta.is_dir() {
            n += copy_tree(&e.path(), &to)?;
        } else if meta.is_file() {
            std::fs::copy(e.path(), &to)?;
            n += 1;
        }
    }
    Ok(n)
}

impl Core {
    pub fn backup_create(&self, label: &str) -> Result<Value> {
        let id = format!("backup-{}", now().format("%Y%m%dT%H%M%S%.3fZ"));
        let dir = self.paths.backups.join(&id);
        std::fs::create_dir_all(&dir)?;
        // 本文→DBの順で取ると、DBが参照する本文は必ず含まれる（新しい本文の方が多い場合は外部変更検知で再取り込み）
        let kn = copy_tree(&self.paths.knowledge, &dir.join("knowledge"))?;
        let sk = copy_tree(&self.paths.skills, &dir.join("skills"))?;
        self.db.backup_to(&dir.join("yoke.sqlite"))?;
        let db_hash = sha256_hex(&std::fs::read(dir.join("yoke.sqlite"))?);
        let manifest = json!({ "id": id, "label": label, "createdAt": now_str(), "schemaVersion": self.db.schema_version()?, "appVersion": self.app_version,
            "dbSha256": db_hash, "knowledgeFiles": kn, "skillFiles": sk, "includesExternalOriginals": false });
        fsx::write_private(
            &dir.join("manifest.json"),
            serde_json::to_string_pretty(&manifest)?.as_bytes(),
        )?;
        self.prune_backups()?;
        self.emit("backups", None);
        Ok(manifest)
    }

    fn prune_backups(&self) -> Result<()> {
        let keep = self
            .setting("backupGenerations")
            .and_then(|v| v.as_u64())
            .unwrap_or(5) as usize;
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&self.paths.backups)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("backup-"))
            })
            .collect();
        dirs.sort();
        while dirs.len() > keep {
            let d = dirs.remove(0);
            if d.starts_with(&self.paths.backups) {
                let _ = std::fs::remove_dir_all(d);
            }
        }
        Ok(())
    }

    pub fn backup_list(&self) -> Result<Vec<Value>> {
        let mut out = vec![];
        if let Ok(rd) = std::fs::read_dir(&self.paths.backups) {
            for e in rd.filter_map(|e| e.ok()) {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if p.is_dir() {
                    let m: Value = std::fs::read(p.join("manifest.json"))
                        .ok()
                        .and_then(|b| serde_json::from_slice(&b).ok())
                        .unwrap_or(json!({ "id": name, "label": tr!("（manifestなし）", "(no manifest)") }));
                    out.push(json!({ "id": name, "kind": if name.starts_with("backup-") { "manual" } else { "safety" }, "manifest": m }));
                } else if name.starts_with("pre-migration") {
                    out.push(json!({ "id": name, "kind": "pre_migration", "manifest": { "label": tr!("migration前のDB", "Database before migration") } }));
                }
            }
        }
        out.sort_by(|a, b| b["id"].as_str().cmp(&a["id"].as_str()));
        Ok(out)
    }

    /// 復元。稼働中runがあれば拒否。現在のデータは退避してから置き換える。外部原本は上書きしない。
    pub fn backup_restore(&self, id: &str) -> Result<Value> {
        if !self.supervisor.live_runs().is_empty() {
            return Err(AppError::conflict(tr!(
                "稼働中のセッションがあります。停止してから復元してください",
                "A session is running. Stop it before restoring"
            )));
        }
        if id.contains('/') || id.contains("..") || !id.starts_with("backup-") {
            return Err(AppError::validation(tr!(
                "バックアップIDが不正です",
                "Invalid backup ID"
            )));
        }
        let src = self.paths.backups.join(id);
        let manifest: Value = std::fs::read(src.join("manifest.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or_else(|| {
                AppError::not_found(tr!("バックアップが見つかりません", "Backup not found"))
            })?;
        let db_file = src.join("yoke.sqlite");
        if manifest["dbSha256"].as_str() != Some(&sha256_hex(&std::fs::read(&db_file)?)) {
            return Err(AppError::validation(tr!(
                "バックアップのDBが破損しています（hash不一致）",
                "The backup database is damaged (hash mismatch)"
            )));
        }
        // 現在の状態を退避
        let safety = self
            .paths
            .backups
            .join(format!("pre-restore-{}", now().format("%Y%m%dT%H%M%SZ")));
        std::fs::create_dir_all(&safety)?;
        self.db.backup_to(&safety.join("yoke.sqlite"))?;
        for d in ["knowledge", "skills"] {
            let cur = self.paths.root.join(d);
            if cur.exists() {
                std::fs::rename(&cur, safety.join(d))?;
            }
        }
        copy_tree(&src.join("knowledge"), &self.paths.knowledge)?;
        copy_tree(&src.join("skills"), &self.paths.skills)?;
        std::fs::create_dir_all(&self.paths.knowledge)?;
        std::fs::create_dir_all(&self.paths.skills)?;
        // 端末の登録は復元しない（解除した端末を戻さない。DEC-20261224-phone-remote）
        let remote = self.remote_keep()?;
        self.db.restore_from(&db_file)?;
        self.remote_carry_over(remote)?;
        // 復元したDBで稼働中だったrunは、このプロセスでは管理していない
        self.recover_after_restart()?;
        let _ = self.scan_external_changes();
        for e in [
            "projects",
            "tasks",
            "runs",
            "knowledge",
            "skills",
            "tools",
            "profiles",
            "usage",
            "settings",
            "backups",
        ] {
            self.emit(e, None);
        }
        Ok(
            json!({ "restored": id, "safetyCopy": display_path(&safety), "externalOriginalsTouched": false }),
        )
    }

    /// 保持期間。rawは既定30日、日別投影/サンプルは180日。receiptは整理時にwatermarkを確定してから消す。
    pub fn run_retention(&self) -> Result<Value> {
        let raw_days = self
            .setting("retentionRawDays")
            .and_then(|v| v.as_i64())
            .unwrap_or(30);
        let daily_days = self
            .setting("retentionDailyDays")
            .and_then(|v| v.as_i64())
            .unwrap_or(180);
        let raw_cut = ts(&(now() - chrono::Duration::days(raw_days)));
        let daily_cut = ts(&(now() - chrono::Duration::days(daily_days)));
        let tz = self.timezone();
        let daily_cut_day =
            crate::domain::period::local_day_of(tz, now() - chrono::Duration::days(daily_days))
                .to_string();
        let res = self.db.tx(|tx| {
            // 投影済みcheckpointを残す
            let checkpoint: Value = json!({ "rawBefore": raw_cut, "dailyBefore": daily_cut, "at": now_str(),
                "seriesTotals": tx.query_row("SELECT count(*), coalesce(sum(local_total),0) FROM usage_series", [], |r| Ok(json!({ "series": r.get::<_, i64>(0)?, "sum": r.get::<_, f64>(1)? })))? });
            tx.execute(
                "INSERT INTO projection_checkpoints(projection_id, checkpoint_json, updated_at) VALUES('retention', ?1, ?2) ON CONFLICT(projection_id) DO UPDATE SET checkpoint_json=excluded.checkpoint_json, updated_at=excluded.updated_at",
                params![checkpoint.to_string(), now_str()],
            )?;
            let raw = tx.execute("DELETE FROM observations WHERE received_at < ?1", [&raw_cut])?;
            let samples = tx.execute("DELETE FROM usage_samples WHERE observed_at < ?1", [&daily_cut])?;
            let rollups = tx.execute("DELETE FROM daily_rollups WHERE day < ?1", [&daily_cut_day])?;
            tx.execute("DELETE FROM quota_snapshots WHERE observed_at < ?1", [&daily_cut])?;
            // receiptを消す前にsource別のwatermarkを確定
            tx.execute(
                "INSERT INTO replay_watermarks(source_key, observed_before, updated_at)
                 SELECT source_key, max(observed_at), ?2 FROM ingest_receipts WHERE received_at < ?1 GROUP BY source_key
                 ON CONFLICT(source_key) DO UPDATE SET observed_before=max(observed_before, excluded.observed_before), updated_at=excluded.updated_at",
                params![daily_cut, now_str()],
            )?;
            let receipts = tx.execute("DELETE FROM ingest_receipts WHERE received_at < ?1", [&daily_cut])?;
            tx.execute("DELETE FROM plans WHERE expires_at < ?1", [&now_str()])?;
            tx.execute("DELETE FROM operation_requests WHERE updated_at < ?1", [&raw_cut])?;
            tx.execute("DELETE FROM quarantined_events WHERE received_at < ?1", [&raw_cut])?;
            Ok(json!({ "observations": raw, "samples": samples, "rollups": rollups, "receipts": receipts }))
        })?;
        // チャットに添付した画像（DEC-20261128-chat-image-input）：7日より古く、稼働中でないセッションのもの
        let mut res = res;
        res["attachmentDirs"] = json!(self.prune_attachments());
        Ok(res)
    }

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
            super::query_one_json(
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
