//! 工程の委任（予約・起動の記録）・提出・承認・省略・完了の申告。

use super::judge::{
    Contents, NewEvidence, add_evidence, artifact_at, artifacts, attempts_of, facts, file_inside,
    fill, read_inside, record, send_back, settle, steps_now,
};
use super::{Caller, Ev, Exec, Reply, Req, Role, only, problem, refused, stale, str_of};
use crate::app::Core;
use crate::domain::ask::Ask;
use crate::domain::execution::{
    Actor, ExecEvent, ExecState, Facts, Plan, Refusal, StepEvent, StepState, Unmet, can_delegate,
    completion, evaluate_step, skip_blocker,
};
use crate::domain::gate::{GateKind, Outcome, Reason, Target, Verdict};
use crate::domain::tool::has_secret;
use crate::error::{AppError, Result};
use crate::util::{new_id, now_str, sha256_hex};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use yoke_i18n::{tr, trf};

pub(crate) const TEXT_ARTIFACT_MAX: usize = 200_000;
const SUMMARY_MAX: usize = 2000;
const REASON_MAX: usize = 4000;

fn text_field(p: &Value, key: &str, max: usize) -> Result<String> {
    let s = p[key].as_str().unwrap_or("").trim().to_string();
    if s.chars().count() > max {
        return Err(AppError::validation(trf!(
            "{key} は{max}文字までです",
            "{key} can be up to {max} characters",
            key = key,
            max = max
        )));
    }
    if has_secret(&s) {
        return Err(secret());
    }
    Ok(s)
}

fn secret() -> AppError {
    AppError::validation(tr!(
        "APIキーなどの秘密の値が含まれています",
        "It contains a secret such as an API key"
    ))
}

/// 担当が出した成果物（DB に書く前）
struct Submitted {
    kind: &'static str,
    content: Option<String>,
    root: Option<String>,
    path: Option<String>,
    hash: String,
    bytes: i64,
}

struct Review {
    gate_id: String,
    target: (String, i64),
    verdict: Verdict,
    reason: String,
}

