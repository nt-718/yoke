//! プレイブック（作業の進め方の型。DEC-20261216-playbooks）。段・終わりの条件・エージェント・頼むことのひな形を保存し、
//! 開始時にタスクへ写す。写したものは計画（DEC-20261212-live-work-plan）の雛形と、起動時のスキルに使う。

use super::{Core, query_json, query_one_json};
use crate::domain::playbook::{self, SnapStep, Snapshot};
use crate::domain::playbook_presets;
use crate::error::{AppError, Result};
use crate::util::{new_id, now_str};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use yoke_i18n::{tr, trf};

const COLS: &str = "b.id, b.name, b.use_when, b.request, b.steps_json, b.done_when, b.profile_id, b.revision, b.created_at, b.updated_at, b.archived_at,
    (SELECT p.name FROM profiles p WHERE p.id=b.profile_id AND p.archived_at IS NULL) AS profile_name";

fn not_found() -> AppError {
    AppError::not_found(tr!("プレイブックが見つかりません", "Playbook not found"))
}

fn conflict() -> AppError {
    AppError::conflict(tr!(
        "他の操作でプレイブックが更新されています。再読み込みしてください",
        "The playbook was updated by another operation. Reload"
    ))
}

/// スキルの名前とアーカイブ（ないものは None）
fn skill_of(c: &Connection, id: &str) -> Result<Option<(String, bool)>> {
    use rusqlite::OptionalExtension;
    Ok(c.query_row(
        "SELECT name, archived_at IS NOT NULL FROM skills WHERE id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?)
}

impl Core {
    /// 段のスキルに名前と状態を添える（一覧は数だけ）
    fn playbook_decorate(&self, b: &mut Value) -> Result<()> {
        let steps = b["steps"].as_array().cloned().unwrap_or_default();
        b["stepCount"] = json!(steps.len());
        let decorated: Vec<Value> = self.db.with(|c| {
            steps
                .into_iter()
                .map(|mut s| {
                    if let Some(id) = s["skillId"].as_str() {
                        match skill_of(c, id)? {
                            Some((name, archived)) => {
                                s["skill"] = json!(name);
                                s["skillArchived"] = json!(archived);
                            }
                            None => s["skillMissing"] = json!(true),
                        }
                    }
                    Ok(s)
                })
                .collect::<Result<Vec<_>>>()
        })?;
        b["steps"] = json!(decorated);
        Ok(())
    }

    pub fn playbook_list(&self, filter: &Value) -> Result<Vec<Value>> {
        let archived = filter
            .get("includeArchived")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let q = filter
            .get("q")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|q| {
                format!(
                    "%{}%",
                    q.replace('\\', "\\\\")
                        .replace('%', "\\%")
                        .replace('_', "\\_")
                )
            });
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                &format!(
                    "SELECT {COLS} FROM playbooks b
                     WHERE (?1 OR b.archived_at IS NULL)
                       AND (?2 IS NULL OR b.name LIKE ?2 ESCAPE '\\' OR b.use_when LIKE ?2 ESCAPE '\\' OR b.steps_json LIKE ?2 ESCAPE '\\')
                     ORDER BY b.archived_at IS NOT NULL, b.name COLLATE NOCASE LIMIT 1000"
                ),
                params![archived, q],
            )
        })?;
        for b in rows.iter_mut() {
            self.playbook_decorate(b)?;
        }
        Ok(rows)
    }

    fn playbook_row(&self, id: &str) -> Result<Value> {
        self.db
            .with(|c| {
                query_one_json(
                    c,
                    &format!("SELECT {COLS} FROM playbooks b WHERE b.id=?1"),
                    [id],
                )
            })?
            .ok_or_else(not_found)
    }

    pub fn playbook_get(&self, id: &str) -> Result<Value> {
        let mut b = self.playbook_row(id)?;
        self.playbook_decorate(&mut b)?;
        b["taskCount"] = json!(self.db.with(|c| Ok(c.query_row(
            "SELECT count(*) FROM tasks WHERE json_extract(playbook_json,'$.id')=?1 AND archived_at IS NULL",
            [id],
            |r| r.get::<_, i64>(0),
        )?))?);
        Ok(b)
    }

    /// 検証して、参照先（エージェント・スキル）が今あるかを確かめる
    fn playbook_check(&self, v: &Value) -> Result<playbook::Draft> {
        let d = playbook::validate(v).map_err(AppError::validation)?;
        self.db.with(|c| {
            if let Some(pid) = &d.profile_id {
                let n: i64 = c.query_row(
                    "SELECT count(*) FROM profiles WHERE id=?1 AND archived_at IS NULL",
                    [pid],
                    |r| r.get(0),
                )?;
                if n == 0 {
                    return Err(AppError::not_found(tr!(
                        "エージェントが見つかりません",
                        "Agent not found"
                    )));
                }
            }
            for id in d.steps.iter().filter_map(|s| s.skill_id.as_deref()) {
                if skill_of(c, id)?.is_none() {
                    return Err(AppError::not_found(trf!(
                        "スキルが見つかりません: {id}",
                        "Skill not found: {id}"
                    )));
                }
            }
            Ok(())
        })?;
        Ok(d)
    }

    pub fn playbook_create(&self, value: &Value) -> Result<Value> {
        let d = self.playbook_check(value)?;
        let id = new_id("pbk");
        let now = now_str();
        self.db.with(|c| {
            Ok(c.execute(
                "INSERT INTO playbooks(id, name, use_when, request, steps_json, done_when, profile_id, revision, created_at, updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,1,?8,?8)",
                params![id, d.name, d.use_when, d.request, serde_json::to_string(&d.steps)?, d.done_when, d.profile_id, now],
            )?)
        })?;
        self.emit("playbooks", Some(&id));
        self.playbook_get(&id)
    }

    /// 最初から入れておくプレイブック（DEC-20261219-default-playbooks）を、固定のIDで入れる。起動時と、言語を変えたときに呼ぶ。
    /// 一度も直していないもの（版が1）は今の言語・中身に合わせ、直したもの・アーカイブしたものは触らない。
    pub(crate) fn sync_default_playbooks(&self) -> Result<()> {
        let now = now_str();
        let changed = self.db.tx(|tx| {
            let mut n = 0;
            for p in playbook_presets::presets() {
                let d = p.draft;
                n += tx.execute(
                    "INSERT INTO playbooks(id, name, use_when, request, steps_json, done_when, profile_id, revision, created_at, updated_at)
                     VALUES(?1,?2,?3,?4,?5,?6,NULL,1,?7,?7)
                     ON CONFLICT(id) DO UPDATE SET name=excluded.name, use_when=excluded.use_when, request=excluded.request,
                        steps_json=excluded.steps_json, done_when=excluded.done_when, updated_at=excluded.updated_at
                     WHERE playbooks.revision=1 AND (playbooks.name, playbooks.use_when, playbooks.request, playbooks.steps_json, playbooks.done_when)
                        IS NOT (excluded.name, excluded.use_when, excluded.request, excluded.steps_json, excluded.done_when)",
                    params![p.id, d.name, d.use_when, d.request, serde_json::to_string(&d.steps)?, d.done_when, now],
                )?;
            }
            Ok(n)
        })?;
        if changed > 0 {
            self.emit("playbooks", None);
        }
        Ok(())
    }

    /// 全体を置き換える（画面の編集は全項目を送る）。版が違えば CONFLICT。
    pub fn playbook_save(&self, id: &str, value: &Value, expected_revision: i64) -> Result<Value> {
        let d = self.playbook_check(value)?;
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE playbooks SET name=?3, use_when=?4, request=?5, steps_json=?6, done_when=?7, profile_id=?8,
                    revision=revision+1, updated_at=?9 WHERE id=?1 AND revision=?2",
                params![id, expected_revision, d.name, d.use_when, d.request, serde_json::to_string(&d.steps)?, d.done_when, d.profile_id, now_str()],
            )?)
        })?;
        if n == 0 {
            self.playbook_row(id)?;
            return Err(conflict());
        }
        self.emit("playbooks", Some(id));
        self.playbook_get(id)
    }

    /// 一覧から外す・戻す。写したタスクは変わらない。
    pub fn playbook_archive(
        &self,
        id: &str,
        expected_revision: i64,
        archived: bool,
    ) -> Result<Value> {
        self.playbook_row(id)?;
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE playbooks SET archived_at=?3, revision=revision+1, updated_at=?4 WHERE id=?1 AND revision=?2",
                params![id, expected_revision, archived.then(now_str), now_str()],
            )?)
        })?;
        if n == 0 {
            return Err(conflict());
        }
        self.emit("playbooks", Some(id));
        Ok(json!({ "id": id, "archived": archived }))
    }

    /// タスクへ写す内容。アーカイブしたものは写さない。
    pub(crate) fn playbook_snapshot(&self, id: &str) -> Result<Snapshot> {
        let mut b = self.playbook_row(id)?;
        if b["archivedAt"].is_string() {
            return Err(AppError::validation(tr!(
                "アーカイブしたプレイブックです。戻してから選んでください",
                "The playbook is archived. Restore it before choosing it"
            )));
        }
        self.playbook_decorate(&mut b)?;
        let steps = b["steps"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|s| SnapStep {
                text: s["text"].as_str().unwrap_or("").to_string(),
                skill_id: s["skillId"].as_str().map(str::to_string),
                skill: s["skill"].as_str().map(str::to_string),
                done_when: s["doneWhen"].as_str().unwrap_or("").to_string(),
            })
            .collect();
        Ok(Snapshot {
            id: id.to_string(),
            name: b["name"].as_str().unwrap_or("").to_string(),
            revision: b["revision"].as_i64().unwrap_or(1),
            steps,
            done_when: b["doneWhen"].as_str().unwrap_or("").to_string(),
        })
    }

    /// タスクに写したプレイブック（なければ None）
    pub(crate) fn task_playbook(&self, task_id: &str) -> Option<Snapshot> {
        let raw: Option<String> = self
            .db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT playbook_json FROM tasks WHERE id=?1",
                    [task_id],
                    |r| r.get(0),
                )?)
            })
            .ok()
            .flatten();
        raw.and_then(|s| serde_json::from_str(&s).ok())
    }

    /// IDか名前 → ID（yoke-cli）
    pub(crate) fn resolve_playbook(&self, key: &str) -> Result<String> {
        let key = key.trim();
        let ids: Vec<String> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id FROM playbooks WHERE (id=?1 OR (name=?1 AND archived_at IS NULL)) ORDER BY id=?1 DESC",
            )?;
            let v = st
                .query_map([key], |r| r.get(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        match ids.as_slice() {
            [] => Err(AppError::not_found(trf!(
                "プレイブックが見つかりません: {key}",
                "Playbook not found: {key}"
            ))),
            [one] => Ok(one.clone()),
            [first, ..] if first == key => Ok(first.clone()),
            many => Err(AppError::validation(trf!(
                "同じ名前のプレイブックが{}件あります。IDで指定してください: {}",
                "{} playbooks have the same name. Specify one by ID: {}",
                many.len(),
                many.join(" / ")
            ))),
        }
    }
}
