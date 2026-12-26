//! 仕様と計画の提案・確定。

use super::{Caller, Ev, Exec, Reply, Req, only, problem, refused, spec_at, stale};
use crate::app::Core;
use crate::domain::execution::{
    ATTEMPTS_MAX, Actor, ExecEvent, ExecState, Fault, PLANS_MAX, Plan, Spec, StepState,
    dropped_questions, meaning_changed, validate, with_base_skills,
};
use crate::domain::gate::Reason;
use crate::error::{AppError, Result};
use crate::util::now_str;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use yoke_i18n::tr;

fn next_version(c: &Connection, table: &str, id: &str) -> Result<i64> {
    Ok(c.query_row(
        &format!("SELECT coalesce(max(version),0)+1 FROM {table} WHERE execution_id=?1"),
        [id],
        |r| r.get(0),
    )?)
}

/// 人が再開した回数だけ、計画の版の上限を増やす
fn plans_allowed(c: &Connection, id: &str) -> Result<i64> {
    let n: i64 = c.query_row(
        "SELECT count(*) FROM execution_events WHERE execution_id=?1 AND kind='resumed' AND reason=?2",
        params![id, Reason::PlanLimit.as_str()],
        |r| r.get(0),
    )?;
    Ok(PLANS_MAX * (n + 1))
}

/// 計画が指すスキル・エージェントが今もあるか
fn missing_refs(c: &Connection, plan: &Plan) -> Result<Vec<Value>> {
    let mut out = vec![];
    for s in &plan.steps {
        for k in &s.skill_ids {
            let ok: bool = c.query_row(
                "SELECT count(*)>0 FROM skills WHERE id=?1 AND archived_at IS NULL",
                [k],
                |r| r.get(0),
            )?;
            if !ok {
                out.push(problem(
                    "UNKNOWN_SKILL",
                    &format!("{}→{k}", s.id),
                    tr!("スキルがありません", "The skill doesn't exist"),
                ));
            }
        }
        if let Some(p) = &s.profile_id {
            let ok: bool = c.query_row(
                "SELECT count(*)>0 FROM profiles WHERE id=?1 AND archived_at IS NULL",
                [p],
                |r| r.get(0),
            )?;
            if !ok {
                out.push(problem(
                    "UNKNOWN_PROFILE",
                    &format!("{}→{p}", s.id),
                    tr!("エージェントがありません", "The agent doesn't exist"),
                ));
            }
        }
    }
    Ok(out)
}

