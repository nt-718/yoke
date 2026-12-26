//! 途切れたセッションの一括再開（DEC-20261201-resume-interrupted-sessions）。
//!
//! yoke の終了（⌘Q）・クラッシュ・再ビルドで止まった run に印（run_gauges の `interrupted`）を付け、次に開いたときにまとめて再開する。
//! - 印を付けるのは、終了のときに稼働していた run と、起動したときに稼働中のまま残っていた run だけ。ユーザーが停止したものには付けない。
//! - 再開は会話の続き（`--resume`）を開くだけで、依頼は送らない。実行中だった処理は戻らない。
//! - 1つずつの再開と同じく、確認が要る点（連携の警告・権限の注意）があるものは起動せずに知らせる。

use super::{Core, query_json};
use crate::adapters::procinfo::{self, ProcessIdentity};
use crate::error::{AppError, Result};

use crate::util::{new_id, now_str};
use parking_lot::Mutex;
use rusqlite::params;
use serde_json::{Value, json};
use std::path::PathBuf;
use yoke_i18n::tr;

const KIND: &str = "interrupted";
/// 続けて押されても、同じセッションを二重に起動しない
static RESUMING: Mutex<()> = Mutex::new(());

/// 止まった理由
#[derive(Clone, Copy)]
pub(crate) enum InterruptedBy {
    /// yoke の終了で止めた
    Quit,
    /// yoke が先にいなくなった（クラッシュ・再ビルドなど）
    Lost,
}

pub(crate) fn mark_interrupted(
    c: &rusqlite::Connection,
    run_id: &str,
    by: InterruptedBy,
) -> rusqlite::Result<()> {
    let v =
        json!({ "by": match by { InterruptedBy::Quit => "quit", InterruptedBy::Lost => "lost" } });
    c.execute(
        "INSERT INTO run_gauges(run_id, kind, value_json, source, observed_at) VALUES(?1,?2,?3,'host',?4)
         ON CONFLICT(run_id, kind) DO UPDATE SET value_json=excluded.value_json, observed_at=excluded.observed_at",
        params![run_id, KIND, v.to_string(), now_str()],
    )?;
    Ok(())
}

/// 再開できない理由（できるなら None）
fn blocked_reason(row: &Value) -> Option<&'static str> {
    if row["adapter"] != "claude_code" {
        return Some(tr!(
            "Codexの会話は yoke から再開できません",
            "Codex conversations can't be resumed from yoke"
        ));
    }
    if !row["nativeSessionId"].is_string() {
        return Some(tr!(
            "会話のIDが分からないため再開できません",
            "Can't resume because the conversation ID isn't known"
        ));
    }
    let ident: Option<ProcessIdentity> =
        serde_json::from_value(row["processIdentity"].clone()).ok();
    if ident.as_ref().is_some_and(procinfo::same_process_alive) {
        return Some(tr!(
            "前のプロセスがまだ動いています",
            "The previous process is still running"
        ));
    }
    None
}

