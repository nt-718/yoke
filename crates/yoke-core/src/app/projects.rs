//! プロジェクトとタスク。プロジェクト＝名前＋リポジトリのリスト＋基準フォルダ（任意、DEC-20261126-project-repository-list。作成・リポジトリの変更は project_repos.rs）。
//! アーカイブで作業ファイルを消さない（以前の「登録解除」。列は unregistered_at のまま。DEC-20261213-archive-projects）。

use super::{Core, query_json, query_one_json};
use crate::domain::task_launch::{self, TaskLaunch};
use crate::domain::types::Adapter;
use crate::error::{AppError, Result};
use crate::util::{new_id, now_str};
use rusqlite::params;
use serde_json::{Value, json};
use std::path::Path;
use yoke_i18n::tr;

const PROJECT_COLS: &str = "p.id, p.canonical_path, p.git_root, p.display_name, p.timezone, p.tags_json, p.default_adapter, p.default_profile_id, p.revision, p.unregistered_at AS archived_at, p.created_at, p.updated_at, p.kind, p.home_unit_id";

impl Core {
    pub fn project_get(&self, id: &str) -> Result<Value> {
        let mut p = self
            .db
            .with(|c| {
                query_one_json(
                    c,
                    &format!("SELECT {PROJECT_COLS} FROM projects p WHERE p.id=?1"),
                    [id],
                )
            })?
            .ok_or_else(|| {
                AppError::not_found(tr!("プロジェクトが見つかりません", "Project not found"))
            })?;
        self.decorate_project(&mut p);
        // 詳細だけ：単一リポジトリの状態（statusは大きいリポジトリで数秒かかる）、基準フォルダの未追加のリポジトリ、worktree数
        if let (Some(g), Some(root)) = (&self.git, p["gitRoot"].as_str()) {
            p["git"] = serde_json::to_value(g.summary(Path::new(root))).unwrap_or(Value::Null);
        } else {
            p["git"] = Value::Null;
        }
        p["unaddedRepos"] = json!(self.unadded_repos(p["canonicalPath"].as_str()));
        p["unitCount"] = json!(self.db.with(|c| Ok(c.query_row(
            "SELECT count(*) FROM workspace_units WHERE project_id=?1 AND removed_at IS NULL",
            [id],
            |r| r.get::<_, i64>(0)
        )?))?);
        p["worktreeCount"] = json!(self.db.with(|c| Ok(c.query_row(
            "SELECT count(*) FROM worktrees WHERE project_id=?1 AND unit_id IS NULL AND removed_at IS NULL",
            [id],
            |r| r.get::<_, i64>(0)
        )?))?);
        Ok(p)
    }

    /// 基準フォルダ（任意）とリポジトリの一覧。
    fn decorate_project(&self, p: &mut Value) {
        let base = p["canonicalPath"].as_str().map(str::to_string);
        p["displayPath"] = json!(
            base.as_deref()
                .map(|b| crate::util::display_path(Path::new(b)))
        );
        p["exists"] = json!(base.as_deref().is_none_or(|b| Path::new(b).is_dir()));
        let rows = self
            .project_repo_rows(p["id"].as_str().unwrap_or(""))
            .unwrap_or_default();
        // 既定の作業フォルダ（DEC-20261203-read-only-main-clone）。片付けたもの・別のプロジェクトへ移したものは出さない
        let home = self.project_home_unit(p["id"].as_str().unwrap_or(""));
        p["homeUnitId"] = json!(home);
        p["homeUnit"] = match home.as_deref().and_then(|u| self.unit_brief(u)) {
            Some(v) => v,
            None => Value::Null,
        };
        p["repos"] = json!(
            rows.iter()
                .map(|r| json!({
                    "repo": r.label, "folder": r.folder(), "displayPath": crate::util::display_path(&r.path),
                    "exists": r.path.is_dir(),
                }))
                .collect::<Vec<_>>()
        );
    }

