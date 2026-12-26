//! セッション/runの起動計画・起動・入出力・停止・終了処理・再起動後の復旧。
//! 起動は実行ファイル＋引数配列。ユーザー入力をsh -cへ埋め込まない。

use super::{Core, Mode, TokenEntry, idempotent, query_json, query_one_json, save_plan, take_plan};
use crate::adapters::pty::{ExitInfo, LaunchSpec, StopMode, Supervisor};
use crate::adapters::{claude, probe, procinfo};
use crate::domain::activity::{self, RunActivity, Signal};
use crate::domain::event::{EventBuilder, EventScope, EventSource};
use crate::domain::initial_prompt;
use crate::domain::profile::{self, IntegrationSettings, ProfileConfig, ResolvedProfile};
use crate::domain::task_launch::{self, TaskLaunch};
use crate::domain::types::*;
use crate::domain::work_plan;
use crate::domain::workspace_guide::{self, Place};
use crate::error::{AppError, ErrorCode, Result};
use crate::util::{new_id, now, now_str, random_token};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

pub(crate) const KNOWLEDGE_PACK_MAX: usize = 60_000;
/// 起動時に渡すツールの説明の合計の上限（文字数）
const TOOLS_TEXT_MAX: usize = 20_000;
/// エージェント（セッション）名の上限（文字数）
pub const SESSION_NAME_MAX: usize = 40;

/// セッション名を整える：前後の空白と改行・制御文字を除き、空ならNone。長すぎる名前は拒否する。
pub fn normalize_session_name(raw: &str) -> Result<Option<String>> {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let t = cleaned.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if t.chars().count() > SESSION_NAME_MAX {
        return Err(AppError::validation(trf!(
            "名前は{SESSION_NAME_MAX}文字以内にしてください",
            "The name must be up to {SESSION_NAME_MAX} characters"
        )));
    }
    Ok(Some(t.to_string()))
}

/// 親のClaude Codeセッション固有の環境変数（子CLIへ渡すと別セッションの子として振る舞う可能性がある）。
pub const PARENT_SESSION_ENV: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_SSE_PORT",
    "CLAUDE_PID",
    "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDE_CODE_EMIT_STARTUP_TIMING",
    "CLAUDE_CODE_STARTUP_FAILURE_RESULTS",
    "CLAUDE_CODE_QUESTION_PREVIEW_FORMAT",
    "CLAUDE_CODE_ENABLE_SDK_FILE_CHECKPOINTING",
    "CLAUDE_EFFORT",
];

impl Core {
    pub(crate) fn default_profile_config(&self, adapter: Adapter) -> ProfileConfig {
        let integ: IntegrationSettings = self
            .setting("defaultIntegration")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        ProfileConfig {
            adapter,
            model: None,
            extra_argv: vec![],
            knowledge_ids: vec![],
            skill_ids: vec![],
            tool_ids: vec![],
            working_directory_policy: "ask".into(),
            integration_settings: integ,
            secret_references: vec![],
            notes: None,
            instructions: None,
            icon: None,
            summary: None,
            // エージェントのファイルの取り込みの土台。エージェントなしの起動は呼び出し側で設定の文脈に替える（DEC-20261212-agentless-repo-settings）
            cli_context: crate::domain::profile::CLI_CONTEXT_ALL.into(),
            autocompact_tokens: None,
        }
    }