impl Core {
    /// 途切れたセッション（新しいものが先）。その後に再開したもの・アーカイブしたタスク・アシスタントは含めない。
    pub fn interrupted_list(&self) -> Result<Vec<Value>> {
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                "SELECT r.id AS run_id, r.session_id, r.adapter, r.cwd, r.ended_at, r.process_identity_json, g.value_json AS mark_json,
                        s.native_session_id, t.id AS task_id, p.id AS project_id, p.display_name AS project_name,
                        COALESCE(s.title, t.title) AS label
                 FROM run_gauges g JOIN runs r ON r.id=g.run_id JOIN sessions s ON s.id=r.session_id
                 JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 WHERE g.kind=?1 AND r.process_state IN ('lost','exited') AND t.archived_at IS NULL
                   AND p.kind='normal' AND p.unregistered_at IS NULL
                   AND NOT EXISTS (SELECT 1 FROM task_executions e WHERE e.task_id=t.id AND e.state NOT IN ('completed','cancelled','failed')
                         AND (e.parent_session_id=r.session_id OR EXISTS(SELECT 1 FROM step_attempts a WHERE a.execution_id=e.id AND a.run_id=r.id)))
                   AND NOT EXISTS (SELECT 1 FROM runs n WHERE n.session_id=r.session_id AND n.rowid > r.rowid)
                 ORDER BY r.started_at DESC LIMIT 64",
                [KIND],
            )
        })?;
        for r in rows.iter_mut() {
            let reason = blocked_reason(r);
            r["resumable"] = json!(reason.is_none());
            r["reason"] = json!(reason);
            r["by"] = r["mark"]["by"].take();
            if let Some(o) = r.as_object_mut() {
                o.remove("mark");
                o.remove("processIdentity");
            }
        }
        Ok(rows)
    }

    /// まとめて再開する。run_ids を省くと、再開できるものすべて。
    pub fn interrupted_resume(&self, run_ids: Option<&[String]>) -> Result<Value> {
        self.interrupted_resume_with(run_ids, |plan_id| {
            self.session_launch(&new_id("resume"), plan_id)
        })
    }

    pub(crate) fn interrupted_resume_with(
        &self,
        run_ids: Option<&[String]>,
        launch: impl Fn(&str) -> Result<Value>,
    ) -> Result<Value> {
        let _one = RESUMING.lock();
        let mut resumed = vec![];
        let mut skipped = vec![];
        for r in self.interrupted_list()? {
            let run_id = r["runId"].as_str().unwrap_or("").to_string();
            if run_ids.is_some_and(|ids| !ids.contains(&run_id)) {
                continue;
            }
            let label = r["label"].clone();
            if let Some(reason) = r["reason"].as_str() {
                skipped.push(json!({ "runId": run_id, "label": label, "reason": reason }));
                continue;
            }
            match self.resume_one(&r, &launch) {
                Ok(v) => resumed.push(json!({ "oldRunId": run_id, "runId": v["runId"], "sessionId": v["sessionId"], "label": label })),
                Err(e) => skipped.push(json!({ "runId": run_id, "label": label, "reason": e.message })),
            }
        }
        Ok(json!({ "resumed": resumed, "skipped": skipped }))
    }

    fn resume_one(&self, r: &Value, launch: &impl Fn(&str) -> Result<Value>) -> Result<Value> {
        let sid = r["sessionId"].as_str().unwrap_or("");
        let plan = self.session_plan_launch(&json!({
            "taskId": r["taskId"],
            "resumeSessionId": sid,
            "profilePolicy": "snapshot",
            "workspace": self.workspace_of_session(sid)?,
            "rows": 40,
            "cols": 140,
        }))?;
        if let Some(why) = needs_review(&plan) {
            return Err(AppError::conflict(why));
        }
        let plan_id = plan["planId"].as_str().ok_or_else(|| {
            AppError::conflict(tr!(
                "再開の計画を作れませんでした",
                "Couldn't plan the resume"
            ))
        })?;
        launch(plan_id)
    }

    /// 一覧から消す（セッションは残る。1つずつの再開はできる）。
    pub fn interrupted_dismiss(&self) -> Result<Value> {
        let n = self
            .db
            .with(|c| Ok(c.execute("DELETE FROM run_gauges WHERE kind=?1", [KIND])?))?;
        self.emit("runs", None);
        Ok(json!({ "dismissed": n }))
    }

    /// セッションの前回の作業フォルダ。Claude Code の会話は作業フォルダごとに保存されるため、再開は同じ場所で行う。
    pub(crate) fn workspace_of_session(&self, session_id: &str) -> Result<Value> {
        let (unit, worktree, cwd, project): (Option<String>, Option<String>, String, String) =
            self.db.with(|c| {
                c.query_row(
                    "SELECT r.unit_id, r.worktree_id, r.cwd, t.project_id FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                     WHERE r.session_id=?1 ORDER BY r.rowid DESC LIMIT 1",
                    [session_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .map_err(|_| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))
            })?;
        if let Some(u) = unit {
            return Ok(json!({ "kind": "unit", "id": u }));
        }
        if let Some(w) = worktree {
            return Ok(json!({ "kind": "worktree", "id": w }));
        }
        let cwd = PathBuf::from(cwd);
        if self.project_launch_dir(&project).is_ok_and(|p| p == cwd) {
            return Ok(json!({ "kind": "project" }));
        }
        if let Some(r) = self
            .project_repo_rows(&project)?
            .into_iter()
            .find(|r| r.path == cwd)
        {
            return Ok(json!({ "kind": "repo", "repo": r.label }));
        }
        Err(AppError::conflict(tr!(
            "前回の作業フォルダがプロジェクトにありません",
            "The last working folder is no longer in the project"
        )))
    }
}

/// 確認が要る点（画面の quickLaunchBlockers と同じ条件）
pub(crate) fn needs_review(plan: &Value) -> Option<String> {
    if let Some(w) = plan["integration"]["warnings"]
        .as_array()
        .and_then(|w| w.first())
        .and_then(Value::as_str)
    {
        return Some(w.to_string());
    }
    plan["profileIssues"]
        .as_array()?
        .iter()
        .find(|i| matches!(i["severity"].as_str(), Some("warning" | "error")))
        .map(|i| i["message"].as_str().unwrap_or("").to_string())
}
