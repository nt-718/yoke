//! メモリ・ルール。原本はmanaged（アプリ管理Markdown）かnative_reference（既存ファイル）のどちらか一方。
//! 保存はhash条件付き・原子的。外部編集を検知し、競合時は保存を止めて3者比較へ。
//! 反映（Deployment）は別操作で、managed blockだけを書き換える。生成だけで読込済みにしない。

use super::{Core, query_json, query_one_json, save_plan, take_plan};
use crate::adapters::filesystem::{self, Expected, WriteError};
use crate::adapters::{claude, codex};
use crate::domain::knowledge_layers as layers;
use crate::domain::knowledge_presets;
use crate::domain::managed_block;
use crate::domain::textdiff::line_diff;
use crate::domain::types::*;
use crate::error::{AppError, ErrorCode, Result};
use crate::util::{display_path, new_id, now_str, sha256_hex};
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

const ITEM_COLS: &str = "k.id, k.kind, k.title, k.scope_kind, k.scope_id, k.source_kind, k.source_path, k.source_reference, k.adapter_hint, k.read_only,
    k.verification_status, k.tags_json, k.content_hash, k.file_mtime, k.external_change, k.revision, k.created_at, k.updated_at, k.archived_at,
    k.auto_apply, k.delivery, k.use_when";

fn conflict_err(current: Option<String>) -> AppError {
    let mut e = AppError::conflict(tr!(
        "他の操作でファイルが更新されています。現在の内容と編集案を比較してください",
        "The file was updated by another operation. Compare the current content with your edits"
    ));
    e.detail_id = current;
    e
}

fn fts_update(
    tx: &Transaction,
    fts: bool,
    id: &str,
    title: &str,
    body: &str,
    tags: &str,
) -> Result<()> {
    if fts {
        tx.execute("DELETE FROM knowledge_fts WHERE item_id=?1", [id])?;
        tx.execute(
            "INSERT INTO knowledge_fts(item_id, title, body, tags) VALUES(?1,?2,?3,?4)",
            params![id, title, body, tags],
        )?;
    }
    Ok(())
}

impl Core {
    fn item_path(&self, item: &Value) -> PathBuf {
        PathBuf::from(item["sourcePath"].as_str().unwrap_or(""))
    }