    pub fn project_list(&self, include_archived: bool) -> Result<Vec<Value>> {
        let mut list = self.db.with(|c| {
            query_json(
                c,
                &format!(
                    "SELECT {PROJECT_COLS},
                        (SELECT count(*) FROM tasks t WHERE t.project_id=p.id AND t.archived_at IS NULL) AS open_tasks,
                        (SELECT count(*) FROM tasks t WHERE t.project_id=p.id AND t.archived_at IS NULL AND {AWAITING}) AS review_tasks,
                        (SELECT count(*) FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                           WHERE t.project_id=p.id AND r.process_state IN ('starting','running','stopping')) AS live_runs
                     FROM projects p WHERE (?1 OR p.unregistered_at IS NULL) AND p.kind='normal' ORDER BY p.display_name COLLATE NOCASE"
                ),
                [include_archived],
            )
        })?;
        for p in list.iter_mut() {
            self.decorate_project(p);
        }
        Ok(list)
    }

    pub fn project_update(&self, id: &str, expected_revision: i64, patch: &Value) -> Result<Value> {
        let now = now_str();
        self.db.tx(|tx| {
            let rev: i64 = tx
                .query_row("SELECT revision FROM projects WHERE id=?1", [id], |r| {
                    r.get(0)
                })
                .map_err(|_| {
                    AppError::not_found(tr!("プロジェクトが見つかりません", "Project not found"))
                })?;
            if rev != expected_revision {
                return Err(AppError::conflict(tr!(
                    "他の操作でプロジェクトが更新されています。再読み込みしてください",
                    "The project was updated by another operation. Reload"
                )));
            }
            if let Some(n) = patch.get("displayName").and_then(Value::as_str) {
                let n = n.trim();
                if n.is_empty() || n.chars().count() > 120 {
                    return Err(AppError::validation(tr!(
                        "表示名は1〜120文字で入力してください",
                        "The display name must be 1–120 characters"
                    )));
                }
                tx.execute(
                    "UPDATE projects SET display_name=?2 WHERE id=?1",
                    params![id, n],
                )?;
            }
            if let Some(t) = patch.get("tags") {
                let tags = normalize_tags(t)?;
                tx.execute(
                    "UPDATE projects SET tags_json=?2 WHERE id=?1",
                    params![id, serde_json::to_string(&tags)?],
                )?;
            }
            if let Some(a) = patch.get("defaultAdapter") {
                let a = match a {
                    Value::Null => None,
                    Value::String(s) => Some(
                        Adapter::parse(s)
                            .ok_or_else(|| {
                                AppError::validation(tr!("CLIの指定が不正です", "Invalid CLI"))
                            })?
                            .as_str(),
                    ),
                    _ => {
                        return Err(AppError::validation(tr!(
                            "CLIの指定が不正です",
                            "Invalid CLI"
                        )));
                    }
                };
                tx.execute(
                    "UPDATE projects SET default_adapter=?2 WHERE id=?1",
                    params![id, a],
                )?;
            }
            if let Some(p) = patch.get("defaultProfileId") {
                tx.execute(
                    "UPDATE projects SET default_profile_id=?2 WHERE id=?1",
                    params![id, p.as_str()],
                )?;
            }
            tx.execute(
                "UPDATE projects SET revision=revision+1, updated_at=?2 WHERE id=?1",
                params![id, now],
            )?;
            Ok(())
        })?;
        self.emit("projects", Some(id));
        self.project_get(id)
    }

