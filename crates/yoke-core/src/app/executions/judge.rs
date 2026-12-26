//! 証拠を集めて判定する。検査はトランザクションの外、書き込みは版を確かめ直してから行う。

use super::{Ev, Exec, stale};
use crate::app::Core;
use crate::domain::execution::{
    ArtifactNow, Facts, Plan, StepEvent, StepNow, StepResult, StepState, Unmet, evaluate_step,
};
use crate::domain::gate::{
    self, CHECK_REV, CheckResult, Evidence, GateKind, Judgement, Reason, Source, Target, Verdict,
    Work,
};
use crate::error::Result;
use crate::util::{new_id, now_str, sha256_hex};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub(crate) const FILE_MAX: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct Artifact {
    pub target: Target,
    pub attempt_id: String,
    pub run_id: Option<String>,
    pub kind: String,
    pub content: Option<String>,
    pub root: Option<String>,
    pub path: Option<String>,
    pub bytes: i64,
    pub summary: String,
    /// 人に決めてもらうこと（承認を求める工程だけ）
    pub ask: Option<Value>,
}

/// 読み直した内容。`None` は、今は同じ内容を確かめられない
pub(crate) type Contents = HashMap<(String, i64), Option<String>>;

pub(super) fn key(t: &Target) -> (String, i64) {
    (t.artifact_id.clone(), t.version)
}

/// root の中のファイルだけを読む。リンクで外へ出るもの・大きすぎるもの・普通のファイルでないものは読まない
pub(crate) fn read_inside(root: &Path, rel: &str) -> Option<Vec<u8>> {
    let p = file_inside(root, rel)?;
    if std::fs::metadata(&p).ok()?.len() > FILE_MAX {
        return None;
    }
    std::fs::read(&p).ok()
}

/// root の中の普通のファイルの場所。リンクで外へ出るものは返さない
pub(crate) fn file_inside(root: &Path, rel: &str) -> Option<std::path::PathBuf> {
    let r = Path::new(rel);
    if r.is_absolute()
        || r.components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let p = root.join(r).canonicalize().ok()?;
    if !p.starts_with(&root) {
        return None;
    }
    std::fs::metadata(&p).ok()?.is_file().then_some(p)
}

impl Artifact {
    /// 提出されたときと同じ内容なら返す
    pub(crate) fn read(&self) -> Option<String> {
        match (&self.content, &self.root, &self.path) {
            (Some(t), _, _) => (sha256_hex(t.as_bytes()) == self.target.hash).then(|| t.clone()),
            (None, Some(root), Some(path)) => {
                let b = read_inside(Path::new(root), path)?;
                (sha256_hex(&b) == self.target.hash)
                    .then(|| String::from_utf8_lossy(&b).into_owned())
            }
            _ => None,
        }
    }
}

const COLS: &str = "a.artifact_id, a.version, a.hash, a.attempt_id, t.run_id, a.kind, a.content, a.root, a.path, a.bytes, a.summary, a.ask_json";

fn artifact_row(r: &rusqlite::Row) -> rusqlite::Result<Artifact> {
    Ok(Artifact {
        target: Target {
            artifact_id: r.get(0)?,
            version: r.get(1)?,
            hash: r.get(2)?,
        },
        attempt_id: r.get(3)?,
        run_id: r.get(4)?,
        kind: r.get(5)?,
        content: r.get(6)?,
        root: r.get(7)?,
        path: r.get(8)?,
        bytes: r.get(9)?,
        summary: r.get(10)?,
        ask: r
            .get::<_, Option<String>>(11)?
            .and_then(|s| serde_json::from_str(&s).ok()),
    })
}

/// 工程ごとの最新の成果物
pub(crate) fn artifacts(c: &Connection, exec_id: &str) -> Result<BTreeMap<String, Artifact>> {
    let mut st = c.prepare_cached(&format!(
        "SELECT {COLS} FROM execution_artifacts a JOIN step_attempts t ON t.id=a.attempt_id WHERE a.execution_id=?1 ORDER BY a.artifact_id, a.version"
    ))?;
    let mut out = BTreeMap::new();
    for a in st.query_map([exec_id], artifact_row)? {
        let a = a?;
        out.insert(a.target.artifact_id.clone(), a);
    }
    Ok(out)
}

pub(crate) fn artifact_at(
    c: &Connection,
    exec_id: &str,
    artifact_id: &str,
    version: i64,
) -> Result<Option<Artifact>> {
    Ok(c.query_row(
        &format!(
            "SELECT {COLS} FROM execution_artifacts a JOIN step_attempts t ON t.id=a.attempt_id WHERE a.execution_id=?1 AND a.artifact_id=?2 AND a.version=?3"
        ),
        params![exec_id, artifact_id, version],
        artifact_row,
    )
    .optional()?)
}

