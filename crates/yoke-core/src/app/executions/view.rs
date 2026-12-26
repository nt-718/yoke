//! 管理実行の照会。親・画面には全体、担当には自分の工程だけを返す。

use super::judge::{Artifact, artifacts, attempts_of, facts, fill, steps_now};
use super::plan::previous_spec;
use super::steps::{digest, final_ok};
use super::{Caller, Exec, Role, plan_at, spec_at};
use crate::app::{Core, query_json, query_one_json};
use crate::domain::execution::{
    ExecState, Facts, Plan, StepState, completion, evaluate_step, next_actions,
};
use crate::domain::gate::{GateKind, Outcome, Reason};
use crate::error::{AppError, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

/// 理由コードに文を添える
fn reason_json(code: &str) -> Value {
    json!({ "code": code, "text": Reason::parse(code).map(Reason::text) })
}

impl Core {
    /// タスクの管理実行（新しい順）。一覧に出す分だけ
    pub fn execution_list(&self, task_id: &str) -> Result<Vec<Value>> {
        self.db.with(|c| {
            query_json(
                c,
                "SELECT id, task_id, state, stop_reason, parent_session_id, parent_run_id, plan_version, revision, last_seq, created_at, updated_at, ended_at,
                        (SELECT json_group_array(DISTINCT r.session_id) FROM step_attempts a JOIN runs r ON r.id=a.run_id WHERE a.execution_id=task_executions.id) AS worker_session_ids_json
                 FROM task_executions WHERE task_id=?1 ORDER BY created_at DESC, rowid DESC",
                [task_id],
            )
        })
    }

    /// 任せていること（終わっていないもの。待っているものを先に、古い順）。人に求めていることがあれば `waitingFor` と `ask` を付ける。
    /// ホーム・サイドメニュー・対応待ちの件数・通知・アシスタントが、この1つを使う（DEC-20261226-hand-off）
    pub fn executions_active(&self) -> Result<Vec<Value>> {
        let mut rows = self.db.with(|c| {
            let ids: Vec<String> = c
                .prepare_cached(
                    "SELECT e.id FROM task_executions e JOIN tasks t ON t.id=e.task_id
                     WHERE t.archived_at IS NULL AND e.state NOT IN ('completed','cancelled','failed') ORDER BY e.updated_at, e.rowid",
                )?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            ids.iter().map(|id| active_row(c, id)).collect::<Result<Vec<_>>>()
        })?;
        for r in &mut rows {
            let id = r["id"].as_str().unwrap_or("").to_string();
            let run = r["parentRunId"].as_str().map(str::to_string);
            let seq = r["lastSeq"].as_i64().unwrap_or(0);
            if r["waitingFor"] == "questions" && self.answer_in_hand(&id, run.as_deref(), seq) {
                r["waitingFor"] = Value::Null;
                r["ask"] = Value::Null;
            } else if r["waitingFor"].is_null()
                && let Some(w) = self.lead_stopped(&id, run.as_deref(), seq)
            {
                r["waitingFor"] = w["kind"].clone();
                r["ask"] = json!({ "title": super::watch::lead_title(w["limit"].as_u64()) });
            }
        }
        rows.sort_by_key(|r| r["waitingFor"].is_null());
        Ok(rows)
    }

    /// 任せていることのうち、人の返事を待っているもの
    pub fn executions_waiting(&self) -> Result<Vec<Value>> {
        let mut rows = self.executions_active()?;
        rows.retain(|r| !r["waitingFor"].is_null());
        Ok(rows)
    }

    /// 今の状態。担当には自分の工程だけを返す
    pub fn execution_get(&self, who: &Caller, exec_id: &str) -> Result<Value> {
        let contents = self.exec_contents(exec_id)?;
        let mut seen = None;
        let mut human = false;
        let mut v = self.db.with(|c| {
            let e = Exec::load(c, exec_id)?;
            let role = e.role(c, who)?;
            seen = matches!(role, Role::Orchestrator(_)).then_some(e.last_seq);
            human = matches!(role, Role::Human);
            match role {
                Role::Worker { attempt_id, .. } => worker_view(c, &e, &attempt_id, &contents),
                role => {
                    let mut v = full_view(c, &e, &contents)?;
                    if matches!(role, Role::Human) {
                        v["runs"] = json!(query_json(
                            c,
                            "SELECT r.id, r.session_id, r.process_state, r.activity_state, a.step_id, a.id AS attempt_id FROM step_attempts a JOIN runs r ON r.id=a.run_id
                             WHERE a.execution_id=?1 AND a.rowid=(SELECT max(x.rowid) FROM step_attempts x WHERE x.run_id=r.id) ORDER BY a.rowid",
                            [exec_id],
                        )?);
                    }
                    Ok(v)
                }
            }
        })?;
        if let Some(seq) = seen {
            self.exec_seen.lock().insert(exec_id.into(), seq);
        }
        if human {
            let run = v["parentRunId"].as_str().map(str::to_string);
            let seq = v["lastSeq"].as_i64().unwrap_or(0);
            let answered = self.answer_in_hand(exec_id, run.as_deref(), seq);
            let lead = self.lead_stopped(exec_id, run.as_deref(), seq);
            if let Some(l) = v["waiting"].as_array_mut() {
                l.retain(|w| !(answered && w["kind"] == "questions"));
                l.extend(lead);
            }
        }
        Ok(v)
    }

    /// セッションが入っている管理実行（会話の画面から、タスクの管理実行へ移るため）。なければ null
    pub fn execution_for_run(&self, run_id: &str) -> Result<Value> {
        let Some(id) = self.execution_of_run(run_id)? else {
            return Ok(Value::Null);
        };
        self.db.with(|c| {
            let mut v = query_one_json(
                c,
                "SELECT e.id, e.task_id, e.state, e.parent_run_id, a.step_id, a.state AS attempt_state, a.number, a.plan_version
                 FROM task_executions e LEFT JOIN step_attempts a ON a.execution_id=e.id AND a.run_id=?2 WHERE e.id=?1 ORDER BY a.rowid DESC LIMIT 1",
                [id.as_str(), run_id],
            )?
            .unwrap_or(Value::Null);
            // 担当の会話には、内部の ID ではなく「何番目の工程の、だれか」を出す
            if let (Some(step), Some(version)) = (v["stepId"].as_str(), v["planVersion"].as_i64()) {
                let e = Exec::load(c, &id)?;
                let plan = plan_at(c, &id, version)?;
                if let Some(i) = plan.steps.iter().position(|s| s.id == step) {
                    v["step"] = json!({ "id": step, "title": plan.steps[i].title, "index": i + 1, "agent": agent_names(c, &e, &plan)?.get(step) });
                }
            }
            Ok(v)
        })
    }

    /// 履歴（seq より後のもの）。担当には出さない
    pub fn execution_events(&self, who: &Caller, exec_id: &str, after: i64) -> Result<Vec<Value>> {
        self.db.with(|c| {
            let e = Exec::load(c, exec_id)?;
            if matches!(e.role(c, who)?, Role::Worker { .. }) {
                return Err(AppError::denied(tr!(
                    "担当は自分の工程だけを見られます",
                    "A worker can only see its own step"
                )));
            }
            query_json(
                c,
                "SELECT seq, at, actor, run_id, kind, step_id, attempt_id, from_state, to_state, reason, detail_json FROM execution_events WHERE execution_id=?1 AND seq>?2 ORDER BY seq LIMIT 500",
                params![exec_id, after],
            )
        })
    }

    /// 状態が変わる（seq が after を超える）まで待つ。期限が来たら今の状態を返す
    pub fn execution_wait(
        &self,
        who: &Caller,
        exec_id: &str,
        after: i64,
        timeout: Duration,
    ) -> Result<Value> {
        let until = Instant::now() + timeout;
        loop {
            // 担当が資料を読んだ記録では起こさない
            let moved: bool = self.db.with(|c| {
                Exec::load(c, exec_id)?.role(c, who)?;
                Ok(c.query_row(
                    "SELECT count(*)>0 FROM execution_events WHERE execution_id=?1 AND seq>?2 AND kind<>'read'",
                    params![exec_id, after],
                    |r| r.get(0),
                )?)
            })?;
            if moved || Instant::now() >= until {
                let mut v = self.execution_get(who, exec_id)?;
                v["timedOut"] = json!(!moved);
                return Ok(v);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

/// 任せていることの1行：今の工程・終わった数・次に人が決める工程・いま求めていること
pub(super) fn active_row(c: &Connection, id: &str) -> Result<Value> {
    let e = Exec::load(c, id)?;
    let mut r = query_one_json(
        c,
        "SELECT e.id, e.task_id, t.title AS task_title, p.id AS project_id, p.display_name AS project_name, s.adapter, e.state,
                e.parent_run_id, e.parent_session_id, e.last_seq, e.updated_at,
                (SELECT json_group_array(DISTINCT a.run_id) FROM step_attempts a WHERE a.execution_id=e.id AND a.run_id IS NOT NULL) AS worker_run_ids_json
         FROM task_executions e JOIN tasks t ON t.id=e.task_id JOIN projects p ON p.id=t.project_id LEFT JOIN sessions s ON s.id=e.parent_session_id
         WHERE e.id=?1",
        [id],
    )?
    .unwrap_or(Value::Null);
    r["finalApproval"] = json!(e.policy.final_approval);
    r["stopReason"] = e.stop_reason.as_deref().map_or(Value::Null, reason_json);
    let mut ask: Option<(&str, Value)> = None;
    if let Some(version) = e.plan_version {
        let plan = plan_at(c, id, version)?;
        let now = steps_now(c, &e)?;
        let names = agent_names(c, &e, &plan)?;
        let at = |i: usize| {
            now.get(&plan.steps[i].id)
                .map_or(StepState::Pending, |s| s.state)
        };
        let closed = |s: StepState| matches!(s, StepState::Passed | StepState::Skipped);
        let row = |i: usize| {
            let s = &plan.steps[i];
            json!({ "id": s.id, "title": s.title, "index": i + 1, "state": at(i).as_str(), "agent": names.get(&s.id) })
        };
        let all = 0..plan.steps.len();
        r["stepsTotal"] = json!(plan.steps.len());
        r["stepsDone"] = json!(all.clone().filter(|i| closed(at(*i))).count());
        // 進んでいる工程があればそれを、なければ次に始める工程を「今」とする
        let current = all
            .clone()
            .find(|i| !closed(at(*i)) && at(*i) != StepState::Pending)
            .or_else(|| all.clone().find(|i| !closed(at(*i))));
        if let Some(i) = current {
            let s = &plan.steps[i];
            r["step"] = row(i);
            let attempt = query_one_json(
                c,
                "SELECT a.run_id, a.started_at, a.state, r.activity_state FROM execution_steps x JOIN step_attempts a ON a.id=x.current_attempt_id LEFT JOIN runs r ON r.id=a.run_id
                 WHERE x.execution_id=?1 AND x.plan_version=?2 AND x.step_id=?3",
                params![id, version, s.id],
            )?
            .unwrap_or(Value::Null);
            r["step"]["runId"] = attempt["runId"].clone();
            r["step"]["startedAt"] = attempt["startedAt"].clone();
            if at(i) == StepState::AwaitingApproval {
                let a = artifacts(c, id)?.remove(&s.id);
                let g = s.gates.iter().find(|g| g.kind == GateKind::Approval);
                ask = Some((
                    "gate",
                    ask_or_text(
                        a.as_ref().and_then(|a| a.ask.as_ref()),
                        g.map_or("", |g| &g.text),
                        &s.title,
                    ),
                ));
            } else if attempt["state"] == "running"
                && attempt["activityState"] == "response_finished"
            {
                ask = Some((
                    "worker",
                    json!({ "title": tr!("担当が結果を出さないまま止まっています。会話を見てください", "A worker stopped without giving a result. Check its conversation") }),
                ));
            }
        }
        // 次に声をかける工程（今の承認待ちは除く）
        r["nextAsk"] = all
            .clone()
            .find(|i| {
                matches!(
                    at(*i),
                    StepState::Pending
                        | StepState::Assigned
                        | StepState::Running
                        | StepState::Submitted
                        | StepState::Checking
                        | StepState::Rework
                        | StepState::Held
                ) && plan.steps[*i]
                    .gates
                    .iter()
                    .any(|g| g.kind == GateKind::Approval)
            })
            .map_or(Value::Null, row);
    }
    let title = |s: &str| json!({ "title": s });
    match e.state {
        ExecState::AwaitingInput => {
            let p = proposal(c, &e)?;
            ask = Some(if p["plan"].is_null() {
                let q = p["spec"]["openQuestions"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let n = q.len();
                (
                    "questions",
                    title(&match (n, q.first().and_then(Value::as_str)) {
                        (1, Some(q)) => q.to_string(),
                        _ => trf!(
                            "教えていただきたいことが{n}件あります",
                            "{n} questions for you"
                        ),
                    }),
                )
            } else {
                (
                    "plan",
                    title(tr!(
                        "この進め方で始めてよいですか",
                        "Can we start this way?"
                    )),
                )
            });
        }
        ExecState::FinalReview => {
            ask = Some((
                "final",
                title(tr!(
                    "できあがりました。完了にしてよいですか",
                    "It's ready. Can we call it done?"
                )),
            ));
        }
        // 自分で止めたものは、返事を求めない
        ExecState::Paused => {
            ask = (e.stop_reason != Some(Reason::PausedByUser.as_str())).then(|| {
                let why = r["stopReason"]["text"].as_str().unwrap_or("").to_string();
                (
                    "paused",
                    title(&trf!(
                        "止まっています（{why}）。続けてよいですか",
                        "It stopped ({why}). Shall we continue?"
                    )),
                )
            });
        }
        _ => {}
    }
    if let Some((kind, v)) = ask {
        r["waitingFor"] = json!(kind);
        r["ask"] = v;
    } else {
        r["waitingFor"] = Value::Null;
    }
    Ok(r)
}

/// 決めてもらうこと。v25 までの成果物には無いので、判定の「見るところ」を問いに使う
fn ask_or_text(ask: Option<&Value>, text: &str, step: &str) -> Value {
    ask.cloned().unwrap_or_else(
        || json!({ "title": if text.trim().is_empty() { step } else { text.trim() } }),
    )
}

/// 確定待ちの案（計画のない質問だけの案も含む）
fn proposal(c: &Connection, e: &Exec) -> Result<Value> {
    let plan: Option<(i64, i64, String)> = c
        .query_row(
            "SELECT version, spec_version, reason FROM execution_plans WHERE execution_id=?1 AND state='proposed'",
            [&e.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    if let Some((v, s, reason)) = plan {
        let previous = previous_spec(c, e)?;
        let plan = plan_at(c, &e.id, v)?;
        return Ok(json!({
            "planVersion": v, "specVersion": s, "reason": reason,
            "spec": spec_at(c, &e.id, s)?, "plan": plan, "agents": agent_names(c, e, &plan)?,
            "previousSpec": previous,
            "previousPlan": e.plan_version.map(|v| plan_at(c, &e.id, v)).transpose()?
        }));
    }
    let spec: Option<i64> = c
        .query_row(
            "SELECT version FROM execution_specs WHERE execution_id=?1 AND state='proposed'",
            [&e.id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match spec {
        Some(v) => json!({ "specVersion": v, "spec": spec_at(c, &e.id, v)? }),
        None => Value::Null,
    })
}

/// 依頼者が決めたこと。承認に添えた返事も、まとめ役と担当へ言葉のまま渡す
fn decisions(c: &Connection, e: &Exec, version: i64, plan: &Plan) -> Result<Vec<Value>> {
    // 進め方への一言は、計画を直した後も効く
    let notes: Vec<String> = c
        .prepare_cached(
            "SELECT note FROM execution_plans WHERE execution_id=?1 AND version<=?2 AND note<>'' ORDER BY version",
        )?
        .query_map(params![e.id, version], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut list = vec![];
    if !notes.is_empty() {
        list.push(json!({ "stepId": null, "title": tr!("進め方", "The plan"), "said": notes }));
    }
    let mut st = c.prepare_cached(
        "SELECT g.step_id, g.detail_json FROM gate_evidence g
         JOIN execution_steps x ON x.execution_id=g.execution_id AND x.plan_version=g.plan_version AND x.step_id=g.step_id AND x.current_attempt_id=g.attempt_id
         WHERE g.execution_id=?1 AND g.plan_version=?2 AND g.source='human' AND g.verdict='pass' AND x.state='passed' ORDER BY g.rowid",
    )?;
    let rows = st.query_map(params![e.id, version], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    // やり直しに戻った工程の返事は使わない。承認が2つある工程は、後の返事が全部を含む
    let mut said: BTreeMap<String, Value> = BTreeMap::new();
    for r in rows {
        let (step, detail) = r?;
        let detail: Value = serde_json::from_str(&detail)?;
        said.insert(step, detail);
    }
    list.extend(plan.steps.iter().filter_map(|s| {
        let d = said
            .get(&s.id)
            .filter(|d| d.as_array().is_some_and(|l| !l.is_empty()))?;
        Some(json!({ "stepId": s.id, "title": s.title, "said": d }))
    }));
    Ok(list)
}

fn full_view(c: &Connection, e: &Exec, contents: &super::judge::Contents) -> Result<Value> {
    let mut v = query_one_json(
        c,
        "SELECT id, task_id, (SELECT project_id FROM tasks WHERE id=task_id) AS project_id, state, paused_from, request, playbook_json, policy_json, parent_session_id, parent_run_id, spec_version, plan_version, report_json, revision, last_seq, created_at, updated_at, ended_at
         FROM task_executions WHERE id=?1",
        [&e.id],
    )?
    .unwrap_or(Value::Null);
    v["stopReason"] = e.stop_reason.as_deref().map_or(Value::Null, reason_json);
    v["base"] = json!(e.base);
    v["proposal"] = proposal(c, e)?;
    // 却下された直後だけ、その理由を親に渡す
    v["rejected"] = query_one_json(
        c,
        "SELECT version AS plan_version, reason FROM execution_plans WHERE execution_id=?1 AND version=(SELECT max(version) FROM execution_plans WHERE execution_id=?1) AND state='rejected'",
        [&e.id],
    )?
    .unwrap_or(Value::Null);
    let Some(version) = e.plan_version else {
        v["steps"] = json!([]);
        v["waiting"] = waiting(e, None, &v, "", &Default::default());
        v["nextActions"] = json!(next_actions(e.state, None, &Default::default()));
        return Ok(v);
    };
    let plan = plan_at(c, &e.id, version)?;
    let spec = e.spec(c)?;
    let (f, notes) = facts(c, e, contents)?;
    let arts = artifacts(c, &e.id)?;
    let asks = asks_now(&arts, &f);
    let names = agent_names(c, e, &plan)?;
    let mut steps = vec![];
    let mut passed: Vec<(String, String, String)> = vec![];
    for s in &plan.steps {
        let state = f.steps.get(&s.id).map_or(StepState::Pending, |x| x.state);
        let mut ev = evaluate_step(s, &f);
        fill(&mut ev.unmet, &ev.gates, &notes);
        let (used, max) = attempts_of(c, e, &s.id)?;
        let why: Option<String> = c.query_row(
            "SELECT reason_json FROM execution_steps WHERE execution_id=?1 AND plan_version=?2 AND step_id=?3",
            params![e.id, version, s.id],
            |r| r.get(0),
        )?;
        let gates: Vec<Value> = s
            .gates
            .iter()
            .zip(&ev.gates)
            .map(|(g, (_, j))| {
                if j.outcome == Outcome::Passed {
                    passed.extend(
                        g.criteria
                            .iter()
                            .map(|x| (x.clone(), s.id.clone(), g.id.clone())),
                    );
                }
                let mut o = json!(g);
                o["target"] = json!(g.target_or(&s.id));
                o["onFail"] = json!(g.return_to(&s.id));
                o["outcome"] = json!(j.outcome);
                o["reason"] = reason_json(&j.reason.as_str());
                o["evidenceId"] = json!(j.evidence_id);
                o["detail"] = json!(notes.of(j));
                o
            })
            .collect();
        let mut o = json!({
            "id": s.id, "title": s.title, "required": s.required, "needs": s.needs, "output": s.output,
            "instructions": s.instructions, "skillIds": s.skill_ids, "profileId": s.profile_id, "agent": names.get(&s.id),
            "state": state.as_str(), "gates": gates, "attemptsUsed": used, "attemptsMax": max,
            "reason": why.and_then(|w| serde_json::from_str::<Value>(&w).ok()),
            "attempts": query_json(
                c,
                "SELECT a.id, a.number, a.state, a.run_id, a.stop_reason, a.created_at, a.started_at, a.ended_at, r.process_state, r.activity_state
                 FROM step_attempts a LEFT JOIN runs r ON r.id=a.run_id WHERE a.execution_id=?1 AND a.plan_version=?2 AND a.step_id=?3 ORDER BY a.number",
                params![e.id, version, s.id],
            )?,
            "evidence": query_json(
                c,
                "SELECT id, gate_id, attempt_id, artifact_id, artifact_version, artifact_hash, source, run_id, verdict, reason, detail_json, created_at FROM gate_evidence WHERE execution_id=?1 AND plan_version=?2 AND step_id=?3 ORDER BY rowid",
                params![e.id, version, s.id],
            )?,
        });
        // 今の試行が出したものだけを「今の成果物」にする。前の版は版の数で分かる
        o["artifact"] = arts.get(&s.id).map_or(Value::Null, |a| {
            json!({
                "artifactId": a.target.artifact_id, "version": a.target.version, "hash": a.target.hash, "kind": a.kind,
                "path": a.path, "bytes": a.bytes, "summary": a.summary, "attemptId": a.attempt_id,
                "current": f.steps.get(&s.id).is_some_and(|x| x.attempt_id.as_deref() == Some(&a.attempt_id)),
                "readable": f.artifacts.get(&s.id).is_some_and(|x| x.readable)
            })
        });
        steps.push(o);
    }
    v["spec"] = json!(spec);
    v["omitted"] = json!(plan.omitted);
    v["decisions"] = json!(decisions(c, e, version, &plan)?);
    v["criteria"] = json!(
        spec.criteria
            .iter()
            .map(|cr| {
                let gates: Vec<Value> = plan
                    .steps
                    .iter()
                    .flat_map(|s| s.gates.iter().map(move |g| (s, g)))
                    .filter(|(_, g)| g.criteria.contains(&cr.id))
                    .map(|(s, g)| {
                        let ok = passed
                            .iter()
                            .any(|(x, a, b)| *x == cr.id && *a == s.id && *b == g.id);
                        json!({ "stepId": s.id, "gateId": g.id, "kind": g.kind.as_str(), "passed": ok })
                    })
                    .collect();
                json!({ "id": cr.id, "text": cr.text, "gates": gates })
            })
            .collect::<Vec<_>>()
    );
    v["steps"] = json!(steps);
    let set = digest(e, &f);
    if matches!(
        e.state,
        ExecState::Ready | ExecState::Running | ExecState::FinalReview | ExecState::Paused
    ) {
        v["unmet"] = json!(
            completion(&spec, &plan, &f, final_ok(e, &set))
                .iter()
                .map(|u| u.json())
                .collect::<Vec<_>>()
        );
    }
    v["waiting"] = waiting(e, Some((&plan, &f)), &v, &set, &asks);
    let mut actions = next_actions(e.state, Some(&plan), &f.steps);
    // 引き継ぎ直後の委任には理由を添え、まとめ役が残りの負荷を見積もり直せるようにする。
    if actions.iter().any(|a| a["action"] == "delegate") {
        let handoff = query_one_json(
            c,
            "SELECT step_id, reason FROM execution_events WHERE execution_id=?1 AND kind='handoff'
             AND seq=(SELECT max(seq) FROM execution_events WHERE execution_id=?1 AND kind<>'read')",
            [&e.id],
        )?;
        if let Some(h) = handoff {
            for a in &mut actions {
                if a["action"] == "delegate" && a["stepId"] == h["stepId"] {
                    a["handoffReason"] = h["reason"].clone();
                }
            }
        }
    }
    v["nextActions"] = json!(actions);
    Ok(v)
}

/// 今の試行が出した「決めてもらうこと」。開くファイルは、出した run の作業場所から読む
fn asks_now(arts: &BTreeMap<String, Artifact>, f: &Facts) -> BTreeMap<String, Value> {
    arts.iter()
        .filter(|(id, a)| {
            f.steps
                .get(*id)
                .is_some_and(|s| s.attempt_id.as_deref() == Some(&a.attempt_id))
        })
        .filter_map(|(id, a)| {
            let mut ask = a.ask.clone()?;
            ask["runId"] = json!(a.run_id);
            Some((id.clone(), ask))
        })
        .collect()
}

/// 工程ごとの担当の名前とアイコン。選んでいない工程は、まとめ役と同じエージェント
fn agent_names(c: &Connection, e: &Exec, plan: &Plan) -> Result<BTreeMap<String, Value>> {
    let own: Option<String> = c
        .query_row(
            "SELECT json_extract(profile_snapshot_json,'$.profileId') FROM sessions WHERE id=?1",
            [&e.parent_session_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let mut out = BTreeMap::new();
    for s in &plan.steps {
        let Some(id) = s.profile_id.as_ref().or(own.as_ref()) else {
            continue;
        };
        if let Some(v) = query_one_json(
            c,
            "SELECT id, name, json_extract(config_json,'$.icon') AS icon FROM profiles WHERE id=?1",
            [id],
        )? {
            out.insert(s.id.clone(), v);
        }
    }
    Ok(out)
}

/// 人の判断を待っているもの。判断に付ける版・ハッシュも一緒に返す
fn waiting(
    e: &Exec,
    now: Option<(&Plan, &Facts)>,
    v: &Value,
    digest: &str,
    asks: &BTreeMap<String, Value>,
) -> Value {
    let mut out = vec![];
    if e.state == ExecState::AwaitingInput {
        let p = &v["proposal"];
        out.push(if p["plan"].is_null() {
            json!({ "kind": "questions", "questions": p["spec"]["openQuestions"] })
        } else {
            json!({ "kind": "plan", "specVersion": p["specVersion"], "planVersion": p["planVersion"] })
        });
    }
    if e.state == ExecState::FinalReview {
        out.push(json!({ "kind": "final", "digest": digest }));
    }
    // 担当が、提出しないまま応答を終えた・確認や質問で止まっている（人が担当の会話を開いて進める）
    for (s, a) in v["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s, s["attempts"].as_array()?.last()?)))
    {
        if a["state"] == "running"
            && let Some(x @ ("response_finished" | "awaiting_approval" | "awaiting_input")) =
                a["activityState"].as_str()
        {
            out.push(
                json!({ "kind": "worker", "stepId": s["id"], "runId": a["runId"], "activity": x }),
            );
        }
    }
    if let Some((plan, f)) = now.filter(|_| !e.state.is_terminal()) {
        for s in &plan.steps {
            if f.steps
                .get(&s.id)
                .is_none_or(|x| x.state != StepState::AwaitingApproval)
            {
                continue;
            }
            let ev = evaluate_step(s, f);
            for (g, (_, j)) in s.gates.iter().zip(&ev.gates) {
                if g.kind == GateKind::Approval
                    && j.outcome == Outcome::Missing
                    && let Some(a) = f.artifacts.get(g.target_or(&s.id))
                {
                    out.push(json!({
                        "kind": "gate", "stepId": s.id, "gateId": g.id, "planVersion": e.plan_version, "text": g.text,
                        "artifactId": a.target.artifact_id, "artifactVersion": a.target.version, "artifactHash": a.target.hash,
                        "readable": a.readable, "criteria": g.criteria,
                        "ask": ask_or_text(asks.get(&s.id), &g.text, &s.title)
                    }));
                }
            }
        }
    }
    json!(out)
}

/// 担当に見せるもの：自分の工程・渡された成果物の版・差し戻しの理由・読んでよい資料の目次
fn worker_view(
    c: &Connection,
    e: &Exec,
    attempt_id: &str,
    contents: &super::judge::Contents,
) -> Result<Value> {
    let (step_id, version, state, input, assets, number): (
        String,
        i64,
        String,
        String,
        String,
        i64,
    ) = c.query_row(
        "SELECT step_id, plan_version, state, input_json, assets_json, number FROM step_attempts WHERE id=?1",
        [attempt_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
    )?;
    let plan = plan_at(c, &e.id, version)?;
    let step = plan.step(&step_id).ok_or_else(super::stale)?;
    let spec_version: i64 = c.query_row(
        "SELECT spec_version FROM execution_plans WHERE execution_id=?1 AND version=?2",
        params![e.id, version],
        |r| r.get(0),
    )?;
    let spec = spec_at(c, &e.id, spec_version)?;
    let input: Value = serde_json::from_str(&input)?;
    // この工程を対象にするゲート（ほかの工程のレビューも、作る前に知っておく）と、その条件
    let judged: Vec<Value> = plan
        .steps
        .iter()
        .flat_map(|s| s.gates.iter().map(move |g| (s, g)))
        .filter(|(s, g)| s.id == step_id || g.target_or(&s.id) == step_id)
        .map(|(s, g)| {
            let mut o = json!(g);
            o["stepId"] = json!(s.id);
            o["target"] = json!(g.target_or(&s.id));
            o
        })
        .collect();
    let criteria: Vec<Value> = spec
        .criteria
        .iter()
        .filter(|cr| {
            judged.iter().any(|g| {
                g["criteria"]
                    .as_array()
                    .is_some_and(|l| l.iter().any(|x| x == &json!(cr.id)))
            })
        })
        .map(|cr| json!(cr))
        .collect();
    let steps = steps_now(c, e)?;
    let inputs: Vec<Value> = input["artifacts"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|t| {
            let a = super::judge::artifact_at(
                c,
                &e.id,
                t["artifactId"].as_str().unwrap_or(""),
                t["version"].as_i64().unwrap_or(0),
            )?;
            Ok(a.map(|a| {
                // 旧計画・差し戻し前・提出後に書き換わった成果物は参考用。
                let passed = e.plan_version == Some(version)
                    && t["hash"] == a.target.hash
                    && contents.get(&super::judge::key(&a.target)).is_some_and(Option::is_some)
                    && steps.get(&a.target.artifact_id).is_some_and(|s| {
                        s.state == StepState::Passed && s.attempt_id.as_deref() == Some(&a.attempt_id)
                    });
                json!({ "artifactId": a.target.artifact_id, "version": a.target.version, "hash": a.target.hash,
                        "kind": a.kind, "path": a.path, "bytes": a.bytes, "summary": a.summary, "passed": passed })
            }))
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();
    let assets: Value = serde_json::from_str(&assets)?;
    let decisions = decisions(c, e, version, &plan)?;
    let active = state == "running" && !e.state.is_terminal() && e.plan_version == Some(version);
    let now = steps.get(&step_id).map(|s| s.state.as_str());
    Ok(json!({
        "id": e.id, "role": "worker", "state": e.state.as_str(), "revision": e.revision, "lastSeq": e.last_seq, "planVersion": version,
        "goal": spec.goal, "constraints": spec.constraints, "outOfScope": spec.out_of_scope,
        "step": { "id": step.id, "title": step.title, "instructions": step.instructions, "output": step.output, "skillIds": step.skill_ids, "state": now },
        "remaining": input["then"].as_array().into_iter().flatten().filter_map(|id| plan.step(id.as_str()?)).map(|s| json!({"id":s.id,"title":s.title})).collect::<Vec<_>>(),
        "attempt": { "id": attempt_id, "number": number, "state": state },
        "gates": judged, "criteria": criteria, "inputs": inputs, "decisions": decisions, "returned": input["returned"], "assets": assets,
        "nextActions": if active { json!([{ "action": "read" }, { "action": "submit" }]) } else { json!([]) }
    }))
}