    pub(crate) fn load_profile(&self, id: &str) -> Result<(i64, String, ProfileConfig)> {
        self.db.with(|c| {
            let (rev, name, cfg): (i64, String, String) = c
                .query_row("SELECT revision, name, config_json FROM profiles WHERE id=?1 AND archived_at IS NULL", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(|_| AppError::not_found(tr!("エージェントが見つかりません", "Agent not found")))?;
            Ok((rev, name, serde_json::from_str(&cfg)?))
        })
    }

    /// 起動計画を作る（副作用なし）。返すのは公開してよい情報だけ。
    pub fn session_plan_launch(&self, req: &Value) -> Result<Value> {
        // 最初のメッセージを依頼文の代わりに渡す（新しいセッションで続ける。DEC-20261205-continue-in-new-session）
        match req.get("firstMessage") {
            Some(Value::String(m)) if !m.trim().is_empty() => {
                if m.chars().count() > crate::domain::handoff::MESSAGE_MAX {
                    return Err(AppError::validation(trf!(
                        "最初のメッセージは{}文字までです",
                        "The first message can be up to {} characters",
                        crate::domain::handoff::MESSAGE_MAX
                    )));
                }
                self.plan_launch(req, Some(m))
            }
            _ => self.plan_launch(req, None),
        }
    }

    /// session_plan_launch の本体。prompt は最初のメッセージの本文（タスクの依頼文の代わり。アシスタントの起動だけが使う）。
    /// 本文は計画に残さず、起動まで手元（メモリ）に置く。
    pub(crate) fn plan_launch(&self, req: &Value, prompt: Option<&str>) -> Result<Value> {
        if self.mode == Mode::Demo {
            return Err(AppError::unsupported(tr!(
                "デモモードではCLIを起動しません。設定から実データモードへ切り替えてください",
                "CLIs aren't started in demo mode. Switch to real data in Settings"
            )));
        }
        let task_id = req
            .get("taskId")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation(tr!("taskIdが必要です", "taskId is required")))?;
        let task = self.task_get(task_id)?;
        // 分岐は選んだ発言の写しを送る新規セッション。resumeや別タスクには結び付けない。
        let fork_source = if let Some(source) = req.get("forkSource").filter(|v| !v.is_null()) {
            let run_id = source["runId"].as_str().ok_or_else(|| {
                AppError::validation(tr!(
                    "分岐元のrunIdが必要です",
                    "A source runId is required for branching"
                ))
            })?;
            let item_id = source["itemId"].as_str().ok_or_else(|| {
                AppError::validation(tr!(
                    "分岐するitemIdが必要です",
                    "An itemId is required for branching"
                ))
            })?;
            if prompt.is_none() || req["resumeSessionId"].is_string() {
                return Err(AppError::validation(tr!(
                    "分岐には最初のメッセージが必要です。resumeとは併用できません",
                    "Branching requires a first message and cannot be combined with resume"
                )));
            }
            let draft = self.session_fork_draft(run_id, item_id)?;
            if draft["taskId"] != task_id {
                return Err(AppError::validation(tr!(
                    "分岐元と同じタスクを選んでください",
                    "Choose the same task as the source conversation"
                )));
            }
            Some(draft)
        } else {
            None
        };
        let project_id = task["projectId"].as_str().unwrap_or("").to_string();
        let project = self.project_get(&project_id)?;
        if project["archivedAt"].is_string() {
            return Err(AppError::validation(tr!(
                "アーカイブしたプロジェクトです。戻してから起動してください",
                "The project is archived. Restore it before starting"
            )));
        }

        // resume
        let resume_session = req.get("resumeSessionId").and_then(Value::as_str);
        let mut resume_native: Option<String> = None;
        let mut snapshot_cfg: Option<ProfileConfig> = None;
        if let Some(sid) = resume_session {
            let (adapter, native, snap): (String, Option<String>, String) = self.db.with(|c| {
                c.query_row("SELECT adapter, native_session_id, profile_snapshot_json FROM sessions WHERE id=?1 AND task_id=?2", params![sid, task_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .map_err(|_| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))
            })?;
            if adapter != "claude_code" {
                return Err(AppError::unsupported(tr!(
                    "Codexは特定会話のresumeに対応していません（native session IDを取得できないため）",
                    "Codex doesn't support resuming a specific conversation (its native session ID isn't available)"
                )));
            }
            resume_native = Some(native.ok_or_else(|| {
                AppError::unsupported(tr!(
                    "このセッションのnative session IDが未取得のため、正確なresumeができません",
                    "Can't resume exactly because this session's native session ID wasn't obtained"
                ))
            })?);
            let live: i64 = self.db.with(|c| Ok(c.query_row("SELECT count(*) FROM runs WHERE session_id=?1 AND process_state IN ('starting','running','stopping')", [sid], |r| r.get(0))?))?;
            if live > 0 {
                return Err(AppError::conflict(tr!(
                    "このセッションは稼働中です",
                    "This session is running"
                )));
            }
            if req.get("profilePolicy").and_then(Value::as_str) != Some("current") {
                let snap: Value = serde_json::from_str(&snap)?;
                snapshot_cfg = serde_json::from_value(snap["config"].clone()).ok();
            }
        }

        // タスクの起動の設定（DEC-20261205-task-agent-model-mode）：新しい作業で選んだエージェント・モデル・権限モード。再開（snapshot）には当てない
        let tl: TaskLaunch = serde_json::from_value(task["launch"].clone()).unwrap_or_default();
        let profile_id = match req.get("profileId") {
            Some(v) => v.as_str().map(str::to_string),
            // 指定がなければタスクのエージェント（アーカイブ・削除されていれば使わない）
            None if resume_session.is_none() => tl
                .profile_id
                .clone()
                .filter(|id| self.load_profile(id).is_ok()),
            None => None,
        };
        let (profile_rev, profile_name, mut cfg) = match (&snapshot_cfg, &profile_id) {
            (Some(c), _) => (
                None,
                Some(tr!("起動時のsnapshot", "Snapshot at launch").to_string()),
                c.clone(),
            ),
            (None, Some(id)) => {
                let (r, n, c) = self.load_profile(id)?;
                (Some(r), Some(n), c)
            }
            (None, None) => {
                let a = req
                    .get("adapter")
                    .and_then(Value::as_str)
                    .and_then(Adapter::parse)
                    .or_else(|| project["defaultAdapter"].as_str().and_then(Adapter::parse))
                    .unwrap_or(Adapter::ClaudeCode);
                // エージェントなしの起動は設定の文脈で（DEC-20261212-agentless-repo-settings。既定は project）
                let mut c = self.default_profile_config(a);
                c.cli_context = self.agentless_cli_context();
                (None, None, c)
            }
        };
        if let Some(a) = req
            .get("adapter")
            .and_then(Value::as_str)
            .and_then(Adapter::parse)
        {
            if profile_id.is_none() && snapshot_cfg.is_none() {
                cfg.adapter = a;
            } else if a != cfg.adapter {
                return Err(AppError::validation(tr!(
                    "選択したCLIとエージェントのCLIが一致しません",
                    "The selected CLI doesn't match the agent's CLI"
                )));
            }
        }
        // モデルの上書き（アシスタントのモデル選択など。DEC-20261128-assistant-and-proposals）。空ならCLIの既定、キーなし・nullならエージェントの設定のまま
        let model_requested = matches!(req.get("model"), Some(Value::String(_)));
        match req.get("model") {
            None | Some(Value::Null) => {}
            Some(Value::String(m)) if m.trim().is_empty() => cfg.model = None,
            Some(Value::String(m)) if crate::domain::types::valid_model(m.trim()) => {
                cfg.model = Some(m.trim().to_string())
            }
            Some(_) => {
                return Err(AppError::validation(tr!(
                    "モデル名に使えない文字があります（例: sonnet、opus）",
                    "The model name has invalid characters (e.g. sonnet, opus)"
                )));
            }
        }
        // タスクのモデル（DEC-20261205-task-agent-model-mode）は、起動時の指定がないときにエージェントのモデルより先に使う
        // タスクのモデル欄は Claude Code 用（DEC-20261205-task-agent-model-mode）。CLIを切り替えても sonnet 等を Codex へ渡さない。
        let task_model =
            if !model_requested && snapshot_cfg.is_none() && cfg.adapter == Adapter::ClaudeCode {
                tl.model.clone()
            } else {
                None
            };
        if let Some(m) = &task_model {
            cfg.model = Some(m.clone());
        }
        // モデルの出どころ。起動時の指定 > タスク（DEC-20261205-task-agent-model-mode）> エージェント > 設定の既定（DEC-20261128-default-model）> CLIの既定。
        // 再開（起動時のsnapshot）は元のモデルのまま（設定の既定を後から当てない）
        let model_source = if model_requested {
            if cfg.model.is_some() {
                "request"
            } else {
                "cli"
            }
        } else if task_model.is_some() {
            "task"
        } else if cfg.model.is_some() {
            if snapshot_cfg.is_some() {
                "snapshot"
            } else {
                "agent"
            }
        } else if snapshot_cfg.is_none()
            && let Some(m) = self.default_model(cfg.adapter)
        {
            cfg.model = Some(m);
            "default"
        } else {
            "cli"
        };
        // 権限モード（DEC-20261205-task-agent-model-mode）：起動時の指定 > タスク。Claude Code の --permission-mode でエージェントの引数に入れる
        // 起動時に指定がなければタスクの設定（人が画面で選んだもの。DEC-20261218-auto-mode-without-confirm）
        let mode_from_task =
            !matches!(req.get("permissionMode"), Some(Value::String(m)) if !m.trim().is_empty());
        let mode = match req.get("permissionMode") {
            Some(Value::String(m)) if !m.trim().is_empty() => {
                task_launch::parse(&json!({ "permissionMode": m }))
                    .map_err(AppError::validation)?
                    .permission_mode
            }
            _ => tl.permission_mode.clone(),
        }
        .filter(|_| snapshot_cfg.is_none());
        let mut mode_note: Option<profile::ProfileIssue> = None;
        let mut permission_mode: Option<String> = None;
        if let Some(m) = mode {
            if cfg.adapter == Adapter::ClaudeCode {
                match task_launch::with_permission_mode(&cfg.extra_argv, &m) {
                    Ok(a) => {
                        cfg.extra_argv = a;
                        permission_mode = Some(m);
                    }
                    Err(e) => {
                        mode_note = Some(profile::ProfileIssue {
                            severity: "warning".into(),
                            message: e,
                            category: None,
                            origin: None,
                        })
                    }
                }
            } else {
                mode_note = Some(profile::ProfileIssue {
                    severity: "info".into(),
                    message: tr!(
                        "Codex ではタスクの権限モードを使いません",
                        "The task's permission mode isn't used with Codex"
                    )
                    .into(),
                    category: None,
                    origin: None,
                });
            }
        }
        // プレイブックの段で参照したスキルを、エージェントのスキルに足す（DEC-20261216-playbooks）。再開（snapshot）には足さない
        if snapshot_cfg.is_none()
            && let Some(pb) = self.task_playbook(task_id)
        {
            for id in pb.skill_ids() {
                if !cfg.skill_ids.contains(&id) {
                    cfg.skill_ids.push(id);
                }
            }
        }
        if let Some(i) = req.get("integration")
            && let Ok(over) = serde_json::from_value::<IntegrationSettings>(i.clone())
        {
            cfg.integration_settings = over;
        }
        let adapter = cfg.adapter;
        let want_prompt = prompt.is_some()
            || req
                .get("initialPrompt")
                .and_then(Value::as_bool)
                .unwrap_or(false);
        let (mut exe_id, mut exe, mut version, mut caps, mut flags) =
            self.selected_executable(adapter)?;
        // initialPromptを判定する前に診断した実行ファイルは、送る指定があれば診断し直す（help/--versionの読取のみ）
        if want_prompt
            && resume_native.is_none()
            && !caps.contains_key("initialPrompt")
            && probe::is_executable(&exe)
        {
            let _ = self.agent_probe(&exe_id);
            (exe_id, exe, version, caps, flags) = self.selected_executable(adapter)?;
        }
        if !probe::is_executable(&exe) {
            return Err(AppError::new(
                ErrorCode::Unsupported,
                trf!(
                    "{}の実行ファイルが見つかりません（{}）。CLI診断を実行してください",
                    "The {} executable was not found ({}). Run CLI diagnostics",
                    adapter.label(),
                    crate::util::display_path(&exe)
                ),
            ));
        }
        let known: std::collections::BTreeSet<String> = flags.into_iter().collect();
        let mut issues =
            profile::validate(&cfg, if known.is_empty() { None } else { Some(&known) });
        if let Some(e) = issues.iter().find(|i| i.severity == "error") {
            return Err(AppError::validation(e.message.clone()));
        }
        issues.extend(mode_note);
        // タスクで選んだ権限モード（auto など）の注意には出どころを付ける。「開始」はこれだけでは確認を挟まない（DEC-20261218-auto-mode-without-confirm）
        if let (Some(m), true) = (&permission_mode, mode_from_task) {
            let mut only = cfg.clone();
            only.extra_argv = vec!["--permission-mode".into(), m.clone()];
            let mine = profile::permission_issues(&only);
            for i in issues.iter_mut().filter(|i| mine.contains(i)) {
                i.origin = Some("task".into());
            }
        }
        // 推論の労力（DEC-20261218-reasoning-effort）：起動時の指定 > タスク。Claude Code の --effort。再開（snapshot）には当てない
        let effort_req = match req.get("effort") {
            Some(Value::String(e)) if !e.trim().is_empty() => {
                task_launch::parse(&json!({ "effort": e }))
                    .map_err(AppError::validation)?
                    .effort
            }
            // 保存時に確かめた値だが、引数に入れるので使える値だけにする
            _ => tl
                .effort
                .as_deref()
                .and_then(task_launch::normalize_effort)
                .map(str::to_string),
        }
        .filter(|_| snapshot_cfg.is_none());
        let mut effort: Option<String> = None;
        if let Some(e) = effort_req {
            let note = if cfg.adapter == Adapter::ClaudeCode {
                match task_launch::with_effort(&cfg.extra_argv, &e, &known) {
                    Ok(a) => {
                        cfg.extra_argv = a;
                        effort = Some(e);
                        None
                    }
                    Err(m) => Some(m),
                }
            } else {
                Some(
                    tr!(
                        "Codex ではタスクの effort を使いません",
                        "The task's effort isn't used with Codex"
                    )
                    .to_string(),
                )
            };
            if let Some(message) = note {
                issues.push(profile::ProfileIssue {
                    severity: "info".into(),
                    message,
                    category: None,
                    origin: None,
                });
            }
        }

        // 作業フォルダ
        // 指定がなければプロジェクトの既定の作業フォルダ（DEC-20261203-read-only-main-clone）、なければプロジェクト（本線のクローン・基準フォルダ）
        let ws = req
            .get("workspace")
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| match self.project_home_unit(&project_id) {
                Some(u) => json!({ "kind": "unit", "id": u }),
                None => json!({ "kind": "project" }),
            });
        let mut unit_id: Option<String> = None;
        let mut unit_repos: Option<Vec<Value>> = None;
        let (cwd, worktree_id, base_ref, base_commit, base_note) = match ws
            .get("kind")
            .and_then(Value::as_str)
        {
            Some("unit") => {
                let uid = ws.get("id").and_then(Value::as_str).ok_or_else(|| {
                    AppError::validation(tr!(
                        "作業フォルダを選択してください",
                        "Choose a working folder"
                    ))
                })?;
                let (path, repos) = self.unit_for_launch(uid, &project_id)?;
                unit_id = Some(uid.to_string());
                unit_repos = Some(repos);
                (
                    path,
                    None,
                    None,
                    None,
                    tr!("作業フォルダ: 各リポジトリの作業フォルダを作成したときの基準コミットとの差分を、リポジトリごとに表示します", "Working folder: shows each repository's diff from the base commit when the working folder was created").to_string(),
                )
            }
            Some("worktree") => {
                let wid = ws.get("id").and_then(Value::as_str).ok_or_else(|| {
                    AppError::validation(tr!("worktreeを選択してください", "Choose a worktree"))
                })?;
                let (path, branch, base_ref, base_commit, pid): (String, String, Option<String>, Option<String>, String) = self.db.with(|c| {
                    c.query_row("SELECT canonical_path, branch, base_ref, base_commit, project_id FROM worktrees WHERE id=?1 AND removed_at IS NULL", [wid], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                    })
                    .map_err(|_| AppError::not_found(tr!("worktreeが見つかりません", "Worktree not found")))
                })?;
                if pid != project_id {
                    return Err(AppError::validation(tr!(
                        "別プロジェクトのworktreeです",
                        "The worktree belongs to another project"
                    )));
                }
                (
                    PathBuf::from(path),
                    Some(wid.to_string()),
                    base_ref.or(Some(branch)),
                    base_commit,
                    tr!(
                        "新規worktree: 作成時の基準コミットとの差分を表示します",
                        "New worktree: shows the diff from its base commit at creation"
                    )
                    .to_string(),
                )
            }
            Some("repo") => {
                // プロジェクトのリポジトリ1つの本線のクローンでそのまま起動
                let label = ws.get("repo").and_then(Value::as_str).ok_or_else(|| {
                    AppError::validation(tr!("リポジトリを選択してください", "Choose a repository"))
                })?;
                let r = self
                    .project_repo_rows(&project_id)?
                    .into_iter()
                    .find(|r| r.label == label)
                    .ok_or_else(|| {
                        AppError::not_found(trf!(
                            "リポジトリ「{label}」はこのプロジェクトにありません",
                            "Repository “{label}” is not in this project"
                        ))
                    })?;
                let head = self.git.as_ref().and_then(|g| g.head(&r.path));
                (
                    r.path,
                    None,
                    Some("HEAD".to_string()),
                    head,
                    tr!(
                        "本線のクローン: 起動前からある未コミットの変更も差分に含まれます",
                        "Main clone: the diff includes changes uncommitted before launch"
                    )
                    .to_string(),
                )
            }
            _ => {
                let p = self.project_launch_dir(&project_id)?;
                let head = self.git.as_ref().and_then(|g| g.head(&p));
                (
                    p,
                    None,
                    Some("HEAD".to_string()),
                    head,
                    tr!(
                        "既存フォルダ: 起動前からある未コミットの変更も差分に含まれます",
                        "Existing folder: the diff includes changes uncommitted before launch"
                    )
                    .to_string(),
                )
            }
        };
        if !cwd.is_dir() {
            return Err(AppError::validation(tr!(
                "作業フォルダが存在しません",
                "The working folder doesn't exist"
            )));
        }
        if let Some(source) = &fork_source
            && Path::new(source["cwd"].as_str().unwrap_or("")) != cwd
        {
            return Err(AppError::validation(tr!(
                "分岐元と同じ作業フォルダを選んでください",
                "Choose the same working folder as the source conversation"
            )));
        }