pub(crate) fn steps_now(c: &Connection, e: &Exec) -> Result<BTreeMap<String, StepNow>> {
    let mut st = c.prepare_cached(
        "SELECT step_id, state, current_attempt_id FROM execution_steps WHERE execution_id=?1 AND plan_version=?2",
    )?;
    let mut out = BTreeMap::new();
    let rows = st.query_map(params![e.id, e.plan_version], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
        ))
    })?;
    for r in rows {
        let (id, state, attempt_id) = r?;
        let state = StepState::parse(&state)
            .ok_or_else(|| crate::error::AppError::internal("unknown execution step state"))?;
        out.insert(id, StepNow { state, attempt_id });
    }
    Ok(out)
}

/// 証拠と、その理由・詳細（判定には使わない。表示と差し戻しに渡す）
pub(crate) struct Notes(HashMap<String, Vec<String>>);

impl Notes {
    pub(crate) fn of(&self, j: &Judgement) -> Vec<String> {
        j.evidence_id
            .as_ref()
            .and_then(|id| self.0.get(id))
            .cloned()
            .unwrap_or_default()
    }
}

fn evidence(c: &Connection, e: &Exec) -> Result<(Vec<Evidence>, Notes)> {
    let mut st = c.prepare_cached(
        "SELECT id, step_id, gate_id, plan_version, attempt_id, artifact_id, artifact_version, artifact_hash, source, run_id, check_json, check_rev, verdict, reason, detail_json
         FROM gate_evidence WHERE execution_id=?1 AND plan_version=?2 ORDER BY rowid",
    )?;
    let mut out = vec![];
    let mut notes = HashMap::new();
    let rows = st.query_map(params![e.id, e.plan_version], |r| {
        let attempt_id: String = r.get(4)?;
        let source = match r.get::<_, String>(8)?.as_str() {
            "checker" => Source::Checker,
            "human" => Source::Human,
            "reviewer" => Source::Reviewer(Work {
                attempt_id: attempt_id.clone(),
                run_id: r.get(9)?,
            }),
            _ => Source::Claim,
        };
        let ev = Evidence {
            id: r.get(0)?,
            step_id: r.get(1)?,
            gate_id: r.get(2)?,
            plan_version: r.get(3)?,
            attempt_id,
            target: Target {
                artifact_id: r.get(5)?,
                version: r.get(6)?,
                hash: r.get(7)?,
            },
            source,
            check: r
                .get::<_, Option<String>>(10)?
                .and_then(|s| serde_json::from_str(&s).ok()),
            check_rev: r.get(11)?,
            // 読めない値は「調べられなかった」に倒す
            verdict: Verdict::parse(&r.get::<_, String>(12)?).unwrap_or(Verdict::Unavailable),
        };
        Ok((ev, r.get::<_, String>(13)?, r.get::<_, String>(14)?))
    })?;
    for r in rows {
        let (ev, reason, detail) = r?;
        let mut d: Vec<String> = serde_json::from_str(&detail).unwrap_or_default();
        if !reason.is_empty() {
            d.insert(
                0,
                Reason::parse(&reason)
                    .map(|r| r.text().to_string())
                    .unwrap_or(reason),
            );
        }
        notes.insert(ev.id.clone(), d);
        out.push(ev);
    }
    Ok((out, Notes(notes)))
}

/// 今の事実を集める。contents にない成果物は「確かめられない」として扱う（合格にしない）
pub(crate) fn facts(c: &Connection, e: &Exec, contents: &Contents) -> Result<(Facts, Notes)> {
    let (evidence, notes) = evidence(c, e)?;
    let artifacts = artifacts(c, &e.id)?
        .into_iter()
        .map(|(id, a)| {
            let readable = contents.get(&key(&a.target)).is_some_and(Option::is_some);
            (
                id,
                ArtifactNow {
                    producer: Work {
                        attempt_id: a.attempt_id,
                        run_id: a.run_id,
                    },
                    target: a.target,
                    readable,
                },
            )
        })
        .collect();
    Ok((
        Facts {
            plan_version: e.plan_version.unwrap_or(0),
            steps: steps_now(c, e)?,
            artifacts,
            evidence,
        },
        notes,
    ))
}

/// 理由の詳細を入れる
pub(crate) fn fill(unmet: &mut [Unmet], gates: &[(String, Judgement)], notes: &Notes) {
    for u in unmet {
        if let Some((_, j)) = gates.iter().find(|(id, _)| Some(id) == u.gate_id.as_ref()) {
            u.detail = notes.of(j);
        }
    }
}

