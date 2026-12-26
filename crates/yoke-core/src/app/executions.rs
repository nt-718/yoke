//! 管理実行（依頼から完了までを Yoke が進める1件。DEC-20261226-task-orchestration）。
//!
//! 状態の変更はすべてここを通す。判定は `domain::execution`・`domain::gate` に任せ、ここは保存と照合を受け持つ。
//! - 状態・証拠・履歴は同じトランザクションで書き、画面への通知はコミットの後に出す。
//! - ファイルの読み取りと検査はトランザクションの外で行い、書く直前に版を確かめ直す。
//! - 呼び出し元の役割（人・親・担当）は、受け取った値ではなく保存した run の対応から決める。

mod judge;
mod launch;
mod lifecycle;
mod plan;
mod steps;
mod view;
mod watch;

use super::Core;
use crate::domain::execution::{
    Actor, Base, ExecEvent, ExecState, Plan, Policy, Spec, StepEvent, StepState, next_exec,
    next_step,
};
use crate::domain::gate::Reason;
use crate::error::{AppError, Result};
use crate::util::{new_id, now_str, sha256_hex};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use yoke_i18n::{tr, trf};

pub(crate) use launch::{Attach, Managed, knowledge_asset, open_execution};
#[cfg(test)]
pub(crate) use lifecycle::NewExecution;

/// 呼び出し元。run の ID は、制御ソケットのトークンか画面の操作から決まったもの
#[derive(Debug, Clone, PartialEq)]
pub enum Caller {
    Human,
    Run(String),
}

/// 呼び出し元の、この実行での役割
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Role {
    Human,
    Orchestrator(String),
    Worker { run_id: String, attempt_id: String },
}

impl Role {
    pub(crate) fn actor(&self) -> Actor {
        match self {
            Role::Human => Actor::Human,
            Role::Orchestrator(_) => Actor::Orchestrator,
            Role::Worker { .. } => Actor::Worker,
        }
    }
    fn run_id(&self) -> Option<&str> {
        match self {
            Role::Human => None,
            Role::Orchestrator(r) | Role::Worker { run_id: r, .. } => Some(r),
        }
    }
}

/// 更新の要求に必ず付けるもの
#[derive(Debug, Clone)]
pub(crate) struct Req {
    pub id: String,
    expected: i64,
    request_id: String,
    hash: String,
    then: Vec<String>,
}

impl Req {
    fn check_follow_ups(
        &self,
        plan: &Plan,
        id: &str,
        steps: &std::collections::BTreeMap<String, crate::domain::execution::StepNow>,
    ) -> Result<()> {
        if !self.then.is_empty()
            && !crate::domain::execution::follow_ups(plan, id, steps).starts_with(&self.then)
        {
            return Err(AppError::validation(tr!(
                "同じ担当に任せられません。canContinueWith の先頭から順に選ぶか、1工程ずつ任せてください",
                "Choose a prefix of canContinueWith or delegate one step at a time"
            )));
        }
        Ok(())
    }

    pub(crate) fn parse(op: &str, p: &Value) -> Result<Req> {
        let id = str_of(p, "executionId")?;
        let request_id = str_of(p, "requestId")?;
        if request_id.len() > 128 {
            return Err(AppError::validation(tr!(
                "requestIdが不正です",
                "Invalid requestId"
            )));
        }
        let expected = p["expectedRevision"].as_i64().ok_or_else(|| {
            AppError::validation(tr!(
                "expectedRevision（今の版）を指定してください",
                "Specify expectedRevision (the current revision)"
            ))
        })?;
        Ok(Req {
            id,
            expected,
            request_id,
            hash: sha256_hex(json!([op, p]).to_string().as_bytes()),
            then: if op == "delegate" && !p["then"].is_null() {
                serde_json::from_value(p["then"].clone()).map_err(|_| {
                    AppError::validation(tr!(
                        "then は続ける工程IDの配列です",
                        "then must be a list of subsequent step IDs"
                    ))
                })?
            } else {
                vec![]
            },
        })
    }
}

pub(crate) fn str_of(p: &Value, key: &str) -> Result<String> {
    p[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            AppError::validation(trf!("{key} を指定してください", "Specify {key}", key = key))
        })
}

