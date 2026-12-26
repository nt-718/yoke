//! 変更案（docs/16-assistant-plan.md、DEC-20261128-assistant-and-proposals）。AI（yoke-cli）は案を作るところまでで、反映・却下は画面で人が行う。
//! 制御ソケットに反映の口は作らない。案を作るときにプレビュー（本体の計画）を作り、反映のときに計画を作り直す。
//! 作り直した計画に、作成時になかった警告・問題があれば反映せず、プレビューを更新してもう一度確認してもらう。
//!
//! 種類（段階1）：
//! - work：新しい作業（DEC-20261126-new-work/DEC-20261126-request-as-first-messageと同じ）。作業フォルダの計画→作成（同じブランチなら共有、DEC-20261127-second-task-same-branch）→タスク作成→起動
//!   at（対象）があれば、作業フォルダは作らずその場所でタスクを作って起動する（差分のレビューなど。DEC-20261129-prepare-diff-review）
//! - launch：既存のタスクを起動する
//! - memory：作業から分かった「覚えておくこと」（DEC-20261129-memory-proposals）。反映するとメモリに保存し、選んだエージェントに持たせる

use super::control::Caller;
use super::{Core, query_json, query_one_json};
use crate::domain::workspace_unit as wu;
use crate::error::{AppError, Result};
use crate::util::{new_id, now_str, truncate};
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

/// 1つのrunが同時に出せる確認待ちの案
pub const MAX_PENDING_PER_RUN: i64 = 10;
/// 確認待ちのまま期限切れになるまで
pub const EXPIRE_HOURS: i64 = 24;
/// proposal_wait の上限（秒）
pub const PROPOSAL_WAIT_MAX_SECS: u64 = 300;
const TITLE_MAX: usize = 200;
/// メモリの本文の上限（起動のたびに全文が渡るため短くする）
const MEMORY_MAX: usize = 4000;
const OBJECTIVE_MAX: usize = wu::MAX_GOAL_CHARS;

const COLS: &str = "p.id, p.kind, p.status, p.caller_kind, p.caller_run_id, p.title, p.payload_json, p.preview_json, p.result_json, p.message, p.revision, p.created_at, p.decided_at,
    (SELECT COALESCE(s.title, t.title) FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=p.caller_run_id) AS caller_label";

fn str_field<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn req_field<'a>(p: &'a Value, key: &str, label: &str) -> Result<&'a str> {
    str_field(p, key).ok_or_else(|| {
        AppError::validation(trf!(
            "{label}（{key}）を指定してください",
            "Specify {label} ({key})"
        ))
    })
}

fn str_list(p: &Value, key: &str) -> Result<Vec<String>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(vec![]),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| {
                v.as_str()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        AppError::validation(trf!(
                            "{key} は文字列の配列です",
                            "{key} must be an array of strings"
                        ))
                    })
            })
            .collect(),
        Some(_) => Err(AppError::validation(trf!(
            "{key} は文字列の配列です",
            "{key} must be an array of strings"
        ))),
    }
}

/// 確認が要る点（作業フォルダの計画の警告・起動計画の警告）。反映時に増えていたら確認し直す。
pub(crate) fn notes_of(preview: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for key in ["warnings", "launchWarnings"] {
        for w in preview[key].as_array().into_iter().flatten() {
            if let Some(s) = w.as_str() {
                out.insert(s.to_string());
            }
        }
    }
    out
}