pub(crate) struct NewEvidence<'a> {
    pub step_id: &'a str,
    pub gate_id: &'a str,
    pub attempt_id: &'a str,
    pub target: &'a Target,
    pub source: &'a str,
    pub run_id: Option<&'a str>,
    pub check: Option<&'a gate::CheckSpec>,
    pub verdict: Verdict,
    pub reason: &'a str,
    pub detail: &'a [String],
}

pub(crate) fn add_evidence(c: &Connection, e: &Exec, n: NewEvidence) -> Result<()> {
    c.execute(
        "INSERT INTO gate_evidence(id, execution_id, plan_version, step_id, gate_id, attempt_id, artifact_id, artifact_version, artifact_hash, source, run_id, check_json, check_rev, verdict, reason, detail_json, created_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
        params![
            new_id("ev"),
            e.id,
            e.plan_version,
            n.step_id,
            n.gate_id,
            n.attempt_id,
            n.target.artifact_id,
            n.target.version,
            n.target.hash,
            n.source,
            n.run_id,
            n.check.map(serde_json::to_string).transpose()?,
            CHECK_REV,
            n.verdict.as_str(),
            n.reason,
            json!(n.detail).to_string(),
            now_str()
        ],
    )?;
    Ok(())
}

/// 判定の結果を残す
pub(crate) fn record(
    c: &Connection,
    e: &Exec,
    step_id: &str,
    phase: &str,
    gates: &[(String, Judgement)],
) -> Result<()> {
    for (gate_id, j) in gates {
        c.execute(
            "INSERT INTO gate_decisions(execution_id, plan_version, step_id, gate_id, evidence_id, phase, outcome, reason, at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![e.id, e.plan_version, step_id, gate_id, j.evidence_id, phase, json!(j.outcome).as_str(), j.reason.as_str(), now_str()],
        )?;
    }
    Ok(())
}

pub(crate) fn attempt_state(c: &Connection, id: &str, state: &str) -> Result<()> {
    c.execute("UPDATE step_attempts SET state=?2 WHERE id=?1", [id, state])?;
    Ok(())
}

/// 工程 `to` に戻す。`to` の結果に頼る工程は、すべて最初から判定し直す
pub(crate) fn send_back(
    c: &Connection,
    e: &mut Exec,
    plan: &Plan,
    to: &str,
    reason: Value,
) -> Result<()> {
    let now = steps_now(c, e)?;
    e.step_go(c, to, StepEvent::Return, Some(reason))?;
    if let Some(a) = now.get(to).and_then(|s| s.attempt_id.as_deref()) {
        attempt_state(c, a, "returned")?;
    }
    for id in plan.descendants(to) {
        let s = now.get(&id).map_or(StepState::Pending, |s| s.state);
        // 対象外とした工程は残す。前工程の検証に頼った省略だけは、版が変わるので判断し直す。
        let reused = s == StepState::Skipped && c.query_row(
            "SELECT json_extract(reason_json,'$.reused') IS NOT NULL FROM execution_steps WHERE execution_id=?1 AND plan_version=?2 AND step_id=?3",
            params![e.id, e.plan_version, id], |r| r.get::<_, bool>(0),
        )?;
        if reused || !matches!(s, StepState::Pending | StepState::Skipped) {
            e.step_go(c, &id, StepEvent::Reset, None)?;
        }
    }
    hold_at_limit(c, e, to)
}

/// やり直しの上限に達していたら、理由を付けて全体を止める
pub(crate) fn hold_at_limit(c: &Connection, e: &mut Exec, step_id: &str) -> Result<()> {
    let (n, max) = attempts_of(c, e, step_id)?;
    if n >= max {
        e.pause_by_yoke(c, Reason::AttemptLimit)?;
    }
    Ok(())
}

