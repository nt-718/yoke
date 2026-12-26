//! yoke-cli（制御ソケット）のメソッド表（docs/15-cli-control-plan.md）。
//! 各メソッドは画面（Tauriコマンド）と同じ Core の関数を呼ぶ。ここで扱うのは、許可レベル・呼び出し元の識別・
//! run からの act の確認・上限・監査記録と、CLI向けのまとめ（エージェントのファイル形式・待機・会話の末尾）。
//!
//! 呼び出し元の識別は run に渡したトークン（YOKE_CONTROL_TOKEN）の自己申告まで。権限の根拠はソケットの0600。

use super::{Core, query_json};
use crate::adapters::control::ControlHandler;
use crate::adapters::pty::StopMode;
use crate::domain::activity;
use crate::domain::agent_file::{self, AgentFile};
use crate::domain::profile::{self, ProfileConfig};
use crate::domain::skill_check::parse_skill_md;
use crate::domain::textdiff::{LineDiff, line_diff};
use crate::domain::types::{ActivityState, Adapter};
use crate::error::{AppError, ErrorCode, Result};
use crate::util::{display_path, new_id, now_str, truncate};
use parking_lot::Mutex;
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::Weak;
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// 読むだけ
    Read,
    /// yokeのデータ・表示を変える
    Write,
    /// CLIのプロセスを起動・入力・停止する、yokeの外（CLIのスキルのフォルダ・設定・登録した原本）へ書き込む、
    /// 後のセッションの権限・指示を変える（エージェントの設定・ルール。DEC-20261129-confirm-agent-rule-changes）、
    /// yokeが扱うフォルダを増やす（プロジェクト・リポジトリの追加。DEC-20261129-assistant-add-project/DEC-20261129-assistant-open-and-read）、
    /// またはシェル・エディタ・外部アプリを開く（DEC-20261129-assistant-open-and-read）
    /// （run からは画面の確認が要る）
    Act,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Level::Read => "read",
            Level::Write => "write",
            Level::Act => "act",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    /// トークンなし（人が端末から）
    Human,
    /// yokeが起動したrunから（YOKE_CONTROL_TOKEN）
    Run(String),
}

type Handler = fn(&Core, &Caller, &Value) -> Result<Value>;

pub struct Method {
    pub name: &'static str,
    pub level: Level,
    call: Handler,
}

const fn m(name: &'static str, level: Level, call: Handler) -> Method {
    Method { name, level, call }
}

/// 同時に稼働できるセッション（runから起動するとき）
pub const MAX_LIVE_RUNS: usize = 8;
/// runから起動できる親子の段数（人が起動したrunが0段目）
pub const MAX_LAUNCH_DEPTH: i64 = 2;
/// runからの act の回数（1分あたり）
pub const MAX_ACTS_PER_MINUTE: usize = 20;
/// runからの act を画面で確認する待ち時間
pub const CONFIRM_TIMEOUT: Duration = Duration::from_secs(300);
/// session wait の上限
pub const WAIT_MAX_SECS: u64 = 3600;
const WAIT_DEFAULT_SECS: u64 = 600;
fn quota_note() -> &'static str {
    tr!(
        "CLI（Claude Code / Codex）の利用枠を使います",
        "Uses the CLI's (Claude Code / Codex) usage limits"
    )
}
/// runからの act を確認なしで許可するエージェント（プロファイルID）の設定キー
pub const ALLOWED_AGENTS_KEY: &str = "controlActAllowedAgents";
/// runから「開くだけ」の操作を確認なしで許可するエージェントの設定キー（DEC-20261129-assistant-open-and-read）。
/// 起動・送信などの許可とは分ける（シェルを開く許可で、セッションの起動まで許可しない）
pub const ALLOWED_OPEN_AGENTS_KEY: &str = "controlOpenAllowedAgents";

/// 開くだけの操作（シェル・エディタのペイン、外部アプリ）
const OPEN_METHODS: &[&str] = &["shell_open", "editor_open", "app_open"];

/// 「以後確認しない」にしたエージェントからでも毎回確認する操作
/// （エージェントが自分の権限や指示を変えたり、扱えるフォルダを広げたりできないように）
const ALWAYS_CONFIRM: &[&str] = &[
    "agent_import",
    "agent_archive",
    "agent_restore",
    "knowledge_import",
    "tool_register",
    "tool_update",
    "tool_archive",
    "tool_restore",
    "project_add",
    "project_add_repos",
];
/// 確認の画面に出す差分の上限。これを超えるものはrunからは受け付けない（見えない変更を許可させない）
const CONFIRM_DIFF_LINES: usize = 3000;