/// 作業フォルダの計画で作成を止める理由（画面の planProblem と同じ）。
fn unit_plan_problem(p: &Value) -> Option<String> {
    if let Some(first) = p["problems"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(Value::as_str)
    {
        return Some(first.to_string());
    }
    if let Some(r) = p["repos"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|r| r["problem"].as_str())
    {
        return Some(r.to_string());
    }
    if p["planId"].is_null() && p["sharedUnit"].is_null() {
        return Some(
            tr!(
                "作業フォルダを計画できませんでした",
                "Couldn't plan the working folder"
            )
            .into(),
        );
    }
    None
}

/// 起動計画で、そのまま起動せずに確かめる点（画面の quickLaunchBlockers と同じ）。
pub(crate) fn launch_blockers(preview: &Value, has_objective: bool) -> Vec<String> {
    let mut out = vec![];
    for w in preview["integration"]["warnings"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(s) = w.as_str() {
            out.push(s.to_string());
        }
    }
    for i in preview["profileIssues"].as_array().into_iter().flatten() {
        if matches!(i["severity"].as_str(), Some("warning" | "error"))
            && let Some(m) = i["message"].as_str()
        {
            out.push(m.to_string());
        }
    }
    let ip = &preview["initialPrompt"];
    if has_objective && ip.is_object() && ip["send"] != json!(true) {
        out.push(trf!(
            "依頼文を送れません（{}）",
            "The request can't be sent ({})",
            ip["reason"]
                .as_str()
                .unwrap_or(tr!("理由不明", "unknown reason"))
        ));
    }
    out
}

/// 対象（run: など）を起動する作業場所に直したもの
struct TargetPlace {
    project_id: String,
    workspace: Value,
    cwd: PathBuf,
}

/// 案を作った人（起動した run の親に記録する）
fn proposal_caller(p: &Value) -> Caller {
    match p["callerRunId"].as_str() {
        Some(r) => Caller::Run(r.to_string()),
        None => Caller::Human,
    }
}

fn work_title(preview: &Value) -> String {
    let verb = if preview["launch"] == json!(true) {
        tr!("作成して開始", "create and start")
    } else {
        tr!("作成", "create")
    };
    trf!(
        "新しい作業を{verb}：{}",
        "New work ({verb}): {}",
        preview["title"].as_str().unwrap_or("")
    )
}

fn launch_title(preview: &Value) -> String {
    trf!(
        "タスクを起動：{}",
        "Launch task: {}",
        preview["task"]["title"].as_str().unwrap_or("")
    )
}

impl Core {
    fn proposals_expire(&self) -> Result<()> {
        let cutoff = crate::util::ts(&(chrono::Utc::now() - chrono::Duration::hours(EXPIRE_HOURS)));
        let n = self.db.with(|c| {
            Ok(c.execute(
                &format!(
                    "UPDATE proposals SET status='expired', decided_at=?2, message='{}'
                  WHERE status='pending' AND created_at < ?1",
                    tr!(
                        "確認されないまま24時間たちました",
                        "Not reviewed within 24 hours"
                    )
                ),
                params![cutoff, now_str()],
            )?)
        })?;
        if n > 0 {
            self.emit("proposals", None);
        }
        Ok(())
    }

    pub fn proposal_get(&self, id: &str) -> Result<Value> {
        self.proposals_expire()?;
        self.db
            .with(|c| {
                query_one_json(
                    c,
                    &format!("SELECT {COLS} FROM proposals p WHERE p.id=?1"),
                    [id],
                )
            })?
            .ok_or_else(|| AppError::not_found(tr!("変更案が見つかりません", "Proposal not found")))
    }

    /// 一覧（新しい順）。filter: status（pending/…、"all"）、callerRunId、limit
    pub fn proposal_list(&self, filter: &Value) -> Result<Vec<Value>> {
        self.proposals_expire()?;
        let status = match str_field(filter, "status") {
            Some("all") => None,
            Some(s) => Some(s.to_string()),
            None => None,
        };
        let run = str_field(filter, "callerRunId");
        let limit = filter
            .get("limit")
            .and_then(Value::as_i64)
            .unwrap_or(50)
            .clamp(1, 200);
        self.db.with(|c| {
            query_json(
                c,
                &format!(
                    "SELECT {COLS} FROM proposals p WHERE (?1 IS NULL OR p.status=?1) AND (?2 IS NULL OR p.caller_run_id=?2)
                     ORDER BY p.status='pending' DESC, p.created_at DESC, p.rowid DESC LIMIT ?3"
                ),
                params![status, run, limit],
            )
        })
    }

    /// 決まる（pending以外になる）まで待つ。
    pub fn proposal_wait(&self, id: &str, timeout_sec: u64) -> Result<Value> {
        let deadline =
            Instant::now() + Duration::from_secs(timeout_sec.min(PROPOSAL_WAIT_MAX_SECS));
        loop {
            let p = self.proposal_get(id)?;
            if p["status"] != "pending" {
                return Ok(p);
            }
            if Instant::now() >= deadline {
                return Err(AppError::conflict(trf!(
                    "{timeout_sec}秒以内に確認されませんでした（変更案はyokeの画面で確認待ちのままです）", "Not reviewed within {timeout_sec} seconds (the proposal is still pending on the yoke screen)"
                ))
                .retryable());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn proposal_insert(
        &self,
        caller: &Caller,
        kind: &str,
        title: &str,
        payload: &Value,
        preview: &Value,
    ) -> Result<Value> {
        self.proposals_expire()?;
        let (caller_kind, caller_run) = match caller {
            Caller::Human => ("human", None),
            Caller::Run(r) => ("run", Some(r.as_str())),
        };
        if let Some(run) = caller_run {
            let n: i64 = self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT count(*) FROM proposals WHERE caller_run_id=?1 AND status='pending'",
                    [run],
                    |r| r.get(0),
                )?)
            })?;
            if n >= MAX_PENDING_PER_RUN {
                return Err(AppError::denied(trf!(
                    "確認待ちの変更案が多すぎます（1つのセッションにつき{MAX_PENDING_PER_RUN}件まで）。先に画面で確認してもらってください",
                    "Too many pending proposals (up to {MAX_PENDING_PER_RUN} per session). Have a person review them on screen first"
                )));
            }
        }
        let id = new_id("prp");
        let title = truncate(title.trim(), TITLE_MAX);
        self.db.with(|c| {
            c.execute(
                "INSERT INTO proposals(id, kind, status, caller_kind, caller_run_id, title, payload_json, preview_json, created_at)
                 VALUES(?1,?2,'pending',?3,?4,?5,?6,?7,?8)",
                params![id, kind, caller_kind, caller_run, title, payload.to_string(), preview.to_string(), now_str()],
            )?;
            Ok(())
        })?;
        self.emit("proposals", Some(&id));
        self.os_notify_if(
            "notifyApproval",
            tr!("アシスタントの変更案", "Proposal from the assistant"),
            &title,
            caller_run,
        );
        self.proposal_get(&id)
    }

    // ---- work：新しい作業 ----

    /// work の内容を検証して、プレビュー（作業フォルダの計画とエージェント）を作る。
    pub(crate) fn work_preview(&self, payload: &Value) -> Result<Value> {
        let project_id = req_field(payload, "projectId", tr!("プロジェクト", "the project"))?;
        let project = self.project_get(project_id)?;
        if project["archivedAt"].is_string() || project["kind"] != "normal" {
            return Err(AppError::validation(tr!(
                "このプロジェクトには作業を作れません",
                "Work can't be created in this project"
            )));
        }
        let title = req_field(payload, "title", tr!("タスク名", "the task name"))?;
        if title.chars().count() > TITLE_MAX {
            return Err(AppError::validation(trf!(
                "タスク名は{TITLE_MAX}文字以内にしてください",
                "The task name must be up to {TITLE_MAX} characters"
            )));
        }
        let objective = payload["objective"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        if objective.chars().count() > OBJECTIVE_MAX {
            return Err(AppError::validation(trf!(
                "依頼文は{OBJECTIVE_MAX}文字以内にしてください",
                "The request must be up to {OBJECTIVE_MAX} characters"
            )));
        }
        if let Some(at) = str_field(payload, "at") {
            return self.work_preview_at(payload, &project, at, title, &objective);
        }
        let branch = req_field(payload, "branch", tr!("ブランチ", "the branch"))?;
        let mut repos = str_list(payload, "repos")?;
        let all_repos: Vec<String> = project["repos"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r["repo"].as_str().map(str::to_string))
            .collect();
        if repos.is_empty() {
            match all_repos.as_slice() {
                [one] => repos.push(one.clone()),
                [] => {
                    return Err(AppError::validation(tr!(
                        "このプロジェクトにはリポジトリがありません",
                        "This project has no repositories"
                    )));
                }
                _ => {
                    return Err(AppError::validation(trf!(
                        "リポジトリ（repos）を指定してください：{}",
                        "Specify repositories (repos): {}",
                        all_repos.join(tr!("、", ", "))
                    )));
                }
            }
        }
        let issues = str_list(payload, "issues")?;
        for k in &issues {
            wu::validate_issue_key(k).map_err(AppError::validation)?;
        }
        let slug = wu::slug_from_branch(branch);
        if slug.is_empty() {
            return Err(AppError::validation(tr!(
                "ブランチ名から作業フォルダ名を作れません。英数字を含むブランチ名にしてください（例: fix/login）",
                "Can't derive a working folder name from the branch. Use a branch name with letters or digits (e.g. fix/login)"
            )));
        }
        let launch = payload["launch"].as_bool().unwrap_or(true);
        let agent = self.preview_agent(
            str_field(payload, "agent"),
            project["defaultProfileId"].as_str(),
        )?;
        let plan = self.unit_plan(
            project_id,
            &json!({
                "slug": slug, "autoSlug": true, "allowShare": true,
                "repos": repos.iter().map(|r| json!({ "repo": r })).collect::<Vec<_>>(),
                "branch": branch, "base": str_field(payload, "base"), "goal": objective, "focus": title,
                "fetch": payload["fetch"].as_bool().unwrap_or(true), "issues": issues,
            }),
        )?;
        if let Some(problem) = unit_plan_problem(&plan) {
            return Err(AppError::validation(trf!(
                "作業フォルダを作れません：{problem}",
                "Can't create the working folder: {problem}"
            )));
        }
        Ok(json!({
            "project": { "id": project_id, "name": project["displayName"] },
            "title": title, "objective": objective, "branch": branch, "base": str_field(payload, "base"),
            "repos": plan["repos"], "slug": plan["slug"], "displayPath": plan["displayPath"],
            "sharedUnit": plan["sharedUnit"], "warnings": plan["warnings"], "issues": issues,
            // 反映のときに作り直したプレビューの計画をそのまま使う（30分有効。保存した案の値は古いので使わない）
            "unitPlanId": plan["planId"],
            "agent": agent, "launch": launch, "sendObjective": launch && !objective.is_empty(),
            "usesCliQuota": launch,
        }))
    }

    /// 既にある作業場所（対象）で新しいタスクを始める案のプレビュー（DEC-20261129-prepare-diff-review）。作業フォルダは作らない。
    fn work_preview_at(
        &self,
        payload: &Value,
        project: &Value,
        at: &str,
        title: &str,
        objective: &str,
    ) -> Result<Value> {
        for (key, label) in [("branch", "--branch"), ("base", "--base")] {
            if str_field(payload, key).is_some() {
                return Err(AppError::validation(trf!(
                    "--at（既にある場所で始める）と {label} は一緒に指定できません",
                    "--at (start in an existing place) can't be combined with {label}"
                )));
            }
        }
        if !str_list(payload, "repos")?.is_empty() || !str_list(payload, "issues")?.is_empty() {
            return Err(AppError::validation(tr!(
                "--at（既にある場所で始める）と --repo・--issue は一緒に指定できません",
                "--at (start in an existing place) can't be combined with --repo or --issue"
            )));
        }
        let place = self.target_place(at)?;
        if project["id"] != place.project_id.as_str() {
            return Err(AppError::validation(tr!(
                "対象（at）は別のプロジェクトのものです",
                "The target (at) belongs to another project"
            )));
        }
        let launch = payload["launch"].as_bool().unwrap_or(true);
        let agent = self.preview_agent(
            str_field(payload, "agent"),
            project["defaultProfileId"].as_str(),
        )?;
        let has_changes = self.has_changes_scope(at);
        let show = launch && has_changes && payload["showChanges"].as_bool().unwrap_or(true);
        let mut warnings: Vec<String> = vec![];
        // 同じ場所で動いているセッションがあれば知らせる（互いの変更が混ざる）
        if launch && self.live_runs_at(&place.cwd)? > 0 {
            warnings.push(
                tr!("この場所では稼働中のセッションがあります（同じファイルを同時に変えないよう注意してください）", "A session is running here (be careful not to change the same files at the same time)")
                    .into(),
            );
        }
        let (label, _) = self.shell_label(at, &place.cwd);
        Ok(json!({
            "project": { "id": project["id"], "name": project["displayName"] },
            "title": title, "objective": objective,
            "at": { "target": at, "label": label, "cwdDisplay": crate::util::display_path(&place.cwd) },
            "workspace": place.workspace, "displayPath": crate::util::display_path(&place.cwd),
            "hasChanges": has_changes, "showChanges": show,
            "repos": [], "issues": [], "warnings": warnings,
            "agent": agent, "launch": launch, "sendObjective": launch && !objective.is_empty(),
            "usesCliQuota": launch,
        }))
    }

    /// 対象（project: / repo: / worktree: / unit: / run:）を、起動する作業場所に直す。
    /// セッション（run:）は、そのセッションが使った作業フォルダになる。
    fn target_place(&self, target: &str) -> Result<TargetPlace> {
        let bad = || {
            AppError::validation(tr!(
                "対象（at）は project:<ID>・repo:<プロジェクトID>/<名前>・worktree:<ID>・unit:<ID>・run:<ID> のどれかです",
                "The target (at) must be project:<ID>, repo:<projectID>/<name>, worktree:<ID>, unit:<ID>, or run:<ID>"
            ))
        };
        let (kind, id) = target.split_once(':').ok_or_else(bad)?;
        let place = |project_id: String, workspace: Value, cwd: PathBuf| TargetPlace {
            project_id,
            workspace,
            cwd,
        };
        let found = match kind {
            "project" => place(
                id.to_string(),
                json!({ "kind": "project" }),
                self.project_launch_dir(id)?,
            ),
            "repo" => {
                let (pid, label) = super::project_files::split_repo_target(id).ok_or_else(bad)?;
                let row = self
                    .project_repo_rows(pid)?
                    .into_iter()
                    .find(|r| r.label == label)
                    .ok_or_else(|| {
                        AppError::not_found(tr!(
                            "リポジトリが見つかりません",
                            "Repository not found"
                        ))
                    })?;
                place(
                    pid.to_string(),
                    json!({ "kind": "repo", "repo": label }),
                    row.path,
                )
            }
            "worktree" => {
                let (pid, path): (String, String) = self.db.with(|c| {
                    c.query_row(
                        "SELECT project_id, canonical_path FROM worktrees WHERE id=?1 AND removed_at IS NULL",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .map_err(|_| AppError::not_found(tr!("worktreeが見つかりません", "Worktree not found")))
                })?;
                place(
                    pid,
                    json!({ "kind": "worktree", "id": id }),
                    PathBuf::from(path),
                )
            }
            "unit" => {
                let pid: String = self.db.with(|c| {
                    c.query_row(
                        "SELECT project_id FROM workspace_units WHERE id=?1 AND removed_at IS NULL",
                        [id],
                        |r| r.get(0),
                    )
                    .map_err(|_| {
                        AppError::not_found(tr!(
                            "作業フォルダが見つかりません",
                            "Working folder not found"
                        ))
                    })
                })?;
                let (path, _) = self.unit_for_launch(id, &pid)?;
                place(pid, json!({ "kind": "unit", "id": id }), path)
            }
            "run" => {
                let (pid, cwd, wt, unit): (String, String, Option<String>, Option<String>) =
                    self.db.with(|c| {
                        c.query_row(
                            "SELECT t.project_id, r.cwd, r.worktree_id, r.unit_id FROM runs r JOIN sessions s ON s.id=r.session_id
                               JOIN tasks t ON t.id=s.task_id WHERE r.id=?1",
                            [id],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                        )
                        .map_err(|_| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))
                    })?;
                if let Some(u) = unit {
                    return self.target_place(&format!("unit:{u}"));
                }
                if let Some(w) = wt {
                    return self.target_place(&format!("worktree:{w}"));
                }
                let cwd = PathBuf::from(cwd);
                if self.project_launch_dir(&pid).is_ok_and(|d| d == cwd) {
                    place(pid, json!({ "kind": "project" }), cwd)
                } else if let Some(r) = self
                    .project_repo_rows(&pid)?
                    .into_iter()
                    .find(|r| r.path == cwd || r.canonical == cwd)
                {
                    place(pid, json!({ "kind": "repo", "repo": r.label }), r.path)
                } else {
                    return Err(AppError::validation(tr!(
                        "このセッションの作業場所は、今のプロジェクトの場所にありません",
                        "This session's location isn't among the project's current locations"
                    )));
                }
            }
            _ => return Err(bad()),
        };
        if !found.cwd.is_dir() {
            return Err(AppError::validation(tr!(
                "作業フォルダが存在しません",
                "The working folder doesn't exist"
            )));
        }
        Ok(found)
    }

    /// その場所で動いているセッションの数（シェル・エディタは含まない）
    fn live_runs_at(&self, cwd: &Path) -> Result<i64> {
        let cwd = cwd.to_string_lossy().to_string();
        self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM runs WHERE cwd=?1 AND process_state IN ('starting','running','stopping')",
                [cwd],
                |r| r.get(0),
            )?)
        })
    }

    /// エージェントの表示（名前・アイコン・CLI・モデル）。指定がなければプロジェクトの既定、なければなし。
    fn preview_agent(&self, spec: Option<&str>, project_default: Option<&str>) -> Result<Value> {
        let id = match spec {
            Some(a) => Some(self.resolve_agent(&json!({ "name": a }))?),
            None => project_default.map(str::to_string),
        };
        let Some(id) = id else {
            return Ok(Value::Null);
        };
        let (_, name, cfg) = self.load_profile(&id)?;
        Ok(json!({
            "id": id, "name": name, "icon": cfg.icon, "adapter": cfg.adapter.as_str(), "model": cfg.model,
            "fromProjectDefault": spec.is_none(),
            // カードで目立たせる（DEC-20261129-confirm-agent-rule-changes）
            "permissionNotes": crate::domain::profile::permission_issues(&cfg),
        }))
    }

    /// 新しい作業の案を作る（作業フォルダ・タスク・セッションはまだ作らない）。
    pub(crate) fn work_propose(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let at = str_field(p, "at");
        // 対象があれば、プロジェクトはそこから決まる
        let project_id = match (str_field(p, "projectId"), at) {
            (Some(id), _) => Some(id.to_string()),
            (None, Some(at)) => Some(self.target_place(at)?.project_id),
            (None, None) => None,
        };
        let payload = json!({
            "projectId": project_id, "at": at, "showChanges": p["showChanges"].as_bool().unwrap_or(true),
            "repos": str_list(p, "repos")?,
            "branch": str_field(p, "branch"), "base": str_field(p, "base"),
            "title": str_field(p, "title"), "objective": p["objective"].as_str().unwrap_or("").trim(),
            "agent": str_field(p, "agent"), "issues": str_list(p, "issues")?,
            "launch": p["launch"].as_bool().unwrap_or(true), "fetch": p["fetch"].as_bool().unwrap_or(true),
            "reason": str_field(p, "reason").map(|r| truncate(r, 2000)),
        });
        let preview = self.work_preview(&payload)?;
        let title = work_title(&preview);
        self.proposal_insert(caller, "work", &title, &payload, &preview)
    }

    // ---- launch：既存のタスクを起動 ----

    fn launch_request(&self, payload: &Value) -> Result<Value> {
        let task_id = req_field(payload, "taskId", tr!("タスク", "the task"))?;
        let task = self.task_get(task_id)?;
        if task["archivedAt"].is_string() {
            return Err(AppError::validation(tr!(
                "アーカイブしたタスクです",
                "The task is archived"
            )));
        }
        let project = self.project_get(task["projectId"].as_str().unwrap_or(""))?;
        if project["kind"] != "normal" {
            return Err(AppError::validation(tr!(
                "このタスクは起動できません",
                "This task can't be launched"
            )));
        }
        let profile = match str_field(payload, "agent") {
            Some(a) => Some(self.resolve_agent(&json!({ "name": a }))?),
            None => project["defaultProfileId"].as_str().map(str::to_string),
        };
        let workspace = match payload.get("workspace").filter(|w| w.is_object()) {
            Some(w) => w.clone(),
            None => self.last_workspace_of_task(task_id)?,
        };
        Ok(json!({
            "taskId": task_id, "profileId": profile, "workspace": workspace,
            "initialPrompt": payload["prompt"].as_bool().unwrap_or(false),
            "setTaskInProgress": true, "rows": 40, "cols": 140,
        }))
    }

    fn launch_preview(&self, payload: &Value) -> Result<(Value, Value)> {
        let req = self.launch_request(payload)?;
        let plan = self.session_plan_launch(&req)?;
        let task = self.task_get(req["taskId"].as_str().unwrap_or(""))?;
        let has_obj = req["initialPrompt"] == json!(true)
            && !task["objective"].as_str().unwrap_or("").trim().is_empty();
        let agent = match req["profileId"].as_str() {
            Some(id) => self.preview_agent(Some(id), None)?,
            None => Value::Null,
        };
        Ok((
            req,
            json!({
                "task": { "id": task["id"], "title": task["title"], "objective": task["objective"], "projectName": task["projectName"] },
                "agent": agent, "adapter": plan["adapter"], "cwdDisplay": plan["cwdDisplay"],
                "argvPublic": plan["argvPublic"], "sessionName": plan["sessionName"],
                "initialPrompt": plan["initialPrompt"], "sendObjective": has_obj,
                "launchWarnings": launch_blockers(&plan, has_obj), "usesCliQuota": true,
            }),
        ))
    }

    pub(crate) fn launch_propose(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let payload = json!({
            "taskId": str_field(p, "taskId"), "agent": str_field(p, "agent"),
            "workspace": p.get("workspace").filter(|w| w.is_object()),
            "prompt": p["prompt"].as_bool().unwrap_or(false),
            "reason": str_field(p, "reason").map(|r| truncate(r, 2000)),
        });
        let (_, preview) = self.launch_preview(&payload)?;
        let title = launch_title(&preview);
        self.proposal_insert(caller, "launch", &title, &payload, &preview)
    }

    // ---- 確認する前に、画面で直す（DEC-20261129-prepare-diff-review） ----

    /// 確認待ちの案を人が直す。プレビュー（エージェントの権限の注意・警告を含む）を作り直して保存するだけで、反映はしない。
    /// work：題名・依頼文・エージェント・起動するか・差分を並べるか。launch：エージェント・依頼文を渡すか。
    /// patch にないものは変えない。agent の null はプロジェクトの既定。制御ソケットには出さない。
    pub fn proposal_edit(&self, id: &str, expected_revision: i64, patch: &Value) -> Result<Value> {
        let p = self.proposal_get(id)?;
        if p["status"] != "pending" {
            return Err(AppError::conflict(tr!(
                "この変更案はもう確認済みです",
                "This proposal has already been reviewed"
            )));
        }
        let kind = p["kind"].as_str().unwrap_or("");
        let allowed: &[&str] = match kind {
            "work" => &["title", "objective", "agent", "launch", "showChanges"],
            "launch" => &["agent", "prompt"],
            _ => {
                return Err(AppError::validation(tr!(
                    "この種類の変更案は、ここでは直せません",
                    "This kind of proposal can't be edited here"
                )));
            }
        };
        let fields = patch
            .as_object()
            .ok_or_else(|| AppError::validation(tr!("直す内容が不正です", "Invalid edit")))?;
        let mut payload = p["payload"].clone();
        let mut edited: BTreeSet<String> =
            str_list(&payload, "editedByHuman")?.into_iter().collect();
        for (key, v) in fields {
            if !allowed.contains(&key.as_str()) {
                return Err(AppError::validation(trf!(
                    "{key} は直せません",
                    "{key} can't be edited"
                )));
            }
            let ok = match key.as_str() {
                "launch" | "showChanges" | "prompt" => v.is_boolean(),
                "agent" => v.is_string() || v.is_null(),
                _ => v.is_string(),
            };
            if !ok {
                return Err(AppError::validation(trf!(
                    "{key} の値が不正です",
                    "Invalid value for {key}"
                )));
            }
            let v = match v.as_str() {
                Some(s) if s.trim().is_empty() && key == "agent" => Value::Null,
                Some(s) => json!(s.trim()),
                None => v.clone(),
            };
            if payload[key.as_str()] != v {
                payload[key.as_str()] = v;
                edited.insert(key.clone());
            }
        }
        payload["editedByHuman"] = json!(edited);
        let (preview, title) = if kind == "work" {
            // 直すたびに取得（fetch）しない。反映のときには、案のとおり取得して計画を作り直す
            let mut quick = payload.clone();
            quick["fetch"] = json!(false);
            let pv = self.work_preview(&quick)?;
            let t = work_title(&pv);
            (pv, t)
        } else {
            let (_, pv) = self.launch_preview(&payload)?;
            let t = launch_title(&pv);
            (pv, t)
        };
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE proposals SET payload_json=?3, preview_json=?4, title=?5, revision=revision+1
                  WHERE id=?1 AND status='pending' AND revision=?2",
                params![id, expected_revision, payload.to_string(), preview.to_string(), truncate(title.trim(), TITLE_MAX)],
            )?)
        })?;
        if n == 0 {
            return Err(AppError::conflict(tr!(
                "変更案が更新されました。内容を確かめてからもう一度直してください",
                "The proposal was updated. Review it and edit again"
            )));
        }
        self.emit("proposals", Some(id));
        self.proposal_get(id)
    }

    // ---- memory：覚えておくこと（DEC-20261129-memory-proposals） ----

    fn memory_text(title: &str, body: &str) -> Result<(String, String)> {
        let (title, body) = (title.trim(), body.trim());
        if title.is_empty() || title.chars().count() > TITLE_MAX {
            return Err(AppError::validation(trf!(
                "題名（title）は1〜{TITLE_MAX}文字で指定してください",
                "The title must be 1–{TITLE_MAX} characters"
            )));
        }
        if body.is_empty() || body.chars().count() > MEMORY_MAX {
            return Err(AppError::validation(trf!(
                "本文（body）は1〜{MEMORY_MAX}文字で指定してください",
                "The body must be 1–{MEMORY_MAX} characters"
            )));
        }
        Ok((title.to_string(), body.to_string()))
    }

    /// 案の内容を確かめる。runId があれば、その作業をしたエージェントを渡す先の候補にする。
    fn memory_preview(&self, payload: &Value) -> Result<Value> {
        let project_id = req_field(payload, "projectId", tr!("プロジェクト", "the project"))?;
        let project = self.project_get(project_id)?;
        if project["archivedAt"].is_string() || project["kind"] != "normal" {
            return Err(AppError::validation(tr!(
                "このプロジェクトにはメモリを作れません",
                "Memories can't be created in this project"
            )));
        }
        let (title, body) = Self::memory_text(
            payload["title"].as_str().unwrap_or(""),
            payload["body"].as_str().unwrap_or(""),
        )?;
        let mut agent = Value::Null;
        if let Some(run) = str_field(payload, "runId") {
            let (pid, profile): (String, Option<String>) = self.db.with(|c| {
                c.query_row(
                    "SELECT t.project_id, json_extract(s.profile_snapshot_json,'$.profileId') FROM runs r
                       JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=?1",
                    [run],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(|_| AppError::not_found(tr!("作業のセッション（runId）が見つかりません", "The work session (runId) was not found")))
            })?;
            if pid != project_id {
                return Err(AppError::validation(tr!(
                    "作業のセッション（runId）は別のプロジェクトのものです",
                    "The work session (runId) belongs to another project"
                )));
            }
            if let Some(id) = profile
                && let Ok(p) = self.profile_get(&id)
                && p["archivedAt"].is_null()
            {
                agent = json!({ "id": id, "name": p["name"], "icon": p["config"]["icon"] });
            }
        }
        let mut warnings: Vec<String> = vec![];
        let same = self.knowledge_list(
            &json!({ "kind": "memory", "scopeKind": "project", "scopeId": project_id }),
        )?;
        if same
            .iter()
            .any(|k| k["title"].as_str().map(str::trim) == Some(title.as_str()))
        {
            warnings.push(
                tr!(
                    "同じ題名のメモリが既にあります",
                    "A memory with the same title already exists"
                )
                .into(),
            );
        }
        Ok(json!({
            "project": { "id": project_id, "name": project["displayName"] },
            "title": title, "body": body, "agent": agent, "warnings": warnings, "usesCliQuota": false,
        }))
    }

    pub(crate) fn memory_propose(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let payload = json!({
            "projectId": str_field(p, "projectId"), "title": str_field(p, "title"), "body": str_field(p, "body"),
            "runId": str_field(p, "runId"),
            "reason": str_field(p, "reason").map(|r| truncate(r, 2000)),
        });
        let preview = self.memory_preview(&payload)?;
        let title = trf!(
            "覚える：{}",
            "Remember: {}",
            preview["title"].as_str().unwrap_or("")
        );
        self.proposal_insert(caller, "memory", &title, &payload, &preview)
    }

    /// メモリの案を反映する（画面から人が押す）。題名・本文は人が直したもの、agentIds は人が選んだ渡す先。
    /// 保存したあとの紐づけの失敗は注意にする（メモリは残る）。
    pub fn proposal_apply_memory(
        &self,
        id: &str,
        expected_revision: i64,
        title: &str,
        body: &str,
        agent_ids: &[String],
    ) -> Result<Value> {
        if self.proposal_get(id)?["kind"] != "memory" {
            return Err(AppError::validation(tr!(
                "メモリの変更案ではありません",
                "Not a memory proposal"
            )));
        }
        // 直した内容が不正なら、案は確認待ちのまま返す
        let (title, body) = Self::memory_text(title, body)?;
        let p = self.proposal_claim(id, expected_revision)?;
        match self.apply_memory(&p, &title, &body, agent_ids) {
            Ok(r) => self.proposal_finish(id, "applied", Some(&r), None),
            Err(e) => {
                self.proposal_finish(id, "failed", None, Some(&truncate(&e.message, 500)))?;
                Err(e)
            }
        }
    }

    fn apply_memory(
        &self,
        p: &Value,
        title: &str,
        body: &str,
        agent_ids: &[String],
    ) -> Result<Value> {
        let pl = &p["payload"];
        let item = self.knowledge_save(&json!({
            "kind": "memory", "title": title, "body": body, "scopeKind": "project", "scopeId": pl["projectId"],
            "verificationStatus": "confirmed", "tags": [],
            "sourceReference": pl["runId"].as_str().map(|r| format!("run {r}")),
        }))?;
        let kid = item["id"].as_str().unwrap_or("").to_string();
        let (mut attached, mut warnings) = (vec![], vec![]);
        for aid in agent_ids {
            match self.attach_knowledge(aid, &kid) {
                Ok(name) => attached.push(json!({ "id": aid, "name": name })),
                Err(e) => warnings.push(trf!(
                    "エージェントに持たせられませんでした：{}",
                    "Couldn't give it to the agent: {}",
                    e.message
                )),
            }
        }
        Ok(json!({ "knowledgeId": kid, "agents": attached, "warnings": warnings }))
    }

    /// エージェントの知識に足す。合計が起動の上限を超えるなら足さない（次の起動が失敗するため）。
    fn attach_knowledge(&self, agent_id: &str, knowledge_id: &str) -> Result<String> {
        if !self.profile_get(agent_id)?["archivedAt"].is_null() {
            return Err(AppError::validation(tr!(
                "アーカイブしたエージェントです",
                "The agent is archived"
            )));
        }
        let (rev, name, mut cfg) = self.load_profile(agent_id)?;
        if !cfg.knowledge_ids.iter().any(|k| k == knowledge_id) {
            cfg.knowledge_ids.push(knowledge_id.to_string());
            let total: usize = cfg
                .knowledge_ids
                .iter()
                .filter_map(|k| self.knowledge_get(k).ok())
                .map(|k| k["body"].as_str().map_or(0, |b| b.chars().count()))
                .sum();
            let max = super::sessions::KNOWLEDGE_PACK_MAX;
            if total > max {
                return Err(AppError::validation(trf!(
                    "「{name}」の知識が長すぎます（{total}文字、上限{max}文字）",
                    "The knowledge of “{name}” is too long ({total} characters, limit {max})"
                )));
            }
            self.profile_save(Some(agent_id), &name, &cfg, Some(rev))?;
        }
        Ok(name)
    }

    // ---- 画面からの操作 ----

    /// 確認待ちの案を「反映中」として押さえる（二重の反映を防ぐ）。版が違えば競合。
    fn proposal_claim(&self, id: &str, expected_revision: i64) -> Result<Value> {
        let p = self.proposal_get(id)?;
        if p["status"] != "pending" {
            return Err(AppError::conflict(trf!(
                "この変更案はもう確認済みです（{}）",
                "This proposal has already been reviewed ({})",
                p["status"].as_str().unwrap_or("")
            )));
        }
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE proposals SET revision=revision+1 WHERE id=?1 AND status='pending' AND revision=?2",
                params![id, expected_revision],
            )?)
        })?;
        if n == 0 {
            return Err(AppError::conflict(tr!(
                "変更案が更新されました。内容を確かめてからもう一度押してください",
                "The proposal was updated. Review it and press again"
            )));
        }
        Ok(p)
    }

    fn proposal_finish(
        &self,
        id: &str,
        status: &str,
        result: Option<&Value>,
        message: Option<&str>,
    ) -> Result<Value> {
        self.db.with(|c| {
            c.execute(
                "UPDATE proposals SET status=?2, result_json=?3, message=?4, decided_at=?5, revision=revision+1 WHERE id=?1",
                params![id, status, result.map(Value::to_string), message, now_str()],
            )?;
            Ok(())
        })?;
        self.emit("proposals", Some(id));
        self.proposal_get(id)
    }

    /// プレビューを作り直した結果、確認していない警告が増えていたら案を更新して競合を返す。
    fn proposal_refresh_if_changed(&self, p: &Value, fresh: &Value) -> Result<()> {
        let added: Vec<String> = notes_of(fresh)
            .difference(&notes_of(&p["preview"]))
            .cloned()
            .collect();
        if added.is_empty() {
            return Ok(());
        }
        let id = p["id"].as_str().unwrap_or("");
        self.db.with(|c| {
            c.execute(
                "UPDATE proposals SET preview_json=?2, revision=revision+1 WHERE id=?1",
                params![id, fresh.to_string()],
            )?;
            Ok(())
        })?;
        self.emit("proposals", Some(id));
        Err(AppError::conflict(trf!(
            "確認していない注意が増えました。内容を確かめてからもう一度押してください：{}",
            "There are new warnings. Review them and press again: {}",
            added.join(" / ")
        )))
    }

    /// 反映（画面から人が押す）。起動したrunの親には案を作ったrunを記録する。
    pub fn proposal_apply(&self, id: &str, expected_revision: i64) -> Result<Value> {
        // memory は渡す先を人が選ぶので、専用の口で反映する（案は確認待ちのまま）
        if self.proposal_get(id)?["kind"] == "memory" {
            return Err(AppError::validation(tr!(
                "メモリの変更案は、内容と渡す先を選んで反映してください",
                "For a memory proposal, choose its content and recipients before applying"
            )));
        }
        let p = self.proposal_claim(id, expected_revision)?;
        let r = match p["kind"].as_str() {
            Some("work") => self.apply_work(&p),
            Some("launch") => self.apply_launch(&p),
            _ => Err(AppError::internal(tr!(
                "未知の変更案です",
                "Unknown proposal"
            ))),
        };
        match r {
            Ok(result) => self.proposal_finish(id, "applied", Some(&result), None),
            // 警告が増えた・計画が古い：案は確認待ちのまま（プレビューは更新済み）
            Err(e)
                if e.code == crate::error::ErrorCode::Conflict
                    && self.proposal_get(id)?["status"] == "pending" =>
            {
                Err(e)
            }
            Err(e) => {
                self.proposal_finish(id, "failed", None, Some(&truncate(&e.message, 500)))?;
                Err(e)
            }
        }
    }

    fn apply_work(&self, p: &Value) -> Result<Value> {
        let fresh = self.work_preview(&p["payload"])?;
        self.proposal_refresh_if_changed(p, &fresh)?;
        self.work_run(&fresh, &proposal_caller(p))
    }

    /// 人が確かめたプレビューのとおりに、作業フォルダ → タスク → 起動を行う（変更案の反映・スマホの画面。DEC-20261224-phone-remote）。
    /// 起動計画に注意があれば、タスクまで作って止め、理由を launchBlockers で返す。
    pub(crate) fn work_run(&self, fresh: &Value, caller: &Caller) -> Result<Value> {
        let project_id = fresh["project"]["id"].as_str().unwrap_or("");
        if fresh["at"].is_object() {
            return self.work_run_at(fresh, project_id, caller);
        }
        let mut warnings: Vec<String> = vec![];
        // 作業フォルダ：同じブランチの作業フォルダがあれば共有する（DEC-20261127-second-task-same-branch）
        let (unit_id, shared) = match fresh["sharedUnit"]["id"].as_str() {
            Some(uid) => (uid.to_string(), true),
            None => {
                let u = self.unit_create(fresh["unitPlanId"].as_str().unwrap_or(""))?;
                for w in u["warnings"].as_array().into_iter().flatten() {
                    if let Some(s) = w.as_str() {
                        warnings.push(s.to_string());
                    }
                }
                (u["id"].as_str().unwrap_or("").to_string(), false)
            }
        };
        // 課題の写しを config/docs/ に置く（読めなければ注意だけ。DEC-20261129-ai-entry-and-library）
        let issues = str_list(fresh, "issues")?;
        if !issues.is_empty() {
            match self.unit_attach_issues(project_id, &unit_id, &issues) {
                Ok(r) => warnings.extend(
                    r["warnings"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|w| w.as_str().map(str::to_string)),
                ),
                Err(e) => warnings.push(trf!(
                    "課題の写しを付けられませんでした：{}",
                    "Couldn't attach a copy of the issue: {}",
                    e.message
                )),
            }
        }
        let objective = fresh["objective"].as_str().unwrap_or("");
        let task =
            self.task_create(project_id, fresh["title"].as_str().unwrap_or(""), objective)?;
        let task_id = task["id"].as_str().unwrap_or("").to_string();
        let mut out = json!({
            "taskId": task_id, "unitId": unit_id, "sharedUnit": shared, "launched": false,
            "runId": null, "launchBlockers": [], "warnings": warnings,
        });
        if fresh["launch"] != json!(true) {
            return Ok(out);
        }
        let has_obj = !objective.is_empty();
        let preview = self.session_plan_launch(&json!({
            "taskId": task_id, "profileId": fresh["agent"]["id"], "workspace": { "kind": "unit", "id": unit_id },
            "setTaskInProgress": true, "initialPrompt": has_obj, "rows": 40, "cols": 140,
        }))?;
        let blockers = launch_blockers(&preview, has_obj);
        if !blockers.is_empty() {
            // 作業フォルダとタスクは作った。起動は画面の起動ダイアログで確かめてもらう
            out["launchBlockers"] = json!(blockers);
            return Ok(out);
        }
        let r = self.control_launch(
            caller,
            &new_id("prp"),
            preview["planId"].as_str().unwrap_or(""),
        )?;
        out["launched"] = json!(true);
        out["runId"] = r["runId"].clone();
        Ok(out)
    }

    /// 既にある場所でタスクを作って起動する（作業フォルダは作らない。DEC-20261129-prepare-diff-review）
    fn work_run_at(&self, fresh: &Value, project_id: &str, caller: &Caller) -> Result<Value> {
        let objective = fresh["objective"].as_str().unwrap_or("");
        let task =
            self.task_create(project_id, fresh["title"].as_str().unwrap_or(""), objective)?;
        let task_id = task["id"].as_str().unwrap_or("").to_string();
        let ws = &fresh["workspace"];
        let mut out = json!({
            "taskId": task_id, "unitId": if ws["kind"] == "unit" { ws["id"].clone() } else { Value::Null },
            "sharedUnit": true, "launched": false, "runId": null, "launchBlockers": [], "warnings": [],
            "workspace": ws, "agentId": fresh["agent"]["id"],
            "showChanges": if fresh["showChanges"] == json!(true) {
                json!({ "target": fresh["at"]["target"], "label": fresh["at"]["label"], "projectId": project_id, "projectName": fresh["project"]["name"] })
            } else {
                Value::Null
            },
        });
        if fresh["launch"] != json!(true) {
            return Ok(out);
        }
        let has_obj = !objective.is_empty();
        let preview = self.session_plan_launch(&json!({
            "taskId": task_id, "profileId": fresh["agent"]["id"], "workspace": ws,
            "setTaskInProgress": true, "initialPrompt": has_obj, "rows": 40, "cols": 140,
        }))?;
        let blockers = launch_blockers(&preview, has_obj);
        if !blockers.is_empty() {
            out["launchBlockers"] = json!(blockers);
            return Ok(out);
        }
        let r = self.control_launch(
            caller,
            &new_id("prp"),
            preview["planId"].as_str().unwrap_or(""),
        )?;
        out["launched"] = json!(true);
        out["runId"] = r["runId"].clone();
        Ok(out)
    }

    fn apply_launch(&self, p: &Value) -> Result<Value> {
        let (_, fresh) = self.launch_preview(&p["payload"])?;
        self.proposal_refresh_if_changed(p, &fresh)?;
        let req = self.launch_request(&p["payload"])?;
        let plan = self.session_plan_launch(&req)?;
        let r = self.control_launch(
            &proposal_caller(p),
            &new_id("prp"),
            plan["planId"].as_str().unwrap_or(""),
        )?;
        Ok(json!({ "taskId": req["taskId"], "runId": r["runId"], "launched": true }))
    }

    /// 却下（理由は任意。AIに返る）。
    pub fn proposal_reject(&self, id: &str, reason: Option<&str>) -> Result<Value> {
        let p = self.proposal_get(id)?;
        if p["status"] != "pending" {
            return Err(AppError::conflict(tr!(
                "この変更案はもう確認済みです",
                "This proposal has already been reviewed"
            )));
        }
        let reason = reason
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(|r| truncate(r, 500));
        self.proposal_finish(id, "rejected", None, reason.as_deref())
    }

    /// 画面で編集に回した（「新しい作業」などの画面に値を入れて開く。反映はその画面で人が行う）。
    pub fn proposal_handoff(&self, id: &str) -> Result<Value> {
        let p = self.proposal_get(id)?;
        if p["status"] != "pending" {
            return Err(AppError::conflict(tr!(
                "この変更案はもう確認済みです",
                "This proposal has already been reviewed"
            )));
        }
        self.proposal_finish(
            id,
            "handed_off",
            None,
            Some(tr!(
                "画面で編集してから作成します（結果はこの案には残りません）",
                "Edited on screen before creating (the result isn't recorded in this proposal)"
            )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_blockers_match_quick_launch() {
        let p = json!({
            "integration": { "warnings": ["OTELの上書き"] },
            "profileIssues": [{ "severity": "info", "message": "x" }, { "severity": "warning", "message": "注意" }],
            "initialPrompt": { "send": false, "reason": "対応していません" },
        });
        assert_eq!(
            launch_blockers(&p, true),
            [
                "OTELの上書き",
                "注意",
                "依頼文を送れません（対応していません）"
            ]
        );
        assert_eq!(
            launch_blockers(&p, false).len(),
            2,
            "依頼文がなければ送れなくても止めない"
        );
        assert!(launch_blockers(&json!({ "initialPrompt": { "send": true } }), true).is_empty());
    }

    #[test]
    fn unit_plan_problem_matches_the_screen() {
        assert_eq!(
            unit_plan_problem(&json!({ "planId": "p", "problems": [] })),
            None
        );
        assert_eq!(
            unit_plan_problem(&json!({ "planId": null, "problems": ["名前が重複"] })).as_deref(),
            Some("名前が重複")
        );
        assert_eq!(
            unit_plan_problem(
                &json!({ "planId": "p", "repos": [{ "problem": "ブランチがない" }] })
            )
            .as_deref(),
            Some("ブランチがない")
        );
        assert!(unit_plan_problem(&json!({ "planId": null, "sharedUnit": null })).is_some());
        assert_eq!(
            unit_plan_problem(&json!({ "planId": null, "sharedUnit": { "id": "u" } })),
            None
        );
    }

    #[test]
    fn notes_combine_unit_and_launch_warnings() {
        let a = json!({ "warnings": ["w1"], "launchWarnings": ["l1"] });
        let b = json!({ "warnings": ["w1", "w2"], "launchWarnings": ["l1"] });
        let added: Vec<String> = notes_of(&b).difference(&notes_of(&a)).cloned().collect();
        assert_eq!(added, ["w2"]);
    }

    #[test]
    fn str_list_rejects_non_strings() {
        assert_eq!(str_list(&json!({}), "repos").unwrap(), Vec::<String>::new());
        assert_eq!(
            str_list(&json!({ "repos": [" a ", "b"] }), "repos").unwrap(),
            ["a", "b"]
        );
        assert!(str_list(&json!({ "repos": [1] }), "repos").is_err());
        assert!(str_list(&json!({ "repos": "a" }), "repos").is_err());
    }
}
