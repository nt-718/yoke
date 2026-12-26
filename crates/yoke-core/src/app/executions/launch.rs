//! 管理実行の親・担当の起動と、資料の読み取り。
//!
//! 担当の内容・場所・権限は、確定した計画から決める。親が渡した起動の引数やパスは使わない。

use super::lifecycle::NewExecution;
use super::{Caller, Ev, Exec, Req, Role, problem, stale, str_of};
use crate::adapters::filesystem;
use crate::app::sessions::SESSION_NAME_MAX;
use crate::app::{Core, idempotent};
use crate::domain::activity;
use crate::domain::execution::{ExecState, PlanStep, Policy};
use crate::domain::execution_guide::{self as guide, Asset};
use crate::domain::gate::Reason;
use crate::domain::types::{ActivityState, Adapter};
use crate::error::{AppError, Result};
use crate::util::sha256_hex;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

/// 応答中の親が、変化を読むか応答を終えるのを待つ長さ
const NUDGE_WAIT: Duration = Duration::from_secs(1800);

/// 起動の計画での役割
#[derive(Debug, Clone)]
pub(crate) enum Managed {
    Parent {
        policy: Policy,
    },
    /// 止まった親の続き
    Reparent {
        execution_id: String,
    },
    Worker {
        execution_id: String,
        parent_run_id: String,
        step: Box<PlanStep>,
    },
}

impl Managed {
    pub(crate) fn role(&self) -> &'static str {
        match self {
            Managed::Parent { .. } => "parent",
            Managed::Reparent { .. } => "reparent",
            Managed::Worker { .. } => "worker",
        }
    }
    pub(crate) fn guide(&self, assets: &[Asset]) -> String {
        guide_for(self.role(), assets)
    }
    pub(crate) fn json(&self, assets: &[Asset]) -> Value {
        let mut v = match self {
            Managed::Parent { policy } => json!({ "policy": policy }),
            Managed::Reparent { execution_id } => json!({ "executionId": execution_id }),
            Managed::Worker {
                execution_id,
                parent_run_id,
                step,
            } => {
                json!({ "executionId": execution_id, "parentRunId": parent_run_id, "stepId": step.id })
            }
        };
        v["role"] = json!(self.role());
        v["assets"] = json!(assets);
        v
    }
}

fn guide_for(role: &str, assets: &[Asset]) -> String {
    if role == "worker" {
        guide::worker(assets)
    } else {
        guide::parent(assets)
    }
}

/// 起動した run を、何として記録するか
#[derive(Debug, Clone)]
pub(crate) enum Attach {
    Parent {
        policy: Policy,
        task_revision: i64,
    },
    Reparent {
        execution_id: String,
    },
    Worker {
        execution_id: String,
        attempt_id: String,
        parent_run_id: String,
    },
}

impl Attach {
    pub(crate) fn role(&self) -> &'static str {
        match self {
            Attach::Parent { .. } => "parent",
            Attach::Reparent { .. } => "reparent",
            Attach::Worker { .. } => "worker",
        }
    }
    pub(crate) fn guide(&self, assets: &[Asset]) -> String {
        guide_for(self.role(), assets)
    }
}

pub(crate) fn knowledge_asset(item: &Value, from_skill: Option<&str>) -> Asset {
    let s = |k: &str| item[k].as_str().unwrap_or("").to_string();
    Asset {
        id: s("id"),
        kind: "knowledge".into(),
        title: s("title"),
        when: s("useWhen"),
        revision: item["revision"].as_i64().unwrap_or(1),
        hash: s("contentHash"),
        from_skill: from_skill.map(str::to_string),
    }
}

/// 委任の準備（確認の画面と実行の両方で使う。何も変えない）
pub(crate) struct Prepared {
    pub step: PlanStep,
    pub following: Vec<PlanStep>,
    pub plan_version: i64,
    pub preview: Value,
}