pub static METHODS: &[Method] = &[
    m("status", Level::Read, status),
    m("agent_list", Level::Read, agent_list),
    m("agent_get", Level::Read, agent_get),
    // スキル・必要なときだけの知識が呼ばれた回数（DEC-20261205-unused-skill-notice）
    m("agent_usage", Level::Read, agent_usage),
    m("agent_export", Level::Read, agent_export),
    // 後のセッションの権限・指示を変えるもの。runからは毎回画面で確認する（DEC-20261129-confirm-agent-rule-changes）
    m("agent_import", Level::Act, agent_import),
    m("agent_archive", Level::Act, agent_archive),
    m("agent_restore", Level::Act, agent_restore),
    m("project_list", Level::Read, project_list),
    m("project_get", Level::Read, project_get),
    m("project_places", Level::Read, project_places),
    m("project_inspect", Level::Read, project_inspect),
    m("project_add", Level::Act, project_add),
    m("project_add_repos", Level::Act, project_add_repos),
    // エージェントの権限を緩める引数があるときだけ、runからは確認する（DEC-20261129-assistant-open-and-read）
    m("project_update", Level::Write, project_update),
    // 作業フォルダ・Git（読むだけ。DEC-20261129-assistant-open-and-read）
    m("unit_list", Level::Read, unit_list),
    m("unit_get", Level::Read, unit_get),
    m("worktree_list", Level::Read, worktree_list),
    m("git_state", Level::Read, git_state),
    m("git_changes", Level::Read, git_changes),
    m("git_diff", Level::Read, git_diff),
    m("git_log", Level::Read, git_log),
    m("git_branches", Level::Read, git_branches),
    // 本線で試す（DEC-20261203-try-on-main-clone）。本線のクローンのファイルを切り替えるので、runからは画面で確認する
    m("main_test_status", Level::Read, main_test_status),
    m("main_test_start", Level::Act, main_test_start),
    m("main_test_end", Level::Act, main_test_end),
    // 開くだけ（DEC-20261129-assistant-open-and-read）。シェルへの入力・終了の口は持たない
    m("shell_list", Level::Read, shell_list),
    m("shell_open", Level::Act, shell_open),
    m("editor_open", Level::Act, editor_open),
    m("app_list", Level::Read, app_list),
    m("app_open", Level::Act, app_open),
    m("task_list", Level::Read, task_list),
    m("task_get", Level::Read, task_get),
    m("task_create", Level::Write, task_create),
    m("task_update", Level::Write, task_update),
    m("task_archive", Level::Write, task_archive),
    m("task_set_favorite", Level::Write, task_set_favorite),
    // チャットのブックマーク（DEC-20261218-chat-bookmarks）。yoke の中の印だけで、会話ログは変えない
    m("bookmark_list", Level::Read, bookmark_list),
    m("bookmark_add", Level::Write, bookmark_add),
    m("bookmark_remove", Level::Write, bookmark_remove),
    m("knowledge_list", Level::Read, knowledge_list),
    m("knowledge_get", Level::Read, knowledge_get),
    m("knowledge_import", Level::Act, knowledge_import),
    // 後のセッションの指示に入る文（用途・呼び方）と場所。runからは毎回画面で確認する（DEC-20261202-tools-and-library）
    m("tool_list", Level::Read, tool_list),
    m("tool_get", Level::Read, tool_get),
    m("tool_register", Level::Act, tool_register),
    m("tool_update", Level::Act, tool_update),
    m("tool_archive", Level::Act, tool_archive),
    m("tool_restore", Level::Act, tool_restore),
    // プレイブック（DEC-20261216-playbooks）。頼むことと段は後のセッションの計画に入るので、作成・変更は画面だけ
    m("playbook_list", Level::Read, playbook_list),
    m("playbook_get", Level::Read, playbook_get),
    m("skill_list", Level::Read, skill_list),
    m("skill_install_bundled", Level::Write, skill_install_bundled),
    m("skill_get", Level::Read, skill_get),
    m("skill_file_read", Level::Read, skill_file_read),
    m("skill_source_list", Level::Read, skill_source_list),
    m(
        "skill_source_candidates",
        Level::Read,
        skill_source_candidates,
    ),
    m("skill_source_add", Level::Write, skill_source_add),
    m("skill_source_remove", Level::Write, skill_source_remove),
    m("skill_scan", Level::Write, skill_scan),
    m("skill_create", Level::Write, skill_create),
    m("skill_duplicate", Level::Write, skill_duplicate),
    m("skill_validate", Level::Write, skill_validate),
    // 計画（プレビュー）は書き込まない。適用は Act（runからは画面で確認）
    m("skill_deploy_plan", Level::Read, skill_deploy_plan),
    m("skill_deploy_apply", Level::Act, skill_deploy_apply),
    m("skill_undeploy", Level::Act, skill_undeploy),
    m("skill_toggle_plan", Level::Read, skill_toggle_plan),
    m("skill_toggle_apply", Level::Act, skill_toggle_apply),
    m("skill_save_file", Level::Act, skill_save_file),
    // 一覧から外す・戻す（DEC-20261208-archive-skills）。後のセッションに渡るスキルが変わるので、runからは画面で確認する
    m("skill_archive", Level::Act, skill_archive),
    m("skill_restore", Level::Act, skill_restore),
    // 設定：モデルの既定（DEC-20261128-default-model）
    m("default_model_get", Level::Read, default_model_get),
    m("default_model_set", Level::Write, default_model_set),
    m("session_list", Level::Read, session_list),
    m("session_get", Level::Read, session_get),
    m("session_plan", Level::Read, session_plan),
    m("session_launch", Level::Act, session_launch),
    m("session_resume", Level::Act, session_resume),
    // 途切れたセッション（DEC-20261201-resume-interrupted-sessions）
    m("session_interrupted", Level::Read, session_interrupted),
    m(
        "session_resume_interrupted",
        Level::Act,
        session_resume_interrupted,
    ),
    // 指示ファイルの診断（DEC-20261205-instruction-file-diagnosis）。直すのは CLI が読むファイルへの書き込みなので act（run からは画面で確認）
    m("context_check", Level::Read, context_check),
    m("context_fix_plan", Level::Read, context_fix_plan),
    m("context_fix_apply", Level::Act, context_fix_apply),
    // 振り返り（DEC-20261205-context-review。読むだけ）
    m("session_context", Level::Read, session_context),
    m("context_recent", Level::Read, context_recent),
    // 会話ログからコンテキストの推移を分析（DEC-20261212-context-trend-analysis。読むだけ）
    m(
        "session_context_analysis",
        Level::Read,
        session_context_analysis,
    ),
    // 新しいセッションで続ける（DEC-20261205-continue-in-new-session）：引き継ぎメモを作るだけ（起動・停止は session_plan/launch/stop）
    m("session_handoff_draft", Level::Read, session_handoff_draft),
    m("session_fork_draft", Level::Read, session_fork_draft),
    m("session_rename", Level::Write, session_rename),
    m("session_send", Level::Act, session_send),
    m("session_stop", Level::Act, session_stop),
    m("session_wait", Level::Read, session_wait),
    m("session_tail", Level::Read, session_tail),
    m("attention_list", Level::Read, attention_list),
    m("usage_summary", Level::Read, usage_summary),
    m("workspace_open", Level::Write, workspace_open),
    m("workspace_arrange", Level::Write, workspace_arrange),
    m("screen_get", Level::Read, screen_get),
    m("screen_open", Level::Write, screen_open),
    m("screen_file", Level::Write, screen_file),
    m("screen_changes", Level::Write, screen_changes),
    m("screen_issue", Level::Write, screen_issue),
    m("screen_new_work", Level::Write, screen_new_work),
    m("screen_launch", Level::Write, screen_launch),
    m("screen_pane", Level::Write, screen_pane),
    // 課題（取得だけ。DEC-20261127-issues-in-app）
    m("issue_sources", Level::Read, issue_sources),
    m("issue_list", Level::Read, issue_list),
    m("issue_get", Level::Read, issue_get),
    // 管理実行（DEC-20261226-task-orchestration）。親と担当の run だけ。開始・停止・承認は画面だけ
    m("execution_get", Level::Read, execution_get),
    m("execution_wait", Level::Read, execution_wait),
    m("execution_read", Level::Read, execution_read),
    m("execution_propose", Level::Write, execution_propose),
    m("execution_skip", Level::Write, execution_skip),
    m("execution_delegate", Level::Act, execution_delegate),
    m("execution_submit", Level::Write, execution_submit),
    m(
        "execution_request_completion",
        Level::Write,
        execution_request_completion,
    ),
    // 変更案（DEC-20261128-assistant-and-proposals）。作るところまで。反映・却下は画面で人が行う（ソケットに口はない）
    m("work_propose", Level::Write, work_propose),
    m("launch_propose", Level::Write, launch_propose),
    m("memory_propose", Level::Write, memory_propose),
    m("proposal_list", Level::Read, proposal_list),
    m("proposal_get", Level::Read, proposal_get),
    m("proposal_wait", Level::Read, proposal_wait),
];

