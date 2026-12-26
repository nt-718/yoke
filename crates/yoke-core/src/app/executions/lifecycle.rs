//! 管理実行の作成・停止・再開・取消と、担当・親の run が止まったときの扱い。

use super::judge::{attempt_state, attempts_of, steps_now};
use super::{Caller, Ev, Exec, Reply, Req, new_execution_id, only};
use crate::app::Core;
use crate::domain::execution::{
    ATTEMPTS_MAX, Actor, ExecEvent, ExecState, Policy, StepEvent, StepState, base_of,
};
use crate::domain::gate::Reason;
use crate::domain::playbook::Snapshot;
use crate::error::{AppError, Result};
use crate::util::now_str;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use yoke_i18n::{tr, trf};

pub(crate) const REQUEST_MAX: usize = 20_000;

pub(crate) struct NewExecution<'a> {
    pub task_id: &'a str,
    /// 依頼の原文
    pub request: &'a str,
    pub policy: Policy,
    pub parent_session_id: Option<&'a str>,
    pub parent_run_id: Option<&'a str>,
}

/// 状態を変えたあとに止める run（トランザクションの外で止める）
pub(crate) fn live_worker_runs(c: &Connection, exec_id: &str) -> Result<Vec<String>> {
    let mut st = c.prepare_cached(
        "SELECT r.id FROM step_attempts a JOIN runs r ON r.id=a.run_id WHERE a.execution_id=?1 AND r.process_state IN ('starting','running')",
    )?;
    let rows = st.query_map([exec_id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// 作業中の試行を終わらせ、工程を保留にする
fn drop_attempt(
    c: &Connection,
    e: &mut Exec,
    attempt_id: &str,
    state: &str,
    reason: &str,
) -> Result<()> {
    let row: Option<(String, i64)> = c
        .query_row(
            "SELECT step_id, plan_version FROM step_attempts WHERE id=?1 AND execution_id=?2 AND state IN ('reserved','running')",
            [attempt_id, &e.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((step, version)) = row else {
        return Ok(());
    };
    attempt_state(c, attempt_id, state)?;
    c.execute(
        "UPDATE step_attempts SET stop_reason=?2, ended_at=?3 WHERE id=?1",
        params![attempt_id, reason, now_str()],
    )?;
    if e.plan_version == Some(version) {
        e.as_yoke(|e| e.step_go(c, &step, StepEvent::Hold, Some(json!({ "reason": reason }))))?;
    }
    Ok(())
}

impl Core {
    /// 管理実行の行を作る。親の run の行を作るのと同じトランザクションで呼ぶ
    pub(crate) fn execution_insert(&self, c: &Connection, n: NewExecution) -> Result<String> {
        let request = n.request.trim();
        if request.is_empty() || request.chars().count() > REQUEST_MAX {
            return Err(AppError::validation(trf!(
                "依頼は1〜{REQUEST_MAX}文字で書いてください",
                "Write a request of 1 to {REQUEST_MAX} characters",
                REQUEST_MAX = REQUEST_MAX
            )));
        }
        if crate::domain::tool::has_secret(request) {
            return Err(AppError::validation(tr!(
                "依頼にAPIキーなどの秘密の値が含まれています",
                "The request contains a secret such as an API key"
            )));
        }
        let row: Option<(Option<String>, Option<String>)> = c
            .query_row(
                "SELECT playbook_json, archived_at FROM tasks WHERE id=?1",
                [n.task_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((playbook, archived)) = row else {
            return Err(AppError::not_found(tr!(
                "タスクが見つかりません",
                "Task not found"
            )));
        };
        if archived.is_some() {
            return Err(AppError::conflict(tr!(
                "アーカイブ済みのタスクでは始められません",
                "You can't start this on an archived task"
            )));
        }
        let open: bool = c.query_row(
            "SELECT count(*)>0 FROM task_executions WHERE task_id=?1 AND state NOT IN ('completed','cancelled','failed')",
            [n.task_id],
            |r| r.get(0),
        )?;
        if open {
            return Err(AppError::conflict(tr!(
                "このタスクでは、すでに管理実行が進んでいます",
                "This task already has a managed run in progress"
            )));
        }
        let snapshot: Option<Snapshot> = playbook
            .map(|s| serde_json::from_str::<Snapshot>(&s))
            .transpose()?
            .map(Snapshot::with_ids);
        let base = snapshot.as_ref().map(base_of).unwrap_or_default();
        let id = new_execution_id();
        let now = now_str();
        c.execute(
            "INSERT INTO task_executions(id, task_id, state, request, playbook_json, base_json, policy_json, parent_session_id, parent_run_id, created_at, updated_at)
             VALUES(?1,?2,'drafting',?3,?4,?5,?6,?7,?8,?9,?9)",
            params![
                id,
                n.task_id,
                request,
                snapshot.as_ref().map(serde_json::to_string).transpose()?,
                serde_json::to_string(&base)?,
                serde_json::to_string(&n.policy)?,
                n.parent_session_id,
                n.parent_run_id,
                now
            ],
        )?;
        let mut e = Exec::load(c, &id)?;
        e.actor = Actor::Human;
        e.log(
            c,
            Ev {
                kind: "created",
                to: Some(e.state.as_str()),
                detail: json!({
                    "playbookId": snapshot.as_ref().map(|s| s.id.as_str()),
                    "playbookRevision": snapshot.as_ref().map(|s| s.revision)
                }),
                ..Default::default()
            },
        )?;
        e.changed = false;
        e.store(c)?;
        Ok(id)
    }

    pub fn execution_pause(&self, p: &Value) -> Result<Value> {
        let req = Req::parse("pause", p)?;
        self.exec_request(&req, &Caller::Human, "pause", |c, e, role| {
            only(role, Actor::Human)?;
            e.go(
                c,
                ExecEvent::Pause,
                "paused",
                Some(Reason::PausedByUser.as_str()),
            )?;
            Ok(Reply::Done(
                json!({ "accepted": true, "state": e.state.as_str() }),
            ))
        })
    }

    /// 止める前の状態へ戻す。やり直しの上限に達していた工程は、上限を増やす
    pub(crate) fn execution_unpause(&self, req: &Req) -> Result<Value> {
        self.exec_request(req, &Caller::Human, "resume", |c, e, role| {
            only(role, Actor::Human)?;
            let Some(to) = e.paused_from.filter(|_| e.state == ExecState::Paused) else {
                return Err(super::stale());
            };
            if e.plan_version.is_some() {
                for (id, s) in steps_now(c, e)? {
                    if matches!(s.state, StepState::Pending | StepState::Rework | StepState::Held) {
                        let (n, max) = attempts_of(c, e, &id)?;
                        if n >= max {
                            c.execute(
                                "UPDATE execution_steps SET allowance=?4 WHERE execution_id=?1 AND plan_version=?2 AND step_id=?3",
                                params![e.id, e.plan_version, id, n + ATTEMPTS_MAX],
                            )?;
                        }
                    }
                }
            }
            let reason = e.stop_reason.clone();
            e.go(c, ExecEvent::Resume(to), "resumed", reason)?;
            Ok(Reply::Done(json!({ "accepted": true, "state": e.state.as_str() })))
        })
    }

    /// 取り消す。動いている担当の run を返す（呼び出し側が止める）
    pub(crate) fn execution_cancel_state(&self, req: &Req) -> Result<(Value, Vec<String>)> {
        let mut stop = vec![];
        let v = self.exec_request(req, &Caller::Human, "cancel", |c, e, role| {
            only(role, Actor::Human)?;
            stop = live_worker_runs(c, &e.id)?;
            let active: Vec<String> = {
                let mut st = c.prepare_cached(
                    "SELECT id FROM step_attempts WHERE execution_id=?1 AND state IN ('reserved','running')",
                )?;
                st.query_map([&e.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
            };
            for a in active {
                drop_attempt(c, e, &a, "cancelled", "CANCELLED")?;
            }
            e.go(c, ExecEvent::Cancel, "cancelled", None)?;
            Ok(Reply::Done(json!({ "accepted": true, "state": e.state.as_str() })))
        })?;
        Ok((v, stop))
    }

    /// 起動できなかった・提出の前に止まった試行。工程を保留にして全体を止める（自動でやり直さない）
    pub(crate) fn execution_attempt_failed(
        &self,
        exec_id: &str,
        attempt_id: &str,
        reason: Reason,
    ) -> Result<()> {
        self.exec_tx(exec_id, |c, e| {
            let live: bool = c.query_row(
                "SELECT count(*)>0 FROM step_attempts WHERE id=?1 AND execution_id=?2 AND state IN ('reserved','running')",
                [attempt_id, exec_id],
                |r| r.get(0),
            )?;
            if !live || e.state.is_terminal() {
                return Ok(());
            }
            drop_attempt(c, e, attempt_id, "failed", &reason.as_str())?;
            e.pause_by_yoke(c, reason)
        })
    }

    /// run が終わった・追えなくなった。管理実行の担当か親なら、未提出・未完了の実行を止める
    pub(crate) fn execution_run_ended(&self, run_id: &str) -> Result<()> {
        let attempt: Option<(String, String)> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT execution_id, id FROM step_attempts WHERE run_id=?1 AND state='running'",
                [run_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
        })?;
        if let Some((exec, attempt)) = attempt {
            return self.execution_attempt_failed(&exec, &attempt, Reason::WorkerStopped);
        }
        let parent: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT id FROM task_executions WHERE parent_run_id=?1 AND state NOT IN ('completed','cancelled','failed','paused')",
                [run_id],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        match parent {
            Some(id) => self.exec_tx(&id, |c, e| e.pause_by_yoke(c, Reason::ParentStopped)),
            None => Ok(()),
        }
    }

    /// 起動時の突き合わせ。予約だけで run のないものは起動していない。run が追えないものは止め、検査の途中のものは検査し直す
    pub(crate) fn recover_executions(&self) -> Result<()> {
        let (reserved, dead, checking) = self.db.with(|c| {
            let pairs = |sql: &str| -> Result<Vec<(String, String)>> {
                let mut st = c.prepare(sql)?;
                let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            };
            Ok((
                pairs("SELECT execution_id, id FROM step_attempts WHERE state='reserved'")?,
                pairs(
                    "SELECT e.id, r.id FROM task_executions e JOIN runs r ON (r.id=e.parent_run_id OR r.id IN (SELECT run_id FROM step_attempts a WHERE a.execution_id=e.id AND a.state='running'))
                     WHERE e.state NOT IN ('completed','cancelled','failed') AND r.process_state NOT IN ('starting','running','stopping')",
                )?,
                pairs(
                    "SELECT s.execution_id, s.step_id FROM execution_steps s JOIN task_executions e ON e.id=s.execution_id AND e.plan_version=s.plan_version
                     WHERE s.state='checking' AND e.state NOT IN ('completed','cancelled','failed')",
                )?,
            ))
        })?;
        for (exec, attempt) in reserved {
            self.execution_attempt_failed(&exec, &attempt, Reason::LaunchFailed)?;
        }
        for (exec, step) in checking {
            self.execution_check(&exec, &step)?;
        }
        for (_, run) in dead {
            self.execution_run_ended(&run)?;
        }
        Ok(())
    }
}
