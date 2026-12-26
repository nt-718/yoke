//! 管理実行の口（DEC-20261226-task-orchestration）。使えるのは、その実行に紐づいた親と担当の run だけ。
//!
//! 開始・停止・再開・取消・人の承認は、ここには出さない（画面の Tauri コマンドだけ）。
//! トークンのない呼び出しは人かどうかを確かめられないので、読むことも含めて断る。

use super::*;
use crate::app::executions::Caller as Who;

/// 管理実行の親が使えるメソッド。起動・送信・設定の変更など、判定を通らずに進められるものは出さない
const PARENT: &[&str] = &[
    "status",
    "execution_get",
    "execution_wait",
    "execution_read",
    "execution_propose",
    "execution_delegate",
    "execution_skip",
    "execution_request_completion",
    "agent_list",
    "skill_list",
    "knowledge_list",
    "playbook_list",
    "playbook_get",
    "project_get",
    "task_get",
    "memory_propose",
];

/// 担当が使えるメソッド
const WORKER: &[&str] = &[
    "status",
    "execution_get",
    "execution_wait",
    "execution_read",
    "execution_submit",
];

/// 呼び出し元の run と、対象の管理実行。ID を省くと、その run の実行を使う
fn target(c: &Core, caller: &Caller, p: &Value) -> Result<(String, Value)> {
    let Caller::Run(run) = caller else {
        return Err(AppError::denied(tr!(
            "任された作業の操作は、そのまとめ役か担当のセッションからだけ使えます。人の操作は yoke の画面で行ってください",
            "Handed-off work commands work only from its lead or worker sessions. Use the yoke window for your own actions"
        )));
    };
    let mut p = obj(p);
    if opt_str(&p, "executionId").is_none() {
        let id = c.execution_of_run(run)?.ok_or_else(|| {
            AppError::not_found(tr!(
                "このセッションに任された作業はありません",
                "This session isn't part of handed-off work"
            ))
        })?;
        p["executionId"] = json!(id);
    }
    Ok((run.clone(), p))
}

pub(super) fn execution_get(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let (run, p) = target(c, caller, p)?;
    c.execution_get(&Who::Run(run), req_str(&p, "executionId")?)
}

pub(super) fn execution_wait(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let (run, p) = target(c, caller, p)?;
    // CLI のコマンドの実行時間の上限（Claude Code の既定は2分）より短くする
    let secs = p["timeoutSec"].as_u64().unwrap_or(90).clamp(1, 600);
    c.execution_wait(
        &Who::Run(run),
        req_str(&p, "executionId")?,
        p["afterSeq"].as_i64().unwrap_or(0),
        Duration::from_secs(secs),
    )
}

pub(super) fn execution_read(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let (run, p) = target(c, caller, p)?;
    c.execution_read(&Who::Run(run), &p)
}

pub(super) fn execution_propose(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let (run, p) = target(c, caller, p)?;
    c.execution_propose(&Who::Run(run), &p)
}

pub(super) fn execution_delegate(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let (run, p) = target(c, caller, p)?;
    c.execution_delegate(&run, &p)
}

pub(super) fn execution_skip(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let (run, p) = target(c, caller, p)?;
    c.execution_skip(&Who::Run(run), &p)
}

pub(super) fn execution_submit(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let (run, p) = target(c, caller, p)?;
    let v = c.execution_submit(&Who::Run(run.clone()), &p)?;
    if v["accepted"] == json!(true) && v["continueWith"].is_null() {
        c.execution_retire_worker(&run);
        c.execution_nudge(req_str(&p, "executionId")?, false);
    }
    Ok(v)
}

pub(super) fn execution_request_completion(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let (run, p) = target(c, caller, p)?;
    c.execution_request_completion(&Who::Run(run), &p)
}

impl Core {
    /// 管理実行に入っている run が使えるメソッドか。判定を避ける経路（別の起動・送信・設定の変更など）を断る。
    /// 担当は最後まで、親は実行が終わるまで制限する
    pub(super) fn managed_method_gate(&self, caller: &Caller, method: &str) -> Result<()> {
        let Caller::Run(run) = caller else {
            return Ok(());
        };
        let role: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT 'worker' FROM step_attempts WHERE run_id=?1
                 UNION ALL SELECT 'parent' FROM task_executions WHERE parent_run_id=?1 AND state NOT IN ('completed','cancelled','failed') LIMIT 1",
                [run],
                |r| r.get(0),
            )
            .ok())
        })?;
        let allowed = match role.as_deref() {
            Some("worker") => WORKER,
            Some(_) => PARENT,
            None => return Ok(()),
        };
        if allowed.contains(&method) {
            return Ok(());
        }
        Err(AppError::denied(trf!(
            "任された作業の中では {method} を使えません（yoke-cli execution を使ってください）",
            "{method} isn't available inside handed-off work (use yoke-cli execution)"
        )))
    }

    /// 委任を画面で確認する必要があるか。前に受け付けた要求の再送と、始めるときに「毎回は確認しない」を選んだものは要らない。
    /// 権限を緩めるエージェントは、選んでいても確認する
    pub(super) fn delegate_skips_confirm(
        &self,
        run: &str,
        p: &Value,
        preview: &ActPreview,
    ) -> Result<bool> {
        let (_, p) = target(self, &Caller::Run(run.into()), p)?;
        let req = crate::app::executions::Req::parse("delegate", &p)?;
        if self
            .execution_replayed(&req, &Who::Run(run.into()))?
            .is_some()
        {
            return Ok(true);
        }
        Ok(self.execution_auto_delegate(&req.id) && !preview.loosens())
    }

    /// 確認の画面に出す委任の内容（計画から決まったもの）
    pub(super) fn delegate_preview(&self, caller: &Caller, p: &Value) -> Result<ActPreview> {
        let (run, p) = target(self, caller, p)?;
        // 再送時には先頭の工程がすでに始まり、続ける候補から外れている。
        let req = crate::app::executions::Req::parse("delegate", &p)?;
        if self
            .execution_replayed(&req, &Who::Run(run.clone()))?
            .is_some()
        {
            return Ok(ActPreview::default());
        }
        let x = self.delegate_prepare(&run, &p)?;
        let v = &x.preview;
        let mut out = ActPreview {
            target: Some(format!("{}:{}", x.plan_version, x.step.id)),
            ..Default::default()
        };
        // タスクで人が選んだ権限モードは、ここで改めて確認しない（DEC-20261218-auto-mode-without-confirm）
        out.warnings = v["profileIssues"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["severity"] == "warning" && i["origin"] != "task")
            .cloned()
            .collect();
        let none = tr!("なし", "None");
        out.details = vec![
            (
                tr!("工程", "Step").into(),
                format!("{} {}", x.step.id, x.step.title),
            ),
            (
                tr!("内容", "Instructions").into(),
                truncate(&x.step.instructions, 600),
            ),
            (
                tr!("エージェント", "Agent").into(),
                v["profileName"].as_str().unwrap_or(none).into(),
            ),
            (
                "CLI".into(),
                adapter_label(v["adapter"].as_str()).to_string(),
            ),
            (
                tr!("場所", "Place").into(),
                v["cwdDisplay"].as_str().unwrap_or("").into(),
            ),
        ];
        for s in &x.following {
            out.details.push((
                tr!("合格後に続ける工程", "Next after passing").into(),
                format!("{} {}\n{}", s.id, s.title, truncate(&s.instructions, 600)),
            ));
        }
        Ok(out)
    }
}