/// 履歴の1件。本文・秘密は入れない
#[derive(Default)]
pub(crate) struct Ev<'a> {
    pub kind: &'a str,
    pub step_id: Option<&'a str>,
    pub attempt_id: Option<&'a str>,
    pub from: Option<&'a str>,
    pub to: Option<&'a str>,
    pub reason: Option<String>,
    pub detail: Value,
}

/// 読み込んだ管理実行。`store` で書き戻す
#[derive(Debug, Clone)]
pub(crate) struct Exec {
    pub id: String,
    pub task_id: String,
    pub state: ExecState,
    pub paused_from: Option<ExecState>,
    pub stop_reason: Option<String>,
    pub base: Base,
    pub policy: Policy,
    pub parent_session_id: Option<String>,
    pub parent_run_id: Option<String>,
    pub spec_version: Option<i64>,
    pub plan_version: Option<i64>,
    pub final_digest: Option<String>,
    pub final_decision: Option<String>,
    pub revision: i64,
    pub last_seq: i64,
    ended_at: Option<String>,
    /// 状態に関わる変更があった（資料を読んだ記録だけなら版を上げない）
    changed: bool,
    /// これから書く履歴の主体
    actor: Actor,
    actor_run: Option<String>,
}

/// 更新の結果。何も書かずに理由だけ返すこともある
pub(crate) enum Reply {
    Done(Value),
    /// 受け付けなかった（状態は変わらない。同じ requestId でやり直せる）
    Refused(Value),
}

/// 受け付けなかった理由の形（計画の不備・委任できない理由などに共通）
pub(crate) fn refused(problems: Vec<Value>) -> Reply {
    Reply::Refused(json!({ "accepted": false, "problems": problems }))
}

pub(crate) fn problem(code: &str, id: &str, text: &str) -> Value {
    json!({ "code": code, "id": id, "text": text })
}

fn parse_err<T: serde::de::DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(AppError::from)
}

impl Exec {
    pub(crate) fn load(c: &Connection, id: &str) -> Result<Exec> {
        type Row = (
            [String; 5],
            [Option<String>; 7],
            [Option<i64>; 2],
            [i64; 2],
            Option<String>,
        );
        let row: Option<Row> = c
            .query_row(
                "SELECT id, task_id, state, base_json, policy_json, paused_from, stop_reason, parent_session_id, parent_run_id,
                        final_digest, final_decision, NULL, spec_version, plan_version, revision, last_seq, ended_at
                 FROM task_executions WHERE id=?1",
                [id],
                |r| {
                    Ok((
                        [r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?],
                        [r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?],
                        [r.get(12)?, r.get(13)?],
                        [r.get(14)?, r.get(15)?],
                        r.get(16)?,
                    ))
                },
            )
            .optional()?;
        let Some((a, b, v, n, ended_at)) = row else {
            return Err(AppError::not_found(tr!(
                "任せた作業が見つかりません",
                "Handed-off work not found"
            )));
        };
        let [id, task_id, state, base, policy] = a;
        let [
            paused_from,
            stop_reason,
            parent_session_id,
            parent_run_id,
            final_digest,
            final_decision,
            _,
        ] = b;
        Ok(Exec {
            id,
            task_id,
            state: ExecState::parse(&state)
                .ok_or_else(|| AppError::internal("unknown execution state"))?,
            paused_from: paused_from.as_deref().and_then(ExecState::parse),
            stop_reason,
            base: parse_err(&base)?,
            policy: parse_err(&policy)?,
            parent_session_id,
            parent_run_id,
            spec_version: v[0],
            plan_version: v[1],
            final_digest,
            final_decision,
            revision: n[0],
            last_seq: n[1],
            ended_at,
            changed: false,
            actor: Actor::Yoke,
            actor_run: None,
        })
    }

    fn store(&mut self, c: &Connection) -> Result<()> {
        let now = now_str();
        if self.changed {
            self.revision += 1;
        }
        if self.state.is_terminal() && self.ended_at.is_none() {
            self.ended_at = Some(now.clone());
        }
        c.execute(
            "UPDATE task_executions SET state=?2, paused_from=?3, stop_reason=?4, parent_session_id=?5, parent_run_id=?6, spec_version=?7,
                    plan_version=?8, final_digest=?9, final_decision=?10, revision=?11, last_seq=?12, updated_at=?13, ended_at=?14 WHERE id=?1",
            params![
                self.id,
                self.state.as_str(),
                self.paused_from.map(ExecState::as_str),
                self.stop_reason,
                self.parent_session_id,
                self.parent_run_id,
                self.spec_version,
                self.plan_version,
                self.final_digest,
                self.final_decision,
                self.revision,
                self.last_seq,
                now,
                self.ended_at
            ],
        )?;
        Ok(())
    }