impl Core {
    /// 管理実行に要る機能がそろっているか。足りなければ理由を返す（通常の起動は使える）
    pub(crate) fn managed_supported(
        &self,
        adapter: Adapter,
        flags: &BTreeSet<String>,
        argv: &[String],
    ) -> Result<()> {
        let missing = if self.control_socket_path().is_none() || self.bundled_cli_dir().is_none() {
            Some(tr!("yoke-cli を使えません", "yoke-cli isn't available"))
        } else if adapter == Adapter::ClaudeCode
            && !flags.is_empty()
            && !flags.contains("--append-system-prompt")
        {
            Some(tr!(
                "この版の CLI は、起動時の指示を受け取れません",
                "This CLI version doesn't accept instructions at launch"
            ))
        } else if adapter == Adapter::Codex && !guide::codex_reaches_yoke(argv) {
            // 権限を黙って緩めない。エージェントの設定で人が選んだときだけ使う
            Some(tr!(
                "Codex のサンドボックスから yoke-cli が yoke へつながりません（エージェントの起動引数で sandbox_workspace_write.network_access=true などを選んだときだけ使えます）",
                "yoke-cli can't reach yoke from the Codex sandbox (it works only if the agent's launch arguments allow it, for example sandbox_workspace_write.network_access=true)"
            ))
        } else {
            None
        };
        match missing {
            Some(why) => Err(AppError::unsupported(trf!(
                "任せられません：{why}。通常の起動は使えます",
                "Can't hand off: {why}. A normal launch still works"
            ))),
            None => Ok(()),
        }
    }

    /// スキルの本文が指す知識を目次に足す。プラグインで渡せない CLI では、スキル自体も目次に入れる。
    /// 読めないスキル・見つからない参照は、黙って飛ばさずに断る
    pub(crate) fn skill_assets(
        &self,
        skill_ids: &[String],
        project_id: &str,
        task_id: &str,
        plugin: bool,
        out: &mut Vec<Asset>,
    ) -> Result<()> {
        for id in skill_ids {
            let (name, revision, body, when) = self.skill_text(id)?;
            if !plugin && !out.iter().any(|a| a.id == *id) {
                out.push(Asset {
                    id: id.clone(),
                    kind: "skill".into(),
                    title: name.clone(),
                    when,
                    revision,
                    hash: sha256_hex(body.as_bytes()),
                    from_skill: None,
                });
            }
            for r in guide::refs_in(&body) {
                if out.iter().any(|a| a.id == r) {
                    continue;
                }
                let item = self
                    .knowledge_get(&r)
                    .ok()
                    .filter(|k| usable(k, project_id, task_id))
                    .ok_or_else(|| {
                        AppError::validation(trf!(
                            "スキル「{name}」が指す資料（{r}）がないか、このタスクでは使えません",
                            "The reference ({r}) in skill “{name}” is missing or can't be used for this task"
                        ))
                    })?;
                out.push(knowledge_asset(&item, Some(id)));
            }
        }
        Ok(())
    }

    /// スキルの名前・版・SKILL.md・説明
    fn skill_text(&self, id: &str) -> Result<(String, i64, String, String)> {
        let s = self.skill_row(id)?;
        let name = s["name"].as_str().unwrap_or("").to_string();
        let unusable = || {
            AppError::conflict(trf!(
                "スキル「{name}」を読めません（アーカイブされたか、原本がありません）",
                "Can't read skill “{name}” (it is archived or its source is missing)"
            ))
        };
        if s["archivedAt"].is_string() {
            return Err(unusable());
        }
        let dir = self.skill_bundle_dir(&s)?;
        let md = filesystem::read_snapshot(&dir.join("SKILL.md"))
            .ok()
            .flatten()
            .ok_or_else(unusable)?;
        Ok((
            name,
            s["revision"].as_i64().unwrap_or(1),
            String::from_utf8_lossy(&md.bytes).into_owned(),
            s["description"].as_str().unwrap_or("").to_string(),
        ))
    }