/// 取り込むエージェント（保存前）
struct AgentImport {
    file: AgentFile,
    /// 同じ名前のエージェント（ID・版・今の設定）
    existing: Option<(String, i64, ProfileConfig)>,
    cfg: ProfileConfig,
}

/// 確認の画面に出す内容。確認の前後で同じかどうかも比べる。
#[derive(Default, PartialEq)]
struct ActPreview {
    diff: Option<LineDiff>,
    /// 権限に関わる引数の注意（severity・message）
    warnings: Vec<Value>,
    /// 対象のIDと版（前後の比較だけに使う）
    target: Option<String>,
    /// 内容の内訳（見出しと値）
    details: Vec<(String, String)>,
}

impl ActPreview {
    /// 権限を緩める引数がある
    fn loosens(&self) -> bool {
        self.warnings.iter().any(|w| w["severity"] == "warning")
    }
}

/// 「以後確認しない」を記憶する設定
fn remember_key(method: &str) -> &'static str {
    if OPEN_METHODS.contains(&method) {
        ALLOWED_OPEN_AGENTS_KEY
    } else {
        ALLOWED_AGENTS_KEY
    }
}

fn permission_values(cfg: &ProfileConfig) -> Vec<Value> {
    profile::permission_issues(cfg)
        .iter()
        .map(|i| json!(i))
        .collect()
}

