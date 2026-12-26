//! 実行プロファイル。版を持ち、起動時は解決結果をセッションへsnapshot保存する（後の編集で過去を書き換えない）。

use super::{Core, query_json, query_one_json};
use crate::domain::profile::{self, ProfileConfig};
use crate::domain::types::Tri;
use crate::error::{AppError, Result};
use crate::util::{new_id, now_str};
use rusqlite::params;
use serde_json::{Value, json};
use yoke_i18n::{tr, trf};

impl Core {
    pub fn profile_list(&self) -> Result<Vec<Value>> {
        self.profile_list_with(false)
    }

    /// include_archived：アーカイブしたものも、後ろに並べて返す（DEC-20261130-restore-archived-agents）
    pub fn profile_list_with(&self, include_archived: bool) -> Result<Vec<Value>> {
        // 一覧に経歴の要約（起動回数・最後の起動）を添える
        self.db.with(|c| query_json(c, "SELECT p.id, p.name, p.revision, p.config_json, p.archived_at, p.updated_at,
                (SELECT count(r.id) FROM sessions s JOIN runs r ON r.session_id=s.id WHERE json_extract(s.profile_snapshot_json,'$.profileId')=p.id) AS run_count,
                (SELECT max(r.started_at) FROM sessions s JOIN runs r ON r.session_id=s.id WHERE json_extract(s.profile_snapshot_json,'$.profileId')=p.id) AS last_started_at
            FROM profiles p WHERE ?1 OR p.archived_at IS NULL
            ORDER BY p.archived_at IS NOT NULL, p.name COLLATE NOCASE", [include_archived]))
    }

    pub fn profile_get(&self, id: &str) -> Result<Value> {
        let mut p = self
            .db
            .with(|c| query_one_json(c, "SELECT id, name, revision, config_json, archived_at, updated_at FROM profiles WHERE id=?1", [id]))?
            .ok_or_else(|| AppError::not_found(tr!("エージェントが見つかりません", "Agent not found")))?;
        p["history"] = json!(self.db.with(|c| query_json(c, "SELECT revision, name, created_at FROM profile_revisions WHERE profile_id=?1 ORDER BY revision DESC", [id]))?);
        p["usedBySessions"] = json!(self.db.with(|c| Ok(c.query_row(
            "SELECT count(*) FROM sessions WHERE json_extract(profile_snapshot_json,'$.profileId')=?1",
            [id],
            |r| r.get::<_, i64>(0)
        )?))?);
        p["stats"] = self.profile_stats(id)?;
        Ok(p)
    }

    /// エージェントの経歴の集計（起動回数・セッション・タスク・最初/最後の起動・稼働中）。DEC-20261127-agent-icon-and-bio
    /// トークン・費用はここで合算しない（runごとの計測の有無が違うため、一覧の各行で示す）。
    pub fn profile_stats(&self, id: &str) -> Result<Value> {
        self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(r.id), count(DISTINCT s.id), count(DISTINCT s.task_id), min(r.started_at), max(r.started_at),
                        sum(r.process_state IN ('starting','running','stopping'))
                 FROM sessions s JOIN runs r ON r.session_id=s.id
                 WHERE json_extract(s.profile_snapshot_json,'$.profileId')=?1",
                [id],
                |r| {
                    Ok(json!({
                        "runs": r.get::<_, i64>(0)?,
                        "sessions": r.get::<_, i64>(1)?,
                        "tasks": r.get::<_, i64>(2)?,
                        "firstStartedAt": r.get::<_, Option<String>>(3)?,
                        "lastStartedAt": r.get::<_, Option<String>>(4)?,
                        "live": r.get::<_, Option<i64>>(5)?.unwrap_or(0),
                    }))
                },
            )?)
        })
    }

    /// 検証（不明なフラグ・秘密値・衝突）と、CLI能力への解決結果。
    pub fn profile_check(&self, cfg: &ProfileConfig) -> Result<Value> {
        let exe = self.selected_executable(cfg.adapter).ok();
        let known: Option<std::collections::BTreeSet<String>> =
            exe.as_ref().map(|e| e.4.iter().cloned().collect());
        let issues = profile::validate(cfg, known.as_ref().filter(|k| !k.is_empty()));
        let caps = exe.as_ref().map(|e| e.3.clone()).unwrap_or_default();
        let items = profile::resolve_items(
            cfg,
            &caps,
            self.bridge_path.is_some() && self.ingest_base().is_some(),
        );
        let mut missing = vec![];
        for kid in &cfg.knowledge_ids {
            if self.knowledge_get(kid).is_err() {
                missing.push(trf!(
                    "知識 {kid} が見つかりません",
                    "Knowledge {kid} was not found"
                ));
            }
        }
        for sid in &cfg.skill_ids {
            let ok: i64 = self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT count(*) FROM skills WHERE id=?1 AND archived_at IS NULL",
                    [sid],
                    |r| r.get(0),
                )?)
            })?;
            if ok == 0 {
                missing.push(trf!(
                    "スキル {sid} が見つかりません",
                    "Skill {sid} was not found"
                ));
            }
        }
        missing.extend(self.tools_for_launch(&cfg.tool_ids)?.1);
        Ok(json!({
            "issues": issues, "resolved": items, "missing": missing,
            "executable": exe.as_ref().map(|e| json!({ "path": crate::util::display_path(&e.1), "version": e.2 })),
            "unsupported": items.iter().filter(|i| i.requested && !i.applied).count(),
            "capabilityUnknown": caps.values().filter(|c| c.value == Tri::Unknown).count(),
        }))
    }

    pub fn profile_save(
        &self,
        id: Option<&str>,
        name: &str,
        cfg: &ProfileConfig,
        expected_revision: Option<i64>,
    ) -> Result<Value> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            return Err(AppError::validation(tr!(
                "エージェント名は1〜80文字で入力してください",
                "The agent name must be 1–80 characters"
            )));
        }
        let check = self.profile_check(cfg)?;
        if let Some(e) = check["issues"]
            .as_array()
            .and_then(|a| a.iter().find(|i| i["severity"] == "error"))
        {
            return Err(AppError::validation(
                e["message"]
                    .as_str()
                    .unwrap_or(tr!("検証エラー", "Validation error"))
                    .to_string(),
            ));
        }
        let cfg_s = serde_json::to_string(cfg)?;
        let now = now_str();
        let id = match id {
            None => {
                let id = new_id("prf");
                self.db.tx(|tx| {
                    tx.execute("INSERT INTO profiles(id, name, revision, config_json, updated_at) VALUES(?1,?2,1,?3,?4)", params![id, name, cfg_s, now])?;
                    tx.execute("INSERT INTO profile_revisions(profile_id, revision, name, config_json, created_at) VALUES(?1,1,?2,?3,?4)", params![id, name, cfg_s, now])?;
                    Ok(())
                })?;
                id
            }
            Some(id) => {
                self.db.tx(|tx| {
                    let rev: i64 = tx.query_row("SELECT revision FROM profiles WHERE id=?1", [id], |r| r.get(0)).map_err(|_| AppError::not_found(tr!("エージェントが見つかりません", "Agent not found")))?;
                    if expected_revision != Some(rev) {
                        return Err(AppError::conflict(tr!("他の操作でエージェントの設定が更新されています。再読み込みしてください", "The agent's settings were updated by another operation. Reload")));
                    }
                    tx.execute("UPDATE profiles SET name=?2, config_json=?3, revision=revision+1, updated_at=?4 WHERE id=?1", params![id, name, cfg_s, now])?;
                    tx.execute("INSERT INTO profile_revisions(profile_id, revision, name, config_json, created_at) VALUES(?1,?2,?3,?4,?5)", params![id, rev + 1, name, cfg_s, now])?;
                    Ok(())
                })?;
                id.to_string()
            }
        };
        self.emit("profiles", Some(&id));
        let mut p = self.profile_get(&id)?;
        p["check"] = check;
        Ok(p)
    }

    pub fn profile_archive(&self, id: &str) -> Result<()> {
        self.db.with(|c| {
            Ok(c.execute(
                "UPDATE profiles SET archived_at=?2 WHERE id=?1 AND archived_at IS NULL",
                params![id, now_str()],
            )?)
        })?;
        self.emit("profiles", Some(id));
        Ok(())
    }

    /// アーカイブを戻す（DEC-20261130-restore-archived-agents）。`sameName`：同じ名前の（アーカイブしていない）ほかのエージェントの数。
    /// 名前は重複できるので戻すのは止めないが、名前で指定できなくなるため知らせる。
    pub fn profile_restore(&self, id: &str) -> Result<Value> {
        let same: i64 = self.db.tx(|tx| {
            let n = tx.execute(
                "UPDATE profiles SET archived_at=NULL WHERE id=?1 AND archived_at IS NOT NULL",
                [id],
            )?;
            if n == 0 {
                return Err(AppError::not_found(tr!(
                    "アーカイブしたエージェントが見つかりません",
                    "The archived agent was not found"
                )));
            }
            Ok(tx.query_row(
                "SELECT count(*) FROM profiles o JOIN profiles p ON p.id=?1
                  WHERE o.id<>p.id AND o.name=p.name AND o.archived_at IS NULL",
                [id],
                |r| r.get(0),
            )?)
        })?;
        self.emit("profiles", Some(id));
        let mut p = self.profile_get(id)?;
        p["sameName"] = json!(same);
        Ok(p)
    }
}