    /// runs の行を作るトランザクションの中で、管理実行と結び付ける。管理実行の ID を返す
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn execution_bind(
        &self,
        c: &Connection,
        a: &Attach,
        task_id: &str,
        request: &str,
        session_id: &str,
        run_id: &str,
        assets: &[Asset],
    ) -> Result<String> {
        match a {
            Attach::Parent {
                policy,
                task_revision,
            } => {
                let now: i64 =
                    c.query_row("SELECT revision FROM tasks WHERE id=?1", [task_id], |r| {
                        r.get(0)
                    })?;
                if now != *task_revision {
                    return Err(AppError::conflict(tr!(
                        "計画後にタスクが変更されました。もう一度プレビューしてください",
                        "The task changed after planning. Preview again"
                    )));
                }
                let id = self.execution_insert(
                    c,
                    NewExecution {
                        task_id,
                        request,
                        policy: *policy,
                        parent_session_id: Some(session_id),
                        parent_run_id: Some(run_id),
                    },
                )?;
                c.execute(
                    "UPDATE task_executions SET parent_assets_json=?2 WHERE id=?1",
                    params![id, json!(assets).to_string()],
                )?;
                Ok(id)
            }
            Attach::Reparent { execution_id } => {
                let mut e = Exec::load(c, execution_id)?;
                let before = e.parent_run_id.clone();
                e.parent_session_id = Some(session_id.into());
                e.parent_run_id = Some(run_id.into());
                e.log(
                    c,
                    Ev {
                        kind: "parent_replaced",
                        from: before.as_deref(),
                        to: Some(run_id),
                        ..Default::default()
                    },
                )?;
                e.store(c)?;
                c.execute(
                    "UPDATE task_executions SET parent_assets_json=?2 WHERE id=?1",
                    params![execution_id, json!(assets).to_string()],
                )?;
                Ok(execution_id.clone())
            }
            Attach::Worker {
                execution_id,
                attempt_id,
                parent_run_id,
            } => {
                c.execute(
                    "UPDATE runs SET parent_run_id=?2 WHERE id=?1",
                    [run_id, parent_run_id],
                )?;
                self.execution_attach(c, execution_id, attempt_id, run_id)?;
                Ok(execution_id.clone())
            }
        }
    }