struct Pending {
    info: Value,
    tx: crossbeam_channel::Sender<bool>,
}

/// 制御ソケットの実行時の状態（DBには保存しない）。
#[derive(Default)]
pub(crate) struct ControlState {
    /// YOKE_CONTROL_TOKEN → run ID（runの終了で失効）
    tokens: Mutex<HashMap<String, String>>,
    /// runからの act の確認待ち
    pending: Mutex<HashMap<String, Pending>>,
    /// runごとの act の時刻（1分あたりの上限）
    acts: Mutex<HashMap<String, VecDeque<Instant>>>,
    /// 画面の操作（DEC-20261129-assistant-screen-control）
    pub(super) screen: super::screen::ScreenState,
}

/// ソケットの受け口からCoreへ（終了したCoreを保持し続けない）。
pub(crate) struct ControlBridge(pub Weak<Core>);

impl ControlHandler for ControlBridge {
    fn call(&self, token: Option<&str>, method: &str, params: &Value) -> Result<Value> {
        let core = self.0.upgrade().ok_or_else(|| {
            AppError::conflict(tr!("yokeを終了しています", "yoke is quitting")).retryable()
        })?;
        core.control_call(token, method, params)
    }
}

// ---- 引数 ----

fn obj(p: &Value) -> Value {
    if p.is_object() { p.clone() } else { json!({}) }
}

fn req_str<'a>(p: &'a Value, key: &str) -> Result<&'a str> {
    p.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::validation(trf!("{key} を指定してください", "Specify {key}")))
}

fn opt_str<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn with_quota_note(mut v: Value) -> Value {
    if v.is_object() {
        v["usesCliQuota"] = json!(true);
        v["note"] = json!(quota_note());
    }
    v
}

// ---- メソッド ----

fn status(c: &Core, caller: &Caller, _: &Value) -> Result<Value> {
    let caller_json = match caller {
        Caller::Human => json!({ "kind": "human" }),
        Caller::Run(run_id) => {
            let ctx = c.run_ctx(run_id)?;
            let (agent_id, agent_name) = c.run_agent(run_id)?;
            json!({ "kind": "run", "runId": run_id, "taskTitle": ctx.task_title, "agentId": agent_id, "agentName": agent_name })
        }
    };
    Ok(json!({
        "app": "yoke",
        "version": c.app_version,
        "mode": c.mode,
        "dataDir": display_path(&c.paths.root),
        "socket": c.control_socket_path().map(|p| display_path(&p)),
        "liveRuns": c.live_cli_runs(),
        "caller": caller_json,
        "limits": { "maxLiveRuns": MAX_LIVE_RUNS, "maxLaunchDepth": MAX_LAUNCH_DEPTH, "maxActsPerMinute": MAX_ACTS_PER_MINUTE, "confirmTimeoutSec": CONFIRM_TIMEOUT.as_secs() },
        "methods": METHODS.iter().map(|m| json!({ "name": m.name, "level": m.level })).collect::<Vec<_>>(),
    }))
}

