//! スキル。選択したネイティブフォルダの索引、アプリ管理bundle（版付き）、構造検査（実行しない）、
//! 配置（コピー＋hash manifest）、無効化（CLIの仕組み／配置コピーを探索対象から外す。原本は削除しない）、呼出履歴。

use super::{Core, query_json, query_one_json, save_plan, take_plan};
use crate::adapters::filesystem::{self, BundleEntry, Expected, WriteError};
use crate::adapters::{claude, codex};
use crate::domain::skill_availability::{self, AvailabilityInput};
use crate::domain::skill_check::{self, BundleFile};
use crate::domain::skill_presets;
use crate::domain::textdiff::line_diff;
use crate::domain::types::*;
use crate::error::{AppError, ErrorCode, Result};
use crate::util::{display_path, new_id, now_str, sha256_hex};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

const MAX_BUNDLE_FILES: usize = 500;

/// スキルのフォルダが、そのCLIが探索するスキルのフォルダの直下にあるか。
fn in_cli_skill_dir(adapter: Adapter, dir: &Path, source_adapter: Option<&str>) -> bool {
    if source_adapter == Some(adapter.as_str()) {
        return true;
    }
    let Some(parent) = dir.parent() else {
        return false;
    };
    match adapter {
        Adapter::ClaudeCode => {
            parent == claude::config_dir().join("skills") || parent.ends_with(".claude/skills")
        }
        Adapter::Codex => {
            parent == crate::adapters::probe::home().join(".agents/skills")
                || parent.ends_with(".agents/skills")
                || parent.ends_with(".codex/skills")
        }
    }
}

fn to_bundle_files(entries: &[BundleEntry]) -> Vec<BundleFile> {
    entries
        .iter()
        .map(|e| BundleFile {
            rel_path: e.rel_path.clone(),
            size: e.size,
            is_symlink: e.is_symlink,
            escapes_root: e.escapes_root,
            executable: e.executable,
        })
        .collect()
}

fn manifest(entries: &[BundleEntry]) -> Value {
    json!({
        "files": entries.iter().map(|e| json!({ "path": e.rel_path, "size": e.size, "hash": e.hash, "symlink": e.is_symlink })).collect::<Vec<_>>(),
        "bundleHash": filesystem::bundle_hash(entries),
    })
}

fn check_dir(dir: &Path) -> Result<(Vec<BundleEntry>, skill_check::SkillCheck, String)> {
    let entries = filesystem::walk_bundle(dir, MAX_BUNDLE_FILES)?;
    let md = std::fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
    let mut dir_name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    // yoke管理のbundleは版ごとのフォルダ（rev-N）に置くため、配置時のフォルダ名＝frontmatterのnameで照合する
    if dir_name.starts_with("rev-")
        && dir_name[4..].chars().all(|c| c.is_ascii_digit())
        && let Some(n) =
            skill_check::parse_skill_md(&md)
                .frontmatter
                .and_then(|f| match f.get("name") {
                    Some(yaml_rust2::Yaml::String(s)) => Some(s.clone()),
                    _ => None,
                })
    {
        dir_name = n;
    }
    let check = skill_check::check_skill(&dir_name, &md, &to_bundle_files(&entries));
    let hash = filesystem::bundle_hash(&entries);
    Ok((entries, check, hash))
}

/// セッション単位のプラグインの名前（スキルは `yoke-agent:<名前>` で呼ばれる。DEC-20261128-agent-skills-per-session）
pub(crate) const SESSION_PLUGIN_NAME: &str = "yoke-agent";

fn skill_md_template(name: &str, description: &str, body: &str) -> String {
    let esc = |s: &str| s.replace('\n', " ").replace('"', "\\\"");
    format!(
        "---\nname: {}\ndescription: \"{}\"\n---\n\n{}\n",
        name,
        esc(description),
        body.trim()
    )
}

impl Core {
    pub fn skill_source_candidates(&self, project_id: Option<&str>) -> Result<Vec<Value>> {
        let project = match project_id {
            Some(pid) => self.project_folder(pid).ok(),
            None => None,
        };
        let mut out = vec![];
        for (adapter, list) in [
            ("claude_code", claude::skill_dirs(project.as_deref())),
            ("codex", codex::skill_dirs(project.as_deref())),
        ] {
            for (label, dir, kind, ro) in list {
                let canonical = std::fs::canonicalize(&dir)
                    .ok()
                    .map(|p| p.to_string_lossy().to_string());
                let registered: Option<String> = match &canonical {
                    Some(cp) => self.db.with(|c| {
                        Ok(c.query_row(
                            "SELECT id FROM skill_sources WHERE canonical_directory=?1",
                            [cp],
                            |r| r.get(0),
                        )
                        .optional()?)
                    })?,
                    None => None,
                };
                out.push(json!({ "adapter": adapter, "label": label, "path": dir.to_string_lossy(), "displayPath": display_path(&dir), "exists": dir.is_dir(),
                    "sourceKind": kind, "readOnly": ro, "registeredId": registered }));
            }
        }
        Ok(out)
    }

    /// スキルのフォルダを登録する。候補リストのパス、またはネイティブ選択で得たパスのみ。
    pub fn skill_source_add(
        &self,
        dir: &Path,
        adapter: Option<Adapter>,
        label: &str,
        source_kind: &str,
        read_only: bool,
    ) -> Result<Value> {
        let canonical = std::fs::canonicalize(dir).map_err(|_| {
            AppError::validation(tr!("フォルダが見つかりません", "Folder not found"))
        })?;
        if !canonical.is_dir() {
            return Err(AppError::validation(tr!(
                "フォルダを選択してください",
                "Choose a folder"
            )));
        }
        if canonical.starts_with(&self.paths.skills) {
            return Err(AppError::validation(tr!(
                "yokeのデータフォルダは登録できません",
                "yoke's data folder can't be registered"
            )));
        }
        let sk = SkillSourceKind::parse(source_kind).unwrap_or(SkillSourceKind::NativeReference);
        let id = new_id("src");
        self.db.with(|c| {
            c.execute(
                "INSERT OR IGNORE INTO skill_sources(id, adapter, label, canonical_directory, source_kind, read_only, created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![id, adapter.map(|a| a.as_str()), label, canonical.to_string_lossy(), sk.as_str(), read_only || sk == SkillSourceKind::Vendor, now_str()],
            )?;
            Ok(())
        })?;
        self.skill_scan()?;
        Ok(json!({ "registered": true }))
    }

    pub fn skill_source_add_candidate(
        &self,
        project_id: Option<&str>,
        path: &str,
    ) -> Result<Value> {
        let c = self.skill_source_candidates(project_id)?;
        let cand = c.iter().find(|x| x["path"] == path).ok_or_else(|| {
            AppError::validation(tr!(
                "候補にないパスです",
                "The path isn't among the candidates"
            ))
        })?;
        if cand["exists"] != true {
            std::fs::create_dir_all(path)?;
        }
        self.skill_source_add(
            Path::new(path),
            cand["adapter"].as_str().and_then(Adapter::parse),
            cand["label"].as_str().unwrap_or(""),
            cand["sourceKind"].as_str().unwrap_or("native_reference"),
            cand["readOnly"] == true,
        )
    }

    pub fn skill_source_list(&self) -> Result<Vec<Value>> {
        let mut v = self.db.with(|c| {
            query_json(
                c,
                "SELECT s.id, s.adapter, s.label, s.canonical_directory, s.source_kind, s.read_only, s.created_at,
                    (SELECT count(*) FROM skills k WHERE k.source_id=s.id AND k.archived_at IS NULL) AS skill_count
                 FROM skill_sources s ORDER BY s.adapter, s.label",
                [],
            )
        })?;
        for s in v.iter_mut() {
            s["displayPath"] = json!(display_path(Path::new(
                s["canonicalDirectory"].as_str().unwrap_or("")
            )));
        }
        Ok(v)
    }