impl Core {
    /// 親が仕様と計画を出す。質問が残っていれば回答待ち、人の合意が要れば確認待ち、どちらでもなければその場で確定する
    pub fn execution_propose(&self, who: &Caller, p: &Value) -> Result<Value> {
        let req = Req::parse("propose", p)?;
        let shape = |e: serde_json::Error| {
            AppError::validation(yoke_i18n::trf!(
                "仕様・計画の形が正しくありません：{e}",
                "The spec or plan is malformed: {e}",
                e = e
            ))
        };
        let spec: Spec = serde_json::from_value(p["spec"].clone()).map_err(shape)?;
        let plan: Option<Plan> = match &p["plan"] {
            Value::Null => None,
            v => Some(serde_json::from_value(v.clone()).map_err(shape)?),
        };
        let reason = p["reason"].as_str().unwrap_or("").trim().to_string();
        if reason.chars().count() > 1000 || crate::domain::tool::has_secret(&reason) {
            return Err(AppError::validation(tr!(
                "理由は1000文字までで、秘密の値を入れないでください",
                "Keep the reason under 1000 characters and free of secrets"
            )));
        }
        self.exec_request(&req, who, "propose", |c, e, role| {
            only(role, Actor::Orchestrator)?;
            if !matches!(e.state, ExecState::Drafting | ExecState::AwaitingInput | ExecState::Ready | ExecState::Running) {
                return Err(AppError::conflict(tr!(
                    "止まっているか、最終確認の途中です",
                    "It is paused or in the final check"
                )));
            }
            if active_step(c, e)? {
                return Ok(refused(vec![problem(
                    "ACTIVE_ATTEMPT",
                    "",
                    tr!("担当が作業中です。終わってから計画を変えてください", "A worker is active. Change the plan after it finishes"),
                )]));
            }
            let asked: Option<String> = c
                .query_row(
                    "SELECT body_json FROM execution_specs WHERE execution_id=?1 ORDER BY version DESC LIMIT 1",
                    [&e.id],
                    |r| r.get(0),
                )
                .optional()?;
            let asked: Vec<String> = asked
                .and_then(|s| serde_json::from_str::<Spec>(&s).ok())
                .map(|s| s.open_questions)
                .unwrap_or_default();
            let mut found = dropped_questions(&asked, &spec);
            let current = match (e.spec_version, e.plan_version) {
                (Some(_), Some(_)) => Some((e.spec(c)?, e.plan(c)?)),
                _ => None,
            };
            let asking = spec.open_questions.iter().any(|q| !q.trim().is_empty());
            let plan = with_base_skills(plan.unwrap_or_default(), &e.base);
            found.extend(
                validate(&spec, &plan, &e.base, current.as_ref().map(|(s, p)| (s, p)))
                    .into_iter()
                    // 質問が残っている間は、計画の形は問わない
                    .filter(|x| !asking || matches!(x.code, Fault::EmptyGoal | Fault::TooLarge | Fault::Secret)),
            );
            let mut problems: Vec<Value> = found.iter().map(|x| json!(x)).collect();
            if !asking {
                problems.extend(missing_refs(c, &plan)?);
            }
            if !problems.is_empty() {
                return Ok(refused(problems));
            }
            let versions = next_version(c, "execution_specs", &e.id)?.max(next_version(c, "execution_plans", &e.id)?);
            if versions > plans_allowed(c, &e.id)? {
                e.pause_by_yoke(c, Reason::PlanLimit)?;
                return Ok(Reply::Done(json!({ "accepted": false, "problems": [problem("PLAN_LIMIT", "", Reason::PlanLimit.text())] })));
            }
            // まだ決まっていない前の案は、新しい案に置き換える
            for t in ["execution_specs", "execution_plans"] {
                c.execute(&format!("UPDATE {t} SET state='superseded' WHERE execution_id=?1 AND state='proposed'"), [&e.id])?;
            }
            let sv = match &current {
                Some((s, _)) if *s == spec => e.spec_version.unwrap_or(1),
                _ => {
                    let v = next_version(c, "execution_specs", &e.id)?;
                    c.execute(
                        "INSERT INTO execution_specs(execution_id, version, state, body_json, created_at) VALUES(?1,?2,'proposed',?3,?4)",
                        params![e.id, v, serde_json::to_string(&spec)?, now_str()],
                    )?;
                    v
                }
            };
            if asking {
                e.as_yoke(|e| e.go(c, ExecEvent::InputNeeded, "questions", None))?;
                return Ok(Reply::Done(json!({
                    "accepted": true, "state": e.state.as_str(), "specVersion": sv, "questions": spec.open_questions
                })));
            }
            let pv = next_version(c, "execution_plans", &e.id)?;
            c.execute(
                "INSERT INTO execution_plans(execution_id, version, spec_version, state, body_json, reason, created_at) VALUES(?1,?2,?3,'proposed',?4,?5,?6)",
                params![e.id, pv, sv, serde_json::to_string(&plan)?, reason, now_str()],
            )?;
            let changed = current.as_ref().is_some_and(|(s, _)| meaning_changed(s, &spec));
            // 初回にプレイブックの範囲を絞るときは、自動確定の設定でも人が判断する。
            if e.policy.confirm_plan || changed || (current.is_none() && !plan.omitted.is_empty()) {
                e.as_yoke(|e| e.go(c, ExecEvent::InputNeeded, "plan_waiting", None))?;
            } else {
                e.as_yoke(|e| confirm(c, e, sv, pv, &plan))?;
            }
            Ok(Reply::Done(json!({
                "accepted": true, "state": e.state.as_str(), "specVersion": sv, "planVersion": pv,
                "confirmed": e.plan_version == Some(pv)
            })))
        })
    }