    pub fn knowledge_list(&self, filter: &Value) -> Result<Vec<Value>> {
        let kind = filter.get("kind").and_then(Value::as_str);
        let scope = filter.get("scopeKind").and_then(Value::as_str);
        let scope_id = filter.get("scopeId").and_then(Value::as_str);
        let tag = filter.get("tag").and_then(Value::as_str);
        let status = filter.get("verificationStatus").and_then(Value::as_str);
        let archived = filter
            .get("includeArchived")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let q = filter
            .get("q")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let fts = self.db.fts5;
        self.db.with(|c| {
            let (search_sql, q_param) = match q {
                Some(q) if fts && q.chars().count() >= 3 => (
                    "AND k.id IN (SELECT item_id FROM knowledge_fts WHERE knowledge_fts MATCH ?7)",
                    Some(format!("\"{}\"", q.replace('"', "\"\""))),
                ),
                Some(q) => ("AND (k.title LIKE ?7 ESCAPE '\\' OR k.tags_json LIKE ?7 ESCAPE '\\')", Some(format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))),
                None => ("AND (?7 IS NULL)", None),
            };
            let sql = format!(
                "SELECT {ITEM_COLS},
                   (SELECT count(*) FROM deployments d WHERE d.artifact_kind='knowledge' AND d.artifact_id=k.id AND d.state IN ('deployed','read_confirmed')) AS deployments
                 FROM knowledge_items k
                 WHERE (?1 IS NULL OR k.kind=?1) AND (?2 IS NULL OR k.scope_kind=?2) AND (?3 IS NULL OR k.scope_id=?3)
                   AND (?4 IS NULL OR EXISTS(SELECT 1 FROM json_each(k.tags_json) WHERE value=?4)) AND (?5 IS NULL OR k.verification_status=?5)
                   AND (?6 OR k.archived_at IS NULL) {search_sql}
                 ORDER BY k.archived_at IS NOT NULL, k.updated_at DESC LIMIT 2000"
            );
            let mut rows = query_json(c, &sql, params![kind, scope, scope_id, tag, status, archived, q_param])?;
            for r in rows.iter_mut() {
                r["sourceDisplay"] = json!(display_path(Path::new(r["sourcePath"].as_str().unwrap_or(""))));
            }
            Ok(rows)
        })
    }

    /// 「常に渡す」にした知識（id, 範囲）。個人・このプロジェクト・このタスクの範囲だけ。アーカイブは除く（DEC-20261205-layered-knowledge）
    pub(crate) fn auto_knowledge(
        &self,
        project_id: &str,
        task_id: &str,
    ) -> Result<Vec<(String, String)>> {
        self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id, scope_kind FROM knowledge_items WHERE auto_apply=1 AND archived_at IS NULL
                   AND (scope_kind='personal' OR (scope_kind='project' AND scope_id=?1) OR (scope_kind='task' AND scope_id=?2))
                 ORDER BY created_at, id",
            )?;
            let v = st
                .query_map(params![project_id, task_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })
    }

    pub fn knowledge_get(&self, id: &str) -> Result<Value> {
        let mut item = self
            .db
            .with(|c| {
                query_one_json(
                    c,
                    &format!("SELECT {ITEM_COLS} FROM knowledge_items k WHERE k.id=?1"),
                    [id],
                )
            })?
            .ok_or_else(|| AppError::not_found(tr!("項目が見つかりません", "Item not found")))?;
        let path = self.item_path(&item);
        match filesystem::read_snapshot(&path) {
            Ok(Some(s)) => {
                item["body"] = json!(String::from_utf8_lossy(&s.bytes).to_string());
                item["fileHash"] = json!(s.hash);
                item["fileExists"] = json!(true);
                item["inSync"] = json!(s.hash == item["contentHash"].as_str().unwrap_or(""));
            }
            Ok(None) => {
                item["body"] = Value::Null;
                item["fileExists"] = json!(false);
                item["inSync"] = json!(false);
            }
            Err(e) => {
                return Err(AppError::io(trf!(
                    "ファイルを読めません: {e}",
                    "Can't read the file: {e}"
                )));
            }
        }
        item["sourceDisplay"] = json!(display_path(&path));
        item["deployments"] = json!(self.deployment_list(Some(id))?);
        Ok(item)
    }

    /// 作成・編集。本文を変える場合はexpectedHash（現在のファイルhash）が必須。
    pub fn knowledge_save(&self, req: &Value) -> Result<Value> {
        let title = req
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if title.is_empty() || title.chars().count() > 200 {
            return Err(AppError::validation(tr!(
                "タイトルは1〜200文字で入力してください",
                "The title must be 1–200 characters"
            )));
        }
        let body = req.get("body").and_then(Value::as_str);
        if body.is_some_and(|b| b.len() > filesystem::MAX_TEXT_FILE as usize) {
            return Err(AppError::validation(tr!(
                "本文が大きすぎます",
                "The body is too large"
            )));
        }
        let tags = super::projects::normalize_tags(req.get("tags").unwrap_or(&json!([])))?;
        let tags_s = serde_json::to_string(&tags)?;
        let verification = VerificationStatus::parse(
            req.get("verificationStatus")
                .and_then(Value::as_str)
                .unwrap_or("draft"),
        )
        .ok_or_else(|| {
            AppError::validation(tr!("確認状態が不正です", "Invalid verification status"))
        })?;
        let scope_kind = KnowledgeScope::parse(
            req.get("scopeKind")
                .and_then(Value::as_str)
                .unwrap_or("project"),
        )
        .ok_or_else(|| AppError::validation(tr!("適用範囲が不正です", "Invalid scope")))?;
        let scope_id = req
            .get("scopeId")
            .and_then(Value::as_str)
            .map(str::to_string);
        if (scope_kind == KnowledgeScope::Personal) != scope_id.is_none() {
            return Err(AppError::validation(tr!(
                "個人スコープ以外は対象（プロジェクト/タスク）の指定が必要です",
                "A target (project or task) is required unless the scope is personal"
            )));
        }
        let source_ref = req
            .get("sourceReference")
            .and_then(Value::as_str)
            .map(str::to_string);
        // 常に渡す・渡し方・使う場面（DEC-20261205-layered-knowledge）。更新でキーがなければ今の値のまま
        let auto_apply = req.get("autoApply").and_then(Value::as_bool);
        let delivery = match req.get("delivery").and_then(Value::as_str) {
            None => None,
            Some(d @ (layers::DELIVERY_ALWAYS | layers::DELIVERY_ON_DEMAND)) => Some(d.to_string()),
            Some(_) => {
                return Err(AppError::validation(tr!(
                    "渡し方は always か on_demand で指定してください",
                    "delivery must be always or on_demand"
                )));
            }
        };
        let use_when: Option<Option<String>> = match req.get("useWhen") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(Value::String(w)) => {
                Some(Some(layers::normalize_use_when(w).ok_or_else(|| {
                    AppError::validation(trf!(
                        "使う場面は{}文字までです",
                        "When to use can be up to {} characters",
                        layers::USE_WHEN_MAX
                    ))
                })?))
                .map(|o| o.filter(|w| !w.is_empty()))
            }
            Some(_) => {
                return Err(AppError::validation(tr!(
                    "使う場面は文字で指定してください",
                    "When to use must be text"
                )));
            }
        };
        let now = now_str();
        let fts = self.db.fts5;
        match req.get("id").and_then(Value::as_str) {
            None => {
                let kind = KnowledgeKind::parse(
                    req.get("kind").and_then(Value::as_str).unwrap_or("memory"),
                )
                .ok_or_else(|| AppError::validation(tr!("種類が不正です", "Invalid kind")))?;
                if kind == KnowledgeKind::NativeAutoMemory {
                    return Err(AppError::validation(tr!(
                        "ネイティブ自動メモリはCLIが作成するものです。既存ファイルの参照として登録してください",
                        "Native auto memory is created by the CLI. Register it as a reference to an existing file"
                    )));
                }
                let body = body.unwrap_or("");
                let id = new_id("kn");
                let path = self.paths.knowledge.join(format!("{id}.md"));
                let hash = match filesystem::atomic_write(&path, body.as_bytes(), &Expected::Absent)
                {
                    Ok(h) => h,
                    Err(WriteError::Conflict { .. }) => {
                        return Err(AppError::conflict(tr!(
                            "同じIDのファイルが既に存在します",
                            "A file with the same ID already exists"
                        )));
                    }
                    Err(WriteError::Io(e)) => return Err(e.into()),
                };
                let mtime = std::fs::metadata(&path)
                    .ok()
                    .and_then(|m| filesystem::mtime_str(&m));
                self.db.tx(|tx| {
                    tx.execute(
                        "INSERT INTO knowledge_items(id, kind, title, scope_kind, scope_id, source_kind, source_path, source_reference, verification_status, tags_json, content_hash, file_mtime, revision, created_at, updated_at, auto_apply, delivery, use_when)
                         VALUES(?1,?2,?3,?4,?5,'managed',?6,?7,?8,?9,?10,?11,1,?12,?12,?13,?14,?15)",
                        params![id, kind.as_str(), title, scope_kind.as_str(), scope_id, path.to_string_lossy(), source_ref, verification.as_str(), tags_s, hash, mtime, now,
                            auto_apply.unwrap_or(false), delivery.as_deref().unwrap_or(layers::DELIVERY_ALWAYS), use_when.clone().flatten()],
                    )?;
                    tx.execute(&format!(
"INSERT INTO knowledge_revisions(item_id, revision, title, body, content_hash, note, created_at) VALUES(?1,1,?2,?3,?4,'{}',?5)",
 tr!("作成", "Created")
), params![id, title, body, hash, now])?;
                    fts_update(tx, fts, &id, title, body, &tags_s)?;
                    Ok(())
                })?;
                self.emit("knowledge", Some(&id));
                self.knowledge_get(&id)
            }
            Some(id) => {
                let item = self.knowledge_get(id)?;
                if item["readOnly"] == true && body.is_some() {
                    return Err(AppError::validation(tr!(
                        "読取専用の項目です。編集する場合はアプリ管理のコピーを作成してください",
                        "This item is read-only. Create a managed copy to edit it"
                    )));
                }
                let expected_rev = req.get("expectedRevision").and_then(Value::as_i64);
                if expected_rev.is_some_and(|r| Some(r) != item["revision"].as_i64())
                    && body.is_none()
                {
                    return Err(AppError::conflict(tr!(
                        "他の操作で項目が更新されています。再読み込みしてください",
                        "The item was updated by another operation. Reload"
                    )));
                }
                let path = self.item_path(&item);
                let mut new_hash = item["contentHash"].as_str().unwrap_or("").to_string();
                let mut new_body: Option<String> = None;
                if let Some(b) = body
                    && item["body"].as_str() != Some(b)
                {
                    let expected =
                        req.get("expectedHash")
                            .and_then(Value::as_str)
                            .ok_or_else(|| {
                                AppError::validation(tr!(
                                    "expectedHashが必要です",
                                    "expectedHash is required"
                                ))
                            })?;
                    let journal = new_id("jr");
                    let target_hash = sha256_hex(b.as_bytes());
                    self.db.with(|c| {
                            c.execute(
                                "INSERT INTO write_journal(id, target_path, expected_hash, new_hash, entity_kind, entity_id, state, created_at) VALUES(?1,?2,?3,?4,'knowledge',?5,'pending',?6)",
                                params![journal, path.to_string_lossy(), expected, target_hash, id, now],
                            )?;
                            Ok(())
                        })?;
                    match filesystem::atomic_write(
                        &path,
                        b.as_bytes(),
                        &Expected::Hash(expected.to_string()),
                    ) {
                        Ok(h) => new_hash = h,
                        Err(WriteError::Conflict { current_hash }) => {
                            self.mark_journal(&journal, "rolled_back");
                            return Err(conflict_err(current_hash));
                        }
                        Err(WriteError::Io(e)) => {
                            self.mark_journal(&journal, "rolled_back");
                            return Err(AppError::io(trf!(
                                "保存できませんでした。元のファイルは変更されていません（{e}）",
                                "Couldn't save. The original file is unchanged ({e})"
                            )));
                        }
                    }
                    new_body = Some(b.to_string());
                    self.mark_journal(&journal, "committed");
                }
                let mtime = std::fs::metadata(&path)
                    .ok()
                    .and_then(|m| filesystem::mtime_str(&m));
                let body_for_rev = new_body
                    .clone()
                    .or_else(|| item["body"].as_str().map(str::to_string))
                    .unwrap_or_default();
                self.db.tx(|tx| {
                    tx.execute(
                        "UPDATE knowledge_items SET title=?2, scope_kind=?3, scope_id=?4, source_reference=?5, verification_status=?6, tags_json=?7, content_hash=?8, file_mtime=?9,
                           revision=revision+1, updated_at=?10, external_change=NULL,
                           auto_apply=COALESCE(?11, auto_apply), delivery=COALESCE(?12, delivery), use_when=CASE WHEN ?13 THEN ?14 ELSE use_when END WHERE id=?1",
                        params![id, title, scope_kind.as_str(), scope_id, source_ref, verification.as_str(), tags_s, new_hash, mtime, now,
                            auto_apply, delivery, use_when.is_some(), use_when.clone().flatten()],
                    )?;
                    let rev: i64 = tx.query_row("SELECT revision FROM knowledge_items WHERE id=?1", [id], |r| r.get(0))?;
                    tx.execute(
                        "INSERT INTO knowledge_revisions(item_id, revision, title, body, content_hash, note, created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                        params![id, rev, title, body_for_rev, new_hash, if new_body.is_some() { tr!("編集", "Edited") } else { tr!("メタデータ変更", "Metadata changed") }, now],
                    )?;
                    fts_update(tx, fts, id, title, &body_for_rev, &tags_s)?;
                    Ok(())
                })?;
                if new_body.is_some() {
                    self.mark_deployments_outdated(id)?;
                }
                self.emit("knowledge", Some(id));
                self.knowledge_get(id)
            }
        }
    }

    /// 最初から入れておくルール（DEC-20261226-default-doc-rules）を、固定のIDで入れる。起動時に呼ぶ。
    /// 題名と本文を直していないものは今の yoke の中身に合わせ、直したもの・アーカイブしたものは触らない。
    /// 「常に渡す」などの設定だけを変えたものは、設定を残して本文を合わせる。
    pub(crate) fn sync_default_rules(&self) -> Result<()> {
        let seeded: bool = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM knowledge_items WHERE substr(id, 1, length(?1))=?1)",
                [knowledge_presets::ID_PREFIX],
                |r| r.get(0),
            )?)
        })?;
        // 初めて入れるときだけ、前の版が入れた同じ内容のスキルを片付ける
        if !seeded && let Err(e) = self.retire_default_doc_skill() {
            log::warn!("retiring the default doc skill failed: {e:?}");
        }
        for p in knowledge_presets::presets() {
            self.sync_default_rule(&p)?;
        }
        Ok(())
    }

    fn sync_default_rule(&self, p: &knowledge_presets::Preset) -> Result<()> {
        struct Row {
            revision: i64,
            title: String,
            hash: String,
            use_when: Option<String>,
            tags: String,
            path: String,
            editable: bool,
        }
        // 最初の版と題名・本文が同じなら、まだ直していない
        let row: Option<Row> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT k.revision, k.title, k.content_hash, k.use_when, k.tags_json, k.source_path,
                    k.archived_at IS NULL AND EXISTS(SELECT 1 FROM knowledge_revisions r
                        WHERE r.item_id=k.id AND r.revision=1 AND r.title=k.title AND r.content_hash=k.content_hash)
                 FROM knowledge_items k WHERE k.id=?1",
                [p.id],
                |r| {
                    Ok(Row {
                        revision: r.get(0)?,
                        title: r.get(1)?,
                        hash: r.get(2)?,
                        use_when: r.get(3)?,
                        tags: r.get(4)?,
                        path: r.get(5)?,
                        editable: r.get(6)?,
                    })
                },
            )
            .optional()?)
        })?;
        if row.as_ref().is_some_and(|r| !r.editable) {
            return Ok(());
        }
        let path = match &row {
            Some(r) => PathBuf::from(&r.path),
            None => self.paths.knowledge.join(format!("{}.md", p.id)),
        };
        let next = sha256_hex(p.body.as_bytes());
        let on_disk = filesystem::current_hash(&path)?;
        // yoke の外でファイルを直してあれば、上書きしない（外部での変更として取り込まれる）
        if let (Some(r), Some(h)) = (&row, &on_disk)
            && *h != r.hash
            && *h != next
        {
            return Ok(());
        }
        // 使う場面とタグは、設定を一度でも変えていれば利用者のもの
        let (use_when, tags) = match &row {
            Some(r) if r.revision > 1 => (r.use_when.clone(), r.tags.clone()),
            _ => (
                Some(p.use_when.to_string()),
                json!([knowledge_presets::TAG]).to_string(),
            ),
        };
        if row.as_ref().is_some_and(|r| {
            on_disk.as_deref() == Some(next.as_str())
                && r.hash == next
                && r.title == p.title
                && r.use_when == use_when
                && r.tags == tags
        }) {
            return Ok(());
        }
        if on_disk.as_deref() != Some(next.as_str()) {
            let expected = on_disk.map_or(Expected::Absent, Expected::Hash);
            filesystem::atomic_write(&path, p.body.as_bytes(), &expected).map_err(|e| match e {
                WriteError::Conflict { current_hash } => conflict_err(current_hash),
                WriteError::Io(e) => e.into(),
            })?;
        }
        let mtime = std::fs::metadata(&path)
            .ok()
            .and_then(|m| filesystem::mtime_str(&m));
        let now = now_str();
        let fts = self.db.fts5;
        self.db.tx(|tx| {
            match &row {
                None => {
                    tx.execute(
                        "INSERT INTO knowledge_items(id, kind, title, scope_kind, source_kind, source_path, verification_status, tags_json, content_hash, file_mtime, revision, created_at, updated_at, auto_apply, delivery, use_when)
                         VALUES(?1,'rule',?2,'personal','managed',?3,'confirmed',?4,?5,?6,1,?7,?7,0,?8,?9)",
                        params![p.id, p.title, path.to_string_lossy(), tags, next, mtime, now, layers::DELIVERY_ON_DEMAND, use_when],
                    )?;
                    tx.execute(
                        "INSERT INTO knowledge_revisions(item_id, revision, title, body, content_hash, note, created_at) VALUES(?1,1,?2,?3,?4,?5,?6)",
                        params![p.id, p.title, p.body, next, tr!("最初から入っているルール", "Included with yoke"), now],
                    )?;
                }
                Some(r) => {
                    tx.execute(
                        "UPDATE knowledge_items SET title=?2, tags_json=?3, content_hash=?4, file_mtime=?5, use_when=?6, external_change=NULL, updated_at=?7 WHERE id=?1",
                        params![p.id, p.title, tags, next, mtime, use_when, now],
                    )?;
                    // 版は増やさない。入れたときの文のままの版だけを置き換え、利用者が書いた版は残す
                    tx.execute(
                        "UPDATE knowledge_revisions SET title=?2, body=?3, content_hash=?4 WHERE item_id=?1 AND title=?5 AND content_hash=?6",
                        params![p.id, p.title, p.body, next, r.title, r.hash],
                    )?;
                }
            }
            fts_update(tx, fts, p.id, p.title, &p.body, &tags)
        })?;
        // 配置してあるコピーは、編集したときと同じく古い版として扱う（配置し直すまで書き換えない）
        if row.is_some_and(|r| r.hash != next) {
            self.mark_deployments_outdated(p.id)?;
        }
        self.emit("knowledge", Some(p.id));
        Ok(())
    }

    fn mark_journal(&self, id: &str, state: &str) {
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE write_journal SET state=?2 WHERE id=?1",
                params![id, state],
            )?;
            Ok(())
        });
    }

    /// 起動時：書込途中で終了したjournalを確認する。ファイルが新しい内容なら外部変更検知で索引へ取り込む。
    pub(crate) fn recover_write_journal(&self) -> Result<()> {
        let rows: Vec<(String, String, String)> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id, target_path, new_hash FROM write_journal WHERE state='pending'",
            )?;
            let v = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        for (id, path, new_hash) in rows {
            let cur = filesystem::current_hash(Path::new(&path)).ok().flatten();
            self.mark_journal(
                &id,
                if cur.as_deref() == Some(new_hash.as_str()) {
                    "committed"
                } else {
                    "rolled_back"
                },
            );
        }
        let _ = self.scan_external_changes();
        Ok(())
    }

    /// 3者比較用：編集開始時の版（base）、現在のファイル（current）。編集案はUI側にある。
    pub fn knowledge_conflict(&self, id: &str, base_revision: i64) -> Result<Value> {
        let item = self.knowledge_get(id)?;
        let base: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT body FROM knowledge_revisions WHERE item_id=?1 AND revision=?2",
                params![id, base_revision],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        let current = item["body"].as_str().unwrap_or("").to_string();
        let base = base.unwrap_or_default();
        Ok(json!({
            "base": base, "current": current, "currentHash": item["fileHash"], "currentRevision": item["revision"],
            "baseToCurrent": line_diff(&base, &current, 3000),
        }))
    }

    pub fn knowledge_history(&self, id: &str) -> Result<Vec<Value>> {
        self.db.with(|c| query_json(c, "SELECT revision, title, content_hash, note, created_at, length(body) AS chars FROM knowledge_revisions WHERE item_id=?1 ORDER BY revision DESC", [id]))
    }

    pub fn knowledge_revision(&self, id: &str, revision: i64) -> Result<Value> {
        self.db
            .with(|c| query_one_json(c, "SELECT revision, title, body, content_hash, note, created_at FROM knowledge_revisions WHERE item_id=?1 AND revision=?2", params![id, revision]))?
            .ok_or_else(|| AppError::not_found(tr!("版が見つかりません", "Revision not found")))
    }

    /// 版への復元も新しい版として保存する（現在のhashを検証）。
    pub fn knowledge_restore(&self, id: &str, revision: i64, expected_hash: &str) -> Result<Value> {
        let rev = self.knowledge_revision(id, revision)?;
        let item = self.knowledge_get(id)?;
        self.knowledge_save(&json!({
            "id": id, "title": rev["title"], "body": rev["body"], "tags": item["tags"], "verificationStatus": item["verificationStatus"],
            "scopeKind": item["scopeKind"], "scopeId": item["scopeId"], "sourceReference": item["sourceReference"], "expectedHash": expected_hash,
        }))
    }

    /// アーカイブ（原本ファイルは削除しない。native参照の解除も同じ）。
    pub fn knowledge_archive(
        &self,
        id: &str,
        expected_revision: i64,
        archived: bool,
    ) -> Result<Value> {
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE knowledge_items SET archived_at=CASE WHEN ?3 THEN ?4 ELSE NULL END, revision=revision+1, updated_at=?4 WHERE id=?1 AND revision=?2",
                params![id, expected_revision, archived, now_str()],
            )?)
        })?;
        if n == 0 {
            return Err(AppError::conflict(tr!(
                "他の操作で項目が更新されています。再読み込みしてください",
                "The item was updated by another operation. Reload"
            )));
        }
        self.emit("knowledge", Some(id));
        Ok(json!({ "id": id, "archived": archived, "fileDeleted": false }))
    }

    /// 既存ファイルを参照として登録する（ネイティブのファイル選択で得たパス）。
    pub fn knowledge_register_native(&self, path: &Path, req: &Value) -> Result<Value> {
        let canonical = std::fs::canonicalize(path)
            .map_err(|_| AppError::validation(tr!("ファイルが見つかりません", "File not found")))?;
        if !canonical.is_file() {
            return Err(AppError::validation(tr!(
                "ファイルを選択してください",
                "Choose a file"
            )));
        }
        let snap = filesystem::read_snapshot(&canonical)
            .map_err(|e| AppError::io(trf!("読めません: {e}", "Can't read: {e}")))?
            .ok_or_else(|| {
                AppError::not_found(tr!("ファイルが見つかりません", "File not found"))
            })?;
        let body = String::from_utf8(snap.bytes).map_err(|_| {
            AppError::validation(tr!(
                "UTF-8のテキストファイルのみ登録できます",
                "Only UTF-8 text files can be registered"
            ))
        })?;
        let ps = canonical.to_string_lossy().to_string();
        let exists: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT id FROM knowledge_items WHERE source_path=?1 AND archived_at IS NULL",
                [&ps],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        if let Some(id) = exists {
            return self.knowledge_get(&id);
        }
        let kind = KnowledgeKind::parse(req.get("kind").and_then(Value::as_str).unwrap_or("rule"))
            .ok_or_else(|| AppError::validation(tr!("種類が不正です", "Invalid kind")))?;
        let scope_kind = KnowledgeScope::parse(
            req.get("scopeKind")
                .and_then(Value::as_str)
                .unwrap_or("project"),
        )
        .ok_or_else(|| AppError::validation(tr!("適用範囲が不正です", "Invalid scope")))?;
        let scope_id = req
            .get("scopeId")
            .and_then(Value::as_str)
            .map(str::to_string);
        if (scope_kind == KnowledgeScope::Personal) != scope_id.is_none() {
            return Err(AppError::validation(tr!(
                "適用範囲の指定が不正です",
                "Invalid scope"
            )));
        }
        let writable = std::fs::OpenOptions::new()
            .append(true)
            .open(&canonical)
            .is_ok();
        let read_only = !writable
            || req
                .get("readOnly")
                .and_then(Value::as_bool)
                .unwrap_or(kind == KnowledgeKind::NativeAutoMemory);
        let title = req
            .get("title")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| display_path(&canonical));
        let adapter = req
            .get("adapter")
            .and_then(Value::as_str)
            .and_then(Adapter::parse)
            .map(|a| a.as_str());
        let id = new_id("kn");
        let now = now_str();
        let tags = "[]".to_string();
        let fts = self.db.fts5;
        self.db.tx(|tx| {
            tx.execute(
                "INSERT INTO knowledge_items(id, kind, title, scope_kind, scope_id, source_kind, source_path, adapter_hint, read_only, verification_status, tags_json, content_hash, file_mtime, revision, created_at, updated_at)
                 VALUES(?1,?2,?3,?4,?5,'native_reference',?6,?7,?8,'needs_review',?9,?10,?11,1,?12,?12)",
                params![id, kind.as_str(), title, scope_kind.as_str(), scope_id, ps, adapter, read_only, tags, snap.hash, snap.mtime, now],
            )?;
            tx.execute(&format!(
"INSERT INTO knowledge_revisions(item_id, revision, title, body, content_hash, note, created_at) VALUES(?1,1,?2,?3,?4,'{}',?5)",
 tr!("既存ファイルを参照登録", "Registered a reference to an existing file")
), params![id, title, body, snap.hash, now])?;
            fts_update(tx, fts, &id, &title, &body, &tags)?;
            Ok(())
        })?;
        self.emit("knowledge", Some(&id));
        self.knowledge_get(&id)
    }

    /// native参照をアプリ管理のコピーへ複製する（原本は変更しない）。
    pub fn knowledge_copy_to_managed(&self, id: &str) -> Result<Value> {
        let item = self.knowledge_get(id)?;
        self.knowledge_save(&json!({
            "title": trf!("{}（コピー）", "{} (copy)", item["title"].as_str().unwrap_or("")), "body": item["body"], "kind": if item["kind"] == "native_auto_memory" { "memory" } else { item["kind"].as_str().unwrap_or("memory") },
            "scopeKind": item["scopeKind"], "scopeId": item["scopeId"], "tags": item["tags"], "sourceReference": format!("copied-from:{}", item["sourcePath"].as_str().unwrap_or("")),
        }))
    }

    pub fn knowledge_native_locations(&self, project_id: Option<&str>) -> Result<Vec<Value>> {
        let project = match project_id {
            Some(pid) => self.project_folder(pid).ok(),
            None => None,
        };
        let mut locs = claude::knowledge_locations(project.as_deref());
        locs.extend(codex::knowledge_locations(project.as_deref()));
        let mut out = vec![];
        for l in locs {
            let canonical = std::fs::canonicalize(&l.path)
                .ok()
                .map(|p| p.to_string_lossy().to_string());
            let registered: Option<String> = match &canonical {
                Some(cp) => self.db.with(|c| Ok(c.query_row("SELECT id FROM knowledge_items WHERE source_path=?1 AND archived_at IS NULL", [cp], |r| r.get(0)).optional()?))?,
                None => None,
            };
            let mut v = serde_json::to_value(&l)?;
            v["registeredId"] = json!(registered);
            out.push(v);
        }
        Ok(out)
    }

    /// 既知のネイティブ場所のファイルを登録する（候補リストにあるパスのみ）。
    pub fn knowledge_register_location(
        &self,
        project_id: Option<&str>,
        path: &str,
    ) -> Result<Value> {
        let locs = self.knowledge_native_locations(project_id)?;
        let loc = locs
            .iter()
            .find(|l| l["path"] == path && l["exists"] == true)
            .ok_or_else(|| {
                AppError::validation(tr!(
                    "候補にないパスです",
                    "The path isn't among the candidates"
                ))
            })?;
        let scope_kind = loc["scope"].as_str().unwrap_or("project");
        self.knowledge_register_native(
            Path::new(path),
            &json!({
                "kind": loc["kind"], "scopeKind": scope_kind, "scopeId": if scope_kind == "personal" { Value::Null } else { json!(project_id) },
                "adapter": loc["adapter"], "title": loc["displayPath"],
            }),
        )
    }

    /// 外部変更の検知：ファイルが原本。変化があれば索引へ取り込み、新しい版として記録する。
    pub(crate) fn scan_external_changes(&self) -> Result<usize> {
        let items: Vec<(String, String, String, Option<String>, String, String)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id, source_path, content_hash, file_mtime, title, tags_json FROM knowledge_items WHERE archived_at IS NULL")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let mut changed = 0;
        let fts = self.db.fts5;
        for (id, path, hash, mtime, title, tags) in items {
            let p = Path::new(&path);
            let meta = match std::fs::metadata(p) {
                Ok(m) => m,
                Err(_) => {
                    let n = self.db.with(|c| Ok(c.execute("UPDATE knowledge_items SET external_change='deleted' WHERE id=?1 AND (external_change IS NULL OR external_change<>'deleted')", [&id])?))?;
                    if n > 0 {
                        changed += 1;
                        self.emit("knowledge", Some(&id));
                    }
                    continue;
                }
            };
            let cur_mtime = filesystem::mtime_str(&meta);
            if cur_mtime == mtime {
                continue;
            }
            let Ok(Some(snap)) = filesystem::read_snapshot(p) else {
                continue;
            };
            if snap.hash == hash {
                self.db.with(|c| {
                    Ok(c.execute(
                        "UPDATE knowledge_items SET file_mtime=?2 WHERE id=?1",
                        params![id, cur_mtime],
                    )?)
                })?;
                continue;
            }
            let body = String::from_utf8_lossy(&snap.bytes).to_string();
            let now = now_str();
            self.db.tx(|tx| {
                tx.execute(
                    "UPDATE knowledge_items SET content_hash=?2, file_mtime=?3, external_change=?4, revision=revision+1, updated_at=?4 WHERE id=?1",
                    params![id, snap.hash, cur_mtime, now],
                )?;
                let rev: i64 = tx.query_row("SELECT revision FROM knowledge_items WHERE id=?1", [&id], |r| r.get(0))?;
                tx.execute(
                    &format!(
"INSERT INTO knowledge_revisions(item_id, revision, title, body, content_hash, note, created_at) VALUES(?1,?2,?3,?4,?5,'{}',?6)",
 tr!("外部での変更を検出", "Detected an external change")
),
                    params![id, rev, title, body, snap.hash, now],
                )?;
                fts_update(tx, fts, &id, &title, &body, &tags)?;
                Ok(())
            })?;
            self.mark_deployments_outdated(&id)?;
            changed += 1;
            self.emit("knowledge", Some(&id));
        }
        Ok(changed)
    }

    // ---- Deployment（反映） ----

    fn knowledge_target(
        &self,
        adapter: Adapter,
        target: &str,
        project_id: Option<&str>,
    ) -> Result<PathBuf> {
        match target {
            "personal" => Ok(match adapter {
                Adapter::ClaudeCode => claude::config_dir().join("CLAUDE.md"),
                Adapter::Codex => codex::codex_home().join("AGENTS.md"),
            }),
            "project" => {
                let pid = project_id.ok_or_else(|| {
                    AppError::validation(tr!("プロジェクトを選択してください", "Choose a project"))
                })?;
                let root = self.project_folder(pid)?;
                Ok(root.join(match adapter {
                    Adapter::ClaudeCode => "CLAUDE.md",
                    Adapter::Codex => "AGENTS.md",
                }))
            }
            _ => Err(AppError::unsupported(tr!(
                "タスク単位のネイティブ指示ファイルはありません。コンテキストパックを使ってください",
                "There's no native instruction file per task. Use a context pack"
            ))),
        }
    }

    pub fn deployment_plan(&self, req: &Value) -> Result<Value> {
        let ids: Vec<String> = req
            .get("artifactIds")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let remove = req.get("remove").and_then(Value::as_bool).unwrap_or(false);
        if ids.is_empty() {
            return Err(AppError::validation(tr!(
                "反映する項目を選択してください",
                "Choose items to apply"
            )));
        }
        let adapter = Adapter::parse(req.get("adapter").and_then(Value::as_str).unwrap_or(""))
            .ok_or_else(|| AppError::validation(tr!("CLIを選択してください", "Choose a CLI")))?;
        let target_kind = req
            .get("target")
            .and_then(Value::as_str)
            .unwrap_or("project");
        let project_id = req.get("projectId").and_then(Value::as_str);
        let target = self.knowledge_target(adapter, target_kind, project_id)?;
        let snap = filesystem::read_snapshot(&target).map_err(|e| {
            AppError::io(trf!(
                "反映先を読めません: {e}",
                "Can't read the target: {e}"
            ))
        })?;
        let original = snap
            .as_ref()
            .map(|s| String::from_utf8_lossy(&s.bytes).to_string())
            .unwrap_or_default();
        let mut content = original.clone();
        let mut items = vec![];
        for id in &ids {
            let item = self.knowledge_get(id)?;
            let body = item["body"].as_str().ok_or_else(|| {
                AppError::not_found(tr!(
                    "項目の原本ファイルがありません",
                    "The item's original file is missing"
                ))
            })?;
            if item["sourcePath"].as_str() == Some(&target.to_string_lossy()) {
                return Err(AppError::validation(tr!(
                    "反映先と同じファイルの項目は反映できません",
                    "An item can't be applied to its own file"
                )));
            }
            let block = format!(
                "## {}\n\n{}",
                item["title"].as_str().unwrap_or(""),
                body.trim()
            );
            content = if remove {
                managed_block::remove_block(&content, id)
            } else {
                managed_block::upsert_block(&content, id, &block)
            }
            .map_err(|e| {
                AppError::conflict(trf!(
                    "反映先のマーカーが壊れているため保存しません: {e}",
                    "Not saved because the target's markers are broken: {e}"
                ))
            })?;
            items.push(json!({ "id": id, "title": item["title"], "revision": item["revision"] }));
        }
        let diff = line_diff(&original, &content, 2000);
        let timing = match adapter {
            Adapter::ClaudeCode => {
                tr!(
                    "Claude Codeはセッション開始時にCLAUDE.mdを読み込みます。稼働中のセッションには反映されません",
                    "Claude Code loads CLAUDE.md when a session starts. Running sessions aren't affected"
                )
            }
            Adapter::Codex => {
                tr!(
                    "Codexは起動時にAGENTS.mdを読み込みます（既定32KiBまで）。再起動後に反映されます",
                    "Codex loads AGENTS.md at startup (32 KiB by default). Takes effect after a restart"
                )
            }
        };
        let plan = json!({
            "target": target.to_string_lossy(), "expectedHash": snap.as_ref().map(|s| s.hash.clone()), "newHash": sha256_hex(content.as_bytes()),
            "content": content, "adapter": adapter.as_str(), "items": items, "remove": remove, "targetKind": target_kind, "projectId": project_id,
        });
        let plan_id = save_plan(self, "knowledge_deploy", &plan, 15)?;
        Ok(json!({
            "planId": plan_id, "target": target.to_string_lossy(), "targetDisplay": display_path(&target), "exists": snap.is_some(),
            "expectedHash": snap.map(|s| s.hash), "diff": diff, "items": items, "remove": remove, "timing": timing,
            "notes": [
                tr!("yokeのマーカー（<!-- yoke:begin ID --> 〜 <!-- yoke:end ID -->）の範囲だけを更新します。他の内容と改行コードは保ちます", "Updates only between yoke's markers (<!-- yoke:begin ID --> to <!-- yoke:end ID -->). Other content and line endings are kept"),
                tr!("「配置済み」はファイルへ書いたという意味で、モデルが読み込んだ・従ったことの保証ではありません", "Deployed means it was written to the file. It doesn't guarantee the model loaded or followed it"),
            ],
        }))
    }

    pub fn deployment_apply(&self, plan_id: &str) -> Result<Value> {
        let plan = take_plan(self, plan_id, "knowledge_deploy")?;
        let target = PathBuf::from(plan["target"].as_str().unwrap_or(""));
        let content = plan["content"].as_str().unwrap_or("");
        let expected = match plan["expectedHash"].as_str() {
            Some(h) => Expected::Hash(h.into()),
            None => Expected::Absent,
        };
        if let Some(p) = target.parent()
            && !p.is_dir()
        {
            return Err(AppError::validation(tr!(
                "反映先のフォルダがありません",
                "The target folder doesn't exist"
            )));
        }
        let result_hash = match filesystem::atomic_write(&target, content.as_bytes(), &expected) {
            Ok(h) => h,
            Err(WriteError::Conflict { current_hash }) => return Err(conflict_err(current_hash)),
            Err(WriteError::Io(e)) => {
                return Err(AppError::new(
                    ErrorCode::Io,
                    trf!(
                        "書き込めませんでした。反映先は変更されていません（{e}）",
                        "Couldn't write. The target is unchanged ({e})"
                    ),
                ));
            }
        };
        let adapter = plan["adapter"].as_str().unwrap_or("claude_code");
        let remove = plan["remove"].as_bool().unwrap_or(false);
        let now = now_str();
        let mut ids = vec![];
        self.db.tx(|tx| {
            for it in plan["items"].as_array().cloned().unwrap_or_default() {
                let aid = it["id"].as_str().unwrap_or("");
                // 同じ反映先の古い記録は置き換える
                tx.execute(
                    "UPDATE deployments SET state='outdated', updated_at=?3 WHERE artifact_kind='knowledge' AND artifact_id=?1 AND target_path=?2 AND state IN ('deployed','read_confirmed','prepared')",
                    params![aid, target.to_string_lossy(), now],
                )?;
                if remove {
                    continue;
                }
                let id = new_id("dep");
                tx.execute(
                    "INSERT INTO deployments(id, artifact_kind, artifact_id, artifact_revision, adapter, method, target_path, target_scope_json, state, expected_hash, result_hash, created_at, updated_at)
                     VALUES(?1,'knowledge',?2,?3,?4,'managed_block',?5,?6,'deployed',?7,?8,?9,?9)",
                    params![id, aid, it["revision"].as_i64(), adapter, target.to_string_lossy(), json!({ "kind": plan["targetKind"], "projectId": plan["projectId"] }).to_string(), plan["expectedHash"].as_str(), result_hash, now],
                )?;
                ids.push(id);
            }
            Ok(())
        })?;
        self.emit("knowledge", None);
        Ok(
            json!({ "deploymentIds": ids, "target": display_path(&target), "resultHash": result_hash, "state": if remove { "removed" } else { "deployed" } }),
        )
    }

    pub fn deployment_list(&self, artifact_id: Option<&str>) -> Result<Vec<Value>> {
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                "SELECT id, artifact_kind, artifact_id, artifact_revision, adapter, method, target_path, target_scope_json, state, expected_hash, result_hash, evidence_json, run_id, created_at, updated_at
                 FROM deployments WHERE (?1 IS NULL OR artifact_id=?1) ORDER BY updated_at DESC LIMIT 200",
                [artifact_id],
            )
        })?;
        for d in rows.iter_mut() {
            d["targetDisplay"] =
                json!(d["targetPath"].as_str().map(|p| display_path(Path::new(p))));
            // 反映先が外部で変更されていれば競合として表示（記録は変えない）
            if d["artifactKind"] == "knowledge"
                && matches!(d["state"].as_str(), Some("deployed" | "read_confirmed"))
                && let Some(p) = d["targetPath"].as_str()
                && let Ok(Some(s)) = filesystem::read_snapshot(Path::new(p))
            {
                let text = String::from_utf8_lossy(&s.bytes);
                let present =
                    managed_block::block_content(&text, d["artifactId"].as_str().unwrap_or(""))
                        .ok()
                        .flatten()
                        .is_some();
                if !present {
                    d["effectiveState"] = json!("conflict");
                    d["effectiveNote"] = json!(tr!(
                        "反映先からブロックが削除・変更されています",
                        "The block was deleted or changed in the target"
                    ));
                } else if s.hash != d["resultHash"].as_str().unwrap_or("") {
                    d["effectiveNote"] = json!(tr!(
                        "反映先ファイルは反映後に別の箇所が変更されています",
                        "Other parts of the target file changed after applying"
                    ));
                }
            }
        }
        Ok(rows)
    }

    fn mark_deployments_outdated(&self, artifact_id: &str) -> Result<()> {
        self.db.with(|c| {
            c.execute(
                "UPDATE deployments SET state='outdated', updated_at=?2 WHERE artifact_kind='knowledge' AND artifact_id=?1 AND state IN ('deployed','read_confirmed','prepared')",
                params![artifact_id, now_str()],
            )?;
            Ok(())
        })
    }

    /// InstructionsLoaded等の根拠がある場合だけread_confirmedにする（反映時と同じ内容であることも確認）。
    pub(crate) fn confirm_instruction_reads(&self, run_id: &str, paths: &[String]) -> Result<()> {
        let now = now_str();
        for p in paths {
            let canonical = std::fs::canonicalize(p)
                .ok()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_else(|| p.clone());
            let cur = filesystem::current_hash(Path::new(&canonical))
                .ok()
                .flatten();
            let Some(cur) = cur else { continue };
            self.db.with(|c| {
                c.execute(
                    "UPDATE deployments SET state='read_confirmed', run_id=?3, evidence_json=?4, updated_at=?5
                     WHERE target_path=?1 AND result_hash=?2 AND state='deployed'",
                    params![canonical, cur, run_id, json!({ "source": "hook:InstructionsLoaded", "runId": run_id, "at": now }).to_string(), now],
                )?;
                Ok(())
            })?;
        }
        self.emit("knowledge", None);
        Ok(())
    }

    /// 選択した項目からMarkdownのコンテキストパックを作る（生成だけでは配置/読込済みにしない）。
    pub fn context_pack(&self, ids: &[String]) -> Result<Value> {
        let mut text = String::from(tr!(
            "# プロジェクト知識（yokeのコンテキストパック）\n\n",
            "# Project knowledge (yoke context pack)\n\n"
        ));
        let mut items = vec![];
        for id in ids {
            let item = self.knowledge_get(id)?;
            text.push_str(&format!(
                "## {}\n\n{}\n\n",
                item["title"].as_str().unwrap_or(""),
                item["body"].as_str().unwrap_or("").trim()
            ));
            items.push(json!({ "id": id, "title": item["title"], "revision": item["revision"] }));
        }
        Ok(
            json!({ "markdown": text, "chars": text.chars().count(), "items": items, "state": "prepared" }),
        )
    }

    pub fn context_pack_send(&self, run_id: &str, ids: &[String]) -> Result<Value> {
        let pack = self.context_pack(ids)?;
        self.send_text_to_run(run_id, pack["markdown"].as_str().unwrap_or(""))?;
        let now = now_str();
        self.db.tx(|tx| {
            for it in pack["items"].as_array().cloned().unwrap_or_default() {
                let adapter: String = tx.query_row("SELECT adapter FROM runs WHERE id=?1", [run_id], |r| r.get(0))?;
                tx.execute(
                    "INSERT INTO deployments(id, artifact_kind, artifact_id, artifact_revision, adapter, method, target_scope_json, state, run_id, evidence_json, created_at, updated_at)
                     VALUES(?1,'knowledge',?2,?3,?4,'session_paste',?5,'deployed',?6,?7,?8,?8)",
                    params![new_id("dep"), it["id"].as_str(), it["revision"].as_i64(), adapter, json!({ "kind": "run", "runId": run_id }).to_string(), run_id,
                        json!({ "note": tr!("端末へ貼り付けました（送信はユーザーのEnter操作）", "Pasted into the terminal (you press Enter to send)") }).to_string(), now],
                )?;
            }
            Ok(())
        })?;
        self.emit("knowledge", None);
        Ok(
            json!({ "sent": true, "chars": pack["chars"], "note": tr!("端末へ貼り付けました。内容を確認してからEnterで送信してください", "Pasted into the terminal. Review it, then press Enter to send") }),
        )
    }
}
