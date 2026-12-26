//! バックアップ/復元、保持期間、診断。
//! backupはDB（online backup API）と管理本文（knowledge・skills）を同じ世代に揃える。外部原本は含めず、復元で上書きしない。

use super::{Core, query_json};
use crate::adapters::{claude, filesystem};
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
        filesystem::write_private(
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
        // 管理実行の親が読んだ位置は、復元した履歴の番号とは合わない
        self.exec_seen.lock().clear();
        self.exec_idle.lock().clear();
        self.exec_answered.lock().clear();
        self.recover_after_restart()?;
        let _ = self.scan_external_changes();
        for e in [
            "projects",
            "tasks",
            "executions",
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
}

mod diagnostics;
mod retention;