    pub(crate) fn log(&mut self, c: &Connection, e: Ev) -> Result<()> {
        self.last_seq += 1;
        self.changed |= e.kind != "read";
        let detail = if e.detail.is_null() {
            json!({})
        } else {
            e.detail
        };
        c.execute(
            "INSERT INTO execution_events(execution_id, seq, at, actor, run_id, kind, step_id, attempt_id, from_state, to_state, reason, detail_json)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                self.id,
                self.last_seq,
                now_str(),
                self.actor.as_str(),
                self.actor_run,
                e.kind,
                e.step_id,
                e.attempt_id,
                e.from,
                e.to,
                e.reason,
                detail.to_string()
            ],
        )?;
        Ok(())
    }

    /// これから書く履歴の主体
    pub(crate) fn set_actor(&mut self, role: Role) {
        self.actor = role.actor();
        self.actor_run = role.run_id().map(str::to_string);
    }

    /// Yoke の判定として記録する（その間だけ主体を替える）
    pub(crate) fn as_yoke<T>(&mut self, f: impl FnOnce(&mut Exec) -> Result<T>) -> Result<T> {
        let kept = (self.actor, self.actor_run.take());
        self.actor = Actor::Yoke;
        let out = f(self);
        (self.actor, self.actor_run) = kept;
        out
    }

    /// 管理実行の状態を進める。許されない組合せは競合にする
    pub(crate) fn go(
        &mut self,
        c: &Connection,
        e: ExecEvent,
        kind: &str,
        reason: Option<String>,
    ) -> Result<()> {
        let to = next_exec(self.state, e, self.actor).ok_or_else(|| {
            AppError::conflict(trf!(
                "今の状態（{state}）ではこの操作はできません",
                "This can't be done in the current state ({state})",
                state = self.state.as_str()
            ))
        })?;
        let from = self.state;
        if to == ExecState::Paused {
            self.paused_from = Some(from);
            self.stop_reason = reason.clone();
        } else {
            self.paused_from = None;
            self.stop_reason = None;
        }
        self.state = to;
        self.log(
            c,
            Ev {
                kind,
                from: Some(from.as_str()),
                to: Some(to.as_str()),
                reason,
                ..Default::default()
            },
        )
    }

    /// Yoke が止める。すでに止まっている・終わっているときは何もしない
    pub(crate) fn pause_by_yoke(&mut self, c: &Connection, reason: Reason) -> Result<()> {
        if self.state == ExecState::Paused || self.state.is_terminal() {
            return Ok(());
        }
        self.as_yoke(|e| e.go(c, ExecEvent::Pause, "paused", Some(reason.as_str())))
    }

    /// 工程の状態を進める。current が変わるのは `Reserve`（呼び出し側が書く）だけ
    pub(crate) fn step_go(
        &mut self,
        c: &Connection,
        step_id: &str,
        e: StepEvent,
        reason: Option<Value>,
    ) -> Result<StepState> {
        let (state, attempt): (String, Option<String>) = c
            .query_row(
                "SELECT state, current_attempt_id FROM execution_steps WHERE execution_id=?1 AND plan_version=?2 AND step_id=?3",
                params![self.id, self.plan_version, step_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::not_found(tr!("その工程は計画にありません", "The step isn't in the plan")))?;
        let from = StepState::parse(&state)
            .ok_or_else(|| AppError::internal("unknown execution step state"))?;
        let to = next_step(from, e, self.actor).ok_or_else(|| {
            AppError::conflict(trf!(
                "工程の今の状態（{state}）ではこの操作はできません",
                "This can't be done in the step's current state ({state})",
                state = from.as_str()
            ))
        })?;
        c.execute(
            // 最初に戻した工程は、前の試行の成果物を「今のもの」にしない
            "UPDATE execution_steps SET state=?4, reason_json=?5, updated_at=?6, current_attempt_id=CASE WHEN ?7 THEN NULL ELSE current_attempt_id END
             WHERE execution_id=?1 AND plan_version=?2 AND step_id=?3",
            params![self.id, self.plan_version, step_id, to.as_str(), reason.as_ref().map(Value::to_string), now_str(), e == StepEvent::Reset],
        )?;
        let code = reason
            .as_ref()
            .and_then(|r| r["unmet"][0]["reason"].as_str().or(r["reason"].as_str()))
            .map(str::to_string);
        self.log(
            c,
            Ev {
                kind: "step",
                step_id: Some(step_id),
                attempt_id: attempt.as_deref(),
                from: Some(from.as_str()),
                to: Some(to.as_str()),
                reason: code,
                detail: Value::Null,
            },
        )?;
        Ok(to)
    }

    /// 呼び出し元の役割。紐づいていない run は拒否する
    pub(crate) fn role(&self, c: &Connection, who: &Caller) -> Result<Role> {
        let run = match who {
            Caller::Human => return Ok(Role::Human),
            Caller::Run(r) => r,
        };
        if self.parent_run_id.as_ref() == Some(run) {
            return Ok(Role::Orchestrator(run.clone()));
        }
        let attempt: Option<String> = c
            .query_row(
                "SELECT id FROM step_attempts WHERE execution_id=?1 AND run_id=?2 ORDER BY rowid DESC LIMIT 1",
                [&self.id, run],
                |r| r.get(0),
            )
            .optional()?;
        match attempt {
            Some(attempt_id) => Ok(Role::Worker {
                run_id: run.clone(),
                attempt_id,
            }),
            None => Err(AppError::denied(tr!(
                "このセッションは、この作業の担当ではありません",
                "This session isn't part of this work"
            ))),
        }
    }

    pub(crate) fn plan(&self, c: &Connection) -> Result<Plan> {
        let v = self.plan_version.ok_or_else(|| {
            AppError::conflict(tr!(
                "計画がまだ確定していません",
                "The plan hasn't been confirmed yet"
            ))
        })?;
        plan_at(c, &self.id, v)
    }

    pub(crate) fn spec(&self, c: &Connection) -> Result<Spec> {
        let v = self.spec_version.ok_or_else(|| {
            AppError::conflict(tr!(
                "計画がまだ確定していません",
                "The plan hasn't been confirmed yet"
            ))
        })?;
        spec_at(c, &self.id, v)
    }
}