        // 知識（起動時にそのセッションだけへ渡す。Claude: --append-system-prompt / Codex: -c developer_instructions。DEC-20261127-agent-role-instructions）
        // 知識の層（DEC-20261205-layered-knowledge）：「常に渡す」にした知識（yoke共通・プロジェクト・タスク）→ エージェントで選んだ知識。
        // 渡し方が「必要なときだけ」なら、Claude Code ではセッション専用のスキルにする（名前と説明だけが文脈に入る）
        let on_demand_ok =
            adapter == Adapter::ClaudeCode && known.contains(probe::CLAUDE_PLUGIN_DIR);
        let layered = crate::domain::knowledge_layers::combine(
            &self.auto_knowledge(&project_id, task_id)?,
            &cfg.knowledge_ids,
        );
        let mut knowledge = vec![];
        let mut pack_chars = 0;
        let mut knowledge_texts: Vec<(String, String)> = vec![];
        let mut knowledge_on_demand: Vec<(String, String)> = vec![];
        let mut on_demand_fallback = 0;
        for (kid, layer) in &layered {
            let Ok(item) = self.knowledge_get(kid) else {
                continue;
            };
            let title = item["title"].as_str().unwrap_or("").to_string();
            let body = item["body"].as_str().unwrap_or("").trim().to_string();
            let wants_on_demand =
                item["delivery"] == crate::domain::knowledge_layers::DELIVERY_ON_DEMAND;
            if wants_on_demand && !on_demand_ok {
                on_demand_fallback += 1;
            }
            let (delivery, skill) = if wants_on_demand && on_demand_ok {
                let name = crate::domain::knowledge_layers::skill_name(kid, &title);
                let desc =
                    crate::domain::knowledge_layers::description(&title, item["useWhen"].as_str());
                knowledge_on_demand.push((name.clone(), desc));
                (
                    crate::domain::knowledge_layers::DELIVERY_ON_DEMAND,
                    Some(name),
                )
            } else {
                pack_chars += body.chars().count();
                knowledge_texts.push((title.clone(), body));
                (crate::domain::knowledge_layers::DELIVERY_ALWAYS, None)
            };
            knowledge.push(json!({ "id": kid, "title": title, "revision": item["revision"], "hash": item["contentHash"], "layer": layer, "delivery": delivery, "skill": skill }));
        }
        if pack_chars > KNOWLEDGE_PACK_MAX {
            return Err(AppError::validation(trf!(
                "選択した知識が長すぎます（{pack_chars}文字）。{KNOWLEDGE_PACK_MAX}文字以内にしてください",
                "The selected knowledge is too long ({pack_chars} characters). Keep it within {KNOWLEDGE_PACK_MAX} characters"
            )));
        }
        if on_demand_fallback > 0 {
            issues.push(profile::ProfileIssue {
                severity: "info".into(),
                message: trf!(
                    "「必要なときだけ」の知識{on_demand_fallback}件は、この CLI ではセッション専用のスキルにできないため全文を渡します",
                    "{on_demand_fallback} “only when needed” knowledge items are passed in full, because this CLI can't load session-only skills"
                ),
                category: None,
                origin: None,
            });
        }

        // ツール（名前・用途・呼び方・場所だけ。DEC-20261202-tools-and-library）
        let (tools, tool_notes) = self.tools_for_launch(&cfg.tool_ids)?;
        let (tools_text, _) = self.tools_text_for(&tools)?;
        let tools_chars = tools_text.chars().count();
        if tools_chars > TOOLS_TEXT_MAX {
            return Err(AppError::validation(trf!(
                "選択したツールの説明が長すぎます（{tools_chars}文字）。{TOOLS_TEXT_MAX}文字以内にしてください",
                "The descriptions of the selected tools are too long ({tools_chars} characters). Keep them within {TOOLS_TEXT_MAX} characters"
            )));
        }
        issues.extend(tool_notes.into_iter().map(|message| profile::ProfileIssue {
            severity: "warning".into(),
            message,
            category: None,
            origin: None,
        }));