mod agents;
use agents::*;
mod projects;
use projects::*;
mod workspace;
use workspace::*;
mod tasks;
use tasks::*;
mod library;
use library::*;
mod sessions;
use sessions::*;
mod screen;
use screen::*;
mod proposals;
use proposals::*;
mod executions;
use executions::*;
mod describe;
mod preview;
mod runs;
/// 監査記録の対象（IDや名前）。本文・依頼文は記録しない。
pub(crate) fn audit_target(p: &Value) -> Option<String> {
    for k in [
        "runId",
        "sessionId",
        "planId",
        "deploymentId",
        "executionId",
        "stepId",
        "skill",
        "tool",
        "path",
        "id",
        "name",
        "taskId",
        "projectId",
        "arrange",
        "target",
        "paneId",
        "screen",
    ] {
        if let Some(v) = opt_str(p, k) {
            return Some(truncate(&format!("{k}={v}"), 200));
        }
    }
    p.get("content")
        .and_then(Value::as_str)
        .and_then(|c| agent_file::parse(c).ok())
        .map(|f| truncate(&format!("name={}", f.name), 200))
}

fn adapter_label(a: Option<&str>) -> &'static str {
    match a {
        Some("claude_code") => "Claude Code",
        Some("codex") => "Codex",
        _ => "CLI",
    }
}

/// 操作エージェントのひな形（アプリの言語。DEC-20261130-english-support）
fn operator_asset() -> &'static str {
    match yoke_i18n::lang() {
        yoke_i18n::Lang::Ja => include_str!("../../assets/yoke-operator.agent.md"),
        yoke_i18n::Lang::En => include_str!("../../assets/yoke-operator.en.agent.md"),
    }
}

/// yoke-cli の使い方のスキル（アプリの言語）
fn skill_asset() -> &'static str {
    match yoke_i18n::lang() {
        yoke_i18n::Lang::Ja => include_str!("../../assets/yoke-cli-skill/SKILL.md"),
        yoke_i18n::Lang::En => include_str!("../../assets/yoke-cli-skill.en/SKILL.md"),
    }
}

impl Core {
    /// スキルをIDか名前で指す（アーカイブしたものは除く）。同じ名前が複数あればIDを求める。
    pub(crate) fn resolve_skill(&self, key: &str) -> Result<String> {
        self.resolve_skill_in(key, false)
    }

    /// archived：アーカイブしたものから探す（戻すとき。DEC-20261208-archive-skills）
    pub(crate) fn resolve_skill_in(&self, key: &str, archived: bool) -> Result<String> {
        let key = key.trim();
        let ids: Vec<(String, String)> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id, COALESCE(canonical_directory,'') FROM skills WHERE (archived_at IS NOT NULL)=?2 AND (id=?1 OR name=?1) ORDER BY id=?1 DESC",
            )?;
            let v = st
                .query_map(params![key, archived], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        match ids.as_slice() {
            [] => Err(AppError::not_found(trf!(
                "スキルが見つかりません: {key}",
                "Skill not found: {key}"
            ))),
            [(id, _), ..] if id == key => Ok(id.clone()),
            [(id, _)] => Ok(id.clone()),
            many => Err(AppError::validation(trf!(
                "同じ名前のスキルが{}件あります。IDで指定してください: {}",
                "{} skills have the same name. Specify one by ID: {}",
                many.len(),
                many.iter()
                    .map(|(id, dir)| trf!(
                        "{id}（{}）",
                        "{id} ({})",
                        display_path(std::path::Path::new(dir))
                    ))
                    .collect::<Vec<_>>()
                    .join(" / ")
            ))),
        }
    }

    fn skill_list_name(&self, id: &str) -> Option<String> {
        self.db
            .with(|c| {
                Ok(
                    c.query_row("SELECT name FROM skills WHERE id=?1", [id], |r| {
                        r.get::<_, String>(0)
                    })
                    .ok(),
                )
            })
            .ok()
            .flatten()
    }

    /// 制御ソケットからの1件の要求。
    pub fn control_call(&self, token: Option<&str>, method: &str, params: &Value) -> Result<Value> {
        let m = METHODS.iter().find(|m| m.name == method).ok_or_else(|| {
            AppError::validation(trf!(
                "未知のメソッドです: {method}",
                "Unknown method: {method}"
            ))
        })?;
        let caller = self.control_caller(token)?;
        if let Err(e) = self.managed_method_gate(&caller, m.name) {
            let r = Err(e);
            self.control_audit(&caller, m, params, &r);
            return r;
        }
        if m.level == Level::Read {
            let r = (m.call)(self, &caller, params);
            // 管理実行の読み取りは、断ったものも監査に残す（ほかの run の実行を読もうとしたなど）
            if m.name.starts_with("execution_") && r.is_err() {
                self.control_audit(&caller, m, params, &r);
            }
            return r;
        }
        let r = self
            .control_gate(m, &caller, params)
            .and_then(|_| (m.call)(self, &caller, params));
        self.control_audit(&caller, m, params, &r);
        r
    }