pub(crate) fn plan_at(c: &Connection, id: &str, version: i64) -> Result<Plan> {
    let s: String = c.query_row(
        "SELECT body_json FROM execution_plans WHERE execution_id=?1 AND version=?2",
        params![id, version],
        |r| r.get(0),
    )?;
    parse_err(&s)
}

pub(crate) fn spec_at(c: &Connection, id: &str, version: i64) -> Result<Spec> {
    let s: String = c.query_row(
        "SELECT body_json FROM execution_specs WHERE execution_id=?1 AND version=?2",
        params![id, version],
        |r| r.get(0),
    )?;
    parse_err(&s)
}

/// 人の判断が要る状態
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asks {
    Input,
    Final,
    Paused,
    /// 承認を待つ工程の数
    Gate(i64),
}

fn asks_person(c: &Connection, e: &Exec) -> Result<Option<Asks>> {
    Ok(match e.state {
        ExecState::AwaitingInput => Some(Asks::Input),
        ExecState::FinalReview => Some(Asks::Final),
        ExecState::Paused => Some(Asks::Paused),
        ExecState::Running => {
            let n: i64 = c.query_row(
                "SELECT count(*) FROM execution_steps WHERE execution_id=?1 AND plan_version=?2 AND state='awaiting_approval'",
                params![e.id, e.plan_version],
                |r| r.get(0),
            )?;
            (n > 0).then_some(Asks::Gate(n))
        }
        _ => None,
    })
}

/// 対象の版が今のものと違うとき
pub(crate) fn stale() -> AppError {
    AppError::conflict(tr!(
        "対象が更新されています。読み直してください",
        "The target has changed. Reload it"
    ))
}