/// 工程の試行の数と上限
pub(crate) fn attempts_of(c: &Connection, e: &Exec, step_id: &str) -> Result<(i64, i64)> {
    Ok(c.query_row(
        "SELECT (SELECT count(*) FROM step_attempts a WHERE a.execution_id=s.execution_id AND a.plan_version=s.plan_version AND a.step_id=s.step_id), s.allowance
         FROM execution_steps s WHERE s.execution_id=?1 AND s.plan_version=?2 AND s.step_id=?3",
        params![e.id, e.plan_version, step_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// checking の工程を判定して進める
pub(crate) fn settle(
    c: &Connection,
    e: &mut Exec,
    plan: &Plan,
    step_id: &str,
    contents: &Contents,
) -> Result<()> {
    let step = plan.step(step_id).ok_or_else(stale)?;
    let (f, notes) = facts(c, e, contents)?;
    let mut ev = evaluate_step(step, &f);
    fill(&mut ev.unmet, &ev.gates, &notes);
    record(c, e, step_id, "step", &ev.gates)?;
    let attempt = f.steps.get(step_id).and_then(|s| s.attempt_id.clone());
    let why = json!({
        "fromStep": step_id,
        "fromAttempt": attempt,
        "unmet": ev.unmet.iter().map(Unmet::json).collect::<Vec<_>>()
    });
    e.as_yoke(|e| match &ev.result {
        StepResult::Pass => {
            e.step_go(c, step_id, StepEvent::Pass, None)?;
            attempt
                .as_deref()
                .map_or(Ok(()), |a| attempt_state(c, a, "passed"))
        }
        StepResult::AwaitApproval => e
            .step_go(c, step_id, StepEvent::NeedApproval, Some(why))
            .map(|_| ()),
        StepResult::Return(to)
            if to == step_id
                || f.steps
                    .get(to)
                    .is_some_and(|s| s.state == StepState::Passed) =>
        {
            send_back(c, e, plan, to, why)
        }
        // 戻り先が省かれているときは、戻さずに止める
        StepResult::Return(_) | StepResult::Hold => {
            e.step_go(c, step_id, StepEvent::Hold, Some(why))?;
            hold_at_limit(c, e, step_id)
        }
    })
}

impl Core {
    /// 今の成果物をすべて読み直す（DB のロックの外で読む）
    pub(crate) fn exec_contents(&self, exec_id: &str) -> Result<Contents> {
        let all = self.db.with(|c| artifacts(c, exec_id))?;
        Ok(all.values().map(|a| (key(&a.target), a.read())).collect())
    }

    /// 提出された工程の検査を行い、判定まで進める。途中で終わっても、もう一度呼べば続きから判定する
    pub(crate) fn execution_check(
        &self,
        exec_id: &str,
        step_id: &str,
        submission: Option<(&str, bool)>,
    ) -> Result<()> {
        let contents = self.exec_contents(exec_id)?;
        let found = self.db.with(|c| {
            let e = Exec::load(c, exec_id)?;
            let plan = e.plan(c)?;
            let steps = steps_now(c, &e)?;
            let Some(StepNow {
                state: StepState::Checking,
                attempt_id: Some(attempt),
            }) = steps.get(step_id)
            else {
                return Ok(None);
            };
            Ok(Some((
                e.plan_version,
                attempt.clone(),
                plan,
                artifacts(c, exec_id)?,
            )))
        })?;
        let Some((version, attempt, plan, arts)) = found else {
            return Ok(());
        };
        if submission.is_some_and(|(id, _)| id != attempt) {
            return Ok(());
        }
        let step = plan.step(step_id).ok_or_else(stale)?;
        let mut results: Vec<(&gate::Gate, &Target, CheckResult)> = vec![];
        for g in step.gates.iter().filter(|g| g.kind == GateKind::Check) {
            let (Some(spec), Some(a)) = (&g.check, arts.get(g.target_or(step_id))) else {
                continue;
            };
            let text = contents.get(&key(&a.target)).and_then(|t| t.as_deref());
            results.push((g, &a.target, gate::run_check(spec, text)));
        }
        self.exec_tx(exec_id, |c, e| {
            let steps = steps_now(c, e)?;
            let same = e.plan_version == version
                && steps.get(step_id).is_some_and(|s| {
                    s.state == StepState::Checking && s.attempt_id.as_ref() == Some(&attempt)
                });
            // 検査の間に別の処理が進めた。その結果は使わない
            if !same || e.state.is_terminal() {
                return Ok(());
            }
            for (g, target, r) in &results {
                add_evidence(
                    c,
                    e,
                    NewEvidence {
                        step_id,
                        gate_id: &g.id,
                        attempt_id: &attempt,
                        target,
                        source: "checker",
                        run_id: None,
                        check: g.check.as_ref(),
                        verdict: r.verdict,
                        reason: &if r.reason == Reason::Ok {
                            String::new()
                        } else {
                            r.reason.as_str()
                        },
                        detail: &r.detail,
                    },
                )?;
            }
            e.as_yoke(|e| {
                e.log(
                    c,
                    Ev {
                        kind: "checked",
                        step_id: Some(step_id),
                        attempt_id: Some(&attempt),
                        detail: json!({ "checks": results.len() }),
                        ..Default::default()
                    },
                )
            })?;
            settle(c, e, &plan, step_id, &contents)?;
            if let Some((_, handoff)) = submission {
                super::steps::advance_worker(c, e, &plan, &attempt, handoff)?;
            }
            Ok(())
        })
    }
}