    /// プロセスを起動できなかった run。担当なら試行を、親なら全体を止める
    pub(crate) fn execution_run_failed(&self, run_id: &str) -> Result<()> {
        let attempt: Option<(String, String)> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT execution_id, id FROM step_attempts WHERE run_id=?1 AND state='running'",
                [run_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
        })?;
        if let Some((e, a)) = attempt {
            return self.execution_attempt_failed(&e, &a, Reason::LaunchFailed);
        }
        let parent: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT id FROM task_executions WHERE parent_run_id=?1",
                [run_id],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        match parent {
            Some(id) => self.exec_tx(&id, |c, e| e.pause_by_yoke(c, Reason::LaunchFailed)),
            None => Ok(()),
        }
    }

    /// 画面から始める。計画は `session_plan_launch`（`managed` つき）で作ったもの
    pub fn execution_start(&self, request_id: &str, plan_id: &str) -> Result<Value> {
        idempotent(
            self,
            request_id,
            "execution_start",
            &json!({ "planId": plan_id }),
            || {
                let plan = self.launch_plan_json(plan_id).unwrap_or(Value::Null);
                let policy: Policy =
                    serde_json::from_value(plan["managed"]["policy"].clone()).unwrap_or_default();
                let attach = Attach::Parent {
                    policy,
                    task_revision: plan["taskRevision"].as_i64().unwrap_or(0),
                };
                self.launch_from_plan(request_id, plan_id, Some(&attach))
            },
        )
    }

    /// この run が関わる管理実行（親なら最新のもの、担当なら自分の試行のもの）
    pub(crate) fn execution_of_run(&self, run_id: &str) -> Result<Option<String>> {
        self.db.with(|c| {
            Ok(c.query_row(
                "SELECT execution_id FROM step_attempts WHERE run_id=?1
                 UNION ALL SELECT id FROM (SELECT id FROM task_executions WHERE parent_run_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT 1) LIMIT 1",
                [run_id],
                |r| r.get(0),
            )
            .optional()?)
        })
    }

    /// セッションが、終わっていない管理実行の親・担当か
    pub(crate) fn managed_session(&self, session_id: &str) -> Result<Option<String>> {
        self.db.with(|c| {
            Ok(c.query_row(
                "SELECT e.id FROM task_executions e WHERE e.state NOT IN ('completed','cancelled','failed')
                   AND (e.parent_session_id=?1 OR EXISTS(SELECT 1 FROM step_attempts a JOIN runs r ON r.id=a.run_id WHERE a.execution_id=e.id AND r.session_id=?1))",
                [session_id],
                |r| r.get(0),
            )
            .optional()?)
        })
    }

    /// タスクの、終わっていない管理実行
    pub(crate) fn managed_task(&self, task_id: &str) -> Result<Option<String>> {
        self.db.with(|c| open_execution(c, task_id))
    }

    /// 委任の起動を計画する。確認の画面にも、この内容を出す
    pub(crate) fn delegate_prepare(&self, run_id: &str, p: &Value) -> Result<Prepared> {
        let id = str_of(p, "executionId")?;
        let step_id = str_of(p, "stepId")?;
        let req = Req::parse("delegate", p)?;
        let (task_id, session, step, following, version, number) = self.db.with(|c| {
            let e = Exec::load(c, &id)?;
            if !matches!(
                e.role(c, &Caller::Run(run_id.into()))?,
                Role::Orchestrator(_)
            ) {
                return Err(AppError::denied(tr!(
                    "この操作は、この作業のまとめ役の会話だけが行えます",
                    "Only this work's lead conversation can do this"
                )));
            }
            if e.plan_version.is_none() || e.plan_version != p["planVersion"].as_i64() {
                return Err(stale());
            }
            let plan = e.plan(c)?;
            let mut step = plan.step(&step_id).cloned().ok_or_else(|| {
                AppError::not_found(tr!(
                    "その工程は計画にありません",
                    "The step isn't in the plan"
                ))
            })?;
            let steps = super::judge::steps_now(c, &e)?;
            req.check_follow_ups(&plan, &step_id, &steps)?;
            let mut following = vec![];
            for id in &req.then {
                let next = plan.step(id).ok_or_else(stale)?;
                for k in &next.skill_ids {
                    if !step.skill_ids.contains(k) {
                        step.skill_ids.push(k.clone());
                    }
                }
                following.push(next.clone());
            }
            let (n, _) = super::judge::attempts_of(c, &e, &step_id)?;
            Ok((
                e.task_id,
                e.parent_session_id.unwrap_or_default(),
                step,
                following,
                e.plan_version.unwrap_or(0),
                n + 1,
            ))
        })?;
        let ctx = self.run_ctx(run_id)?;
        let name: String = format!("{} {}", step.id, step.title)
            .chars()
            .take(SESSION_NAME_MAX)
            .collect();
        // 場所は親と同じ。エージェントは工程の指定、なければプロジェクトの既定、それもなければ親と同じ CLI
        let project = self.project_get(&ctx.project_id)?;
        let profile = step
            .profile_id
            .clone()
            .or_else(|| project["defaultProfileId"].as_str().map(str::to_string));
        let mut req = json!({
            "taskId": task_id,
            "profileId": profile,
            "workspace": self.workspace_of_session(&session)?,
            "sessionName": name,
            "rows": 40, "cols": 140,
        });
        if profile.is_none() {
            req["adapter"] = json!(ctx.adapter.as_str());
        }
        let prompt = guide::worker_prompt(&step.id, &step.title, &step.instructions, number);
        let managed = Managed::Worker {
            execution_id: id,
            parent_run_id: run_id.into(),
            step: Box::new(step.clone()),
        };
        let preview = self.plan_launch_as(&req, Some(&prompt), Some(&managed))?;
        Ok(Prepared {
            step,
            following,
            plan_version: version,
            preview,
        })
    }

    /// 親からの委任。確認（`control_gate`）の後に呼ばれる。予約 → 起動 の順で、同じ要求は二度起動しない
    pub(crate) fn execution_delegate(&self, run_id: &str, p: &Value) -> Result<Value> {
        let req = Req::parse("delegate", p)?;
        let who = Caller::Run(run_id.into());
        let refuse = |code: &str, e: &AppError| {
            Ok(
                json!({ "accepted": false, "problems": [problem(code, p["stepId"].as_str().unwrap_or(""), &e.message)] }),
            )
        };
        if let Some(v) = self.execution_replayed(&req, &who)? {
            return Ok(v);
        }
        self.check_run_limits(run_id)?;
        let pre = match self.delegate_prepare(run_id, p) {
            Ok(x) => x,
            // 起動できない理由（資料がない・エージェントがないなど）は、予約の前に返す
            Err(e) if e.code != crate::error::ErrorCode::Denied => {
                return refuse("CANNOT_LAUNCH", &e);
            }
            Err(e) => return Err(e),
        };
        let assets = pre.preview["managed"]["assets"].clone();
        let plan_id = pre.preview["planId"].as_str().unwrap_or("").to_string();
        let attempt =
            match self.execution_reserve(&req, &who, &pre.step.id, pre.plan_version, &assets)? {
                Ok(id) => id,
                Err(v) => return Ok(v),
            };
        let attach = Attach::Worker {
            execution_id: req.id.clone(),
            attempt_id: attempt.clone(),
            parent_run_id: run_id.into(),
        };
        let key = format!("attempt:{}", attempt);
        let launched = idempotent(
            self,
            &key,
            "execution_delegate",
            &json!({ "planId": plan_id }),
            || self.launch_from_plan(&key, &plan_id, Some(&attach)),
        );
        Ok(match launched {
            Ok(v) => {
                json!({ "accepted": true, "launched": true, "stepId": pre.step.id, "attemptId": attempt, "runId": v["runId"] })
            }
            Err(e) => {
                // run の行を作る前に失敗したら、予約が残っている
                self.execution_attempt_failed(&req.id, &attempt, Reason::LaunchFailed)?;
                json!({ "accepted": true, "launched": false, "stepId": pre.step.id, "attemptId": attempt,
                        "problems": [problem("LAUNCH_FAILED", &pre.step.id, &e.message)] })
            }
        })
    }

    /// 前に受け付けた要求なら、その結果（確認を出し直さない）
    pub(crate) fn execution_replayed(&self, req: &Req, who: &Caller) -> Result<Option<Value>> {
        self.db.with(|c| {
            Exec::load(c, &req.id)?.role(c, who)?;
            let past: Option<(String, Option<String>)> = c
                .query_row(
                    "SELECT request_hash, result_json FROM execution_events WHERE execution_id=?1 AND request_id=?2",
                    [&req.id, &req.request_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            Ok(past
                .filter(|(h, _)| *h == req.hash)
                .and_then(|(_, r)| r)
                .and_then(|r| serde_json::from_str(&r).ok()))
        })
    }

    /// 人が始めたときに、計画した工程の開始を毎回は確認しないと決めたか
    pub(crate) fn execution_auto_delegate(&self, exec_id: &str) -> bool {
        self.db
            .with(|c| Ok(Exec::load(c, exec_id)?.policy.auto_delegate))
            .unwrap_or(false)
    }

    /// 資料・成果物を読む。担当は作業中の試行に渡されたものだけ
    pub fn execution_read(&self, who: &Caller, p: &Value) -> Result<Value> {
        let id = str_of(p, "executionId")?;
        if let Some(a) = p["artifactId"].as_str() {
            let v = p["version"].as_i64().ok_or_else(|| {
                AppError::validation(tr!(
                    "成果物の版（version）を指定してください",
                    "Specify the deliverable's version"
                ))
            })?;
            return self.execution_artifact(who, &id, a, v);
        }
        let asset_id = str_of(p, "assetId")?;
        let (assets, task_id, step, attempt) = self.db.with(|c| {
            let e = Exec::load(c, &id)?;
            Ok(match e.role(c, who)? {
                Role::Worker { attempt_id, .. } => {
                    let (a, s, st): (String, String, String) = c.query_row(
                        "SELECT assets_json, step_id, state FROM step_attempts WHERE id=?1",
                        [&attempt_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )?;
                    if st != "running" || e.state.is_terminal() {
                        return Err(AppError::denied(tr!(
                            "この試行は終わっています",
                            "This attempt has ended"
                        )));
                    }
                    (a, e.task_id, Some(s), Some(attempt_id))
                }
                _ => {
                    let a: String = c.query_row(
                        "SELECT parent_assets_json FROM task_executions WHERE id=?1",
                        [&id],
                        |r| r.get(0),
                    )?;
                    (a, e.task_id, None, None)
                }
            })
        })?;
        let assets: Vec<Asset> = serde_json::from_str(&assets)?;
        let asset = assets
            .iter()
            .find(|a| a.id == asset_id)
            .ok_or_else(|| {
                AppError::denied(tr!(
                    "この工程に渡されていない資料です",
                    "This reference wasn't given to your step"
                ))
            })?
            .clone();
        let (body, source) = self.asset_body(&asset, &task_id)?;
        self.exec_tx(&id, |c, e| {
            e.set_actor(e.role(c, who)?);
            e.log(
                c,
                Ev {
                    kind: "read",
                    step_id: step.as_deref(),
                    attempt_id: attempt.as_deref(),
                    detail: json!({ "assetId": asset.id, "kind": asset.kind, "revision": asset.revision, "source": source }),
                    ..Default::default()
                },
            )
        })?;
        Ok(json!({
            "assetId": asset.id, "kind": asset.kind, "title": asset.title, "revision": asset.revision,
            "source": source, "content": body
        }))
    }

    /// 委任のときに固定した版の本文。今の版が変わっていれば固定した版を使い、それもなければ断る
    fn asset_body(&self, a: &Asset, task_id: &str) -> Result<(String, &'static str)> {
        let changed = || {
            AppError::conflict(trf!(
                "資料「{}」が変わったか、使えなくなりました。計画を見直してください",
                "Reference “{}” changed or is no longer available. Review the plan",
                a.title
            ))
        };
        if a.kind == "skill" {
            let (_, _, body, _) = self.skill_text(&a.id)?;
            return (sha256_hex(body.as_bytes()) == a.hash)
                .then_some((body, "current"))
                .ok_or_else(changed);
        }
        let project: String = self.db.with(|c| {
            Ok(
                c.query_row("SELECT project_id FROM tasks WHERE id=?1", [task_id], |r| {
                    r.get(0)
                })?,
            )
        })?;
        let k = self
            .knowledge_get(&a.id)
            .ok()
            .filter(|k| usable(k, &project, task_id))
            .ok_or_else(changed)?;
        if k["contentHash"] == json!(a.hash)
            && k["inSync"] == json!(true)
            && let Some(b) = k["body"].as_str()
        {
            return Ok((b.to_string(), "current"));
        }
        let fixed: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT body FROM knowledge_revisions WHERE item_id=?1 AND content_hash=?2 ORDER BY revision DESC LIMIT 1",
                [&a.id, &a.hash],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        fixed.map(|b| (b, "fixed_revision")).ok_or_else(changed)
    }

    /// 止まった管理実行を続ける。親が動いていなければ、同じ会話（できなければ新しい会話）で開き直す。
    /// 完了していれば、報告だけをもう一度頼む
    pub fn execution_resume(&self, p: &Value) -> Result<Value> {
        let req = Req::parse("resume", p)?;
        let (e, live) = self.db.with(|c| {
            let e = Exec::load(c, &req.id)?;
            let live: bool = match &e.parent_run_id {
                Some(r) => c.query_row(
                    "SELECT process_state IN ('starting','running') FROM runs WHERE id=?1",
                    [r],
                    |x| x.get(0),
                )?,
                None => false,
            };
            Ok((e, live))
        })?;
        let done = e.state == ExecState::Completed;
        if e.state.is_terminal() && !done {
            return Err(stale());
        }
        // 起動の計画を先に作る（できなければ、止まったままにする）
        let plan = if live {
            None
        } else {
            Some(self.reparent_plan(&e, done, p["confirmed"] == json!(true))?)
        };
        // 止めていないのに、まとめ役が先へ進まないとき（DEC-20261226-hand-off）は、声をかけ直すだけ
        let stalled = live
            && matches!(
                e.state,
                ExecState::Drafting | ExecState::Ready | ExecState::Running
            );
        if !done && !stalled {
            self.execution_unpause(&req)?;
        }
        let Some(plan_id) = plan else {
            self.execution_nudge(&req.id, true);
            return Ok(
                json!({ "executionId": req.id, "runId": e.parent_run_id, "launched": false }),
            );
        };
        let attach = Attach::Reparent {
            execution_id: req.id.clone(),
        };
        let key = format!("{}:{}", req.id, p["requestId"].as_str().unwrap_or(""));
        let r = idempotent(
            self,
            &key,
            "execution_resume",
            &json!({ "planId": plan_id }),
            || self.launch_from_plan(&key, &plan_id, Some(&attach)),
        );
        match r {
            Ok(v) => Ok(json!({ "executionId": req.id, "runId": v["runId"], "launched": true })),
            Err(err) => {
                self.exec_tx(&req.id, |c, e| e.pause_by_yoke(c, Reason::LaunchFailed))?;
                Err(err)
            }
        }
    }

    fn reparent_plan(&self, e: &Exec, done: bool, confirmed: bool) -> Result<String> {
        let sid = e.parent_session_id.clone().unwrap_or_default();
        let (adapter, native): (String, Option<String>) = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT adapter, native_session_id FROM sessions WHERE id=?1",
                [&sid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        })?;
        let mut req = json!({
            "taskId": e.task_id, "workspace": self.workspace_of_session(&sid)?, "rows": 40, "cols": 140
        });
        if adapter == Adapter::ClaudeCode.as_str() && native.is_some() {
            req["resumeSessionId"] = json!(sid);
            req["profilePolicy"] = json!("snapshot");
        }
        let managed = Managed::Reparent {
            execution_id: e.id.clone(),
        };
        let plan = self.plan_launch_as(&req, Some(&guide::resume_prompt(done)), Some(&managed))?;
        if !confirmed && let Some(why) = crate::app::interrupted::needs_review(&plan) {
            return Err(AppError::conflict(why));
        }
        Ok(plan["planId"].as_str().unwrap_or("").to_string())
    }

    /// 親がまだ見ていない変化を伝える。親が自分で読めば何もしない。
    /// 応答を終えて入力を待っていると確かめられたときだけ送り、分からない端末には送らない。`again` は、人が押したとき（見ていても頼む）
    pub(crate) fn execution_nudge(&self, exec_id: &str, again: bool) {
        let Some(core) = self.try_arc() else { return };
        let id = exec_id.to_string();
        let Ok((seq, Some(run))) = self.db.with(|c| {
            let e = Exec::load(c, &id)?;
            Ok((e.last_seq, e.parent_run_id))
        }) else {
            return;
        };
        if again {
            self.exec_seen.lock().remove(&id);
        }
        std::thread::spawn(move || {
            let until = Instant::now() + NUDGE_WAIT;
            while Instant::now() < until && core.supervisor.is_live(&run) {
                if core.exec_seen.lock().get(&id).is_some_and(|s| *s >= seq) {
                    return;
                }
                let idle = core.activity.lock().get(&run).is_some_and(|a| {
                    activity::effective_activity(a) == ActivityState::ResponseFinished
                });
                if idle {
                    core.nudge_now(&id, &run, seq);
                    return;
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        });
    }

    fn nudge_now(&self, id: &str, run: &str, seq: i64) {
        let Ok(v) = self.execution_get(&Caller::Human, id) else {
            return;
        };
        // 親にできることがないとき（担当の作業中・人の判断待ち）は声をかけない
        let todo = v["nextActions"].as_array().is_some_and(|l| {
            l.iter().any(|a| {
                !matches!(
                    a["action"].as_str(),
                    Some("wait" | "wait_for_resume" | "ask_user")
                )
            })
        });
        let waiting = matches!(v["state"].as_str(), Some("awaiting_input" | "paused"));
        if !todo || waiting || v["parentRunId"].as_str() != Some(run) {
            return;
        }
        {
            // 同じ変化で2回は頼まない
            let mut seen = self.exec_seen.lock();
            if seen.get(id).is_some_and(|s| *s >= seq) {
                return;
            }
            seen.insert(id.into(), v["lastSeq"].as_i64().unwrap_or(seq));
        }
        let done = v["state"] == ExecState::Completed.as_str();
        if let Err(e) = self.session_send_prompt(run, &guide::resume_prompt(done)) {
            log::warn!("managed run nudge failed: {e:?}");
        }
        // 声をかけても動き出さなければ、人に知らせる
        self.execution_watch(run);
    }

    /// 結果を受け取った担当を、応答が終わってから止める（応答の終わりが分からない CLI は少し待つ）
    pub(crate) fn execution_retire_worker(&self, run_id: &str) {
        let Some(core) = self.try_arc() else { return };
        let run = run_id.to_string();
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(60);
            while Instant::now() < until && core.supervisor.is_live(&run) {
                std::thread::sleep(Duration::from_millis(300));
                let done = core.activity.lock().get(&run).is_some_and(|a| {
                    activity::effective_activity(a) == ActivityState::ResponseFinished
                });
                if done {
                    break;
                }
            }
            if core.supervisor.is_live(&run) {
                let _ = core.session_stop(&run, crate::adapters::pty::StopMode::Graceful);
            }
        });
    }

    /// 取り消して、動いている担当を止める（親の会話はそのまま残す）
    pub fn execution_cancel(&self, p: &Value) -> Result<Value> {
        let req = Req::parse("cancel", p)?;
        let (v, runs) = self.execution_cancel_state(&req)?;
        for r in runs {
            if self.supervisor.is_live(&r) {
                let _ = self.session_stop(&r, crate::adapters::pty::StopMode::Graceful);
            }
        }
        Ok(v)
    }
}

/// タスクの、終わっていない管理実行
pub(crate) fn open_execution(c: &Connection, task_id: &str) -> Result<Option<String>> {
    Ok(c.query_row(
        "SELECT id FROM task_executions WHERE task_id=?1 AND state NOT IN ('completed','cancelled','failed')",
        [task_id],
        |r| r.get(0),
    )
    .optional()?)
}

/// アーカイブしておらず、このタスクの範囲の知識か
fn usable(k: &Value, project_id: &str, task_id: &str) -> bool {
    k["archivedAt"].is_null()
        && match k["scopeKind"].as_str() {
            Some("personal") => true,
            Some("project") => k["scopeId"] == json!(project_id),
            Some("task") => k["scopeId"] == json!(task_id),
            _ => false,
        }
}