impl Core {
    /// Yoke が行う更新（要求の照合なし）。履歴を1件も書かなければ、何も変えない
    pub(crate) fn exec_tx<T>(
        &self,
        id: &str,
        f: impl FnOnce(&Connection, &mut Exec) -> Result<T>,
    ) -> Result<T> {
        let (out, task, wrote, call) = self.db.tx(|tx| {
            let mut e = Exec::load(tx, id)?;
            let before = (e.last_seq, asks_person(tx, &e)?);
            let out = f(tx, &mut e)?;
            let wrote = e.last_seq != before.0;
            let mut call = None;
            if wrote {
                e.store(tx)?;
                let after = asks_person(tx, &e)?;
                if after != before.1 && e.actor != Actor::Human && after.is_some() {
                    call = Some(view::active_row(tx, id)?);
                }
            }
            Ok((out, e.task_id, wrote, call))
        })?;
        if wrote {
            self.exec_changed(id, &task);
        }
        if let Some(row) = call {
            self.notify_person(&task, &row);
        }
        Ok(out)
    }

    /// 人の返事が要る状態に入ったことを、承認の通知の設定に従って知らせる。押すと、決める画面（タスク）を開く
    fn notify_person(&self, task_id: &str, row: &Value) {
        let head = if row["waitingFor"] == "paused" {
            tr!("任せた作業が止まりました", "Handed-off work stopped")
        } else {
            tr!(
                "決めていただくことがあります",
                "Something needs your decision"
            )
        };
        let task = row["taskTitle"].as_str().unwrap_or("");
        let body = match row["ask"]["title"].as_str() {
            Some(ask) => trf!("{task}：{ask}", "{task}: {ask}"),
            None => task.to_string(),
        };
        if self.os_notify_on("notifyApproval") {
            self.sink.os_notify_task(head, &body, task_id);
        }
    }

    pub(crate) fn exec_changed(&self, id: &str, task_id: &str) {
        self.emit("executions", Some(id));
        self.emit("tasks", Some(task_id));
    }

    /// 要求による更新。同じ requestId・同じ内容なら前の結果を返し、内容が違えば競合。版が違えば競合
    pub(crate) fn exec_request(
        &self,
        req: &Req,
        who: &Caller,
        op: &str,
        f: impl FnOnce(&Connection, &mut Exec, &Role) -> Result<Reply>,
    ) -> Result<Value> {
        self.exec_tx(&req.id, |c, e| {
            let role = e.role(c, who)?;
            let past: Option<(String, Option<String>)> = c
                .query_row(
                    "SELECT request_hash, result_json FROM execution_events WHERE execution_id=?1 AND request_id=?2",
                    [&req.id, &req.request_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((hash, result)) = past {
                if hash != req.hash {
                    return Err(AppError::conflict(tr!(
                        "同じrequestIdで異なる内容の操作が要求されました",
                        "A different operation was requested with the same requestId"
                    )));
                }
                return Ok(result.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or(Value::Null));
            }
            if e.revision != req.expected {
                return Err(AppError::conflict(trf!(
                    "ほかの更新がありました。読み直してください（今の版は {n}）",
                    "It has changed. Reload it (the current revision is {n})",
                    n = e.revision
                )));
            }
            e.set_actor(role.clone());
            match f(c, e, &role)? {
                Reply::Refused(v) => Ok(v),
                Reply::Done(v) => {
                    e.log(c, Ev { kind: op, ..Default::default() })?;
                    c.execute(
                        "UPDATE execution_events SET request_id=?3, request_hash=?4, result_json=?5 WHERE execution_id=?1 AND seq=?2",
                        params![e.id, e.last_seq, req.request_id, req.hash, v.to_string()],
                    )?;
                    Ok(v)
                }
            }
        })
    }
}

fn only(role: &Role, allowed: Actor) -> Result<()> {
    if role.actor() == allowed {
        return Ok(());
    }
    Err(AppError::denied(match allowed {
        Actor::Human => tr!(
            "この操作は yoke の画面で人が行います",
            "Only a person can do this, in the yoke window"
        ),
        Actor::Orchestrator => tr!(
            "この操作は、この作業のまとめ役の会話だけが行えます",
            "Only this work's lead conversation can do this"
        ),
        _ => tr!(
            "この操作は、工程の担当だけが行えます",
            "Only the step's worker can do this"
        ),
    }))
}

pub(crate) fn new_execution_id() -> String {
    new_id("exec")
}