        // 圧縮の後に戻す依頼（DEC-20261205-reinject-first-request）：最初のメッセージ、なければタスクの依頼文
        let recall_source = prompt
            .map(str::to_string)
            .unwrap_or_else(|| task["objective"].as_str().unwrap_or("").to_string());
        // 連携のプレビュー（実際のトークンは起動時に発行）
        let layers = claude::settings_layers(Some(&cwd));
        let allow_otel = req
            .get("allowOtelOverride")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let hook_events = self.hook_events_for(&exe_id);
        let integration = if adapter == Adapter::ClaudeCode {
            let p = claude::plan_integration(&claude::PlanInput {
                bridge: self.bridge_path.as_deref(),
                ingest_base: self.ingest_base().as_deref(),
                run_id: tr!("<起動時に発行>", "<issued at launch>"),
                token: tr!("<非表示>", "<hidden>"),
                settings: &cfg.integration_settings,
                allow_otel_override: allow_otel,
                layers: &layers,
                has_settings_flag: known.contains("--settings"),
                cli_version: version.as_deref(),
                supported_hooks: hook_events.as_ref(),
                process_env_otel_keys: process_otel_keys(),
                // 圧縮の後に戻す依頼（DEC-20261205-reinject-first-request）。ファイルは起動時に作る
                recall_file: (!recall_source.trim().is_empty())
                    .then_some(Path::new("<run>/after-compact.md")),
            });
            claude::public_summary(&p)
        } else {
            json!({ "telemetry": "off", "statuslineMode": "off", "hooksRegistered": [], "notes": [tr!("Codexは既存の画面（TUI）をそのまま端末で起動します。詳細な状態・トークンは取得しません（アカウント利用枠は別欄）", "Codex starts its own TUI in the terminal. Detailed status and tokens aren't retrieved (account usage limits are shown separately)")], "warnings": [] })
        };
        let mut resolved = profile::resolve_items(
            &cfg,
            &caps,
            self.bridge_path.is_some() && self.ingest_base().is_some(),
        );
        profile::mark_layered_knowledge(
            &mut resolved,
            knowledge.iter().filter(|k| k["layer"] != "agent").count(),
            knowledge.iter().filter(|k| k["layer"] == "agent").count(),
        );
        // 最初のメッセージ（依頼文を起動時の引数で渡す。DEC-20261126-request-as-first-message）。自動化の依頼（DEC-20261127-automations）はDBの自動化から読む
        let prompt_automation = req
            .get("promptAutomationId")
            .and_then(Value::as_str)
            .map(str::to_string);
        let prompt_source = match (prompt, &prompt_automation) {
            (Some(p), _) => p.to_string(),
            (None, Some(id)) => self.automation_prompt(id)?,
            (None, None) => task["objective"].as_str().unwrap_or("").to_string(),
        };
        let (prompt_text, prompt_reason) = match initial_prompt::decide(&initial_prompt::Input {
            requested: want_prompt,
            objective: &prompt_source,
            resume: resume_native.is_some(),
            caps: &caps,
            extra_argv: &cfg.extra_argv,
        }) {
            initial_prompt::Decision::Send(t) => (Some(t), None),
            initial_prompt::Decision::Skip(r) => (None, r),
        };
        let prompt_chars = prompt_text.as_ref().map_or(0, |t| t.chars().count());
        // 自動で圧縮する量（DEC-20261205-auto-compact-threshold）：エージェント > 設定の既定。0 は CLI の既定（渡さない）
        let autocompact_setting = self
            .setting("autocompactTokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let (autocompact_tokens, autocompact_source) =
            profile::autocompact_for(&cfg, autocompact_setting);
        let (autocompact_args, autocompact_note) =
            profile::autocompact_args(adapter, autocompact_tokens, &known, &cfg.extra_argv);
        if let Some(n) = autocompact_note {
            issues.push(profile::ProfileIssue {
                severity: "info".into(),
                message: n,
                category: None,
                origin: None,
            });
        }
        // 作業場所の案内（DEC-20261203-try-on-main-clone）。対象の run ID は起動時に決まるので、ここでは渡すかどうかだけ
        let guide_place = self.workspace_place(
            &project_id,
            &cwd,
            unit_id.as_deref(),
            worktree_id.as_deref(),
            "run:<ID>",
        );
        let argv_public = public_argv(
            adapter,
            &cfg,
            resume_native.as_deref(),
            integration["hooksRegistered"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
                || integration["statuslineMode"] == "wrap"
                || integration["statuslineMode"] == "new",
            instructions_chars(&cfg),
            pack_chars,
            tools.len(),
            adapter == Adapter::ClaudeCode
                && !profile::claude_context_args(&cfg.cli_context).is_empty()
                && known.contains("--setting-sources")
                && known.contains("--strict-mcp-config"),
            if adapter == Adapter::ClaudeCode && known.contains(probe::CLAUDE_PLUGIN_DIR) {
                cfg.skill_ids.len() + knowledge_on_demand.len()
            } else {
                0
            },
            prompt_chars,
            guide_place.is_some(),
            &autocompact_args,
        );
        // 文脈の見積もり（DEC-20261205-context-estimate-and-measure）。CLI が自分で読む指示ファイル＋yoke が足す文
        let context_applied = adapter == Adapter::ClaudeCode
            && !profile::claude_context_args(&cfg.cli_context).is_empty()
            && known.contains("--setting-sources")
            && known.contains("--strict-mcp-config");
        let effective_context = if context_applied {
            cfg.cli_context.as_str()
        } else {
            profile::CLI_CONTEXT_ALL
        };
        let parts = super::context::YokeParts {
            instructions: cfg.instructions_text().map(str::to_string),
            knowledge: knowledge_texts,
            knowledge_on_demand: knowledge_on_demand.clone(),
            tools_text: tools_text.clone(),
            tool_count: tools.len(),
            guide: guide_place.as_ref().map(workspace_guide::text),
            prompt: prompt_text.clone(),
        };
        let context_estimate = self.context_estimate(
            adapter,
            &cwd,
            effective_context,
            &parts,
            &project_id,
            resume_native.is_some(),
        );
        let task_rev = task["revision"].as_i64().unwrap_or(1);
        // エージェント（セッション）の名前。任意。resumeでは指定があれば付け直す。
        // 指定がなく（キーなし/null）エージェント定義で新規に起動するときは、その名前を初期名にする（""は名前なし）
        let session_name = match req.get("sessionName") {
            Some(Value::String(n)) => normalize_session_name(n)?,
            None | Some(Value::Null) if resume_session.is_none() && profile_id.is_some() => {
                profile_name.as_deref().and_then(|n| {
                    let t: String = n.trim().chars().take(SESSION_NAME_MAX).collect();
                    normalize_session_name(&t).ok().flatten()
                })
            }
            _ => None,
        };
        let plan = json!({
            "taskId": task_id, "taskRevision": task_rev, "projectId": project_id, "adapter": adapter.as_str(),
            "executableId": exe_id, "executablePath": exe.to_string_lossy(), "executableVersion": version,
            "cwd": cwd.to_string_lossy(), "worktreeId": worktree_id, "unitId": unit_id, "baseRef": base_ref, "baseCommit": base_commit,
            "profileId": profile_id, "profileRevision": profile_rev, "profileName": profile_name, "config": cfg,
            "knowledge": knowledge, "tools": tools, "resumeNativeId": resume_native, "resumeSessionId": resume_session,
            "allowOtelOverride": allow_otel,
            "sessionName": session_name,
            "forkSource": fork_source.as_ref().map(|d| json!({ "runId": d["runId"], "itemId": d["itemId"] })),
            // 本文は計画に保存せず、起動時にDBから読み直してhashで計画後の変更を検出する
            "initialPromptHash": prompt_text.as_ref().map(|t| crate::util::sha256_hex(t.as_bytes())),
            "initialPromptAutomationId": prompt_automation,
            "initialPromptGiven": prompt.is_some() && prompt_text.is_some(),
            "contextEstimate": super::context::estimate_summary(&context_estimate),
            "autocompactArgs": autocompact_args,
            "rows": req.get("rows").and_then(Value::as_u64).unwrap_or(40).clamp(5, 500),
            "cols": req.get("cols").and_then(Value::as_u64).unwrap_or(120).clamp(20, 1000),
        });
        let plan_id = save_plan(self, "launch", &plan, 15)?;
        if prompt.is_some()
            && let (Some(t), Some(h)) = (&prompt_text, plan["initialPromptHash"].as_str())
        {
            self.pending_prompts.lock().insert(h.to_string(), t.clone());
        }
        Ok(json!({
            "planId": plan_id,
            "adapter": adapter.as_str(),
            "executable": { "path": crate::util::display_path(&exe), "version": version },
            "argvPublic": argv_public,
            "model": cfg.model,
            "modelSource": model_source,
            "permissionMode": permission_mode,
            "effort": effort,
            "cwd": cwd.to_string_lossy(),
            "cwdDisplay": crate::util::display_path(&cwd),
            "worktreeId": worktree_id,
            "unitId": unit_id,
            "unitRepos": unit_repos,
            "diffBase": { "ref": base_ref, "commit": base_commit, "note": base_note },
            "integration": integration,
            "resolved": resolved,
            "profileIssues": issues,
            "profileName": profile_name,
            "sessionName": session_name,
            "knowledge": knowledge,
            "tools": tools,
            "knowledgeChars": pack_chars,
            "instructionsChars": instructions_chars(&cfg),
            "resume": resume_native.is_some(),
            "initialPrompt": { "requested": want_prompt, "send": prompt_text.is_some(), "chars": prompt_chars, "reason": prompt_reason },
            "taskArchived": !task["archivedAt"].is_null(),
            "capabilities": caps,
            "context": context_estimate,
            "autocompact": { "tokens": autocompact_tokens, "source": autocompact_source, "applied": !autocompact_args.is_empty() },
        }))
    }

    pub fn session_launch(&self, request_id: &str, plan_id: &str) -> Result<Value> {
        idempotent(
            self,
            request_id,
            "session_launch",
            &json!({ "planId": plan_id }),
            || self.launch_from_plan(request_id, plan_id),
        )
    }

    fn launch_from_plan(&self, request_id: &str, plan_id: &str) -> Result<Value> {
        let plan = take_plan(self, plan_id, "launch")?;
        let task_id = plan["taskId"].as_str().unwrap_or("").to_string();
        let adapter = Adapter::parse(plan["adapter"].as_str().unwrap_or(""))
            .ok_or_else(|| AppError::internal("adapter"))?;
        let cfg: ProfileConfig = serde_json::from_value(plan["config"].clone())?;
        if let Some(source) = plan.get("forkSource").filter(|v| v.is_object()) {
            let exists: bool = self.db.with(|c| Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM runs r JOIN sessions s ON s.id=r.session_id WHERE r.id=?1 AND s.task_id=?2)",
                params![source["runId"].as_str(), task_id], |r| r.get(0)
            )?))?;
            if !exists {
                return Err(AppError::conflict(tr!(
                    "分岐元の会話がなくなりました。もう一度選んでください",
                    "The source conversation no longer exists. Select it again"
                )));
            }
        }
        // 計画後に対象が変わっていれば再解決を求める
        if let (Some(pid), Some(rev)) =
            (plan["profileId"].as_str(), plan["profileRevision"].as_i64())
        {
            let (cur, _, _) = self.load_profile(pid)?;
            if cur != rev {
                return Err(AppError::conflict(tr!(
                    "計画後にエージェントの設定が変更されました。もう一度プレビューしてください",
                    "The agent's settings changed after planning. Preview again"
                )));
            }
        }
        let (exe_id, exe, version, caps, flags) = self.selected_executable(adapter)?;
        if exe.to_string_lossy() != plan["executablePath"].as_str().unwrap_or("")
            || version.as_deref() != plan["executableVersion"].as_str()
        {
            return Err(AppError::conflict(tr!(
                "計画後に実行ファイルが変わりました。もう一度プレビューしてください",
                "The executable changed after planning. Preview again"
            )));
        }
        let cwd = PathBuf::from(plan["cwd"].as_str().unwrap_or(""));
        if !cwd.is_dir() {
            return Err(AppError::validation(tr!(
                "作業フォルダが存在しません",
                "The working folder doesn't exist"
            )));
        }
        if let Some(uid) = plan["unitId"].as_str() {
            // 計画後に片付けられたテーマでは起動しない
            self.unit_for_launch(uid, plan["projectId"].as_str().unwrap_or(""))?;
        }
        let prompt_text: Option<String> = match plan["initialPromptHash"].as_str() {
            Some(h) => {
                let given = plan["initialPromptGiven"] == json!(true);
                let objective: String = match plan["initialPromptAutomationId"].as_str() {
                    _ if given => self.pending_prompts.lock().remove(h).ok_or_else(|| {
                        AppError::conflict(tr!(
                            "最初のメッセージが見つかりません。もう一度送ってください",
                            "The first message was not found. Send it again"
                        ))
                    })?,
                    Some(aid) => self.automation_prompt(aid)?,
                    None => self.db.with(|c| {
                        c.query_row("SELECT objective FROM tasks WHERE id=?1", [&task_id], |r| {
                            r.get(0)
                        })
                        .map_err(|_| {
                            AppError::not_found(tr!("タスクが見つかりません", "Task not found"))
                        })
                    })?,
                };
                let text = initial_prompt::clean_text(&objective);
                if crate::util::sha256_hex(text.as_bytes()) != h {
                    return Err(AppError::conflict(tr!(
                        "計画後に依頼文が変更されました。もう一度プレビューしてください",
                        "The request changed after planning. Preview again"
                    )));
                }
                Some(text)
            }
            None => None,
        };
        let mut knowledge_revs = vec![];
        let mut knowledge_layers = vec![];
        let mut pack = String::new();
        // 必要なときだけ渡す知識（DEC-20261205-layered-knowledge）：（スキル名, SKILL.md）
        let mut knowledge_skills: Vec<(String, String)> = vec![];
        for k in plan["knowledge"].as_array().cloned().unwrap_or_default() {
            let id = k["id"].as_str().unwrap_or("");
            let item = self.knowledge_get(id)?;
            if item["contentHash"] != k["hash"] {
                return Err(AppError::conflict(tr!(
                    "計画後に選択した知識が更新されました。もう一度プレビューしてください",
                    "The selected knowledge was updated after planning. Preview again"
                )));
            }
            knowledge_revs.push((id.to_string(), item["revision"].as_i64().unwrap_or(1)));
            knowledge_layers
                .push(json!({ "id": id, "layer": k["layer"], "delivery": k["delivery"] }));
            let title = item["title"].as_str().unwrap_or("");
            let body = item["body"].as_str().unwrap_or("").trim();
            match k["skill"].as_str() {
                Some(name) => {
                    let desc = crate::domain::knowledge_layers::description(
                        title,
                        item["useWhen"].as_str(),
                    );
                    knowledge_skills.push((
                        name.to_string(),
                        crate::domain::knowledge_layers::skill_md(name, &desc, title, body),
                    ));
                }
                None => pack.push_str(&format!("## {title}\n\n{body}\n\n")),
            }
        }
        let planned_tools = plan["tools"].as_array().cloned().unwrap_or_default();
        let (tools_text, tool_revs) = self.tools_text_for(&planned_tools)?;
        let skill_revs: Vec<(String, i64)> = cfg
            .skill_ids
            .iter()
            .filter_map(|sid| {
                self.db
                    .with(|c| {
                        Ok(
                            c.query_row("SELECT revision FROM skills WHERE id=?1", [sid], |r| {
                                r.get::<_, i64>(0)
                            })
                            .ok(),
                        )
                    })
                    .ok()
                    .flatten()
                    .map(|r| (sid.clone(), r))
            })
            .collect();
        let resolved = ResolvedProfile {
            profile_id: plan["profileId"].as_str().map(str::to_string),
            profile_revision: plan["profileRevision"].as_i64(),
            config: cfg.clone(),
            items: {
                let mut items = profile::resolve_items(
                    &cfg,
                    &caps,
                    self.bridge_path.is_some() && self.ingest_base().is_some(),
                );
                profile::mark_layered_knowledge(
                    &mut items,
                    knowledge_layers
                        .iter()
                        .filter(|k| k["layer"] != "agent")
                        .count(),
                    knowledge_layers
                        .iter()
                        .filter(|k| k["layer"] == "agent")
                        .count(),
                );
                items
            },
            knowledge_revisions: knowledge_revs,
            skill_revisions: skill_revs,
            tool_revisions: tool_revs,
            knowledge_layers,
            resolved_at: now_str(),
        };

        let run_id = new_id("run");
        let now_s = now_str();
        let resume_sid = plan["resumeSessionId"].as_str().map(str::to_string);
        let session_id = resume_sid.clone().unwrap_or_else(|| new_id("ses"));
        let token = random_token();

        // 連携（Claude）
        let mut env_set: Vec<(String, String)> = vec![];
        let mut args: Vec<String> = vec![];
        let mut integration_public = json!({});
        let mut session_skills: Vec<String> = vec![];
        let mut context_isolated = false;
        // yoke自体がCLIのセッション内（ターミナル等）から起動された場合に、親セッション固有の変数を子へ渡さない。
        // CLAUDE_CODE_USE_BEDROCK等のユーザー設定は渡す。
        let mut env_remove: Vec<String> =
            PARENT_SESSION_ENV.iter().map(|s| s.to_string()).collect();
        env_remove.extend(
            [
                "YOKE_RUN_TOKEN",
                "YOKE_INGEST_URL",
                "YOKE_RUN_ID",
                "YOKE_STATUSLINE_COMMAND",
                "YOKE_CONTROL_TOKEN",
                "YOKE_CONTROL_SOCKET",
            ]
            .map(String::from),
        );
        // yoke-cli から「このrunからの操作」と分かるように、run専用のトークンと制御ソケットの場所を渡す
        if let Some(sock) = self.control_socket_path() {
            env_set.push((
                "YOKE_CONTROL_TOKEN".into(),
                self.control_issue_token(&run_id),
            ));
            env_set.push((
                "YOKE_CONTROL_SOCKET".into(),
                sock.to_string_lossy().to_string(),
            ));
        }
        if let Some(m) = &cfg.model {
            args.push("--model".into());
            args.push(m.clone());
        }
        // 役割の指示（エージェント定義のAGENT.md相当）と選択した知識。新規起動ではエージェント名を見出しに入れる
        let agent_name = if plan["resumeSessionId"].is_null() {
            plan["profileName"].as_str()
        } else {
            None
        };
        let sys_text = profile::system_text(&cfg, agent_name, &pack, &tools_text);
        // 作業場所の案内（DEC-20261203-try-on-main-clone）：役割の指示などの後ろに足す
        let guide = self
            .workspace_place(
                plan["projectId"].as_str().unwrap_or(""),
                &cwd,
                plan["unitId"].as_str(),
                plan["worktreeId"].as_str(),
                &format!("run:{run_id}"),
            )
            .map(|p| workspace_guide::text(&p));
        let sys_text = match (sys_text, &guide) {
            (Some(a), Some(g)) => Some(format!("{a}\n\n{g}")),
            (None, Some(g)) => Some(g.clone()),
            (a, None) => a,
        };
        // 作業の計画（DEC-20261212-dashboard-waiting-consistency）：作業フォルダで起動したら、タスクの計画の雛形を置き（なければ）、従い方を渡す
        let plan_guide = match plan["unitId"].as_str() {
            Some(_) if !task_id.is_empty() => {
                self.ensure_work_plan(&cwd, &task_id);
                Some(work_plan::instructions(&work_plan::file_rel(&task_id)))
            }
            _ => None,
        };
        let sys_text = match (sys_text, plan_guide) {
            (Some(a), Some(g)) => Some(format!("{a}\n\n{g}")),
            (None, Some(g)) => Some(g),
            (a, None) => a,
        };
        if adapter == Adapter::ClaudeCode {
            let layers = claude::settings_layers(Some(&cwd));
            let known: std::collections::BTreeSet<String> = flags.into_iter().collect();
            let hook_events = self.hook_events_for(&exe_id);
            // 圧縮の後に戻す依頼（DEC-20261205-reinject-first-request）。最初のメッセージ、なければタスクの依頼文
            let recall_request = match &prompt_text {
                Some(t) => t.clone(),
                None => self.db.with(|c| {
                    Ok(
                        c.query_row("SELECT objective FROM tasks WHERE id=?1", [&task_id], |r| {
                            r.get::<_, String>(0)
                        })
                        .unwrap_or_default(),
                    )
                })?,
            };
            let task_title: String = self.db.with(|c| {
                Ok(
                    c.query_row("SELECT title FROM tasks WHERE id=?1", [&task_id], |r| {
                        r.get(0)
                    })
                    .unwrap_or_default(),
                )
            })?;
            let recall_file = match initial_prompt::recall_text(&task_title, &recall_request) {
                Some(t) => {
                    let f = self.paths.runtime.join(&run_id).join("after-compact.md");
                    crate::adapters::fsx::write_private(&f, t.as_bytes())?;
                    Some(f)
                }
                None => None,
            };
            let ip = claude::plan_integration(&claude::PlanInput {
                bridge: self.bridge_path.as_deref(),
                ingest_base: self.ingest_base().as_deref(),
                run_id: &run_id,
                token: &token,
                settings: &cfg.integration_settings,
                allow_otel_override: plan["allowOtelOverride"].as_bool().unwrap_or(false),
                layers: &layers,
                has_settings_flag: known.contains("--settings"),
                cli_version: version.as_deref(),
                supported_hooks: hook_events.as_ref(),
                process_env_otel_keys: process_otel_keys(),
                recall_file: recall_file.as_deref(),
            });
            if let Some(native) = plan["resumeNativeId"].as_str() {
                args.push("--resume".into());
                args.push(native.into());
            }
            if let Some(s) = &ip.settings {
                let dir = self.paths.runtime.join(&run_id);
                let f = dir.join("claude-settings.json");
                crate::adapters::fsx::write_private(
                    &f,
                    serde_json::to_string_pretty(s)?.as_bytes(),
                )?;
                args.push("--settings".into());
                args.push(f.to_string_lossy().to_string());
            }
            if let Some(t) = &sys_text {
                args.push("--append-system-prompt".into());
                args.push(t.clone());
            }
            // CLIが自分で読み込む文脈を絞る（DEC-20261128-agent-only-knowledge）。yokeの --settings（hooks・status line）と --plugin-dir は残る
            let context_args = profile::claude_context_args(&cfg.cli_context);
            if !context_args.is_empty()
                && known.contains("--setting-sources")
                && known.contains("--strict-mcp-config")
            {
                args.extend(context_args);
                env_set.push((profile::CLAUDE_DISABLE_AUTO_MEMORY_ENV.into(), "1".into()));
                context_isolated = true;
            }
            // エージェントに紐づけたスキルを、このセッションだけのプラグインとして読み込む（DEC-20261128-agent-skills-per-session）
            if (!cfg.skill_ids.is_empty() || !knowledge_skills.is_empty())
                && known.contains(probe::CLAUDE_PLUGIN_DIR)
            {
                let dir = self.paths.runtime.join(&run_id).join("skills-plugin");
                session_skills = self.build_session_skill_plugin(
                    &dir,
                    &cfg.skill_ids,
                    &knowledge_skills,
                    plan["profileName"].as_str(),
                )?;
                if !session_skills.is_empty() {
                    args.push(probe::CLAUDE_PLUGIN_DIR.into());
                    args.push(dir.to_string_lossy().to_string());
                }
            }
            if ip.telemetry == "on" {
                env_remove.extend(
                    [
                        "OTEL_EXPORTER_OTLP_ENDPOINT",
                        "OTEL_EXPORTER_OTLP_HEADERS",
                        "OTEL_EXPORTER_OTLP_PROTOCOL",
                        // yoke へ送るイベントに本文・ツールの詳細を含めない（DEC-20261202-confirm-mode-switch）
                        "OTEL_LOG_USER_PROMPTS",
                        "OTEL_LOG_TOOL_DETAILS",
                    ]
                    .map(String::from),
                );
            }
            env_set.extend(ip.env.iter().cloned());
            env_set.extend(ip.secret_env.iter().cloned());
            integration_public = claude::public_summary(&ip);
            integration_public["sessionSkills"] = json!(session_skills);
            integration_public["cliContext"] = json!(if context_isolated {
                cfg.cli_context.as_str()
            } else {
                profile::CLI_CONTEXT_ALL
            });
        }
        if adapter == Adapter::Codex
            && let Some(t) = &sys_text
        {
            args.push("-c".into());
            args.push(profile::codex_instructions_arg(t));
        }
        // 自動で圧縮する量（DEC-20261205-auto-compact-threshold）。計画で決めた引数をそのまま使う
        let launch_args: Vec<String> = plan["autocompactArgs"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        args.extend(launch_args.iter().cloned());
        args.extend(cfg.extra_argv.iter().cloned());
        // 最初のメッセージは最後に `--` を挟んで渡す（`-` で始まる本文をオプションとして読ませない）
        if let Some(t) = &prompt_text {
            args.extend(initial_prompt::argv(t));
        }
        let extra_dirs = self.extra_path_dirs();
        let mut path_env = probe::launch_path(&exe, &extra_dirs);
        // 起動中のアプリの yoke-cli を先頭に置く（~/.local/bin のリンクがない・古い版を指していても、
        // run から同じ版の yoke-cli を呼べるように。DEC-20261128-assistant-and-proposals）。フォルダには yoke-cli のリンクだけがある
        if let Some(dir) = self
            .bundled_cli_dir()
            .filter(|_| self.control_socket_path().is_some())
        {
            path_env = format!("{}:{path_env}", dir.to_string_lossy());
        }
        env_set.push(("PATH".into(), path_env));
        env_set.push(("TERM".into(), "xterm-256color".into()));
        env_set.push(("COLORTERM".into(), "truecolor".into()));
        env_set.push(("TERM_PROGRAM".into(), "yoke".into()));
        let lang_ok = std::env::var("LANG")
            .map(|l| l.to_uppercase().contains("UTF-8") || l.to_uppercase().contains("UTF8"))
            .unwrap_or(false);
        if !lang_ok {
            env_set.push(("LANG".into(), "en_US.UTF-8".into()));
        }

        let argv_public = public_argv(
            adapter,
            &cfg,
            plan["resumeNativeId"].as_str(),
            integration_public["hooksRegistered"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
                || integration_public["statuslineMode"] == "wrap"
                || integration_public["statuslineMode"] == "new",
            instructions_chars(&cfg),
            pack.chars().count(),
            planned_tools.len(),
            context_isolated,
            session_skills.len(),
            prompt_text.as_ref().map_or(0, |t| t.chars().count()),
            guide.is_some(),
            &launch_args,
        );
        let base_ref = plan["baseRef"].as_str().map(str::to_string);
        let base_commit = plan["baseCommit"].as_str().map(str::to_string);
        self.db.tx(|tx| {
            let name = plan["sessionName"].as_str();
            if resume_sid.is_none() {
                tx.execute(
                    "INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, title, created_at) VALUES(?1,?2,?3,?4,?5,?6)",
                    params![session_id, task_id, adapter.as_str(), serde_json::to_string(&resolved)?, name, now_s],
                )?;
            } else if name.is_some() {
                tx.execute("UPDATE sessions SET title=?2 WHERE id=?1", params![session_id, name])?;
            }
            if let Some(source) = plan.get("forkSource").filter(|v| v.is_object()) {
                tx.execute(
                    "INSERT INTO session_forks(session_id, source_run_id, source_item_id, created_at) VALUES(?1,?2,?3,?4)",
                    params![session_id, source["runId"].as_str(), source["itemId"].as_str(), now_s],
                )?;
            }
            tx.execute(
                "INSERT INTO runs(id, session_id, worktree_id, launch_request_id, adapter, executable_path, argv_public_json, cwd, base_ref, base_commit, process_state, started_at, capability_snapshot_json, integration_json, unit_id, ctx_estimate_json)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'starting',?11,?12,?13,?14,?15)",
                params![
                    run_id,
                    session_id,
                    plan["worktreeId"].as_str(),
                    request_id,
                    adapter.as_str(),
                    exe.to_string_lossy(),
                    serde_json::to_string(&argv_public)?,
                    cwd.to_string_lossy(),
                    base_ref,
                    base_commit,
                    now_s,
                    serde_json::to_string(&caps)?,
                    integration_public.to_string(),
                    plan["unitId"].as_str(),
                    plan.get("contextEstimate").filter(|v| v.is_object()).map(|v| v.to_string())
                ],
            )?;
            // アーカイブしたタスクで起動したら、アーカイブを戻す（作業を再開したため。DEC-20261127-archive-instead-of-status）
            tx.execute(
                "UPDATE tasks SET archived_at=NULL, revision=revision+1, updated_at=?2 WHERE id=?1 AND archived_at IS NOT NULL",
                params![task_id, now_s],
            )?;
            Ok(())
        })?;
        self.tokens.lock().insert(
            token.clone(),
            TokenEntry {
                run_id: run_id.clone(),
                expires: None,
            },
        );
        self.activity
            .lock()
            .insert(run_id.clone(), RunActivity::default());

        let spec = LaunchSpec {
            run_id: run_id.clone(),
            program: exe.clone(),
            args,
            cwd: cwd.clone(),
            env_set,
            env_remove,
            rows: plan["rows"].as_u64().unwrap_or(40) as u16,
            cols: plan["cols"].as_u64().unwrap_or(120) as u16,
        };
        match self.supervisor.spawn(spec) {
            Ok(sp) => {
                let mut fx_state = self.activity.lock();
                let st = fx_state.entry(run_id.clone()).or_default();
                activity::reduce(st, Signal::ProcessRunning);
                let snapshot = serde_json::to_string(&*st)?;
                drop(fx_state);
                self.db.with(|c| {
                    c.execute(
                        "UPDATE runs SET pid=?2, process_group_id=?3, process_identity_json=?4, process_state='running', activity_json=?5 WHERE id=?1 AND process_state='starting'",
                        params![run_id, sp.pid, sp.pgid, serde_json::to_string(&sp.identity)?, snapshot],
                    )?;
                    Ok(())
                })?;
                self.record_process_event(&run_id, EventType::ProcessStarted, json!({ "pid": sp.pid, "executableName": crate::adapters::probe::exe_name(adapter), "cwdLabel": crate::util::display_path(&cwd) }));
            }
            Err(e) => {
                self.tokens.lock().remove(&token);
                self.control_revoke_tokens(&run_id);
                let msg = trf!("起動に失敗しました: {e}", "Failed to start: {e}");
                let mut fx_state = self.activity.lock();
                let st = fx_state.entry(run_id.clone()).or_default();
                let fx = activity::reduce(
                    st,
                    Signal::ProcessFailed {
                        message: msg.clone(),
                    },
                );
                drop(fx_state);
                self.db.tx(|tx| {
                    tx.execute("UPDATE runs SET process_state='failed', failure_message=?2, ended_at=?3 WHERE id=?1", params![run_id, msg, now_str()])?;
                    for a in &fx.opened {
                        tx.execute(
                            "INSERT OR IGNORE INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,?3,?4,'open',?5,?6)",
                            params![new_id("att"), run_id, a.request_id, a.kind.as_str(), a.summary, now_str()],
                        )?;
                    }
                    Ok(())
                })?;
                let _ = std::fs::remove_dir_all(self.paths.runtime.join(&run_id));
                self.emit("runs", Some(&run_id));
                return Err(AppError::process(msg));
            }
        }
        self.emit("sessions", Some(&session_id));
        self.emit("runs", Some(&run_id));
        self.emit("tasks", Some(&task_id));
        Ok(json!({ "sessionId": session_id, "runId": run_id }))
    }

    fn record_process_event(&self, run_id: &str, et: EventType, payload: Value) {
        let Ok(ctx) = self.run_ctx(run_id) else {
            return;
        };
        let t = now();
        let ev = EventBuilder {
            source: EventSource {
                adapter: SourceAdapter::System,
                channel: Channel::Host,
                stream_id: run_id.into(),
                epoch: run_id.into(),
                sequence: None,
            },
            scope: EventScope {
                kind: ScopeKind::Run,
                id: run_id.into(),
                project_id: Some(ctx.project_id),
                task_id: Some(ctx.task_id),
                run_id: Some(run_id.into()),
            },
        }
        .build(
            &new_id("evt"),
            &format!("host:{run_id}:{}", et.as_str()),
            et,
            &t,
            &t,
            Quality::Reported,
            payload,
        );
        let _ = self.ingest_value(&ev, None);
    }

    /// supervisorからの終了通知。
    pub(crate) fn handle_run_exit(&self, run_id: &str, info: ExitInfo) {
        let expected = info.stop_requested || info.exit_code == Some(0);
        let fx = {
            let mut map = self.activity.lock();
            let st = map
                .entry(run_id.to_string())
                .or_insert_with(|| RunActivity {
                    process: ProcessState::Running,
                    ..Default::default()
                });
            let fx = activity::reduce(
                st,
                Signal::ProcessExited {
                    expected,
                    exit_code: info.exit_code,
                },
            );
            (fx, serde_json::to_string(&*st).unwrap_or_default())
        };
        let now_s = now_str();
        let _ = self.db.tx(|tx| {
            tx.execute(
                "UPDATE runs SET process_state='exited', ended_at=?2, exit_code=?3, exit_signal=?4, activity_state='unknown', activity_reason=?5, activity_updated_at=?2, activity_json=?6 WHERE id=?1",
                params![run_id, now_s, info.exit_code, info.signal, tr!("プロセス終了", "Process exited"), fx.1],
            )?;
            for (rid, state) in &fx.0.closed {
                tx.execute(
                    "UPDATE attention_requests SET state=?3, resolved_at=?4 WHERE run_id=?1 AND native_request_id=?2 AND state='open'",
                    params![run_id, rid, state.as_str(), now_s],
                )?;
            }
            for a in &fx.0.opened {
                tx.execute(
                    "INSERT INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,?3,?4,'open',?5,?6)
                     ON CONFLICT(run_id, native_request_id) DO UPDATE SET state='open', summary=excluded.summary",
                    params![new_id("att"), run_id, a.request_id, a.kind.as_str(), a.summary, now_s],
                )?;
            }
            // 終了を見届けたので、「前回起動したプロセスが動いています」は当てはまらない
            tx.execute("DELETE FROM run_gauges WHERE run_id=?1 AND kind='orphan'", [run_id])?;
            tx.execute(
                "UPDATE attention_requests SET state='resolved', resolved_at=?2 WHERE run_id=?1 AND native_request_id='process:orphan' AND state='open'",
                params![run_id, now_s],
            )?;
            if !info.leftover.is_empty() {
                tx.execute(
                    "INSERT INTO run_gauges(run_id, kind, value_json, source, observed_at) VALUES(?1,'leftover',?2,'host',?3)
                     ON CONFLICT(run_id, kind) DO UPDATE SET value_json=excluded.value_json, observed_at=excluded.observed_at",
                    params![run_id, serde_json::to_string(&info.leftover)?, now_s],
                )?;
                tx.execute(
                    "INSERT OR IGNORE INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,'process:leftover','error','open',?3,?4)",
                    params![new_id("att"), run_id, trf!("終了後も子プロセスが{}件残っています（自動では停止しません）", "Child processes remaining after exit: {} (not stopped automatically)", info.leftover.len()), now_s],
                )?;
            }
            Ok(())
        });
        self.record_process_event(
            run_id,
            EventType::ProcessExited,
            json!({ "exitCode": info.exit_code, "signal": info.signal, "expected": expected }),
        );
        self.control_revoke_tokens(run_id);
        self.permission_release_run(run_id);
        // 遅れて届くOTelのflushを受けるため、トークンは少し後に失効
        for e in self.tokens.lock().values_mut() {
            if e.run_id == run_id {
                e.expires = Some(Instant::now() + Duration::from_secs(60));
            }
        }
        if !expected && let Ok(ctx) = self.run_ctx(run_id) {
            self.os_notify_if(
                "notifyError",
                &trf!("異常終了: {}", "Crashed: {}", ctx.task_title),
                &trf!("終了コード {:?}", "Exit code {:?}", info.exit_code),
                Some(run_id),
            );
        }
        self.emit("runs", Some(run_id));
        self.emit("attention", Some(run_id));
        self.automation_notify(super::automations::AutoEvent::ProcessExited {
            run_id: run_id.to_string(),
            success: expected,
        });
    }

    pub fn session_input(&self, run_id: &str, data: &[u8]) -> Result<()> {
        if !self.supervisor.is_live(run_id) {
            return Err(AppError::conflict(tr!(
                "このセッションは稼働していません",
                "This session isn't running"
            )));
        }
        self.supervisor.write(run_id, data).map_err(|e| {
            AppError::process(trf!(
                "入力を送れませんでした: {e}",
                "Couldn't send the input: {e}"
            ))
        })
    }

    pub fn session_resize(&self, run_id: &str, rows: u16, cols: u16) -> Result<()> {
        if !self.supervisor.is_live(run_id) {
            return Ok(());
        }
        self.supervisor
            .resize(run_id, rows, cols)
            .map_err(|e| AppError::validation(e.to_string()))
    }

    pub fn session_stop(&self, run_id: &str, mode: StopMode) -> Result<Value> {
        if !self.supervisor.is_live(run_id) {
            return Err(AppError::conflict(tr!(
                "このセッションは稼働していません",
                "This session isn't running"
            )));
        }
        if mode != StopMode::Interrupt {
            self.db.with(|c| {
                c.execute("UPDATE runs SET stop_requested=1, process_state='stopping' WHERE id=?1 AND process_state IN ('starting','running')", [run_id])?;
                Ok(())
            })?;
            if let Some(st) = self.activity.lock().get_mut(run_id) {
                st.process = ProcessState::Stopping;
            }
        }
        self.supervisor.stop(run_id, mode).map_err(|e| {
            AppError::process(trf!("停止できませんでした: {e}", "Couldn't stop: {e}"))
        })?;
        self.emit("runs", Some(run_id));
        Ok(json!({ "runId": run_id, "mode": mode }))
    }

    /// 終了後に残ったプロセス・前回起動の残存プロセスを、識別情報が一致する場合だけ停止する（明示操作）。
    pub fn run_terminate_leftovers(&self, run_id: &str) -> Result<Value> {
        let ids: Vec<procinfo::ProcessIdentity> = self.db.with(|c| {
            let mut out = vec![];
            for kind in ["leftover", "orphan"] {
                if let Some(s) = c
                    .query_row(
                        "SELECT value_json FROM run_gauges WHERE run_id=?1 AND kind=?2",
                        params![run_id, kind],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?
                {
                    let v: Vec<procinfo::ProcessIdentity> =
                        serde_json::from_str(&s).unwrap_or_default();
                    out.extend(v);
                }
            }
            Ok(out)
        })?;
        let n = Supervisor::terminate_identities(&ids);
        self.db.with(|c| {
            c.execute("DELETE FROM run_gauges WHERE run_id=?1 AND kind IN ('leftover','orphan')", [run_id])?;
            c.execute("UPDATE attention_requests SET state='resolved', resolved_at=?2 WHERE run_id=?1 AND native_request_id IN ('process:leftover','process:orphan') AND state='open'", params![run_id, now_str()])?;
            Ok(())
        })?;
        self.emit("attention", Some(run_id));
        Ok(json!({ "terminated": n, "skipped": ids.len() - n }))
    }

    pub fn attention_dismiss(&self, id: &str) -> Result<()> {
        // 受信箱の表示を消すだけ。CLI側の承認状態は変えない。
        self.db.with(|c| {
            c.execute("UPDATE attention_requests SET state='dismissed', dismissed_at=?2 WHERE id=?1 AND state='open'", params![id, now_str()])?;
            Ok(())
        })?;
        self.emit("attention", None);
        Ok(())
    }

    pub fn attention_list(&self, include_closed: bool) -> Result<Vec<Value>> {
        self.db.with(|c| {
            query_json(
                c,
                "SELECT a.id, a.run_id, a.native_request_id, a.kind, a.state, a.summary, a.turn_id, a.weak, a.created_at, a.resolved_at, a.dismissed_at,
                        r.session_id, r.adapter, r.process_state, s.title AS session_title, t.id AS task_id, t.title AS task_title, p.display_name AS project_name
                 FROM attention_requests a JOIN runs r ON r.id=a.run_id JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 WHERE (?1 OR a.state='open') ORDER BY a.state='open' DESC, CASE a.kind WHEN 'approval' THEN 0 WHEN 'input' THEN 1 WHEN 'error' THEN 2 ELSE 3 END, a.created_at DESC LIMIT 300",
                [include_closed],
            )
        })
    }

    /// 開いている承認・入力の要求を、プロジェクト・CLI で絞って返す（ダッシュボードの「対応待ち」の件数と一覧。DEC-20261212-dashboard-waiting-consistency）。
    /// 件数はこの長さを使うので、件数を切り詰める LIMIT は付けない。
    pub fn attention_open_filtered(
        &self,
        project: Option<&str>,
        adapter: Option<&str>,
    ) -> Result<Vec<Value>> {
        self.db.with(|c| {
            query_json(
                c,
                "SELECT a.id, a.run_id, a.native_request_id, a.kind, a.state, a.summary, a.turn_id, a.weak, a.created_at, a.resolved_at, a.dismissed_at,
                        r.session_id, r.adapter, r.process_state, s.title AS session_title, t.id AS task_id, t.title AS task_title, p.display_name AS project_name
                 FROM attention_requests a JOIN runs r ON r.id=a.run_id JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 WHERE a.state='open' AND a.kind IN ('approval','input') AND (?1 IS NULL OR t.project_id=?1) AND (?2 IS NULL OR r.adapter=?2)
                 ORDER BY CASE a.kind WHEN 'approval' THEN 0 ELSE 1 END, a.created_at DESC",
                params![project, adapter],
            )
        })
    }

    pub fn session_list(&self, filter: &Value) -> Result<Vec<Value>> {
        let task = filter.get("taskId").and_then(Value::as_str);
        let project = filter.get("projectId").and_then(Value::as_str);
        let live_only = filter
            .get("liveOnly")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let run = filter.get("runId").and_then(Value::as_str);
        // エージェント（プロファイル）で起動したセッションだけ（エージェントの経歴。DEC-20261127-agent-icon-and-bio）
        let agent = filter.get("profileId").and_then(Value::as_str);
        // アーカイブしたタスクのセッションを除く（サイドメニュー・作業一覧など。DEC-20261127-archive-instead-of-status）
        let hide_archived = filter
            .get("hideArchived")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // お気に入りのタスクのセッションだけ（サイドメニューの「お気に入り」。DEC-20261205-favorite-tasks）
        let favorite_only = filter
            .get("favoriteOnly")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // 表示中のペインなど、複数runをまとめて取得する（最大64件）
        let run_ids: Option<String> = filter.get("runIds").and_then(Value::as_array).map(|a| {
            let ids: Vec<&str> = a.iter().filter_map(Value::as_str).take(64).collect();
            serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into())
        });
        let limit = filter
            .get("limit")
            .and_then(Value::as_i64)
            .unwrap_or(300)
            .clamp(1, 300);
        // アシスタント（DEC-20261128-assistant-and-proposals）のセッションは、対象を指定したとき・includeAssistant のときだけ含める
        let include_assistant = filter
            .get("includeAssistant")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || task.is_some()
            || project.is_some()
            || run.is_some()
            || run_ids.is_some();
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                "SELECT r.id AS run_id, r.session_id, r.worktree_id, r.unit_id, r.adapter, r.executable_path, r.argv_public_json, r.pid, r.cwd, r.base_ref, r.base_commit,
                        r.process_state, r.activity_state, r.activity_reason, r.activity_source, r.activity_updated_at, r.stop_requested,
                        r.started_at, r.ended_at, r.exit_code, r.exit_signal, r.failure_message, r.model_label, r.integration_json,
                        r.ctx_first_tokens, r.ctx_peak_tokens, r.ctx_compactions, r.ctx_estimate_json,
                        r.parent_run_id,
                        (SELECT COALESCE(ps.title, pt.title) FROM runs pr JOIN sessions ps ON ps.id=pr.session_id JOIN tasks pt ON pt.id=ps.task_id WHERE pr.id=r.parent_run_id) AS parent_label,
                        s.native_session_id, s.task_id, s.account_id, s.title AS session_title, t.title AS task_title, t.objective AS task_objective, t.archived_at AS task_archived_at, t.favorite_at AS task_favorite_at,
                        sf.source_run_id AS forked_from_run_id, sf.source_item_id AS forked_from_item_id,
                        p.id AS project_id, p.display_name AS project_name, p.kind AS project_kind, w.branch AS worktree_branch,
                        json_extract(s.profile_snapshot_json,'$.profileId') AS agent_id, ag.name AS agent_name,
                        json_extract(ag.config_json,'$.icon') AS agent_icon,
                        (SELECT count(*) FROM attention_requests a WHERE a.run_id=r.id AND a.state='open' AND a.kind='approval') AS open_approvals,
                        (SELECT count(*) FROM attention_requests a WHERE a.run_id=r.id AND a.state='open') AS open_attention,
                        (SELECT value_json FROM run_gauges g WHERE g.run_id=r.id AND g.kind='context') AS context_json,
                        (SELECT observed_at FROM run_gauges g WHERE g.run_id=r.id AND g.kind='context') AS context_observed_at,
                        (SELECT value_json FROM run_gauges g WHERE g.run_id=r.id AND g.kind='cli_cost') AS cli_cost_json,
                        (SELECT value_json FROM run_gauges g WHERE g.run_id=r.id AND g.kind IN ('leftover','orphan') LIMIT 1) AS leftover_json,
                        r.capability_snapshot_json AS run_caps_json
                 FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 LEFT JOIN worktrees w ON w.id=r.worktree_id
                 LEFT JOIN profiles ag ON ag.id=json_extract(s.profile_snapshot_json,'$.profileId')
                 LEFT JOIN session_forks sf ON sf.session_id=s.id
                 WHERE (?1 IS NULL OR s.task_id=?1) AND (?2 IS NULL OR p.id=?2) AND (NOT ?3 OR r.process_state IN ('starting','running','stopping')) AND (?4 IS NULL OR r.id=?4)
                   AND (?5 IS NULL OR r.id IN (SELECT value FROM json_each(?5)))
                   AND (NOT ?7 OR t.archived_at IS NULL)
                   AND (?8 IS NULL OR json_extract(s.profile_snapshot_json,'$.profileId')=?8)
                   AND (?9 OR p.kind='normal')
                   AND (NOT ?10 OR t.favorite_at IS NOT NULL)
                 ORDER BY r.process_state IN ('starting','running','stopping') DESC, open_approvals DESC, r.started_at DESC LIMIT ?6",
                params![task, project, live_only, run, run_ids, limit, hide_archived, agent, include_assistant, favorite_only],
            )
        })?;
        let mut unit_cache: std::collections::HashMap<String, (String, Option<String>)> =
            Default::default();
        let mut unit_now: std::collections::HashMap<String, Option<String>> = Default::default();
        // runを指定した少数の取得（ワークスペースのペイン）
        let few = run.is_some() || run_ids.is_some();
        for r in rows.iter_mut() {
            let rid = r["runId"].as_str().unwrap_or("").to_string();
            r["usage"] = self.run_usage(&rid).unwrap_or(Value::Null);
            r["attached"] = json!(self.supervisor.is_live(&rid));
            // 画面が使える機能。CLI の名前ではなく、起動時に記録した能力で決める（DEC-20261212-feature-based-ui）
            let caps = r
                .as_object_mut()
                .and_then(|m| m.remove("runCaps"))
                .unwrap_or(Value::Null);
            let adapter = r["adapter"]
                .as_str()
                .and_then(Adapter::parse)
                .unwrap_or(Adapter::ClaudeCode);
            r["features"] = json!(crate::domain::run_features::run_features(
                adapter,
                &caps,
                r["nativeSessionId"].as_str().is_some_and(|s| !s.is_empty()),
            ));
            // ブランチは起動後に変わりうる（エージェントや人が git switch する）。稼働中か、表示中のペインに限って
            // 今のブランチを読む（DEC-20261205-show-branch-and-folder）。記録と違えば記録を branchRecorded に入れる。
            // 既存フォルダで起動したrunは記録がないため、今のブランチだけを出す
            let live = matches!(
                r["processState"].as_str(),
                Some("starting" | "running" | "stopping")
            );
            let read_now = live || few;
            let cwd = PathBuf::from(r["cwd"].as_str().unwrap_or(""));
            let (shown, recorded) = if let Some(uid) = r["unitId"].as_str().map(str::to_string) {
                // テーマ：テーマ名と各リポジトリのブランチの要約
                let (slug, summary) = unit_cache
                    .entry(uid.clone())
                    .or_insert_with(|| self.unit_summary(&uid).unwrap_or_default())
                    .clone();
                r["unitSlug"] = json!(slug);
                let now = if read_now {
                    unit_now
                        .entry(uid.clone())
                        .or_insert_with(|| self.unit_branch_now(&uid))
                        .clone()
                } else {
                    None
                };
                crate::domain::workspace_unit::branch_shown(summary.as_deref(), now.as_deref())
            } else {
                let recorded = r["worktreeBranch"].as_str().map(str::to_string);
                let now = match &self.git {
                    Some(g) if read_now => g.branch(&cwd),
                    _ => None,
                };
                crate::domain::workspace_unit::branch_shown(recorded.as_deref(), now.as_deref())
            };
            r["branch"] = json!(shown);
            if let Some(rec) = recorded {
                r["branchRecorded"] = json!(rec);
            }
        }
        Ok(rows)
    }

    /// 1つの run が使える機能（DEC-20261212-feature-based-ui）。起動時に記録した能力と会話の ID から決める
    pub(crate) fn run_features_of(
        &self,
        run_id: &str,
    ) -> Result<crate::domain::run_features::RunFeatures> {
        let (adapter, caps, native): (String, Option<String>, Option<String>) =
            self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT r.adapter, r.capability_snapshot_json, s.native_session_id FROM runs r JOIN sessions s ON s.id=r.session_id WHERE r.id=?1",
                    [run_id],
                    |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?)),
                )?)
            })?;
        let caps: Value = caps
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        Ok(crate::domain::run_features::run_features(
            Adapter::parse(&adapter).unwrap_or(Adapter::ClaudeCode),
            &caps,
            native.is_some_and(|s| !s.is_empty()),
        ))
    }

    /// エージェント（セッション）に名前を付ける。空なら名前を外す（表示はタスク名に戻る）。
    /// 起動中のCLIには何も送らない（yoke内の表示名）。
    pub fn session_rename(&self, session_id: &str, name: &str) -> Result<Value> {
        let name = normalize_session_name(name)?;
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE sessions SET title=?2 WHERE id=?1",
                params![session_id, name],
            )?)
        })?;
        if n == 0 {
            return Err(AppError::not_found(tr!(
                "セッションが見つかりません",
                "Session not found"
            )));
        }
        self.emit("sessions", Some(session_id));
        Ok(json!({ "sessionId": session_id, "title": name }))
    }

    pub fn session_get(&self, session_id: &str) -> Result<Value> {
        let mut s = self
            .db
            .with(|c| {
                query_one_json(
                    c,
                    "SELECT s.id, s.task_id, s.adapter, s.account_id, s.native_session_id, s.profile_snapshot_json, s.title, s.created_at, t.title AS task_title
                     FROM sessions s JOIN tasks t ON t.id=s.task_id WHERE s.id=?1",
                    [session_id],
                )
            })?
            .ok_or_else(|| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))?;
        s["runs"] = json!(
            self.session_list(&json!({ "taskId": s["taskId"] }))?
                .into_iter()
                .filter(|r| r["sessionId"] == session_id)
                .collect::<Vec<_>>()
        );
        s["canResume"] = json!(s["adapter"] == "claude_code" && s["nativeSessionId"].is_string());
        s["activity"] = json!(self.db.with(|c| query_json(
            c,
            "SELECT o.event_type, o.observed_at, o.normalized_json FROM observations o JOIN runs r ON r.id=o.run_id
             WHERE r.session_id=?1 AND o.event_type IN ('activity.changed','process.started','process.exited','skill.invoked') ORDER BY o.observed_at DESC LIMIT 100",
            [session_id]
        ))?);
        Ok(s)
    }

    /// アプリ再起動後：所有権を証明できないrunはlostにする。PIDが存在するだけで再接続したと見なさない。他PIDをkillしない。
    pub(crate) fn recover_after_restart(&self) -> Result<()> {
        let rows: Vec<(String, Option<String>)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id, process_identity_json FROM runs WHERE process_state IN ('starting','running','stopping')")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let now_s = now_str();
        for (id, ident) in rows {
            let ident: Option<procinfo::ProcessIdentity> =
                ident.and_then(|s| serde_json::from_str(&s).ok());
            let alive = ident.as_ref().is_some_and(procinfo::same_process_alive);
            self.db.tx(|tx| {
                tx.execute(
                    &format!(
"UPDATE runs SET process_state='lost', activity_state='unknown', activity_reason='{}', activity_updated_at=?2, ended_at=COALESCE(ended_at, ?2) WHERE id=?1",
 tr!("アプリ再起動により管理が途切れました", "Lost track because the app restarted")
),
                    params![id, now_s],
                )?;
                tx.execute("UPDATE attention_requests SET state='stale', resolved_at=?2 WHERE run_id=?1 AND state='open'", params![id, now_s])?;
                super::interrupted::mark_interrupted(tx, &id, super::interrupted::InterruptedBy::Lost)?;
                if alive {
                    tx.execute(
                        "INSERT INTO run_gauges(run_id, kind, value_json, source, observed_at) VALUES(?1,'orphan',?2,'host',?3)
                         ON CONFLICT(run_id, kind) DO UPDATE SET value_json=excluded.value_json",
                        params![id, serde_json::to_string(&vec![ident.clone().unwrap()])?, now_s],
                    )?;
                    tx.execute(
                        "INSERT OR IGNORE INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,'process:orphan','error','open',?3,?4)",
                        params![new_id("att"), id, trf!("前回起動したプロセス（PID {}）がまだ動いています。yokeからは操作できません", "A process started earlier (PID {}) is still running. It can't be controlled from yoke", ident.as_ref().map(|i| i.pid).unwrap_or(0)), now_s],
                    )?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// 残ったプロセスがすべて消えていたら、その警告を解決済みにする。1つでも残る・確かめられないなら何もしない。
    pub(crate) fn sweep_gone_leftovers(&self) -> Result<()> {
        let rows: Vec<(String, String, String)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT run_id, kind, value_json FROM run_gauges WHERE kind IN ('leftover','orphan')")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        for (run_id, kind, value) in rows {
            let Ok(ids) = serde_json::from_str::<Vec<procinfo::ProcessIdentity>>(&value) else {
                continue;
            };
            if !ids.iter().all(procinfo::confirmed_gone) {
                continue;
            }
            self.db.tx(|tx| {
                tx.execute(
                    "DELETE FROM run_gauges WHERE run_id=?1 AND kind=?2 AND value_json=?3",
                    params![run_id, kind, value],
                )?;
                tx.execute(
                    "UPDATE attention_requests SET state='resolved', resolved_at=?3 WHERE run_id=?1 AND native_request_id=?2 AND state='open'",
                    params![run_id, format!("process:{kind}"), now_str()],
                )?;
                Ok(())
            })?;
            self.emit("attention", Some(&run_id));
        }
        Ok(())
    }

    /// アプリ終了時：稼働中runを停止操作として記録してから、中断→猶予→終了で止める。
    pub fn stop_all_for_quit(&self, timeout: Duration) {
        for id in self.supervisor.live_runs() {
            // シェルは端末を閉じる操作で止める（対話シェルはSIGINT/SIGTERMを無視する）
            if self.is_shell(&id) {
                if let Some(s) = self.shells.lock().get_mut(&id) {
                    s.close_requested = true;
                }
                let _ = self
                    .supervisor
                    .stop(&id, crate::adapters::pty::StopMode::Hangup);
                continue;
            }
            let _ = self.db.with(|c| {
                let n = c.execute("UPDATE runs SET stop_requested=1, process_state='stopping' WHERE id=?1 AND process_state IN ('starting','running')", [&id])?;
                // ユーザーが先に停止していたもの（stopping）には付けない（DEC-20261201-resume-interrupted-sessions）
                if n > 0 {
                    super::interrupted::mark_interrupted(c, &id, super::interrupted::InterruptedBy::Quit)?;
                }
                Ok(())
            });
        }
        self.supervisor.stop_all(timeout);
    }

    /// 稼働中のAIのセッション（シェル・エディタは含めない）。詳細を読めないものも省かない。
    pub fn live_run_summaries(&self) -> Vec<Value> {
        self.supervisor
            .live_runs()
            .into_iter()
            .filter(|id| !self.is_shell(id))
            .map(|id| {
                let ctx = self.run_ctx(&id).ok();
                json!({
                    "runId": id,
                    "label": ctx.as_ref().map(|c| c.task_title.clone()),
                    "adapter": ctx.as_ref().map(|c| c.adapter.as_str()),
                })
            })
            .collect()
    }

    /// 終了すると失われるもの（DEC-20261129-quit-confirmation）：稼働中のAIのセッション、未保存のあるエディタ、コマンド実行中のシェル。
    /// 状態を確かめられないものは含める。待機中のシェル・未保存のないエディタは含めない。
    /// nvimへ問い合わせるため、応答がないと時間がかかる（メインスレッドから呼ばない）。
    pub fn quit_blockers(&self) -> Vec<Value> {
        let mut out: Vec<Value> = self
            .live_run_summaries()
            .into_iter()
            .map(|mut r| {
                r["kind"] = json!("session");
                r["id"] = r["runId"].take();
                r
            })
            .collect();
        out.extend(self.busy_shell_summaries());
        out
    }

    /// コンテキストパックを、明示的に選んだ稼働中のrunへbracketed pasteで送る（自動送信しない）。
    /// タスクの目的（依頼文）を端末へ貼り付ける。bracketed pasteで送り、Enterは送らない（送信はユーザーの操作）。
    /// 本文はrendererから受け取らず、DBのタスクから読む。
    pub fn session_paste_objective(&self, run_id: &str) -> Result<Value> {
        let objective: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT t.objective FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=?1",
                [run_id],
                |r| r.get::<_, String>(0),
            )
            .ok())
        })?;
        let objective = objective.ok_or_else(|| {
            AppError::not_found(tr!("セッションが見つかりません", "Session not found"))
        })?;
        let text = paste_safe_text(&objective);
        if text.is_empty() {
            return Err(AppError::validation(tr!(
                "タスクの目的が空です。タスク詳細で入力してください",
                "The task's request is empty. Enter it in the task details"
            )));
        }
        self.send_text_to_run(run_id, &text)?;
        Ok(json!({ "sent": true, "chars": text.chars().count() }))
    }

    pub fn send_text_to_run(&self, run_id: &str, text: &str) -> Result<()> {
        if text.is_empty() {
            return Err(AppError::validation(tr!(
                "送信する内容がありません",
                "Nothing to send"
            )));
        }
        let bytes = text.replace("\x1b[201~", "").into_bytes();
        let mut framed = b"\x1b[200~".to_vec();
        framed.extend_from_slice(&bytes);
        framed.extend_from_slice(b"\x1b[201~");
        for chunk in framed.chunks(crate::adapters::pty::MAX_INPUT_CHUNK) {
            self.session_input(run_id, chunk)?;
        }
        Ok(())
    }
}