    /// 人が案を認める・却下する。画面で見た版と違えば競合
    pub(super) fn decide_plan(
        &self,
        req: &Req,
        p: &Value,
        approve: bool,
        reason: &str,
    ) -> Result<Value> {
        let (sv, pv) = (p["specVersion"].as_i64(), p["planVersion"].as_i64());
        self.exec_request(req, &Caller::Human, "decide_plan", |c, e, _| {
            let row: Option<(i64, i64, String)> = c
                .query_row(
                    "SELECT version, spec_version, body_json FROM execution_plans WHERE execution_id=?1 AND state='proposed'",
                    [&e.id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let Some((v, s, body)) = row else {
                return Err(stale());
            };
            if e.state != ExecState::AwaitingInput || Some(v) != pv || Some(s) != sv {
                return Err(stale());
            }
            if approve {
                confirm(c, e, s, v, &serde_json::from_str(&body)?)?;
                // 承認に添えた一言は、まとめ役と担当へ言葉のまま渡す（view の decisions）
                c.execute(
                    "UPDATE execution_plans SET note=?3 WHERE execution_id=?1 AND version=?2",
                    params![e.id, v, reason],
                )?;
            } else {
                c.execute(
                    "UPDATE execution_plans SET state='rejected', decided_by='human', decided_at=?3, reason=?4 WHERE execution_id=?1 AND version=?2",
                    params![e.id, v, now_str(), reason],
                )?;
                c.execute("UPDATE execution_specs SET state='rejected' WHERE execution_id=?1 AND state='proposed'", [&e.id])?;
                e.go(c, ExecEvent::BackToDraft, "plan_rejected", None)?;
            }
            Ok(Reply::Done(json!({ "accepted": true, "state": e.state.as_str(), "planVersion": v })))
        })
    }
}

/// 担当が動いているか（工程の状態で見る）
fn active_step(c: &Connection, e: &Exec) -> Result<bool> {
    let Some(v) = e.plan_version else {
        return Ok(false);
    };
    Ok(c.query_row(
        "SELECT count(*)>0 FROM execution_steps WHERE execution_id=?1 AND plan_version=?2 AND state IN ('assigned','running','submitted','checking')",
        params![e.id, v],
        |r| r.get(0),
    )?)
}

/// 案を確定する。工程はすべて最初から判定し直す（前の版の合格・承認は使わない。成果物の履歴は残る）
fn confirm(c: &Connection, e: &mut Exec, spec_v: i64, plan_v: i64, plan: &Plan) -> Result<()> {
    let now = now_str();
    let by = if e.actor == Actor::Human {
        "human"
    } else {
        "yoke"
    };
    // 仕様が同じ版のままなら、確定済みのまま残す
    c.execute(
        "UPDATE execution_specs SET state='superseded' WHERE execution_id=?1 AND state='confirmed' AND version<>?2",
        params![e.id, spec_v],
    )?;
    c.execute(
        "UPDATE execution_plans SET state='superseded' WHERE execution_id=?1 AND state='confirmed'",
        [&e.id],
    )?;
    c.execute(
        "UPDATE execution_specs SET state='confirmed' WHERE execution_id=?1 AND version=?2",
        params![e.id, spec_v],
    )?;
    c.execute(
        "UPDATE execution_plans SET state='confirmed', decided_by=?3, decided_at=?4 WHERE execution_id=?1 AND version=?2",
        params![e.id, plan_v, by, now],
    )?;
    for s in &plan.steps {
        c.execute(
            "INSERT INTO execution_steps(execution_id, plan_version, step_id, state, allowance, updated_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![e.id, plan_v, s.id, StepState::Pending.as_str(), ATTEMPTS_MAX, now],
        )?;
    }
    e.spec_version = Some(spec_v);
    e.plan_version = Some(plan_v);
    e.final_digest = None;
    e.final_decision = None;
    e.go(c, ExecEvent::PlanConfirmed, "plan_confirmed", None)?;
    e.log(
        c,
        Ev {
            kind: "plan",
            detail: json!({ "specVersion": spec_v, "planVersion": plan_v, "by": by }),
            ..Default::default()
        },
    )
}

/// 直前に確定していた仕様（差分を見せるため）
pub(super) fn previous_spec(c: &Connection, e: &Exec) -> Result<Option<Spec>> {
    e.spec_version.map(|v| spec_at(c, &e.id, v)).transpose()
}