    pub fn control_socket_path(&self) -> Option<std::path::PathBuf> {
        self.control_server
            .lock()
            .as_ref()
            .map(|s| s.path().to_path_buf())
    }

    /// runへ渡すトークンを発行する（runの終了で失効）。
    pub(crate) fn control_issue_token(&self, run_id: &str) -> String {
        let token = crate::util::random_token();
        self.control
            .tokens
            .lock()
            .insert(token.clone(), run_id.to_string());
        token
    }

    pub(crate) fn control_revoke_tokens(&self, run_id: &str) {
        self.control.tokens.lock().retain(|_, r| r != run_id);
        self.control.acts.lock().remove(run_id);
        self.control.screen.forget_run(run_id);
    }

    fn control_caller(&self, token: Option<&str>) -> Result<Caller> {
        let Some(token) = token.filter(|t| !t.is_empty()) else {
            return Ok(Caller::Human);
        };
        self.control
            .tokens
            .lock()
            .iter()
            .find(|(t, _)| crate::util::ct_eq(t, token))
            .map(|(_, r)| Caller::Run(r.clone()))
            .ok_or_else(|| {
                AppError::denied(tr!(
                    "YOKE_CONTROL_TOKEN が無効です（終了したセッションのトークンです）",
                    "YOKE_CONTROL_TOKEN is invalid (it belongs to an ended session)"
                ))
            })
    }

    /// runからの act：1分あたりの上限、許可したエージェントでなければ画面で確認する。
    fn control_gate(&self, m: &Method, caller: &Caller, params: &Value) -> Result<()> {
        let Caller::Run(run_id) = caller else {
            return Ok(());
        };
        // 既定のエージェントを、権限を緩める引数のあるものに変えるときは確認する（DEC-20261129-confirm-agent-rule-changes と同じ理由）
        let loosening = m.name == "project_update"
            && params.get("agent").is_some()
            && self.act_preview(m.name, caller, params)?.loosens();
        if m.level != Level::Act && !loosening {
            return Ok(());
        }
        {
            let mut acts = self.control.acts.lock();
            let q = acts.entry(run_id.clone()).or_default();
            while q
                .front()
                .is_some_and(|t| t.elapsed() > Duration::from_secs(60))
            {
                q.pop_front();
            }
            if q.len() >= MAX_ACTS_PER_MINUTE {
                return Err(AppError::denied(trf!(
                    "セッションからの操作が多すぎます（1分あたり{MAX_ACTS_PER_MINUTE}回まで）",
                    "Too many operations from the session (up to {MAX_ACTS_PER_MINUTE} per minute)"
                )));
            }
            q.push_back(Instant::now());
        }
        // 確認に出す前に内容を検証する（不正なものは確認を出さずに断る）
        let preview = self.act_preview(m.name, caller, params)?;
        if m.name == "execution_delegate"
            && self.delegate_skips_confirm(run_id, params, &preview)?
        {
            return Ok(());
        }
        let always = ALWAYS_CONFIRM.contains(&m.name)
            || preview.loosens()
            // 計画の版・工程・エージェントが確認中に変わっていないかを、必ず比べる
            || m.name == "execution_delegate";
        let (agent_id, _) = self.run_agent(run_id)?;
        if !always
            && agent_id.as_deref().is_some_and(|a| {
                self.control_allowed_agents(remember_key(m.name))
                    .iter()
                    .any(|x| x == a)
            })
        {
            return Ok(());
        }
        self.control_confirm(run_id, m, params, &preview, !always)?;
        // 確認している間に対象が変わっていたら、見せた内容と違うものを実行しない
        if always && self.act_preview(m.name, caller, params)? != preview {
            return Err(AppError::conflict(tr!(
                "確認している間に対象が変更されました。もう一度実行してください",
                "The target changed while waiting for confirmation. Run it again"
            )));
        }
        Ok(())
    }

    pub(crate) fn launch_plan_json(&self, id: &str) -> Option<Value> {
        self.db
            .with(|c| {
                Ok(
                    c.query_row("SELECT plan_json FROM plans WHERE id=?1", [id], |r| {
                        r.get::<_, String>(0)
                    })
                    .ok(),
                )
            })
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
    }