    /// アーカイブ（DEC-20261213-archive-projects）。一覧・起動・ファイルの対象から外すだけで、作業ファイル・Git・タスクの履歴には触れない。
    /// 稼働中のrunがあれば拒否する。
    pub fn project_archive(&self, id: &str) -> Result<Value> {
        let live: i64 = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE t.project_id=?1 AND r.process_state IN ('starting','running','stopping')",
                [id],
                |r| r.get(0),
            )?)
        })?;
        if live > 0 {
            return Err(AppError::conflict(tr!(
                "稼働中のセッションがあるためアーカイブできません。先に停止してください",
                "Can't archive while a session is running. Stop it first"
            )));
        }
        let now = now_str();
        let n = self.db.with(|c| Ok(c.execute("UPDATE projects SET unregistered_at=?2, updated_at=?2, revision=revision+1 WHERE id=?1 AND kind='normal'", params![id, now])?))?;
        if n == 0 {
            return Err(AppError::not_found(tr!(
                "プロジェクトが見つかりません",
                "Project not found"
            )));
        }
        self.emit("projects", Some(id));
        Ok(json!({ "id": id, "archived": true, "filesTouched": false }))
    }

    /// アーカイブから戻す（DEC-20261213-archive-projects）。戻したプロジェクトを返す。アーカイブしていなければそのまま返す。
    pub fn project_restore(&self, id: &str) -> Result<Value> {
        let now = now_str();
        let n = self.db.with(|c| Ok(c.execute("UPDATE projects SET unregistered_at=NULL, updated_at=?2, revision=revision+1 WHERE id=?1 AND kind='normal' AND unregistered_at IS NOT NULL", params![id, now])?))?;
        if n > 0 {
            self.emit("projects", Some(id));
        }
        self.project_get(id)
    }

    // ---- tasks ----

    pub fn task_create(&self, project_id: &str, title: &str, objective: &str) -> Result<Value> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > 200 {
            return Err(AppError::validation(tr!(
                "タイトルは1〜200文字で入力してください",
                "The title must be 1–200 characters"
            )));
        }
        if objective.chars().count() > 20_000 {
            return Err(AppError::validation(tr!(
                "目的が長すぎます",
                "The goal is too long"
            )));
        }
        let id = new_id("tsk");
        let now = now_str();
        self.db.with(|c| {
            let ok: i64 = c.query_row("SELECT count(*) FROM projects WHERE id=?1 AND unregistered_at IS NULL", [project_id], |r| r.get(0))?;
            if ok == 0 {
                return Err(AppError::not_found(tr!("プロジェクトが見つかりません", "Project not found")));
            }
            c.execute(
                // status 列は使わない（DEC-20261127-archive-instead-of-status）。旧版との互換で 'open' を入れる
                "INSERT INTO tasks(id, project_id, title, objective, status, created_at, updated_at) VALUES(?1,?2,?3,?4,'open',?5,?5)",
                params![id, project_id, title, objective, now],
            )?;
            Ok(())
        })?;
        self.emit("tasks", Some(&id));
        self.task_get(&id)
    }

    /// タスクの更新。patch: title・objective・archived（true でアーカイブ、false で戻す。DEC-20261127-archive-instead-of-status）・artifactLinks・
    /// launch（起動の設定 {profileId, model, permissionMode}。null で既定。DEC-20261205-task-agent-model-mode）・
    /// playbookId（プレイブックを写す。null で外す。DEC-20261216-playbooks）
    pub fn task_update(&self, id: &str, expected_revision: i64, patch: &Value) -> Result<Value> {
        let now = now_str();
        // プレイブック（DEC-20261216-playbooks）：その時点の中身を写す。null で外す。DB の取引の前に読む
        let playbook: Option<Option<String>> = match patch.get("playbookId") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(Value::String(pid)) if !pid.trim().is_empty() => Some(Some(
                serde_json::to_string(&self.playbook_snapshot(pid.trim())?)?,
            )),
            Some(_) => {
                return Err(AppError::validation(tr!(
                    "playbookId は文字列か null で指定してください",
                    "playbookId must be a string or null"
                )));
            }
        };
        self.db.tx(|tx| {
            let rev: i64 = tx
                .query_row("SELECT revision FROM tasks WHERE id=?1", [id], |r| r.get(0))
                .map_err(|_| {
                    AppError::not_found(tr!("タスクが見つかりません", "Task not found"))
                })?;
            if rev != expected_revision {
                return Err(AppError::conflict(tr!(
                    "他の操作でタスクが更新されています。再読み込みしてください",
                    "The task was updated by another operation. Reload"
                )));
            }
            if let Some(t) = patch.get("title").and_then(Value::as_str) {
                let t = t.trim();
                if t.is_empty() || t.chars().count() > 200 {
                    return Err(AppError::validation(tr!(
                        "タイトルは1〜200文字で入力してください",
                        "The title must be 1–200 characters"
                    )));
                }
                tx.execute("UPDATE tasks SET title=?2 WHERE id=?1", params![id, t])?;
            }
            if let Some(o) = patch.get("objective").and_then(Value::as_str) {
                tx.execute("UPDATE tasks SET objective=?2 WHERE id=?1", params![id, o])?;
            }
            if patch.get("status").is_some() || patch.get("pendingReason").is_some() {
                return Err(AppError::validation(tr!(
                    "タスクのステータスは廃止しました（アーカイブを使ってください）",
                    "Task statuses were removed (use archive)"
                )));
            }
            if let Some(a) = patch.get("archived") {
                let a = a.as_bool().ok_or_else(|| {
                    AppError::validation(tr!(
                        "archived は真偽値で指定してください",
                        "archived must be a boolean"
                    ))
                })?;
                // 進行中のまま見えなくしない（DEC-20261226-task-orchestration）
                if a && super::executions::open_execution(tx, id)?.is_some() {
                    return Err(AppError::conflict(tr!(
                        "任せた作業が終わっていません。取り消してからアーカイブしてください",
                        "The handed-off work hasn't finished. Cancel it before archiving"
                    )));
                }
                // すでに同じ状態なら日時を変えない
                tx.execute(
                    if a {
                        "UPDATE tasks SET archived_at=?2 WHERE id=?1 AND archived_at IS NULL"
                    } else {
                        "UPDATE tasks SET archived_at=NULL WHERE id=?1"
                    },
                    params![id, now],
                )?;
            }
            if let Some(l) = patch.get("launch") {
                // 起動の設定（DEC-20261205-task-agent-model-mode）。null で既定に戻す
                let launch = if l.is_null() {
                    TaskLaunch::default()
                } else {
                    task_launch::parse(l).map_err(AppError::validation)?
                };
                if let Some(pid) = &launch.profile_id {
                    let n: i64 = tx.query_row(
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
                let stored = (!launch.is_empty())
                    .then(|| serde_json::to_string(&launch))
                    .transpose()?;
                tx.execute(
                    "UPDATE tasks SET launch_json=?2 WHERE id=?1",
                    params![id, stored],
                )?;
            }
            if let Some(stored) = &playbook {
                tx.execute(
                    "UPDATE tasks SET playbook_json=?2 WHERE id=?1",
                    params![id, stored],
                )?;
            }
            if let Some(links) = patch.get("artifactLinks") {
                let arr = links.as_array().ok_or_else(|| {
                    AppError::validation(tr!(
                        "成果物リンクの形式が不正です",
                        "Invalid deliverable link format"
                    ))
                })?;
                for l in arr {
                    let u = l.get("url").and_then(Value::as_str).unwrap_or("");
                    if !(u.starts_with("https://") || u.starts_with("http://")) {
                        return Err(AppError::validation(tr!(
                            "成果物リンクはhttp(s)のURLのみ登録できます",
                            "Deliverable links must be http(s) URLs"
                        )));
                    }
                }
                tx.execute(
                    "UPDATE tasks SET artifact_links_json=?2 WHERE id=?1",
                    params![id, links.to_string()],
                )?;
            }
            tx.execute(
                "UPDATE tasks SET revision=revision+1, updated_at=?2 WHERE id=?1",
                params![id, now],
            )?;
            Ok(())
        })?;
        self.emit("tasks", Some(id));
        self.task_get(id)
    }

    /// お気に入りの付け外し（DEC-20261205-favorite-tasks）。表示の好みなので版（revision）は上げない（タスク詳細の書きかけと競合させない）。
    pub fn task_set_favorite(&self, id: &str, on: bool) -> Result<Value> {
        let n = self.db.with(|c| {
            Ok(if on {
                c.execute(
                    "UPDATE tasks SET favorite_at=COALESCE(favorite_at, ?2) WHERE id=?1",
                    params![id, now_str()],
                )?
            } else {
                c.execute("UPDATE tasks SET favorite_at=NULL WHERE id=?1", [id])?
            })
        })?;
        if n == 0 {
            return Err(AppError::not_found(tr!(
                "タスクが見つかりません",
                "Task not found"
            )));
        }
        self.emit("tasks", Some(id));
        self.emit("sessions", Some(id));
        self.task_get(id)
    }

    pub fn task_get(&self, id: &str) -> Result<Value> {
        let mut t = self
            .db
            .with(|c| {
                query_one_json(
                    c,
                    "SELECT t.id, t.project_id, t.title, t.objective, t.archived_at, t.artifact_links_json, t.launch_json, t.playbook_json, t.favorite_at, t.revision, t.created_at, t.updated_at,
                            p.display_name AS project_name, p.canonical_path AS project_path
                     FROM tasks t JOIN projects p ON p.id=t.project_id WHERE t.id=?1",
                    [id],
                )
            })?
            .ok_or_else(|| AppError::not_found(tr!("タスクが見つかりません", "Task not found")))?;
        t["sessions"] = json!(self.session_list(&json!({ "taskId": id }))?);
        with_launch(&mut t);
        Ok(t)
    }

    /// タスクの一覧。filter: projectId・archived（省略時はアーカイブしていないものだけ、true でアーカイブ済みだけ、"all" で両方）・
    /// awaiting（true で確認待ち＝AIの作業が止まっているもの）・adapter（その CLI で起動したことのあるタスクだけ。DEC-20261213-dashboard-filters）
    pub fn task_list(&self, filter: &Value) -> Result<Vec<Value>> {
        let project = filter.get("projectId").and_then(Value::as_str);
        let adapter = filter.get("adapter").and_then(Value::as_str);
        let archived: Option<bool> = match filter.get("archived") {
            Some(Value::String(s)) if s == "all" => None,
            Some(Value::Bool(b)) => Some(*b),
            _ => Some(false),
        };
        let awaiting = filter
            .get("awaiting")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.db.with(|c| {
            query_json(
                c,
                &format!("SELECT t.id, t.project_id, t.title, t.objective, t.archived_at, t.launch_json, t.playbook_json, t.favorite_at, t.revision, t.created_at, t.updated_at,
                        p.display_name AS project_name,
                        (SELECT count(*) FROM sessions s WHERE s.task_id=t.id) AS session_count,
                        (SELECT count(*) FROM runs r JOIN sessions s ON s.id=r.session_id WHERE s.task_id=t.id AND r.process_state IN ('starting','running','stopping')) AS live_runs,
                        (SELECT count(*) FROM attention_requests a JOIN runs r ON r.id=a.run_id JOIN sessions s ON s.id=r.session_id WHERE s.task_id=t.id AND a.state='open' AND a.kind IN ('approval','input')) AS open_attention,
                        (SELECT r.id FROM runs r JOIN sessions s ON s.id=r.session_id WHERE s.task_id=t.id ORDER BY r.started_at DESC, r.rowid DESC LIMIT 1) AS latest_run_id,
                        (SELECT w.branch FROM runs r JOIN sessions s ON s.id=r.session_id LEFT JOIN worktrees w ON w.id=r.worktree_id WHERE s.task_id=t.id ORDER BY r.started_at DESC, r.rowid DESC LIMIT 1) AS latest_run_branch,
                        (SELECT r.unit_id FROM runs r JOIN sessions s ON s.id=r.session_id WHERE s.task_id=t.id ORDER BY r.started_at DESC, r.rowid DESC LIMIT 1) AS latest_run_unit_id
                 FROM tasks t JOIN projects p ON p.id=t.project_id
                 WHERE p.unregistered_at IS NULL AND (?1 IS NULL OR t.project_id=?1) AND (?1 IS NOT NULL OR p.kind='normal')
                   AND (?2 IS NULL OR (t.archived_at IS NOT NULL) = ?2)
                   AND (NOT ?3 OR {AWAITING})
                   AND (?4 IS NULL OR {USED_ADAPTER})
                 ORDER BY t.archived_at IS NOT NULL, t.updated_at DESC
                 LIMIT 500"),
                params![project, archived, awaiting, adapter],
            )
        })
        .map(|mut rows| {
            rows.iter_mut().for_each(with_launch);
            rows
        })
    }
}

/// 保存した起動の設定（launch_json。query_json が `launch` として読む）を、既定を含めた形にそろえる（DEC-20261205-task-agent-model-mode）。
fn with_launch(t: &mut Value) {
    let l: TaskLaunch = serde_json::from_value(t["launch"].clone()).unwrap_or_default();
    t["launch"] = json!(l);
}

/// 確認待ちのタスク（SQLの条件。表の別名 t）：セッションがあり、AIの作業が止まっている（最新のrunが終了しているか、応答を終えている）。
/// ステータスの「レビュー待ち」の代わり（DEC-20261127-archive-instead-of-status）。変更の有無までは見ない（Gitの確認は重いため）
/// 終わっていない管理実行は「管理実行の確認待ち」に出すので除く（DEC-20261226-task-orchestration）
/// その CLI で起動したことのあるタスク（SQLの条件。表の別名 t、CLI は ?4）。ダッシュボードの CLI の絞り込みを、レビュー待ちにも効かせる（DEC-20261213-dashboard-filters）
pub(crate) const USED_ADAPTER: &str = "EXISTS (SELECT 1 FROM runs r JOIN sessions s ON s.id=r.session_id WHERE s.task_id=t.id AND r.adapter=?4)";

pub(crate) const AWAITING: &str = "EXISTS (SELECT 1 FROM runs r JOIN sessions s ON s.id=r.session_id WHERE s.task_id=t.id)
     AND NOT EXISTS (SELECT 1 FROM runs r JOIN sessions s ON s.id=r.session_id WHERE s.task_id=t.id
                     AND r.process_state IN ('starting','running','stopping') AND COALESCE(r.activity_state,'') <> 'response_finished')
     AND NOT EXISTS (SELECT 1 FROM task_executions e WHERE e.task_id=t.id AND e.state NOT IN ('completed','cancelled','failed'))";

pub fn normalize_tags(v: &Value) -> Result<Vec<String>> {
    let arr = v.as_array().ok_or_else(|| {
        AppError::validation(tr!("タグは配列で指定してください", "Tags must be an array"))
    })?;
    let mut out: Vec<String> = vec![];
    for t in arr {
        let s = t
            .as_str()
            .ok_or_else(|| AppError::validation(tr!("タグは文字列です", "Tags must be strings")))?
            .trim()
            .to_string();
        if s.is_empty() || s.chars().count() > 40 {
            return Err(AppError::validation(tr!(
                "タグは1〜40文字です",
                "Tags must be 1–40 characters"
            )));
        }
        if !out.contains(&s) {
            out.push(s);
        }
    }
    if out.len() > 30 {
        return Err(AppError::validation(tr!(
            "タグは30個までです",
            "Up to 30 tags"
        )));
    }
    Ok(out)
}