fn reviews_of(p: &Value) -> Result<Vec<Review>> {
    let empty = vec![];
    p["reviews"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .map(|r| {
            let verdict = match r["verdict"].as_str() {
                Some("pass") => Verdict::Pass,
                Some("fail") => Verdict::Fail,
                _ => {
                    return Err(AppError::validation(tr!(
                        "verdict は pass か fail にしてください",
                        "verdict must be pass or fail"
                    )));
                }
            };
            let reason = text_field(r, "reason", REASON_MAX)?;
            if reason.is_empty() {
                return Err(AppError::validation(tr!(
                    "判定の理由（見た箇所と根拠）を書いてください",
                    "Write the reason for the verdict (what you looked at and why)"
                )));
            }
            Ok(Review {
                gate_id: str_of(r, "gateId")?,
                target: (
                    str_of(r, "artifactId")?,
                    r["version"].as_i64().ok_or_else(|| {
                        AppError::validation(tr!(
                            "判定した成果物の版（version）を指定してください",
                            "Specify the version of the deliverable you judged"
                        ))
                    })?,
                ),
                verdict,
                reason,
            })
        })
        .collect()
}

/// 人に決めてもらうこと。書いていなければ None、形が違えば直すところを返す
fn ask_of(p: &Value) -> Result<Option<Ask>> {
    let v = &p["ask"];
    if v.is_null() {
        return Ok(None);
    }
    if has_secret(&v.to_string()) {
        return Err(secret());
    }
    let ask: Ask = serde_json::from_value(v.clone()).map_err(|e| {
        AppError::validation(trf!(
            "ask の形が違います：{e}",
            "ask has the wrong shape: {e}"
        ))
    })?;
    match ask.problem() {
        Some(why) => Err(AppError::validation(why)),
        None => Ok(Some(ask)),
    }
}

/// 今の成果物の組のハッシュ。最終の承認はこれに結び付く
pub(super) fn digest(e: &Exec, f: &Facts) -> String {
    let set: Vec<Value> = f
        .artifacts
        .values()
        .filter(|a| {
            f.steps
                .get(&a.target.artifact_id)
                .is_some_and(|s| s.attempt_id.as_deref() == Some(&a.producer.attempt_id))
        })
        .map(|a| json!(a.target))
        .collect();
    sha256_hex(
        json!([e.spec_version, e.plan_version, set])
            .to_string()
            .as_bytes(),
    )
}

/// 最終の承認が要るとき、今の組に対する判定（要らなければ None）
pub(super) fn final_ok(e: &Exec, digest: &str) -> Option<Option<bool>> {
    e.policy.final_approval.then(|| {
        e.final_decision
            .as_deref()
            .filter(|_| e.final_digest.as_deref() == Some(digest))
            .map(|d| d == "approve")
    })
}

fn reserve(
    c: &Connection,
    e: &mut Exec,
    plan: &Plan,
    step_id: &str,
    number: i64,
    assets: &str,
    then: &[String],
) -> Result<String> {
    let plan_version = e.plan_version.ok_or_else(stale)?;
    // 渡すもの：前の工程と判定の対象の成果物の版、差し戻しの理由
    let mut wanted = plan.ancestors(step_id);
    wanted.insert(step_id.to_string());
    let inputs: Vec<Value> = artifacts(c, &e.id)?
        .into_values()
        .filter(|a| wanted.contains(&a.target.artifact_id))
        .map(|a| json!(a.target))
        .collect();
    let returned: Option<String> = c.query_row(
        "SELECT reason_json FROM execution_steps WHERE execution_id=?1 AND plan_version=?2 AND step_id=?3",
        params![e.id, plan_version, step_id],
        |r| r.get(0),
    )?;
    let returned: Value = returned
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let id = new_id("att");
    c.execute(
        "INSERT INTO step_attempts(id, execution_id, plan_version, step_id, number, state, input_json, assets_json, created_at) VALUES(?1,?2,?3,?4,?5,'reserved',?6,?7,?8)",
        params![
            id,
            e.id,
            plan_version,
            step_id,
            number,
            json!({ "artifacts": inputs, "returned": returned, "then": then }).to_string(),
            assets,
            now_str()
        ],
    )?;
    e.as_yoke(|e| e.step_go(c, step_id, StepEvent::Reserve, None))?;
    c.execute(
        "UPDATE execution_steps SET current_attempt_id=?4 WHERE execution_id=?1 AND plan_version=?2 AND step_id=?3",
        params![e.id, plan_version, step_id, id],
    )?;
    if e.state == ExecState::Ready {
        e.as_yoke(|e| e.go(c, ExecEvent::WorkStarted, "started", None))?;
    }
    Ok(id)
}

fn attach(c: &Connection, e: &mut Exec, step: &str, attempt_id: &str, run_id: &str) -> Result<()> {
    c.execute(
        "UPDATE step_attempts SET state='running', run_id=?2, started_at=?3 WHERE id=?1",
        params![attempt_id, run_id, now_str()],
    )?;
    e.step_go(c, step, StepEvent::Launched, None)?;
    Ok(())
}

/// 合格と同じトランザクションで次の試行を作る。途中の委任をほかの run が取る隙を作らない。
pub(super) fn advance_worker(
    c: &Connection,
    e: &mut Exec,
    plan: &Plan,
    attempt: &str,
    handoff: bool,
) -> Result<()> {
    if e.state != ExecState::Running {
        return Ok(());
    }
    let row: Option<(String, String, String)> = c
        .query_row(
            "SELECT a.run_id, json_extract(a.input_json,'$.then'), a.assets_json
         FROM step_attempts a JOIN runs r ON r.id=a.run_id
         WHERE a.id=?1 AND a.execution_id=?2 AND a.plan_version=?3 AND a.state='passed'
           AND json_array_length(a.input_json,'$.then')>0 AND r.process_state='running'",
            params![attempt, e.id, e.plan_version],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((run, chain, assets)) = row else {
        return Ok(());
    };
    let then: Vec<String> = serde_json::from_str(&chain)?;
    let Some((next, rest)) = then.split_first() else {
        return Ok(());
    };
    let steps = steps_now(c, e)?;
    let (n, max) = attempts_of(c, e, next)?;
    let reason = if handoff {
        Some("WORKER_HANDOFF")
    } else if can_delegate(plan, next, &steps, n, max).is_err() {
        Some("NOT_READY")
    } else if context_full(c, &run)? {
        Some("CONTEXT_LIMIT")
    } else {
        None
    };
    if let Some(code) = reason {
        e.log(
            c,
            Ev {
                kind: "handoff",
                step_id: Some(next),
                reason: Some(code.into()),
                ..Default::default()
            },
        )?;
        return Ok(());
    }
    let id = reserve(c, e, plan, next, n + 1, &assets, rest)?;
    attach(c, e, next, &id, &run)
}

/// ペインの ctx 警告と同じ目安。自動圧縮が入った場合も次の工程から会話を替える。
fn context_full(c: &Connection, run: &str) -> Result<bool> {
    Ok(c.query_row(
        "SELECT r.ctx_compactions > 0
            OR coalesce(json_extract(g.value_json,'$.usedPercentage'),0) >= 70
            OR (lim.tokens > 0 AND coalesce(json_extract(g.value_json,'$.usedTokens'),r.ctx_peak_tokens,0) >= lim.tokens)
         FROM runs r LEFT JOIN run_gauges g ON g.run_id=r.id AND g.kind='context'
         CROSS JOIN (SELECT coalesce((SELECT CAST(value_json AS INTEGER) FROM settings WHERE key='contextWarnTokens'),?2) AS tokens) lim
         WHERE r.id=?1", params![run, crate::app::CONTEXT_WARN_DEFAULT], |r| r.get(0)
    )?)
}

impl Core {
    /// 工程を予約し、試行の ID を返す（受け付けなければ、その理由）。起動は呼び出し側がトランザクションの外で行い、
    /// run と結び付ける。委任の確認（人・自動）の後に呼ぶ。確認した計画の版と違えば競合
    pub(crate) fn execution_reserve(
        &self,
        req: &Req,
        who: &Caller,
        step_id: &str,
        plan_version: i64,
        assets: &Value,
    ) -> Result<std::result::Result<String, Value>> {
        let mut out: Option<String> = None;
        let v = self.exec_request(req, who, "delegate", |c, e, role| {
            only(role, Actor::Orchestrator)?;
            if !matches!(e.state, ExecState::Ready | ExecState::Running) {
                return Err(AppError::conflict(tr!(
                    "今は委任できません（計画が未確定か、止まっています）",
                    "You can't delegate now (the plan isn't confirmed, or it is paused)"
                )));
            }
            if e.plan_version != Some(plan_version) {
                return Err(stale());
            }
            let plan = e.plan(c)?;
            let steps = steps_now(c, e)?;
            let (n, max) = match steps.contains_key(step_id) {
                true => attempts_of(c, e, step_id)?,
                false => (0, 1),
            };
            if let Err(r) = can_delegate(&plan, step_id, &steps, n, max) {
                let code = json!(r);
                let p = problem(code.as_str().unwrap_or(""), step_id, r.text());
                if r == Refusal::AttemptLimit {
                    e.pause_by_yoke(c, Reason::AttemptLimit)?;
                    return Ok(Reply::Done(json!({ "accepted": false, "problems": [p] })));
                }
                return Ok(refused(vec![p]));
            }
            req.check_follow_ups(&plan, step_id, &steps)?;
            let id = reserve(c, e, &plan, step_id, n + 1, &assets.to_string(), &req.then)?;
            out = Some(id.clone());
            Ok(Reply::Done(
                json!({ "accepted": true, "stepId": step_id, "attemptId": id, "number": n + 1 }),
            ))
        })?;
        Ok(out.ok_or(v))
    }

    /// 起動する run を試行に結び付ける。runs の行を作るトランザクションの中で、プロセスを起動する前に呼ぶ
    pub(crate) fn execution_attach(
        &self,
        c: &Connection,
        exec_id: &str,
        attempt_id: &str,
        run_id: &str,
    ) -> Result<()> {
        let mut e = Exec::load(c, exec_id)?;
        let step: Option<String> = c
            .query_row(
                "SELECT step_id FROM step_attempts WHERE id=?1 AND execution_id=?2 AND plan_version=?3 AND state='reserved'",
                params![attempt_id, exec_id, e.plan_version],
                |r| r.get(0),
            )
            .optional()?;
        let step = step
            .filter(|_| e.state == ExecState::Running)
            .ok_or_else(stale)?;
        attach(c, &mut e, &step, attempt_id, run_id)?;
        e.store(c)
    }

    /// 担当が結果を出す。受け付けたら Yoke が検査し、判定まで進める
    pub fn execution_submit(&self, who: &Caller, p: &Value) -> Result<Value> {
        let req = Req::parse("submit", p)?;
        let (step_id, attempt_id) = (str_of(p, "stepId")?, str_of(p, "attemptId")?);
        let plan_version = p["planVersion"].as_i64();
        let summary = text_field(p, "summary", SUMMARY_MAX)?;
        let reviews = reviews_of(p)?;
        let mut ask = ask_of(p)?;
        if let Some(a) = ask.as_mut().filter(|a| !a.open.is_empty()) {
            let cwd = self.attempt_cwd(who, &req.id, &attempt_id)?;
            let cwd = std::path::Path::new(&cwd);
            // 画面のファイル表示は、リポジトリの直下からのパスで開く。担当は作業場所からのパスで書くので、ここでそろえる
            let root = self.file_root(cwd);
            for o in &mut a.open {
                let Some(real) = file_inside(cwd, &o.path) else {
                    return Err(AppError::validation(trf!(
                        "ask.open のファイルが作業場所にありません：{}",
                        "This ask.open file isn't in the working folder: {}",
                        o.path
                    )));
                };
                if let Some(rel) = real.strip_prefix(&root).ok().and_then(|p| p.to_str()) {
                    o.path = rel.to_string();
                }
            }
        }
        let made = self.read_submission(who, &req.id, &attempt_id, p, &reviews, &summary)?;
        let mut v = self.exec_request(&req, who, "submit", |c, e, role| {
            only(role, Actor::Worker)?;
            let Role::Worker { run_id, attempt_id: own } = role else {
                return Err(stale());
            };
            if *own != attempt_id {
                return Err(AppError::denied(tr!(
                    "ほかの担当の試行には提出できません",
                    "You can't submit to another worker's attempt"
                )));
            }
            if e.state.is_terminal() || e.plan_version != plan_version {
                return Err(stale());
            }
            let plan = e.plan(c)?;
            let step = plan.step(&step_id).ok_or_else(stale)?.clone();
            let steps = steps_now(c, e)?;
            if !steps
                .get(&step_id)
                .is_some_and(|s| s.state == StepState::Running && s.attempt_id.as_ref() == Some(&attempt_id))
            {
                return Err(stale());
            }
            // レビューは、頼まれたゲートのすべてに、今の版を見て答える
            let arts = artifacts(c, &e.id)?;
            let mut problems = vec![];
            for g in step.gates.iter().filter(|g| g.kind == GateKind::Review) {
                let n = reviews.iter().filter(|r| r.gate_id == g.id).count();
                if n != 1 {
                    problems.push(problem("REVIEW_MISSING", &g.id, tr!("このレビューの判定を1つ書いてください", "Give one verdict for this review")));
                }
            }
            let mut targets: Vec<(&Review, Target)> = vec![];
            for r in &reviews {
                let Some(g) = step.gates.iter().find(|g| g.kind == GateKind::Review && g.id == r.gate_id) else {
                    problems.push(problem("UNKNOWN_GATE", &r.gate_id, tr!("このレビューは頼まれていません", "This review wasn't requested")));
                    continue;
                };
                match arts.get(g.target_or(&step_id)) {
                    Some(a) if (a.target.artifact_id.as_str(), a.target.version) == (r.target.0.as_str(), r.target.1) => {
                        targets.push((r, a.target.clone()));
                    }
                    _ => problems.push(problem(
                        "STALE_TARGET",
                        &r.gate_id,
                        tr!("判定した版が、今の成果物の版と違います", "The version you judged isn't the current one"),
                    )),
                }
            }
            // 人の承認を求める工程は、決めてほしいことをそろえて出す。画面・通知は、これをそのまま使う
            let asks = step.gates.iter().any(|g| g.kind == GateKind::Approval);
            if asks && ask.is_none() {
                problems.push(problem(
                    "ASK_MISSING",
                    &step_id,
                    tr!(
                        "この工程は依頼者が決めます。--body に ask（title・recommend・why・tradeoff・unverified・questions・open）を付けて、もう一度出してください",
                        "The requester decides this step. Add ask (title, recommend, why, tradeoff, unverified, questions, open) to --body and submit again"
                    ),
                ));
            }
            if !problems.is_empty() {
                return Ok(refused(problems));
            }
            let ask = ask.as_ref().filter(|_| asks).map(serde_json::to_string).transpose()?;
            let version: i64 = c.query_row(
                "SELECT coalesce(max(version),0)+1 FROM execution_artifacts WHERE execution_id=?1 AND artifact_id=?2",
                [&e.id, &step_id],
                |r| r.get(0),
            )?;
            c.execute(
                "INSERT INTO execution_artifacts(execution_id, artifact_id, version, attempt_id, kind, content, root, path, hash, bytes, summary, created_at, ask_json) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                params![e.id, step_id, version, attempt_id, made.kind, made.content, made.root, made.path, made.hash, made.bytes, summary, now_str(), ask],
            )?;
            for (r, t) in &targets {
                add_evidence(c, e, NewEvidence {
                    step_id: &step_id,
                    gate_id: &r.gate_id,
                    attempt_id: &attempt_id,
                    target: t,
                    source: "reviewer",
                    run_id: Some(run_id),
                    check: None,
                    verdict: r.verdict,
                    reason: "",
                    detail: std::slice::from_ref(&r.reason),
                })?;
            }
            c.execute("UPDATE step_attempts SET state='submitted', ended_at=?2 WHERE id=?1", params![attempt_id, now_str()])?;
            e.step_go(c, &step_id, StepEvent::Submit, None)?;
            e.as_yoke(|e| e.step_go(c, &step_id, StepEvent::Check, None))?;
            Ok(Reply::Done(json!({ "accepted": true, "stepId": step_id, "attemptId": attempt_id, "artifactId": step_id, "version": version, "hash": made.hash })))
        })?;
        if v["accepted"] == true {
            self.execution_check(&req.id, &step_id, Some((&attempt_id, p["handoff"] == true)))?;
            // 再送でも現に担当している工程を返す。過去の提出の再送で同じ run を止めない。
            if let Caller::Run(run) = who {
                let next: Option<String> = self.db.with(|c| Ok(c.query_row(
                    "SELECT step_id FROM step_attempts WHERE execution_id=?1 AND run_id=?2 AND state='running'",
                    params![req.id, run], |r| r.get(0),
                ).optional()?))?;
                if let Some(next) = next {
                    v["continueWith"] = json!(next);
                }
            }
        }
        Ok(v)
    }

    /// 自分の試行の run の作業場所。パスの起点を引数で受け取らない
    fn attempt_cwd(&self, who: &Caller, exec_id: &str, attempt_id: &str) -> Result<String> {
        let Caller::Run(run) = who else {
            return Err(stale());
        };
        let cwd: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT r.cwd FROM step_attempts a JOIN runs r ON r.id=a.run_id WHERE a.id=?1 AND a.execution_id=?2 AND r.id=?3",
                [attempt_id, exec_id, run],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        cwd.ok_or_else(|| {
            AppError::denied(tr!(
                "ほかの担当の試行には提出できません",
                "You can't submit to another worker's attempt"
            ))
        })
    }

    /// 提出された成果物を読む。ファイルは、その担当の作業場所の中のものだけ
    fn read_submission(
        &self,
        who: &Caller,
        exec_id: &str,
        attempt_id: &str,
        p: &Value,
        reviews: &[Review],
        summary: &str,
    ) -> Result<Submitted> {
        let a = &p["artifact"];
        if let Some(path) = a["path"].as_str() {
            let cwd = self.attempt_cwd(who, exec_id, attempt_id)?;
            let bytes = read_inside(std::path::Path::new(&cwd), path).ok_or_else(|| {
                AppError::validation(tr!(
                    "ファイルを読めません（作業場所の中の相対パスで、5MB までの普通のファイルにしてください）",
                    "Can't read the file (use a relative path to a regular file up to 5 MB inside the working folder)"
                ))
            })?;
            return Ok(Submitted {
                kind: "file",
                content: None,
                hash: sha256_hex(&bytes),
                bytes: bytes.len() as i64,
                root: Some(cwd),
                path: Some(path.into()),
            });
        }
        let (kind, text) = match a["content"].as_str() {
            Some(t) => ("text", t.to_string()),
            // レビューだけの工程は、判定そのものが成果物
            None if !reviews.is_empty() => (
                "review",
                json!({ "summary": summary, "reviews": p["reviews"] }).to_string(),
            ),
            None => {
                return Err(AppError::validation(tr!(
                    "成果物（artifact.content か artifact.path）を付けてください",
                    "Attach a deliverable (artifact.content or artifact.path)"
                )));
            }
        };
        if text.len() > TEXT_ARTIFACT_MAX {
            return Err(AppError::validation(tr!(
                "成果物が大きすぎます。作業場所のファイルに書き、path で出してください",
                "The deliverable is too large. Write it to a file in the working folder and submit its path"
            )));
        }
        if has_secret(&text) {
            return Err(secret());
        }
        Ok(Submitted {
            kind,
            hash: sha256_hex(text.as_bytes()),
            bytes: text.len() as i64,
            content: Some(text),
            root: None,
            path: None,
        })
    }

    /// 任意の工程を、理由を残して省く
    pub fn execution_skip(&self, who: &Caller, p: &Value) -> Result<Value> {
        let req = Req::parse("skip", p)?;
        let step_id = str_of(p, "stepId")?;
        let reason = text_field(p, "reason", 1000)?;
        if reason.is_empty() {
            return Err(AppError::validation(tr!(
                "省く理由を書いてください",
                "Write why you are skipping it"
            )));
        }
        let reuse = if p["reuse"].is_null() && p["version"].is_null() {
            None
        } else {
            Some((
                str_of(p, "reuse")?,
                p["version"].as_i64().ok_or_else(stale)?,
                self.exec_contents(&req.id)?,
            ))
        };
        self.exec_request(&req, who, "skip", |c, e, role| {
            only(role, Actor::Orchestrator)?;
            if !matches!(e.state, ExecState::Ready | ExecState::Running)
                || e.plan_version != p["planVersion"].as_i64()
            {
                return Err(stale());
            }
            let plan = e.plan(c)?;
            if plan.step(&step_id).ok_or_else(stale)?.required {
                return Ok(refused(vec![problem(
                    "REQUIRED_STEP",
                    &step_id,
                    tr!("必須の工程は省けません", "A required step can't be skipped"),
                )]));
            }
            // 順序だけの依存は省略できる。対象や戻り先として使う工程は残す。
            let steps = steps_now(c, e)?;
            if let Some(dependent) = skip_blocker(&plan, &step_id, &steps) {
                return Ok(refused(vec![problem(
                    "STEP_IN_USE",
                    &step_id,
                    &trf!(
                        "工程 {id} の判定対象か戻り先なので省けません",
                        "Step {id} needs this step as a gate target or return step",
                        id = dependent.id
                    ),
                )]));
            }
            let mut detail = json!({ "skipped": reason });
            if let Some((source, version, contents)) = &reuse {
                // 省略は検証の合格ではない。依存する工程の現在の版にだけ結び付ける。
                let (f, _) = facts(c, e, contents)?;
                let Some(a) = f.artifacts.get(source).filter(|a| {
                    plan.ancestors(&step_id).contains(source)
                        && can_delegate(&plan, &step_id, &steps, 0, 1).is_ok()
                        && a.readable
                        && a.target.version == *version
                        && steps.get(source).is_some_and(|s| {
                            s.state == StepState::Passed
                                && s.attempt_id.as_deref() == Some(&a.producer.attempt_id)
                        })
                }) else {
                    return Ok(refused(vec![problem(
                        "STALE_TARGET",
                        source,
                        tr!(
                            "着手できる工程で、合格済みの前工程の現在の成果物を指定してください",
                            "Use a ready step and the current deliverable of a passed prerequisite"
                        ),
                    )]));
                };
                detail["reused"] = json!(a.target);
            }
            e.as_yoke(|e| e.step_go(c, &step_id, StepEvent::Skip, Some(detail)))?;
            Ok(Reply::Done(
                json!({ "accepted": true, "stepId": step_id, "state": "skipped" }),
            ))
        })
    }

    /// 人の判断。`target` で対象を分ける：plan（仕様と計画の合意）・gate（工程の承認）・final（最終の承認）
    pub fn execution_decide(&self, p: &Value) -> Result<Value> {
        let req = Req::parse("decide", p)?;
        let approve = match p["decision"].as_str() {
            Some("approve") => true,
            Some("reject") => false,
            _ => {
                return Err(AppError::validation(tr!(
                    "decision は approve か reject です",
                    "decision must be approve or reject"
                )));
            }
        };
        let reason = text_field(p, "reason", REASON_MAX)?;
        if !approve && reason.is_empty() {
            return Err(AppError::validation(tr!(
                "却下の理由を書いてください",
                "Write why you are rejecting it"
            )));
        }
        let v = match p["target"].as_str() {
            Some("plan") => self.decide_plan(&req, p, approve, &reason),
            Some("gate") => self.decide_gate(&req, p, approve, &reason),
            Some("final") => self.decide_final(&req, p, approve, &reason),
            _ => Err(AppError::validation(tr!(
                "target は plan・gate・final のどれかです",
                "target must be plan, gate or final"
            ))),
        }?;
        self.execution_nudge(&req.id, false);
        Ok(v)
    }

    fn decide_gate(&self, req: &Req, p: &Value, approve: bool, reason: &str) -> Result<Value> {
        let (step_id, gate_id) = (str_of(p, "stepId")?, str_of(p, "gateId")?);
        let contents = self.exec_contents(&req.id)?;
        self.exec_request(req, &Caller::Human, "decide_gate", |c, e, _| {
            if e.state.is_terminal() || e.plan_version != p["planVersion"].as_i64() {
                return Err(stale());
            }
            let plan = e.plan(c)?;
            let step = plan.step(&step_id).ok_or_else(stale)?;
            let g = step.gates.iter().find(|g| g.id == gate_id && g.kind == GateKind::Approval).ok_or_else(stale)?;
            let steps = steps_now(c, e)?;
            let attempt = steps
                .get(&step_id)
                .filter(|s| s.state == StepState::AwaitingApproval)
                .and_then(|s| s.attempt_id.clone())
                .ok_or_else(stale)?;
            let mut arts = artifacts(c, &e.id)?;
            // 質問は承認を求めた工程が出したもの。画面からは選んだ番号だけを受け取り、言葉はここで付ける
            let ask: Ask = arts
                .get(&step_id)
                .filter(|a| a.attempt_id == attempt)
                .and_then(|a| a.ask.clone())
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            let choices: Vec<Option<usize>> = p["answers"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| v.as_u64().map(|n| n as usize))
                .collect();
            let said = ask.reply(&choices, reason, approve).map_err(|q| {
                AppError::validation(trf!("「{q}」の答えを選んでください", "Choose an answer for “{q}”"))
            })?;
            let art = arts.remove(g.target_or(&step_id)).ok_or_else(stale)?;
            // 画面で見た版・内容と同じで、今も読めるものだけを承認できる
            if p["artifactVersion"].as_i64() != Some(art.target.version) || p["artifactHash"].as_str() != Some(&art.target.hash) {
                return Err(stale());
            }
            let readable = contents.get(&(art.target.artifact_id.clone(), art.target.version)).is_some_and(Option::is_some);
            if approve && !readable {
                return Err(AppError::conflict(Reason::ArtifactChanged.text()));
            }
            add_evidence(c, e, NewEvidence {
                step_id: &step_id,
                gate_id: &gate_id,
                attempt_id: &attempt,
                target: &art.target,
                source: "human",
                run_id: None,
                check: None,
                verdict: if approve { Verdict::Pass } else { Verdict::Fail },
                reason: "",
                detail: &said,
            })?;
            e.as_yoke(|e| e.step_go(c, &step_id, StepEvent::Check, None))?;
            settle(c, e, &plan, &step_id, &contents)?;
            let state = steps_now(c, e)?.get(&step_id).map(|s| s.state.as_str());
            Ok(Reply::Done(json!({ "accepted": true, "stepId": step_id, "stepState": state, "state": e.state.as_str() })))
        })
    }

    fn decide_final(&self, req: &Req, p: &Value, approve: bool, reason: &str) -> Result<Value> {
        let contents = self.exec_contents(&req.id)?;
        self.exec_request(req, &Caller::Human, "decide_final", |c, e, _| {
            if e.state != ExecState::FinalReview || p["digest"].as_str() != e.final_digest.as_deref()
            {
                return Err(stale());
            }
            let plan = e.plan(c)?;
            if approve {
                e.final_decision = Some("approve".into());
                self.finish(c, e, &plan, &contents)?;
            } else {
                let to = str_of(p, "stepId")?;
                let steps = steps_now(c, e)?;
                if !steps
                    .get(&to)
                    .is_some_and(|s| s.state == StepState::Passed)
                {
                    return Err(AppError::validation(tr!(
                        "やり直す工程を選んでください",
                        "Choose the step to redo"
                    )));
                }
                e.final_decision = Some("reject".into());
                let why = json!({ "unmet": [{
                    "reason": Reason::FinalApprovalRejected.as_str(), "text": Reason::FinalApprovalRejected.text(),
                    "stepId": null, "gateId": null, "criteria": [], "returnTo": to, "detail": [reason]
                }] });
                e.as_yoke(|e| {
                    e.go(c, ExecEvent::GatesUnmet, "completion_refused", Some(Reason::FinalApprovalRejected.as_str()))?;
                    send_back(c, e, &plan, &to, why)
                })?;
            }
            Ok(Reply::Done(json!({ "accepted": true, "state": e.state.as_str() })))
        })
    }

    /// 親の完了の申告。判定を求めるだけで、完了にするのは Yoke
    pub fn execution_request_completion(&self, who: &Caller, p: &Value) -> Result<Value> {
        let req = Req::parse("request_completion", p)?;
        let summary = text_field(p, "summary", REASON_MAX)?;
        let limits: Vec<String> = p["limitations"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if limits.len() > 50
            || limits
                .iter()
                .any(|l| l.chars().count() > 1000 || has_secret(l))
        {
            return Err(AppError::validation(tr!(
                "limitations は50件・各1000文字までで、秘密の値を入れないでください",
                "Keep limitations to 50 items of 1000 characters each, free of secrets"
            )));
        }
        let contents = self.exec_contents(&req.id)?;
        self.exec_request(&req, who, "request_completion", |c, e, role| {
            only(role, Actor::Orchestrator)?;
            if e.plan_version != p["planVersion"].as_i64() {
                return Err(stale());
            }
            let plan = e.plan(c)?;
            e.go(
                c,
                ExecEvent::CompletionRequested,
                "completion_requested",
                None,
            )?;
            // 申告はそのまま残すが、判定には使わない
            c.execute(
                "UPDATE task_executions SET report_json=?2 WHERE id=?1",
                params![
                    e.id,
                    json!({ "claim": { "summary": summary, "limitations": limits } }).to_string()
                ],
            )?;
            let unmet = self.finish(c, e, &plan, &contents)?;
            Ok(Reply::Done(json!({
                "accepted": true,
                "state": e.state.as_str(),
                "completed": e.state == ExecState::Completed,
                "unmet": unmet.iter().map(Unmet::json).collect::<Vec<_>>()
            })))
        })
    }

    /// 最終確認。全部そろえば完了、承認だけが足りなければ待ち、それ以外は足りない工程へ戻す
    fn finish(
        &self,
        c: &Connection,
        e: &mut Exec,
        plan: &Plan,
        contents: &Contents,
    ) -> Result<Vec<Unmet>> {
        let spec = e.spec(c)?;
        let (f, notes) = facts(c, e, contents)?;
        let set = digest(e, &f);
        if e.final_digest.as_deref() != Some(&set) {
            e.final_digest = Some(set.clone());
            e.final_decision = None;
        }
        let mut unmet = completion(&spec, plan, &f, final_ok(e, &set));
        for s in &plan.steps {
            if f.steps
                .get(&s.id)
                .is_some_and(|x| x.state == StepState::Passed)
            {
                let ev = evaluate_step(s, &f);
                record(c, e, &s.id, "final", &ev.gates)?;
                let own: Vec<usize> = (0..unmet.len())
                    .filter(|i| unmet[*i].step_id.as_deref() == Some(&s.id))
                    .collect();
                for i in own {
                    fill(&mut unmet[i..=i], &ev.gates, &notes);
                }
            }
        }
        e.as_yoke(|e| {
            if unmet.is_empty() {
                e.go(c, ExecEvent::GatesMet, "completed", None)?;
                return self.write_report(c, e, plan, &f);
            }
            if unmet
                .iter()
                .all(|u| u.reason == Reason::FinalApprovalMissing)
            {
                return e.log(
                    c,
                    Ev {
                        kind: "final_waiting",
                        reason: Some(Reason::FinalApprovalMissing.as_str()),
                        ..Default::default()
                    },
                );
            }
            e.go(
                c,
                ExecEvent::GatesUnmet,
                "completion_refused",
                unmet.first().map(|u| u.reason.as_str()),
            )?;
            // 通っていた工程の根拠が使えなくなっていたら、その工程からやり直す
            for u in &unmet {
                let Some(to) = u.return_to.as_deref() else {
                    continue;
                };
                if steps_now(c, e)?
                    .get(to)
                    .is_some_and(|s| s.state == StepState::Passed)
                {
                    send_back(
                        c,
                        e,
                        plan,
                        to,
                        json!({ "fromStep": u.step_id, "unmet": [u.json()] }),
                    )?;
                }
            }
            Ok(())
        })?;
        Ok(unmet)
    }

    /// 完了の報告。判定は DB の証拠から作り、親の説明は「申告」として分けて残す
    fn write_report(&self, c: &Connection, e: &mut Exec, plan: &Plan, f: &Facts) -> Result<()> {
        let claim: Option<String> = c.query_row(
            "SELECT report_json FROM task_executions WHERE id=?1",
            [&e.id],
            |r| r.get(0),
        )?;
        let claim = claim
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .map(|v| v["claim"].clone())
            .unwrap_or(Value::Null);
        let spec = e.spec(c)?;
        let criteria: Vec<Value> = spec
            .criteria
            .iter()
            .map(|cr| {
                let by: Vec<Value> = plan
                    .steps
                    .iter()
                    .flat_map(|s| {
                        evaluate_step(s, f)
                            .gates
                            .into_iter()
                            .map(move |(id, j)| (s, id, j))
                    })
                    .filter_map(|(s, id, j)| {
                        let g = s.gates.iter().find(|g| g.id == id)?;
                        (j.outcome == Outcome::Passed && g.criteria.contains(&cr.id)).then(|| {
                            json!({ "stepId": s.id, "gateId": id, "kind": g.kind.as_str(), "evidenceId": j.evidence_id })
                        })
                    })
                    .collect();
                json!({ "id": cr.id, "text": cr.text, "by": by })
            })
            .collect();
        let made: Vec<Value> = artifacts(c, &e.id)?
            .into_values()
            .filter(|a| {
                f.steps
                    .get(&a.target.artifact_id)
                    .is_some_and(|s| s.attempt_id.as_deref() == Some(&a.attempt_id))
            })
            .map(|a| {
                json!({ "artifactId": a.target.artifact_id, "version": a.target.version, "hash": a.target.hash,
                        "kind": a.kind, "path": a.path, "summary": a.summary })
            })
            .collect();
        let skipped: Vec<Value> = {
            let mut st = c.prepare_cached(
                "SELECT step_id, reason_json FROM execution_steps WHERE execution_id=?1 AND plan_version=?2 AND state='skipped' ORDER BY step_id",
            )?;
            let rows = st.query_map(params![e.id, e.plan_version], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })?;
            rows.map(|r| {
                let (id, why) = r?;
                let why: Value = why
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or(Value::Null);
                Ok(json!({ "stepId": id, "reason": why["skipped"], "reused": why["reused"] }))
            })
            .collect::<Result<_>>()?
        };
        c.execute(
            "UPDATE task_executions SET report_json=?2 WHERE id=?1",
            params![
                e.id,
                json!({
                    "claim": claim, "specVersion": e.spec_version, "planVersion": e.plan_version,
                    "criteria": criteria, "artifacts": made, "skipped": skipped, "omitted": plan.omitted,
                    "finalApproval": e.policy.final_approval, "at": now_str()
                })
                .to_string()
            ],
        )?;
        Ok(())
    }

    /// 成果物の中身を読む。担当は、渡された版と自分が出したものだけ
    pub fn execution_artifact(
        &self,
        who: &Caller,
        exec_id: &str,
        artifact_id: &str,
        version: i64,
    ) -> Result<Value> {
        let (a, before) = self.db.with(|c| {
            let e = Exec::load(c, exec_id)?;
            if let Role::Worker { attempt_id, .. } = e.role(c, who)? {
                let input: String = c.query_row(
                    "SELECT input_json FROM step_attempts WHERE id=?1",
                    [&attempt_id],
                    |r| r.get(0),
                )?;
                let input: Value = serde_json::from_str(&input)?;
                let given = input["artifacts"].as_array().is_some_and(|l| {
                    l.iter()
                        .any(|x| x["artifactId"] == artifact_id && x["version"] == version)
                });
                if !given {
                    return Err(AppError::denied(tr!(
                        "この工程に渡されていない成果物です",
                        "This deliverable wasn't given to your step"
                    )));
                }
            }
            let a = artifact_at(c, exec_id, artifact_id, version)?
                .ok_or_else(|| AppError::not_found(Reason::NoArtifact.text()))?;
            // 承認する人には、前の版からの差分も見せる
            let before = match who {
                Caller::Human if version > 1 => artifact_at(c, exec_id, artifact_id, version - 1)?,
                _ => None,
            };
            Ok((a, before))
        })?;
        let text = a
            .read()
            .ok_or_else(|| AppError::conflict(Reason::ArtifactChanged.text()))?;
        Ok(json!({
            "artifactId": artifact_id, "version": version, "hash": a.target.hash, "kind": a.kind,
            "path": a.path, "bytes": a.bytes, "summary": a.summary,
            "diff": before.and_then(|b| b.read()).map(|b| crate::domain::textdiff::line_diff(&b, &text, 2000)),
            "content": text
        }))
    }
}