    fn control_allowed_agents(&self, key: &str) -> Vec<String> {
        self.setting(key)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    /// 画面に確認を出し、人が許可するまで待つ（時間切れ・拒否は DENIED）。
    fn control_confirm(
        &self,
        run_id: &str,
        m: &Method,
        params: &Value,
        preview: &ActPreview,
        rememberable: bool,
    ) -> Result<()> {
        let ctx = self.run_ctx(run_id)?;
        let (agent_id, agent_name) = self.run_agent(run_id)?;
        let label = self.run_label(run_id);
        let id = new_id("ccf");
        let (tx, rx) = crossbeam_channel::bounded(1);
        let info = json!({
            "id": id, "runId": run_id, "runLabel": label, "taskTitle": ctx.task_title,
            "agentId": agent_id, "agentName": agent_name,
            "method": m.name, "summary": self.describe_act(m.name, params),
            "usesCliQuota": matches!(m.name, "session_launch" | "session_resume" | "session_resume_interrupted" | "session_send" | "execution_delegate"),
            "note": quota_note(), "createdAt": now_str(), "timeoutSec": CONFIRM_TIMEOUT.as_secs(),
            "diff": preview.diff, "warnings": preview.warnings, "rememberable": rememberable,
            "details": preview.details,
            "rememberScope": if OPEN_METHODS.contains(&m.name) { "open" } else { "act" },
        });
        self.control.pending.lock().insert(
            id.clone(),
            Pending {
                info: info.clone(),
                tx,
            },
        );
        self.emit("control_confirm", Some(&id));
        self.os_notify_if(
            "notifyApproval",
            tr!("yoke-cli の操作の確認", "Confirm a yoke-cli operation"),
            &format!("{label}: {}", info["summary"].as_str().unwrap_or("")),
            Some(run_id),
        );
        let answer = rx.recv_timeout(CONFIRM_TIMEOUT);
        if self.control.pending.lock().remove(&id).is_some() {
            self.emit("control_confirm", Some(&id));
        }
        match answer {
            Ok(true) => Ok(()),
            Ok(false) => Err(AppError::denied(tr!(
                "yokeの画面で拒否されました",
                "Denied on the yoke screen"
            ))),
            Err(_) => Err(AppError::denied(trf!(
                "{}秒以内にyokeの画面で許可されませんでした",
                "Not allowed on the yoke screen within {} seconds",
                CONFIRM_TIMEOUT.as_secs()
            ))),
        }
    }

    /// 確認待ちの一覧（古い順）。
    pub fn control_confirm_list(&self) -> Vec<Value> {
        let mut v: Vec<Value> = self
            .control
            .pending
            .lock()
            .values()
            .map(|p| p.info.clone())
            .collect();
        v.sort_by(|a, b| a["createdAt"].as_str().cmp(&b["createdAt"].as_str()));
        v
    }

    /// 確認への回答。remember=true で許可すると、そのエージェントからの act は以後確認しない。
    pub fn control_confirm_answer(&self, id: &str, allow: bool, remember: bool) -> Result<Value> {
        let p = self.control.pending.lock().remove(id).ok_or_else(|| {
            AppError::not_found(tr!(
                "確認が見つかりません（時間切れか回答済みです）",
                "The confirmation was not found (timed out or already answered)"
            ))
        })?;
        if allow
            && remember
            && p.info["rememberable"] == json!(true)
            && let Some(agent) = p.info["agentId"].as_str()
        {
            let key = remember_key(p.info["method"].as_str().unwrap_or(""));
            let mut list = self.control_allowed_agents(key);
            if !list.iter().any(|a| a == agent) {
                list.push(agent.to_string());
                self.update_settings(&json!({ key: list }))?;
            }
        }
        let _ = p.tx.send(allow);
        self.emit("control_confirm", Some(id));
        Ok(json!({ "id": id, "allowed": allow }))
    }

    fn control_audit(&self, caller: &Caller, m: &Method, params: &Value, r: &Result<Value>) {
        let who = match caller {
            Caller::Human => ("human", None, None),
            Caller::Run(r) => ("run", Some(r.as_str()), None),
        };
        self.audit_insert(who, m.name, m.level.as_str(), audit_target(params), r);
    }

    /// 監査記録に1件足す。who は（種類・セッション・スマホの端末）
    pub(crate) fn audit_insert(
        &self,
        (kind, run, device): (&str, Option<&str>, Option<&str>),
        method: &str,
        level: &str,
        target: Option<String>,
        r: &Result<Value>,
    ) {
        let (outcome, message) = match r {
            Ok(_) => ("ok", None),
            Err(e) if e.code == ErrorCode::Denied => ("denied", Some(truncate(&e.message, 300))),
            Err(e) => ("error", Some(truncate(&e.message, 300))),
        };
        let res = self.db.with(|c| {
            c.execute(
                "INSERT INTO control_audit(at, caller_kind, caller_run_id, caller_device_id, method, level, target, outcome, message) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![now_str(), kind, run, device, method, level, target, outcome, message],
            )?;
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("control audit failed: {e:?}");
        }
    }

    /// 監査記録（新しい順）。
    pub fn control_audit_list(&self, limit: i64) -> Result<Vec<Value>> {
        self.db.with(|c| {
            query_json(
                c,
                "SELECT a.id, a.at, a.caller_kind, a.caller_run_id, a.method, a.level, a.target, a.outcome, a.message,
                        (SELECT COALESCE(s.title, t.title) FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=a.caller_run_id) AS caller_label,
                        (SELECT d.name FROM remote_devices d WHERE d.id=a.caller_device_id) AS caller_device
                   FROM control_audit a ORDER BY a.id DESC LIMIT ?1",
                [limit.clamp(1, 500)],
            )
        })
    }
}

#[cfg(test)]
impl Core {
    /// runへ渡したYOKE_CONTROL_TOKEN（テストでrunからの呼び出しを再現する）
    pub(crate) fn control_token_for_test(&self, run_id: &str) -> Option<String> {
        self.control
            .tokens
            .lock()
            .iter()
            .find(|(_, r)| *r == run_id)
            .map(|(t, _)| t.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_names_are_unique_and_act_methods_need_confirmation_from_runs() {
        let mut names: Vec<&str> = METHODS.iter().map(|m| m.name).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n);
        let act: Vec<&str> = METHODS
            .iter()
            .filter(|m| m.level == Level::Act)
            .map(|m| m.name)
            .collect();
        assert_eq!(
            act,
            [
                "agent_import",
                "agent_archive",
                "agent_restore",
                "project_add",
                "project_add_repos",
                "main_test_start",
                "main_test_end",
                "shell_open",
                "editor_open",
                "app_open",
                "knowledge_import",
                "tool_register",
                "tool_update",
                "tool_archive",
                "tool_restore",
                "skill_deploy_apply",
                "skill_undeploy",
                "skill_toggle_apply",
                "skill_save_file",
                "skill_archive",
                "skill_restore",
                "session_launch",
                "session_resume",
                "session_resume_interrupted",
                "context_fix_apply",
                "session_send",
                "session_stop",
                "execution_delegate"
            ]
        );
    }

    #[test]
    fn bundled_assets_parse() {
        for (l, name, rule) in [
            (yoke_i18n::Lang::Ja, "yoke 操作", "承認を代行しない"),
            (
                yoke_i18n::Lang::En,
                "yoke operator",
                "Never approve on someone's behalf",
            ),
        ] {
            yoke_i18n::with_lang(l, || {
                let f = agent_file::parse(operator_asset()).unwrap();
                assert_eq!(f.name, name);
                assert_eq!(
                    f.args.as_deref(),
                    Some(&["--allowedTools".to_string(), "Bash(yoke-cli:*)".to_string()][..])
                );
                let s = parse_skill_md(skill_asset());
                assert!(s.frontmatter_error.is_none());
                assert!(s.body.contains(rule));
            });
        }
    }

    /// 英語版は、日本語版と同じコマンド・画面の値・データのキーを書く（片方だけ直して食い違わないように）
    #[test]
    fn bundled_assets_mention_the_same_commands_in_both_languages() {
        use std::collections::BTreeSet;
        // `…` の中の、英数字だけの語（コマンド・フラグ・キー・値）
        let words = |text: &str| -> BTreeSet<String> {
            text.split('`')
                .skip(1)
                .step_by(2)
                .flat_map(|code| {
                    code.split(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)))
                })
                .filter(|w| {
                    w.len() > 1 && w.starts_with(|c: char| c == '-' || c.is_ascii_lowercase())
                })
                .map(str::to_string)
                .collect()
        };
        for get in [operator_asset as fn() -> &'static str, skill_asset] {
            let ja = words(yoke_i18n::with_lang(yoke_i18n::Lang::Ja, get));
            let en = words(yoke_i18n::with_lang(yoke_i18n::Lang::En, get));
            let missing: Vec<_> = ja.difference(&en).collect();
            assert!(missing.is_empty(), "英語版にない: {missing:?}");
        }
    }

    #[test]
    fn audit_target_prefers_ids_and_never_includes_text() {
        assert_eq!(
            audit_target(&json!({ "runId": "run_1", "text": "秘密の依頼" })).as_deref(),
            Some("runId=run_1")
        );
        assert_eq!(
            audit_target(&json!({ "content": "---\nname: レビュー\n---\n本文" })).as_deref(),
            Some("name=レビュー")
        );
        assert_eq!(audit_target(&json!({})), None);
    }
}