/// 端末へ貼り付ける文字列：前後の空白を除き、改行・タブ以外の制御文字（エスケープシーケンスの開始等）を取り除く。
pub fn paste_safe_text(s: &str) -> String {
    initial_prompt::clean_text(s)
}

fn process_otel_keys() -> Vec<String> {
    std::env::vars()
        .map(|(k, _)| k)
        .filter(|k| {
            k.starts_with("OTEL_EXPORTER")
                || k == "OTEL_METRICS_EXPORTER"
                || k == "OTEL_LOGS_EXPORTER"
                || k == "CLAUDE_CODE_ENABLE_TELEMETRY"
        })
        .collect()
}

/// 秘密値や長い本文を含まない、表示・保存用の引数。
fn instructions_chars(cfg: &ProfileConfig) -> usize {
    cfg.instructions_text().map_or(0, |t| t.chars().count())
}

fn public_argv(
    adapter: Adapter,
    cfg: &ProfileConfig,
    resume: Option<&str>,
    has_settings: bool,
    instr_chars: usize,
    pack_chars: usize,
    tools: usize,
    context_isolated: bool,
    skills: usize,
    prompt_chars: usize,
    guide: bool,
    launch_args: &[String],
) -> Vec<String> {
    let mut v = vec![probe::exe_name(adapter).to_string()];
    if let Some(m) = &cfg.model {
        v.push("--model".into());
        v.push(m.clone());
    }
    if let Some(r) = resume {
        v.push("--resume".into());
        v.push(r.into());
    }
    if has_settings {
        v.push("--settings".into());
        v.push(
            tr!(
                "<yoke連携の一時設定>",
                "<temporary yoke integration settings>"
            )
            .into(),
        );
    }
    if instr_chars > 0 || pack_chars > 0 || tools > 0 || guide {
        let mut parts = vec![];
        if instr_chars > 0 {
            parts.push(trf!(
                "役割の指示 {instr_chars}文字",
                "role instructions, {instr_chars} characters"
            ));
        }
        if pack_chars > 0 {
            parts.push(trf!(
                "選択した知識 {pack_chars}文字",
                "selected knowledge, {pack_chars} characters"
            ));
        }
        if tools > 0 {
            parts.push(trf!("ツール {tools}件", "tools: {tools}"));
        }
        if guide {
            parts.push(tr!("作業場所の案内", "working place guide").to_string());
        }
        let label = format!("<{}>", parts.join(tr!("・", ", ")));
        match adapter {
            Adapter::ClaudeCode => {
                v.push("--append-system-prompt".into());
                v.push(label);
            }
            Adapter::Codex => {
                v.push("-c".into());
                v.push(format!("developer_instructions={label}"));
            }
        }
    }
    if context_isolated {
        let a = profile::claude_context_args(&cfg.cli_context);
        v.extend(
            a.into_iter()
                .map(|x| if x.is_empty() { "\"\"".into() } else { x }),
        );
    }
    if skills > 0 {
        v.push(probe::CLAUDE_PLUGIN_DIR.into());
        v.push(trf!(
            "<エージェントのスキル {skills}件>",
            "<agent skills: {skills}>"
        ));
    }
    // yoke が足す起動の引数（自動で圧縮する量など。DEC-20261205-auto-compact-threshold）
    v.extend(launch_args.iter().cloned());
    v.extend(cfg.extra_argv.iter().cloned());
    if prompt_chars > 0 {
        v.push("--".into());
        v.push(initial_prompt::public_label(prompt_chars));
    }
    v
}