    /// 登録解除（索引から外すだけ。ファイルは削除しない）。
    pub fn skill_source_remove(&self, id: &str) -> Result<()> {
        self.db.tx(|tx| {
            tx.execute(
                "UPDATE skills SET archived_at=?2, source_id=NULL WHERE source_id=?1",
                params![id, now_str()],
            )?;
            tx.execute("DELETE FROM skill_sources WHERE id=?1", [id])?;
            Ok(())
        })?;
        self.emit("skills", None);
        Ok(())
    }

    /// 一覧から外す・戻す（ファイルは変えない。DEC-20261208-archive-skills）。外したものはエージェントへ渡らず、
    /// 読み直しでも戻らない。CLIへ配置したコピーがあるあいだは外さない（見えないところで使われ続けないように）。
    pub fn skill_archive(&self, id: &str, archived: bool) -> Result<Value> {
        let s = self.skill_row(id)?;
        let is_archived = !s["archivedAt"].is_null();
        let name = s["name"].as_str().unwrap_or("").to_string();
        if archived {
            if is_archived {
                return Err(AppError::conflict(tr!(
                    "このスキルはアーカイブ済みです",
                    "This skill is already archived"
                )));
            }
            let deployed: i64 = self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT count(*) FROM deployments WHERE artifact_kind='skill' AND artifact_id=?1 AND state='deployed'",
                    [id],
                    |r| r.get(0),
                )?)
            })?;
            if deployed > 0 {
                return Err(AppError::conflict(trf!(
                    "CLIへ配置したコピーが{deployed}件あります。先に「外す」でCLIのフォルダから外してください",
                    "{deployed} copies are deployed to CLIs. Remove them first with Remove"
                )));
            }
        } else {
            if !is_archived {
                return Err(AppError::conflict(tr!(
                    "このスキルはアーカイブされていません",
                    "This skill isn't archived"
                )));
            }
            // 原本が消えた・フォルダの登録を外したことによるアーカイブは、読み直しで決まる
            if s["userArchived"].as_i64() != Some(1) {
                return Err(AppError::conflict(tr!(
                    "原本が見つからないか、登録したフォルダが解除されているため一覧から外れています。原本を戻すかフォルダを登録し直すと、読み直しで戻ります",
                    "It's off the list because the original is missing or its folder was unregistered. Put the original back or register the folder again, and it returns on reload"
                )));
            }
            let dir = PathBuf::from(s["canonicalDirectory"].as_str().unwrap_or(""));
            if s["sourceKind"] != "managed"
                && (s["sourceId"].is_null() || !dir.join("SKILL.md").is_file())
            {
                return Err(AppError::conflict(tr!(
                    "原本のフォルダが見つからないか、登録したフォルダが解除されています",
                    "The original folder is missing or its registered folder was unregistered"
                )));
            }
        }
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE skills SET archived_at=?2, user_archived=?3 WHERE id=?1 AND (archived_at IS NOT NULL)=?4",
                params![id, archived.then(now_str), archived, is_archived],
            )?)
        })?;
        if n == 0 {
            return Err(AppError::conflict(tr!(
                "スキルの状態が変わりました。もう一度読み込んでください",
                "The skill changed. Reload and try again"
            )));
        }
        self.emit("skills", Some(id));
        Ok(json!({ "id": id, "name": name, "archived": archived, "fileDeleted": false }))
    }

    /// 登録フォルダを走査し索引を更新する。内容が変わったスキルは新しい版として記録する。
    pub fn skill_scan(&self) -> Result<Value> {
        let sources: Vec<(String, String, String, bool)> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id, canonical_directory, source_kind, read_only FROM skill_sources",
            )?;
            let v = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let now = now_str();
        let mut seen: Vec<String> = vec![];
        let mut found = 0;
        for (sid, dir, kind, ro) in &sources {
            let Ok(rd) = std::fs::read_dir(dir) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = rd
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.join("SKILL.md").is_file())
                .collect();
            dirs.sort();
            for d in dirs.into_iter().take(1000) {
                let Ok(canonical) = std::fs::canonicalize(&d) else {
                    continue;
                };
                let cs = canonical.to_string_lossy().to_string();
                let Ok((entries, check, hash)) = check_dir(&canonical) else {
                    continue;
                };
                seen.push(cs.clone());
                found += 1;
                let name = check.name.clone().unwrap_or_else(|| {
                    canonical.file_name().unwrap().to_string_lossy().to_string()
                });
                let desc = check.description.clone().unwrap_or_default();
                let compat = serde_json::to_string(&check.compatibility)?;
                let check_s = serde_json::to_string(&check)?;
                let man = manifest(&entries).to_string();
                self.db.tx(|tx| {
                    let existing: Option<(String, String)> = tx.query_row("SELECT id, content_hash FROM skills WHERE canonical_directory=?1", [&cs], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
                    match existing {
                        None => {
                            let id = new_id("skl");
                            tx.execute(
                                "INSERT INTO skills(id, source_id, name, description, source_kind, canonical_directory, revision, content_hash, compatibility_json, check_json, read_only, updated_at)
                                 VALUES(?1,?2,?3,?4,?5,?6,1,?7,?8,?9,?10,?11)",
                                params![id, sid, name, desc, kind, cs, hash, compat, check_s, ro, now],
                            )?;
                            tx.execute(&format!(
"INSERT INTO skill_revisions(skill_id, revision, bundle_root, manifest_json, note, created_at) VALUES(?1,1,?2,?3,'{}',?4)",
 tr!("索引に登録", "Added to the index")
), params![id, cs, man, now])?;
                        }
                        Some((id, h)) if h != hash => {
                            tx.execute(
                                "UPDATE skills SET name=?2, description=?3, content_hash=?4, compatibility_json=?5, check_json=?6, revision=revision+1, external_change=?7, updated_at=?7, archived_at=CASE WHEN user_archived=1 THEN archived_at END, source_id=?8 WHERE id=?1",
                                params![id, name, desc, hash, compat, check_s, now, sid],
                            )?;
                            let rev: i64 = tx.query_row("SELECT revision FROM skills WHERE id=?1", [&id], |r| r.get(0))?;
                            tx.execute(&format!(
"INSERT INTO skill_revisions(skill_id, revision, bundle_root, manifest_json, note, created_at) VALUES(?1,?2,?3,?4,'{}',?5)",
 tr!("外部での変更を検出", "Detected an external change")
), params![id, rev, cs, man, now])?;
                        }
                        Some((id, _)) => {
                            // 人がアーカイブしたもの（DEC-20261208-archive-skills）は戻さない
                            tx.execute("UPDATE skills SET archived_at=CASE WHEN user_archived=1 THEN archived_at END, source_id=?2, check_json=?3, compatibility_json=?4 WHERE id=?1", params![id, sid, check_s, compat])?;
                        }
                    }
                    Ok(())
                })?;
            }
        }
        // 登録フォルダから消えたnativeスキルは索引上でアーカイブ（ファイルには触れない）
        let natives: Vec<(String, String)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id, canonical_directory FROM skills WHERE source_kind<>'managed' AND archived_at IS NULL")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        for (id, dir) in natives {
            if !seen.contains(&dir) {
                self.db.with(|c| {
                    Ok(c.execute(
                        "UPDATE skills SET archived_at=?2, external_change='missing' WHERE id=?1",
                        params![id, now],
                    )?)
                })?;
            }
        }
        self.emit("skills", None);
        Ok(json!({ "found": found }))
    }

    pub fn skill_list(&self, filter: &Value) -> Result<Vec<Value>> {
        let q = filter
            .get("q")
            .and_then(Value::as_str)
            .map(|s| format!("%{}%", s.trim()));
        let kind = filter.get("sourceKind").and_then(Value::as_str);
        let archived = filter
            .get("includeArchived")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                "SELECT k.id, k.source_id, k.name, k.description, k.source_kind, k.canonical_directory, k.revision, k.content_hash, k.compatibility_json, k.tags_json,
                        k.read_only, k.external_change, k.archived_at, k.user_archived, k.updated_at, s.label AS source_label, s.adapter AS source_adapter,
                        (SELECT count(*) FROM skills x WHERE x.name=k.name AND x.id<>k.id AND x.archived_at IS NULL) AS name_collisions,
                        (SELECT count(*) FROM deployments d WHERE d.artifact_kind='skill' AND d.artifact_id=k.id AND d.state='deployed') AS active_deployments,
                        (SELECT count(*) FROM skill_invocations i WHERE i.skill_id=k.id) AS invocations,
                        (SELECT count(*) FROM deployments d WHERE d.artifact_kind='skill' AND d.artifact_id=k.id AND d.state='deployed' AND d.adapter='claude_code') AS deployed_claude,
                        (SELECT count(*) FROM deployments d WHERE d.artifact_kind='skill' AND d.artifact_id=k.id AND d.state='deployed' AND d.adapter='codex') AS deployed_codex,
                        (SELECT count(*) FROM skill_invocations i JOIN runs r ON r.id=i.run_id WHERE i.skill_id=k.id AND r.adapter='claude_code') AS invoked_claude,
                        json_extract(k.check_json, '$.diagnostics') AS diagnostics_json
                 FROM skills k LEFT JOIN skill_sources s ON s.id=k.source_id
                 WHERE (?3 OR k.archived_at IS NULL) AND (?1 IS NULL OR k.name LIKE ?1 OR k.description LIKE ?1) AND (?2 IS NULL OR k.source_kind=?2)
                 ORDER BY k.name COLLATE NOCASE, k.source_kind LIMIT 2000",
                params![q, kind, archived],
            )
        })?;
        for r in rows.iter_mut() {
            r["displayDirectory"] = json!(display_path(Path::new(
                r["canonicalDirectory"].as_str().unwrap_or("")
            )));
            let diags = r["diagnostics"].as_array().cloned().unwrap_or_default();
            r["errorCount"] = json!(diags.iter().filter(|d| d["severity"] == "error").count());
            r["warningCount"] = json!(diags.iter().filter(|d| d["severity"] == "warning").count());
            r.as_object_mut().unwrap().remove("diagnostics");
            // 一覧では配置コピーの内容検査・CLI設定の読込をしない（詳細画面で確認する）
            let managed = r["sourceKind"] == "managed";
            let dir = PathBuf::from(r["canonicalDirectory"].as_str().unwrap_or(""));
            let count = |k: &str| r[k].as_i64().unwrap_or(0).max(0) as usize;
            let mut avail = serde_json::Map::new();
            for (adapter, key, deployed, invoked) in [
                (
                    Adapter::ClaudeCode,
                    "claudeCode",
                    count("deployedClaude"),
                    count("invokedClaude"),
                ),
                (Adapter::Codex, "codex", count("deployedCodex"), 0),
            ] {
                let view = skill_availability::judge(&AvailabilityInput {
                    source_in_cli_dir: !managed
                        && in_cli_skill_dir(adapter, &dir, r["sourceAdapter"].as_str()),
                    deployed_copies: deployed,
                    broken_copies: 0,
                    invocations: invoked,
                    enabled: None,
                    invocation_observable: adapter == Adapter::ClaudeCode,
                });
                avail.insert(key.into(), serde_json::to_value(view)?);
            }
            r["availability"] = Value::Object(avail);
        }
        Ok(rows)
    }

    pub(crate) fn skill_row(&self, id: &str) -> Result<Value> {
        self.db
            .with(|c| {
                query_one_json(
                    c,
                    "SELECT k.*, s.label AS source_label, s.adapter AS source_adapter FROM skills k LEFT JOIN skill_sources s ON s.id=k.source_id WHERE k.id=?1",
                    [id],
                )
            })?
            .ok_or_else(|| AppError::not_found(tr!("スキルが見つかりません", "Skill not found")))
    }

    /// 現在の版のbundleフォルダ。
    fn skill_bundle_dir(&self, skill: &Value) -> Result<PathBuf> {
        if skill["sourceKind"] == "managed" {
            let id = skill["id"].as_str().unwrap_or("");
            let rev = skill["revision"].as_i64().unwrap_or(1);
            let root: String = self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT bundle_root FROM skill_revisions WHERE skill_id=?1 AND revision=?2",
                    params![id, rev],
                    |r| r.get(0),
                )?)
            })?;
            Ok(PathBuf::from(root))
        } else {
            Ok(PathBuf::from(
                skill["canonicalDirectory"].as_str().unwrap_or(""),
            ))
        }
    }

    pub fn skill_get(&self, id: &str) -> Result<Value> {
        let mut s = self.skill_row(id)?;
        let dir = self.skill_bundle_dir(&s)?;
        let (entries, check, hash) = check_dir(&dir).map_err(|_| {
            AppError::not_found(tr!(
                "スキルのフォルダを読めません",
                "Can't read the skill folder"
            ))
        })?;
        s["bundleDir"] = json!(dir.to_string_lossy());
        s["bundleDisplay"] = json!(display_path(&dir));
        s["files"] = json!(entries.iter().map(|e| json!({ "path": e.rel_path, "size": e.size, "symlink": e.is_symlink, "escapesRoot": e.escapes_root, "executable": e.executable, "hash": e.hash })).collect::<Vec<_>>());
        s["check"] = serde_json::to_value(&check)?;
        s["currentHash"] = json!(hash);
        s["inSync"] = json!(Some(hash.as_str()) == s["contentHash"].as_str());
        let md = filesystem::read_snapshot(&dir.join("SKILL.md"))
            .ok()
            .flatten();
        s["skillMd"] = json!(
            md.as_ref()
                .map(|m| String::from_utf8_lossy(&m.bytes).to_string())
        );
        s["skillMdHash"] = json!(md.map(|m| m.hash));
        s["revisions"] = json!(self.db.with(|c| query_json(c, "SELECT revision, bundle_root, note, created_at, json_extract(manifest_json,'$.bundleHash') AS bundle_hash FROM skill_revisions WHERE skill_id=?1 ORDER BY revision DESC", [id]))?);
        s["deployments"] = json!(self.skill_deployments(id)?);
        s["invocations"] = json!(self.db.with(|c| query_json(
            c,
            "SELECT i.id, i.run_id, i.skill_revision, i.native_call_id, i.source, i.observed_at, t.title AS task_title FROM skill_invocations i
             JOIN runs r ON r.id=i.run_id JOIN sessions se ON se.id=r.session_id JOIN tasks t ON t.id=se.task_id WHERE i.skill_id=?1 ORDER BY i.observed_at DESC LIMIT 100",
            [id]
        ))?);
        s["collisions"] = json!(self.db.with(|c| query_json(
            c,
            "SELECT k.id, k.source_kind, k.canonical_directory, s.label AS source_label FROM skills k LEFT JOIN skill_sources s ON s.id=k.source_id WHERE k.name=?1 AND k.id<>?2 AND k.archived_at IS NULL",
            params![s["name"].as_str(), id]
        ))?);
        s["enabledStates"] = self.skill_enabled_states(&s, &dir)?;
        s["availability"] = self.skill_availability(&s)?;
        Ok(s)
    }

    /// CLIごとの「使える状態」（未配置／配置済み／読み込み確認済み／無効／配置に問題）。
    fn skill_availability(&self, s: &Value) -> Result<Value> {
        let id = s["id"].as_str().unwrap_or("");
        let managed = s["sourceKind"] == "managed";
        let canonical = PathBuf::from(s["canonicalDirectory"].as_str().unwrap_or(""));
        let deployments = s["deployments"].as_array().cloned().unwrap_or_default();
        let mut out = serde_json::Map::new();
        for (adapter, key) in [
            (Adapter::ClaudeCode, "claudeCode"),
            (Adapter::Codex, "codex"),
        ] {
            let mine = deployments
                .iter()
                .filter(|d| d["adapter"] == adapter.as_str() && d["state"] == "deployed");
            let (ok, broken) = mine.fold((0, 0), |(ok, broken), d| {
                if d["effectiveState"] == "deployed" {
                    (ok + 1, broken)
                } else {
                    (ok, broken + 1)
                }
            });
            let invocations: i64 = self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT count(*) FROM skill_invocations i JOIN runs r ON r.id=i.run_id WHERE i.skill_id=?1 AND r.adapter=?2",
                    params![id, adapter.as_str()],
                    |r| r.get(0),
                )?)
            })?;
            let enabled = match adapter {
                Adapter::ClaudeCode => {
                    match s["enabledStates"]["claudeCode"]["override"].as_str() {
                        Some("off") => Some(false),
                        Some(_) => Some(true),
                        None => None,
                    }
                }
                Adapter::Codex => s["enabledStates"]["codex"]["configured"].as_bool(),
            };
            let view = skill_availability::judge(&AvailabilityInput {
                source_in_cli_dir: !managed
                    && in_cli_skill_dir(adapter, &canonical, s["sourceAdapter"].as_str()),
                deployed_copies: ok,
                broken_copies: broken,
                invocations: invocations.max(0) as usize,
                enabled,
                invocation_observable: adapter == Adapter::ClaudeCode,
            });
            out.insert(key.into(), serde_json::to_value(view)?);
        }
        Ok(Value::Object(out))
    }

    pub fn skill_file_read(&self, id: &str, rel: &str) -> Result<Value> {
        let s = self.skill_row(id)?;
        let dir = self.skill_bundle_dir(&s)?;
        let relp = filesystem::safe_relative(rel)
            .ok_or_else(|| AppError::validation(tr!("パスが不正です", "Invalid path")))?;
        let full = dir.join(&relp);
        if std::fs::symlink_metadata(&full)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
            || !filesystem::is_within(&dir, &full)
        {
            return Err(AppError::validation(tr!(
                "ルート外またはsymlinkのファイルは表示しません",
                "Files outside the root and symlinks aren't shown"
            )));
        }
        let snap = filesystem::read_snapshot(&full)
            .map_err(|_| {
                AppError::validation(tr!(
                    "ファイルを読めません（大きすぎる可能性があります）",
                    "Can't read the file (it may be too large)"
                ))
            })?
            .ok_or_else(|| {
                AppError::not_found(tr!("ファイルがありません", "The file doesn't exist"))
            })?;
        let binary = snap.bytes.iter().take(8192).any(|b| *b == 0);
        Ok(
            json!({ "path": rel, "hash": snap.hash, "binary": binary, "text": if binary { Value::Null } else { json!(String::from_utf8_lossy(&snap.bytes)) } }),
        )
    }

    pub fn skill_validate(&self, id: &str) -> Result<Value> {
        let s = self.skill_row(id)?;
        let dir = self.skill_bundle_dir(&s)?;
        let (_, check, _) = check_dir(&dir)?;
        self.db.with(|c| {
            Ok(c.execute(
                "UPDATE skills SET check_json=?2, compatibility_json=?3 WHERE id=?1",
                params![
                    id,
                    serde_json::to_string(&check)?,
                    serde_json::to_string(&check.compatibility)?
                ],
            )?)
        })?;
        self.emit("skills", Some(id));
        Ok(serde_json::to_value(check)?)
    }

    fn new_managed(
        &self,
        name: &str,
        description: &str,
        from: Option<(&Path, Vec<BundleEntry>)>,
        body: &str,
        note: &str,
    ) -> Result<Value> {
        let id = new_id("skl");
        let base = self.paths.skills.join(&id);
        let rev_dir = base.join("rev-1");
        match from {
            Some((src, entries)) => {
                let safe: Vec<BundleEntry> =
                    entries.into_iter().filter(|e| !e.is_symlink).collect();
                filesystem::copy_bundle(src, &rev_dir, &safe)?;
            }
            None => {
                std::fs::create_dir_all(&rev_dir)?;
                filesystem::atomic_write(
                    &rev_dir.join("SKILL.md"),
                    skill_md_template(name, description, body).as_bytes(),
                    &Expected::Absent,
                )
                .map_err(|_| {
                    AppError::io(tr!("SKILL.mdを作成できません", "Can't create SKILL.md"))
                })?;
            }
        }
        let (entries, check, hash) = check_dir(&rev_dir)?;
        let now = now_str();
        self.db.tx(|tx| {
            tx.execute(
                "INSERT INTO skills(id, name, description, source_kind, canonical_directory, revision, content_hash, compatibility_json, check_json, read_only, updated_at)
                 VALUES(?1,?2,?3,'managed',?4,1,?5,?6,?7,0,?8)",
                params![id, check.name.clone().unwrap_or_else(|| name.to_string()), check.description.clone().unwrap_or_default(), base.to_string_lossy(), hash,
                    serde_json::to_string(&check.compatibility)?, serde_json::to_string(&check)?, now],
            )?;
            tx.execute("INSERT INTO skill_revisions(skill_id, revision, bundle_root, manifest_json, note, created_at) VALUES(?1,1,?2,?3,?4,?5)", params![id, rev_dir.to_string_lossy(), manifest(&entries).to_string(), note, now])?;
            Ok(())
        })?;
        self.emit("skills", Some(&id));
        self.skill_get(&id)
    }

    /// 最初から入れておくスキル（DEC-20261226-default-doc-skill）を、固定のIDで入れる。起動時と、言語を変えたときに呼ぶ。
    /// 一度も直していないもの（版が1で、ファイルも入れたときのまま）は今の言語・中身に合わせ、
    /// 直したもの・アーカイブしたものは触らない。
    pub(crate) fn sync_default_skills(&self) -> Result<()> {
        for p in skill_presets::presets() {
            self.sync_default_skill(&p)?;
        }
        Ok(())
    }

    fn sync_default_skill(&self, p: &skill_presets::Preset) -> Result<()> {
        let row: Option<(i64, Option<String>, bool)> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT revision, content_hash, archived_at IS NOT NULL FROM skills WHERE id=?1",
                [p.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
        })?;
        if matches!(row, Some((rev, _, archived)) if rev != 1 || archived) {
            return Ok(());
        }
        let base = self.paths.skills.join(p.id);
        let rev_dir = base.join("rev-1");
        let on_disk = match rev_dir.exists() {
            true => Some(filesystem::bundle_hash(&filesystem::walk_bundle(
                &rev_dir,
                MAX_BUNDLE_FILES,
            )?)),
            false => None,
        };
        let stored = row.as_ref().and_then(|(_, h, _)| h.clone());
        // 今の中身を隣に書き出して比べる（.yoke- で始まる名前はスキルの走査に入らない）
        let staged = base.join(format!(".yoke-default-{}", new_id("tmp")));
        let result = (|| -> Result<()> {
            for (rel, text) in p.files {
                filesystem::write_private(&staged.join(rel), text.as_bytes())?;
            }
            let next =
                filesystem::bundle_hash(&filesystem::walk_bundle(&staged, MAX_BUNDLE_FILES)?);
            let in_place = on_disk.as_deref() == Some(next.as_str());
            if in_place && stored.as_deref() == Some(next.as_str()) {
                return Ok(());
            }
            // yoke の外でファイルを直してあれば、上書きしない
            if row.is_some() && on_disk.is_some() && !in_place && on_disk != stored {
                return Ok(());
            }
            if !in_place {
                if on_disk.is_some() {
                    std::fs::remove_dir_all(&rev_dir)?;
                }
                std::fs::rename(&staged, &rev_dir)?;
            }
            let (entries, check, hash) = check_dir(&rev_dir)?;
            let name = check.name.clone().unwrap_or_default();
            let description = check.description.clone().unwrap_or_default();
            let compat = serde_json::to_string(&check.compatibility)?;
            let check = serde_json::to_string(&check)?;
            let manifest = manifest(&entries).to_string();
            let now = now_str();
            self.db.tx(|tx| {
                tx.execute(
                    "INSERT INTO skills(id, name, description, source_kind, canonical_directory, revision, content_hash, compatibility_json, check_json, read_only, updated_at)
                     VALUES(?1,?2,?3,'managed',?4,1,?5,?6,?7,0,?8)
                     ON CONFLICT(id) DO UPDATE SET name=excluded.name, description=excluded.description, content_hash=excluded.content_hash,
                        compatibility_json=excluded.compatibility_json, check_json=excluded.check_json, updated_at=excluded.updated_at",
                    params![p.id, name, description, base.to_string_lossy(), hash, compat, check, now],
                )?;
                tx.execute(
                    "INSERT INTO skill_revisions(skill_id, revision, bundle_root, manifest_json, note, created_at) VALUES(?1,1,?2,?3,?4,?5)
                     ON CONFLICT(skill_id, revision) DO UPDATE SET bundle_root=excluded.bundle_root, manifest_json=excluded.manifest_json, note=excluded.note, created_at=excluded.created_at",
                    params![p.id, rev_dir.to_string_lossy(), manifest, tr!("最初から入っているスキル", "Included with yoke"), now],
                )?;
                // 配置してあるコピーは、編集したときと同じく古い版として扱う（配置し直すまで書き換えない）
                tx.execute("UPDATE deployments SET state='outdated', updated_at=?2 WHERE artifact_kind='skill' AND artifact_id=?1 AND state='deployed'", params![p.id, now])?;
                Ok(())
            })?;
            self.emit("skills", Some(p.id));
            Ok(())
        })();
        if staged.exists() {
            let _ = std::fs::remove_dir_all(&staged);
        }
        result
    }

    pub fn skill_create(&self, name: &str, description: &str, body: &str) -> Result<Value> {
        let name = name.trim();
        if name.is_empty()
            || name.len() > 64
            || !name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(AppError::validation(tr!(
                "名前は小文字英数字とハイフンの64文字以内で入力してください",
                "Use lowercase letters, digits, and hyphens for the name, up to 64 characters"
            )));
        }
        if description.trim().is_empty() {
            return Err(AppError::validation(tr!(
                "descriptionを入力してください（いつ使うスキルかが伝わる説明）",
                "Enter a description (explaining when to use the skill)"
            )));
        }
        self.new_managed(name, description, None, body, tr!("作成", "Created"))
    }

    /// 複製（アプリ管理のコピーを作る。symlinkは含めない）。
    pub fn skill_duplicate(&self, id: &str) -> Result<Value> {
        let s = self.skill_row(id)?;
        let dir = self.skill_bundle_dir(&s)?;
        let entries = filesystem::walk_bundle(&dir, MAX_BUNDLE_FILES)?;
        let name = s["name"].as_str().unwrap_or("skill").to_string();
        self.new_managed(
            &name,
            s["description"].as_str().unwrap_or(""),
            Some((&dir, entries)),
            "",
            &trf!("複製元: {}", "Duplicated from: {}", display_path(&dir)),
        )
    }

    /// ファイル編集。managedは新しい版のbundleを作る。nativeは原本へhash条件付きで書く。vendorは不可。
    pub fn skill_save_file(
        &self,
        id: &str,
        rel: &str,
        content: &str,
        expected_hash: Option<&str>,
    ) -> Result<Value> {
        let s = self.skill_row(id)?;
        if s["readOnly"] == true || s["sourceKind"] == "vendor" {
            return Err(AppError::validation(tr!(
                "読取専用のスキルです。編集するには複製してください",
                "This skill is read-only. Duplicate it to edit"
            )));
        }
        let relp = filesystem::safe_relative(rel)
            .ok_or_else(|| AppError::validation(tr!("パスが不正です", "Invalid path")))?;
        if content.len() > 1024 * 1024 {
            return Err(AppError::validation(tr!(
                "ファイルが大きすぎます",
                "The file is too large"
            )));
        }
        let dir = self.skill_bundle_dir(&s)?;
        let now = now_str();
        if s["sourceKind"] == "managed" {
            let cur = filesystem::current_hash(&dir.join(&relp))?;
            if cur.as_deref() != expected_hash {
                return Err(AppError::conflict(tr!(
                    "他の操作でファイルが更新されています。再読み込みしてください",
                    "The file was updated by another operation. Reload"
                )));
            }
            let base = PathBuf::from(s["canonicalDirectory"].as_str().unwrap_or(""));
            let new_rev = s["revision"].as_i64().unwrap_or(1) + 1;
            let new_dir = base.join(format!("rev-{new_rev}"));
            let entries: Vec<BundleEntry> = filesystem::walk_bundle(&dir, MAX_BUNDLE_FILES)?
                .into_iter()
                .filter(|e| !e.is_symlink)
                .collect();
            filesystem::copy_bundle(&dir, &new_dir, &entries)?;
            let target = new_dir.join(&relp);
            if let Some(p) = target.parent() {
                std::fs::create_dir_all(p)?;
            }
            let exp = match filesystem::current_hash(&target)? {
                Some(h) => Expected::Hash(h),
                None => Expected::Absent,
            };
            filesystem::atomic_write(&target, content.as_bytes(), &exp)
                .map_err(|_| AppError::io(tr!("保存できませんでした", "Couldn't save")))?;
            let (entries, check, hash) = check_dir(&new_dir)?;
            self.db.tx(|tx| {
                tx.execute(
                    "UPDATE skills SET name=?2, description=?3, revision=?4, content_hash=?5, compatibility_json=?6, check_json=?7, updated_at=?8 WHERE id=?1",
                    params![id, check.name.clone().unwrap_or_else(|| s["name"].as_str().unwrap_or("").into()), check.description.clone().unwrap_or_default(), new_rev, hash,
                        serde_json::to_string(&check.compatibility)?, serde_json::to_string(&check)?, now],
                )?;
                tx.execute("INSERT INTO skill_revisions(skill_id, revision, bundle_root, manifest_json, note, created_at) VALUES(?1,?2,?3,?4,?5,?6)", params![id, new_rev, new_dir.to_string_lossy(), manifest(&entries).to_string(), trf!("{rel} を編集", "Edited {rel}"), now])?;
                tx.execute("UPDATE deployments SET state='outdated', updated_at=?2 WHERE artifact_kind='skill' AND artifact_id=?1 AND state='deployed'", params![id, now])?;
                Ok(())
            })?;
        } else {
            let target = dir.join(&relp);
            if !filesystem::is_within(&dir, target.parent().unwrap_or(&dir)) {
                return Err(AppError::validation(tr!(
                    "ルート外には書き込めません",
                    "Can't write outside the root"
                )));
            }
            let exp = match expected_hash {
                Some(h) => Expected::Hash(h.into()),
                None => Expected::Absent,
            };
            match filesystem::atomic_write(&target, content.as_bytes(), &exp) {
                Ok(_) => {}
                Err(WriteError::Conflict { .. }) => {
                    return Err(AppError::conflict(tr!(
                        "他の操作でファイルが更新されています。再読み込みしてください",
                        "The file was updated by another operation. Reload"
                    )));
                }
                Err(WriteError::Io(e)) => {
                    return Err(AppError::io(trf!(
                        "保存できませんでした。原本は変更されていません（{e}）",
                        "Couldn't save. The original is unchanged ({e})"
                    )));
                }
            }
            self.skill_scan()?;
        }
        self.emit("skills", Some(id));
        self.skill_get(id)
    }

    fn skill_deployments(&self, id: &str) -> Result<Vec<Value>> {
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                "SELECT id, artifact_revision, adapter, method, target_path, target_scope_json, state, manifest_json, created_at, updated_at FROM deployments
                 WHERE artifact_kind='skill' AND artifact_id=?1 ORDER BY updated_at DESC LIMIT 50",
                [id],
            )
        })?;
        for d in rows.iter_mut() {
            let p = PathBuf::from(d["targetPath"].as_str().unwrap_or(""));
            d["targetDisplay"] = json!(display_path(&p));
            if d["state"] == "deployed" {
                let expected = d["manifest"]["bundleHash"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                let cur = filesystem::walk_bundle(&p, MAX_BUNDLE_FILES)
                    .ok()
                    .map(|e| filesystem::bundle_hash(&e));
                d["effectiveState"] = json!(match cur {
                    None => "missing",
                    Some(h) if h == expected => "deployed",
                    Some(_) => "conflict",
                });
            }
        }
        Ok(rows)
    }

    fn skill_enabled_states(&self, s: &Value, dir: &Path) -> Result<Value> {
        let name = s["name"].as_str().unwrap_or("");
        let skill_md = dir.join("SKILL.md").to_string_lossy().to_string();
        let codex_cfg = codex::codex_home().join("config.toml");
        let codex_state = std::fs::read_to_string(&codex_cfg)
            .ok()
            .and_then(|t| codex::skill_enabled_in_config(&t, &skill_md));
        let mut claude_state = None;
        for l in claude::settings_layers(None) {
            if let Some(v) = l
                .json
                .as_ref()
                .and_then(|j| j.get("skillOverrides"))
                .and_then(|o| o.get(name))
                .and_then(Value::as_str)
            {
                claude_state = Some(v.to_string());
            }
        }
        Ok(json!({
            "codex": { "configured": codex_state, "label": match codex_state { Some(false) => tr!("無効（config.toml）", "Disabled (config.toml)"), Some(true) => tr!("有効（config.toml）", "Enabled (config.toml)"), None => tr!("既定（有効）", "Default (enabled)") } },
            "claudeCode": { "override": claude_state, "label": match claude_state.as_deref() { Some("off") => tr!("無効（skillOverrides）", "Disabled (skillOverrides)"), Some(x) => x, None => tr!("既定（有効）", "Default (enabled)") } },
        }))
    }

    // ---- 配置 ----

    fn skill_target_dir(
        &self,
        adapter: Adapter,
        target: &str,
        project_id: Option<&str>,
        name: &str,
    ) -> Result<PathBuf> {
        if name.is_empty() || name.contains('/') || name.starts_with('.') || name == "synced" {
            return Err(AppError::validation(tr!(
                "スキル名が配置に使えません",
                "The skill name can't be used for deployment"
            )));
        }
        let base = match (adapter, target) {
            (Adapter::ClaudeCode, "personal") => claude::config_dir().join("skills"),
            (Adapter::Codex, "personal") => crate::adapters::probe::home().join(".agents/skills"),
            (_, "project") => {
                let pid = project_id.ok_or_else(|| {
                    AppError::validation(tr!("プロジェクトを選択してください", "Choose a project"))
                })?;
                let root = self.project_folder(pid)?;
                match adapter {
                    Adapter::ClaudeCode => root.join(".claude/skills"),
                    Adapter::Codex => root.join(".agents/skills"),
                }
            }
            _ => {
                return Err(AppError::validation(tr!(
                    "配置先が不正です",
                    "Invalid deployment target"
                )));
            }
        };
        Ok(base.join(name))
    }

    pub fn skill_deploy_plan(
        &self,
        id: &str,
        adapter: Adapter,
        target: &str,
        project_id: Option<&str>,
    ) -> Result<Value> {
        let s = self.skill_get(id)?;
        if !s["archivedAt"].is_null() {
            return Err(AppError::validation(tr!(
                "アーカイブしたスキルは配置できません。先に「戻す」を押してください",
                "An archived skill can't be deployed. Restore it first"
            )));
        }
        let name = s["check"]["name"]
            .as_str()
            .or(s["name"].as_str())
            .unwrap_or("")
            .to_string();
        let dest = self.skill_target_dir(adapter, target, project_id, &name)?;
        let src = PathBuf::from(s["bundleDir"].as_str().unwrap_or(""));
        if dest == src || filesystem::is_within(&src, &dest) || filesystem::is_within(&dest, &src) {
            return Err(AppError::validation(tr!(
                "配置元と配置先が同じです",
                "The source and target are the same"
            )));
        }
        let errors: Vec<&Value> = s["check"]["diagnostics"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|d| {
                        d["severity"] == "error"
                            && (d["adapter"].is_null() || d["adapter"] == adapter.as_str())
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !errors.is_empty() {
            return Err(AppError::validation(trf!(
                "構造チェックのエラーを解消してください: {}",
                "Fix the structure check errors: {}",
                errors[0]["message"].as_str().unwrap_or("")
            )));
        }
        // 既存の配置先：yokeが配置したもの（manifest一致）なら更新、それ以外は衝突
        let mut replace_hash: Option<String> = None;
        if dest.exists() {
            let cur = filesystem::walk_bundle(&dest, MAX_BUNDLE_FILES)
                .map(|e| filesystem::bundle_hash(&e))
                .ok();
            let ours: Option<String> = self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT json_extract(manifest_json,'$.bundleHash') FROM deployments WHERE artifact_kind='skill' AND target_path=?1 AND state IN ('deployed','outdated') ORDER BY updated_at DESC LIMIT 1",
                    [dest.to_string_lossy()],
                    |r| r.get(0),
                )
                .optional()?)
            })?;
            match (cur, ours) {
                (Some(c), Some(o)) if c == o => replace_hash = Some(c),
                (Some(_), Some(_)) => {
                    return Err(AppError::conflict(tr!(
                        "配置先のコピーが外部で変更されています。上書きしません",
                        "The deployed copy was changed externally. It won't be overwritten"
                    )));
                }
                _ => {
                    return Err(AppError::conflict(tr!(
                        "同名のスキルが配置先に既にあります（yokeが配置したものではありません）。上書きしません",
                        "A skill with the same name already exists at the target (not deployed by yoke). It won't be overwritten"
                    )));
                }
            }
        }
        let files: Vec<Value> = s["files"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|f| f["symlink"] != true)
            .collect();
        let compat = s["check"]["compatibility"]
            .as_array()
            .and_then(|a| a.iter().find(|c| c["adapter"] == adapter.as_str()).cloned());
        let plan = json!({ "skillId": id, "revision": s["revision"], "src": src.to_string_lossy(), "dest": dest.to_string_lossy(), "adapter": adapter.as_str(),
            "target": target, "projectId": project_id, "replaceHash": replace_hash, "sourceHash": s["currentHash"] });
        let plan_id = save_plan(self, "skill_deploy", &plan, 15)?;
        Ok(json!({
            "planId": plan_id, "dest": dest.to_string_lossy(), "destDisplay": display_path(&dest), "replace": replace_hash.is_some(), "files": files, "compatibility": compat,
            "timing": match adapter {
                Adapter::ClaudeCode => tr!("Claude Codeはスキルのフォルダの変更を監視しています。表示されない場合は /reload-skills または再起動してください", "Claude Code watches the skills folder. If it doesn't appear, use /reload-skills or restart"),
                Adapter::Codex => tr!("Codexはスキルの変更を自動検出します。反映されない場合はCodexを再起動してください", "Codex detects skill changes automatically. If it doesn't take effect, restart Codex"),
            },
            "notes": [tr!("symlinkは配置しません", "Symlinks aren't deployed"), tr!("配置はコピーです。原本（配置元）は変更しません", "Deployment makes a copy. The original isn't changed"), tr!("配置しても、モデルがそのスキルを選ぶ・従うことの保証ではありません", "Deploying doesn't guarantee that the model chooses or follows the skill")],
        }))
    }

    pub fn skill_deploy_apply(&self, plan_id: &str) -> Result<Value> {
        let plan = take_plan(self, plan_id, "skill_deploy")?;
        let src = PathBuf::from(plan["src"].as_str().unwrap_or(""));
        let dest = PathBuf::from(plan["dest"].as_str().unwrap_or(""));
        let entries: Vec<BundleEntry> = filesystem::walk_bundle(&src, MAX_BUNDLE_FILES)?
            .into_iter()
            .filter(|e| !e.is_symlink)
            .collect();
        if Some(filesystem::bundle_hash(&filesystem::walk_bundle(&src, MAX_BUNDLE_FILES)?).as_str())
            != plan["sourceHash"].as_str()
        {
            return Err(AppError::conflict(tr!(
                "計画後に配置元が変更されました。もう一度プレビューしてください",
                "The source changed after planning. Preview again"
            )));
        }
        let parent = dest.parent().ok_or_else(|| {
            AppError::validation(tr!("配置先が不正です", "Invalid deployment target"))
        })?;
        std::fs::create_dir_all(parent)?;
        let staged = parent.join(format!(".yoke-stage-{}", uuid::Uuid::new_v4().simple()));
        filesystem::copy_bundle(&src, &staged, &entries)?;
        // 置換は：現在のコピーがmanifest一致であることを再確認→退避→rename
        if dest.exists() {
            let cur = filesystem::walk_bundle(&dest, MAX_BUNDLE_FILES)
                .map(|e| filesystem::bundle_hash(&e))
                .ok();
            if cur.as_deref() != plan["replaceHash"].as_str() {
                let _ = std::fs::remove_dir_all(&staged);
                return Err(AppError::conflict(tr!(
                    "配置先が計画後に変更されました。上書きしません",
                    "The target changed after planning. It won't be overwritten"
                )));
            }
            let trash = self.paths.skills.join("_replaced").join(new_id("old"));
            std::fs::create_dir_all(trash.parent().unwrap())?;
            if let Err(e) = std::fs::rename(&dest, &trash) {
                let _ = std::fs::remove_dir_all(&staged);
                return Err(e.into());
            }
        }
        if let Err(e) = std::fs::rename(&staged, &dest) {
            let _ = std::fs::remove_dir_all(&staged);
            return Err(AppError::new(
                ErrorCode::Io,
                trf!("配置できませんでした: {e}", "Couldn't deploy: {e}"),
            ));
        }
        let deployed = filesystem::walk_bundle(&dest, MAX_BUNDLE_FILES)?;
        let now = now_str();
        let dep_id = new_id("dep");
        self.db.tx(|tx| {
            tx.execute("UPDATE deployments SET state='outdated', updated_at=?2 WHERE artifact_kind='skill' AND target_path=?1 AND state='deployed'", params![dest.to_string_lossy(), now])?;
            tx.execute(
                "INSERT INTO deployments(id, artifact_kind, artifact_id, artifact_revision, adapter, method, target_path, target_scope_json, state, result_hash, manifest_json, created_at, updated_at)
                 VALUES(?1,'skill',?2,?3,?4,'copy',?5,?6,'deployed',?7,?8,?9,?9)",
                params![dep_id, plan["skillId"].as_str(), plan["revision"].as_i64(), plan["adapter"].as_str(), dest.to_string_lossy(),
                    json!({ "kind": plan["target"], "projectId": plan["projectId"] }).to_string(), filesystem::bundle_hash(&deployed), manifest(&deployed).to_string(), now],
            )?;
            Ok(())
        })?;
        self.emit("skills", plan["skillId"].as_str());
        Ok(json!({ "deploymentId": dep_id, "dest": display_path(&dest) }))
    }

    /// 配置コピーを探索対象から外す（削除ではなくアプリ管理領域へ移動）。外部変更があれば何もしない。
    pub fn skill_undeploy(&self, deployment_id: &str) -> Result<Value> {
        let (target, manifest_s, skill_id): (String, Option<String>, String) = self.db.with(|c| {
            c.query_row(
                "SELECT target_path, manifest_json, artifact_id FROM deployments WHERE id=?1 AND artifact_kind='skill' AND state IN ('deployed','outdated')",
                [deployment_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| AppError::not_found(tr!("配置記録が見つかりません", "The deployment record was not found")))
        })?;
        let expected = manifest_s
            .and_then(|m| serde_json::from_str::<Value>(&m).ok())
            .and_then(|m| m["bundleHash"].as_str().map(str::to_string));
        let dest = PathBuf::from(&target);
        if dest.exists() {
            let cur = filesystem::walk_bundle(&dest, MAX_BUNDLE_FILES)
                .map(|e| filesystem::bundle_hash(&e))
                .ok();
            if cur != expected {
                self.db.with(|c| {
                    Ok(c.execute(
                        "UPDATE deployments SET state='conflict', updated_at=?2 WHERE id=?1",
                        params![deployment_id, now_str()],
                    )?)
                })?;
                return Err(AppError::conflict(tr!(
                    "配置先のコピーが外部で変更されているため、外しません",
                    "Not undeployed because the copy was changed externally"
                )));
            }
            let parked = self.paths.skills.join("_undeployed").join(deployment_id);
            std::fs::create_dir_all(parked.parent().unwrap())?;
            std::fs::rename(&dest, &parked)?;
        }
        self.db.with(|c| Ok(c.execute("UPDATE deployments SET state='outdated', evidence_json=?2, updated_at=?3 WHERE id=?1", params![deployment_id, json!({ "undeployed": true }).to_string(), now_str()])?))?;
        self.emit("skills", Some(&skill_id));
        Ok(json!({ "undeployed": true, "originalKept": true }))
    }

    /// CLIの設定による有効/無効の計画（Codex: config.toml [[skills.config]]、Claude: skillOverrides）。
    pub fn skill_toggle_plan(
        &self,
        id: &str,
        adapter: Adapter,
        enabled: bool,
        project_id: Option<&str>,
    ) -> Result<Value> {
        let s = self.skill_get(id)?;
        let dir = PathBuf::from(s["bundleDir"].as_str().unwrap_or(""));
        let name = s["name"].as_str().unwrap_or("").to_string();
        let (target, original, new, notes): (
            PathBuf,
            Option<filesystem::FileSnapshot>,
            String,
            Vec<&str>,
        ) = match adapter {
            Adapter::Codex => {
                let target = codex::codex_home().join("config.toml");
                let snap = filesystem::read_snapshot(&target).map_err(|e| {
                    AppError::io(trf!(
                        "config.tomlを読めません: {e}",
                        "Can't read config.toml: {e}"
                    ))
                })?;
                let text = snap
                    .as_ref()
                    .map(|s| String::from_utf8_lossy(&s.bytes).to_string())
                    .unwrap_or_default();
                let new = codex::config_with_skill_enabled(
                    &text,
                    &dir.join("SKILL.md").to_string_lossy(),
                    enabled,
                )
                .map_err(AppError::validation)?;
                (
                    target,
                    snap,
                    new,
                    vec![
                        tr!(
                            "[[skills.config]]のpath指定でこのスキルだけを切り替えます。コメントと他の設定は保持します",
                            "Toggles only this skill by path in [[skills.config]]. Comments and other settings are kept"
                        ),
                        tr!(
                            "設定変更後はCodexの再起動が必要です",
                            "Restart Codex after changing settings"
                        ),
                    ],
                )
            }
            Adapter::ClaudeCode => {
                let target = match project_id {
                    Some(pid) => self
                        .project_folder(pid)?
                        .join(".claude/settings.local.json"),
                    None => claude::config_dir().join("settings.json"),
                };
                let snap = filesystem::read_snapshot(&target).map_err(|e| {
                    AppError::io(trf!(
                        "設定を読めません: {e}",
                        "Can't read the settings: {e}"
                    ))
                })?;
                let mut v: Value = match &snap {
                    Some(s) => serde_json::from_slice(&s.bytes).map_err(|_| {
                        AppError::validation(tr!(
                            "設定ファイルがJSONとして解釈できないため変更しません",
                            "Not changed because the settings file isn't valid JSON"
                        ))
                    })?,
                    None => json!({}),
                };
                let obj = v.as_object_mut().ok_or_else(|| {
                    AppError::validation(tr!(
                        "設定ファイルの形式が不正です",
                        "Invalid settings file format"
                    ))
                })?;
                let ov = obj.entry("skillOverrides").or_insert_with(|| json!({}));
                let ov = ov.as_object_mut().ok_or_else(|| {
                    AppError::validation(tr!(
                        "skillOverridesがオブジェクトではありません",
                        "skillOverrides is not an object"
                    ))
                })?;
                if enabled {
                    ov.remove(&name);
                } else {
                    ov.insert(name.clone(), json!("off"));
                }
                if ov.is_empty() {
                    obj.remove("skillOverrides");
                }
                let mut new = serde_json::to_string_pretty(&v)?;
                new.push('\n');
                (
                    target,
                    snap,
                    new,
                    vec![
                        tr!(
                            "skillOverridesでこのスキル名だけを切り替えます（プラグインのスキルには適用されません）",
                            "Toggles only this skill name in skillOverrides (doesn't apply to plugin skills)"
                        ),
                        tr!(
                            "JSONを整形し直すため、空白や改行の位置が変わる場合があります。差分を確認してください",
                            "The JSON is reformatted, so whitespace and line breaks may change. Check the diff"
                        ),
                    ],
                )
            }
        };
        let old_text = original
            .as_ref()
            .map(|s| String::from_utf8_lossy(&s.bytes).to_string())
            .unwrap_or_default();
        let plan = json!({ "target": target.to_string_lossy(), "expectedHash": original.as_ref().map(|s| s.hash.clone()), "content": new, "skillId": id, "adapter": adapter.as_str(), "enabled": enabled });
        let plan_id = save_plan(self, "skill_toggle", &plan, 15)?;
        Ok(
            json!({ "planId": plan_id, "target": display_path(&target), "diff": line_diff(&old_text, &new, 2000), "notes": notes, "originalKept": true }),
        )
    }

    pub fn skill_toggle_apply(&self, plan_id: &str) -> Result<Value> {
        let plan = take_plan(self, plan_id, "skill_toggle")?;
        let target = PathBuf::from(plan["target"].as_str().unwrap_or(""));
        let exp = match plan["expectedHash"].as_str() {
            Some(h) => Expected::Hash(h.into()),
            None => Expected::Absent,
        };
        if let Some(p) = target.parent() {
            std::fs::create_dir_all(p)?;
        }
        match filesystem::atomic_write(
            &target,
            plan["content"].as_str().unwrap_or("").as_bytes(),
            &exp,
        ) {
            Ok(_) => {}
            Err(WriteError::Conflict { .. }) => {
                return Err(AppError::conflict(tr!(
                    "計画後に設定ファイルが変更されました。もう一度プレビューしてください",
                    "The settings file changed after planning. Preview again"
                )));
            }
            Err(WriteError::Io(e)) => {
                return Err(AppError::io(trf!(
                    "書き込めませんでした。設定は変更されていません（{e}）",
                    "Couldn't write. The settings are unchanged ({e})"
                )));
            }
        }
        self.emit("skills", plan["skillId"].as_str());
        Ok(json!({ "applied": true, "enabled": plan["enabled"] }))
    }

    /// エージェントに紐づけたスキルを、そのセッションだけのClaude Codeのプラグイン（`--plugin-dir`）にまとめる（DEC-20261128-agent-skills-per-session）。
    /// 現在の版をコピーする（symlink・ルート外は含めない）。見つからない・名前が重なるスキルは入れない。
    /// CLIのスキルのフォルダ・設定・リポジトリには書かない。入れたスキルの名前を返す（空ならフォルダを作らない）。
    pub(crate) fn build_session_skill_plugin(
        &self,
        dir: &Path,
        skill_ids: &[String],
        knowledge_skills: &[(String, String)],
        agent_name: Option<&str>,
    ) -> Result<Vec<String>> {
        let mut names: Vec<String> = vec![];
        // 必要なときだけ渡す知識（DEC-20261205-layered-knowledge）：SKILL.md だけのスキル
        for (name, md) in knowledge_skills {
            if names.contains(name) {
                continue;
            }
            filesystem::write_private(
                &dir.join("skills").join(name).join("SKILL.md"),
                md.as_bytes(),
            )?;
            names.push(name.clone());
        }
        for sid in skill_ids {
            let Ok(s) = self.skill_row(sid) else { continue };
            if s["archivedAt"].is_string() {
                continue;
            }
            let Ok(src) = self.skill_bundle_dir(&s) else {
                continue;
            };
            let Ok((entries, check, _)) = check_dir(&src) else {
                continue;
            };
            let name = check
                .name
                .clone()
                .or_else(|| s["name"].as_str().map(str::to_string))
                .unwrap_or_default();
            if name.is_empty()
                || name.contains('/')
                || name.starts_with('.')
                || names.contains(&name)
            {
                continue;
            }
            let safe: Vec<BundleEntry> = entries
                .into_iter()
                .filter(|e| !e.is_symlink && !e.escapes_root)
                .collect();
            filesystem::copy_bundle(&src, &dir.join("skills").join(&name), &safe)?;
            names.push(name);
        }
        if !names.is_empty() {
            let manifest = json!({
                "name": SESSION_PLUGIN_NAME,
                "version": "0.0.0",
                "description": match agent_name {
                    Some(a) => trf!("yoke のエージェント「{a}」に紐づけたスキル（このセッションだけ）", "Skills linked to yoke agent “{a}” (this session only)"),
                    None => tr!("yoke のエージェントに紐づけたスキル（このセッションだけ）", "Skills linked to a yoke agent (this session only)").to_string(),
                },
            });
            filesystem::write_private(
                &dir.join(".claude-plugin/plugin.json"),
                serde_json::to_string_pretty(&manifest)?.as_bytes(),
            )?;
        }
        Ok(names)
    }

    /// 公式イベント（hookのSkillツール）で根拠がある呼出だけを記録する。版は呼出時点で確認できた場合のみ。
    pub(crate) fn record_skill_invocation(
        &self,
        run_id: &str,
        name: &str,
        call_id: Option<&str>,
        source: &str,
    ) -> Result<()> {
        // セッション専用のプラグインのスキルは `yoke-agent:<名前>` で呼ばれる（DEC-20261128-agent-skills-per-session）。名前で照らすときは外す（DEC-20261205-unused-skill-notice）
        let bare = name
            .strip_prefix(&format!("{SESSION_PLUGIN_NAME}:"))
            .unwrap_or(name);
        let candidates: Vec<(String, String, i64, String)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id, canonical_directory, revision, content_hash FROM skills WHERE name=?1 AND archived_at IS NULL")?;
            let v = st.query_map([bare], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        // yokeが配置したコピーが手つかずなら、その配置の版を採用
        let deployed: Option<(String, i64, String, String)> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT d.artifact_id, d.artifact_revision, d.target_path, json_extract(d.manifest_json,'$.bundleHash') FROM deployments d JOIN skills k ON k.id=d.artifact_id
                 WHERE d.artifact_kind='skill' AND d.state='deployed' AND d.adapter='claude_code' AND k.name=?1 ORDER BY d.updated_at DESC LIMIT 1",
                [bare],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?)
        })?;
        let mut skill_id = None;
        let mut revision = None;
        if let Some((sid, rev, path, hash)) = deployed {
            let cur = filesystem::walk_bundle(Path::new(&path), MAX_BUNDLE_FILES)
                .ok()
                .map(|e| filesystem::bundle_hash(&e));
            skill_id = Some(sid);
            if cur.as_deref() == Some(hash.as_str()) {
                revision = Some(rev);
            }
        } else if candidates.len() == 1 {
            let (sid, dir, rev, hash) = &candidates[0];
            skill_id = Some(sid.clone());
            let cur = filesystem::walk_bundle(Path::new(dir), MAX_BUNDLE_FILES)
                .ok()
                .map(|e| filesystem::bundle_hash(&e));
            if cur.as_deref() == Some(hash.as_str()) {
                revision = Some(*rev);
            }
        }
        let now = now_str();
        let n = self.db.with(|c| {
            Ok(c.execute(
                "INSERT OR IGNORE INTO skill_invocations(id, run_id, skill_id, skill_name, skill_revision, native_call_id, source, observed_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![new_id("inv"), run_id, skill_id, name, revision, call_id, source, now],
            )?)
        })?;
        if n > 0 {
            if let Ok(ctx) = self.run_ctx(run_id) {
                let t = crate::util::now();
                let ev = crate::domain::event::EventBuilder {
                    source: crate::domain::event::EventSource { adapter: SourceAdapter::ClaudeCode, channel: Channel::Hook, stream_id: run_id.into(), epoch: run_id.into(), sequence: None },
                    scope: crate::domain::event::EventScope { kind: ScopeKind::Run, id: run_id.into(), project_id: Some(ctx.project_id), task_id: Some(ctx.task_id), run_id: Some(run_id.into()) },
                }
                .build(
                    &new_id("evt"),
                    &format!("skill:{run_id}:{}", call_id.map(str::to_string).unwrap_or_else(|| sha256_hex(format!("{name}{now}").as_bytes()))),
                    EventType::SkillInvoked,
                    &t,
                    &t,
                    Quality::Reported,
                    json!({ "skillId": skill_id.clone().unwrap_or_else(|| format!("name:{name}")), "revision": revision.map(|r| r.to_string()), "nativeCallId": call_id }),
                );
                let _ = self.ingest_value(&ev, None);
            }
            self.emit("skills", skill_id.as_deref());
        }
        Ok(())
    }
}