impl Core {
    /// 作業場所の案内の対象（DEC-20261203-try-on-main-clone）。設定でオフ・Gitのリポジトリがない場所では None。
    /// target は yoke-cli に渡す対象（起動時は `run:<ID>`）。
    /// 作業の計画の雛形を置く（DEC-20261212-live-work-plan。プレイブックの段は DEC-20261216-playbooks）。すでにあれば触らない（AI と人が書いたものを上書きしない）。
    /// 置けなくても起動は止めない（AI が自分で作れる）。
    fn ensure_work_plan(&self, root: &Path, task_id: &str) {
        let file = root.join(work_plan::file_rel(task_id));
        if file.exists() {
            return;
        }
        let (title, objective): (String, String) = self
            .db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT title, objective FROM tasks WHERE id=?1",
                    [task_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .unwrap_or_default())
            })
            .unwrap_or_default();
        // プレイブックを写したタスクは、段を Next に入れる（DEC-20261216-playbooks）
        let seed = self
            .task_playbook(task_id)
            .map(|p| crate::domain::playbook::plan_seed(&p));
        let text = work_plan::skeleton_with(&title, &objective, seed.as_ref());
        let ok = file
            .parent()
            .map(|d| std::fs::create_dir_all(d).is_ok())
            .unwrap_or(false)
            && crate::adapters::fsx::atomic_write(
                &file,
                text.as_bytes(),
                &crate::adapters::fsx::Expected::Absent,
            )
            .is_ok();
        if !ok {
            log::warn!(
                "work plan skeleton not written: {}",
                crate::util::display_path(&file)
            );
        }
    }

    pub(crate) fn workspace_place(
        &self,
        project_id: &str,
        cwd: &Path,
        unit_id: Option<&str>,
        worktree_id: Option<&str>,
        target: &str,
    ) -> Option<Place> {
        if !self.setting_bool("workspaceGuide", true) {
            return None;
        }
        let g = self.git.as_ref()?;
        let display = crate::util::display_path(cwd);
        if let Some(uid) = unit_id {
            let repos = self
                .unit_repo_rows(uid)
                .ok()?
                .into_iter()
                .map(|r| r.folder)
                .collect();
            return Some(Place::WorkFolder {
                display,
                target: target.into(),
                repos,
            });
        }
        if worktree_id.is_some() {
            return Some(Place::WorkFolder {
                display,
                target: target.into(),
                repos: vec![],
            });
        }
        let rows = self.project_repo_rows(project_id).unwrap_or_default();
        let label_of = |top: &Path| {
            let c = std::fs::canonicalize(top).unwrap_or_else(|_| top.to_path_buf());
            rows.iter()
                .find(|r| std::fs::canonicalize(&r.path).ok().as_deref() == Some(c.as_path()))
                .map(|r| r.label.clone())
        };
        match g.toplevel(cwd) {
            Some(top) => {
                let c = std::fs::canonicalize(&top).unwrap_or_else(|_| top.clone());
                let main = g
                    .main_worktree(&top)
                    .map(|m| std::fs::canonicalize(&m).unwrap_or(m));
                if main.is_some_and(|m| m != c) {
                    // プロジェクトとして登録した worktree など
                    return Some(Place::WorkFolder {
                        display,
                        target: target.into(),
                        repos: vec![],
                    });
                }
                Some(Place::MainClone {
                    display,
                    branch: g.branch(&top),
                    project_id: project_id.into(),
                    repos: label_of(&top).into_iter().collect(),
                })
            }
            // Gitではない基準フォルダ：中のリポジトリは本線のクローン
            None if !rows.is_empty() => Some(Place::MainClone {
                display,
                branch: None,
                project_id: project_id.into(),
                repos: rows.iter().map(|r| r.label.clone()).collect(),
            }),
            None => None,
        }
    }
}

#[cfg(test)]
mod paste_tests {
    use super::paste_safe_text;

    #[test]
    fn paste_text_keeps_newlines_and_drops_control_sequences() {
        assert_eq!(
            paste_safe_text("  修正して\r\n\x1b[201~テスト\t1\x07 "),
            "修正して\n[201~テスト\t1"
        );
        assert_eq!(paste_safe_text(" \n\t "), "");
    }
}
