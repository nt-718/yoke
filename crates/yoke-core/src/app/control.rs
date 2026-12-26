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

fn agent_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let archived = p.get("includeArchived").and_then(Value::as_bool);
    Ok(json!(c.profile_list_with(archived.unwrap_or(false))?))
}

fn agent_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.profile_get(&c.resolve_agent(p)?)
}

fn agent_usage(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.agent_usage(&c.resolve_agent(p)?)
}

fn agent_export(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.agent_export(&c.resolve_agent(p)?)
}

fn agent_import(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.agent_import(p)
}

fn agent_archive(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = c.resolve_agent(p)?;
    c.profile_archive(&id)?;
    Ok(json!({ "id": id, "archived": true }))
}

fn agent_restore(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.profile_restore(&c.resolve_archived_agent(p)?)
}

fn project_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(json!(c.project_list(false)?))
}

fn project_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_get(req_str(p, "id")?)
}

fn project_places(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_places(req_str(p, "id")?)
}

/// フォルダの確認（登録しない）。
fn project_inspect(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_inspect(req_str(p, "path")?)
}

/// フォルダをプロジェクトとして追加する（DEC-20261129-assistant-add-project）。
fn project_add(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_add(req_str(p, "path")?, opt_str(p, "name"), &repo_names(p)?)
}

fn repo_names(p: &Value) -> Result<Vec<String>> {
    match p.get("repos") {
        None | Some(Value::Null) => Ok(vec![]),
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| {
            AppError::validation(tr!(
                "repos は文字列の配列で指定してください",
                "repos must be an array of strings"
            ))
        }),
    }
}

fn project_add_repos(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.project_add_repos_at(req_str(p, "id")?, req_str(p, "path")?, &repo_names(p)?)
}

/// 名前・既定のエージェント（"" で外す）。版を指定しなければ最新に対して更新する。
fn project_update(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = req_str(p, "id")?;
    let cur = c.project_get(id)?;
    if cur["kind"] != "normal" || !cur["archivedAt"].is_null() {
        return Err(AppError::validation(tr!(
            "このプロジェクトは変更できません",
            "This project can't be changed"
        )));
    }
    let mut patch = json!({});
    if let Some(n) = p.get("name").and_then(Value::as_str) {
        super::project_repos::check_visible_name(n)?;
        patch["displayName"] = json!(n);
    }
    if let Some(a) = p.get("agent").and_then(Value::as_str) {
        patch["defaultProfileId"] = if a.trim().is_empty() {
            Value::Null
        } else {
            json!(c.resolve_agent(&json!({ "name": a }))?)
        };
    }
    if patch.as_object().is_none_or(|o| o.is_empty()) {
        return Err(AppError::validation(tr!(
            "name か agent を指定してください",
            "Specify name or agent"
        )));
    }
    let rev = match p.get("expectedRevision").and_then(Value::as_i64) {
        Some(r) => r,
        None => cur["revision"].as_i64().unwrap_or(0),
    };
    c.project_update(id, rev, &patch)
}

fn unit_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.unit_list(req_str(p, "projectId")?)
}

fn unit_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.unit_get(req_str(p, "id")?)
}

fn worktree_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = req_str(p, "projectId")?;
    c.project_get(id)?;
    Ok(json!(c.worktree_list(id)?))
}

fn git_state(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.git_repo_state(req_str(p, "target")?, opt_str(p, "repo"))
}

fn main_test_status(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.main_test_status(req_str(p, "target")?, opt_str(p, "repo"))
}

fn main_test_start(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.main_test_start(req_str(p, "target")?, opt_str(p, "repo"))
}

fn main_test_end(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let forget = p.get("forget").and_then(Value::as_bool).unwrap_or(false);
    c.main_test_end(req_str(p, "target")?, opt_str(p, "repo"), forget)
}

fn git_changes(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.git_changes(req_str(p, "target")?)
}

/// 変更一覧にあるファイルの差分。種類を指定しなければ今の状態から選ぶ。
fn git_diff(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let (target, path, repo) = (
        req_str(p, "target")?,
        req_str(p, "path")?,
        opt_str(p, "repo"),
    );
    let kind = match opt_str(p, "kind") {
        Some(k) => k,
        None => c.git_diff_kind(target, path, repo)?,
    };
    c.git_diff(target, path, kind, repo)
}

fn git_log(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(20);
    c.git_log(
        req_str(p, "target")?,
        opt_str(p, "repo"),
        limit.clamp(1, 300) as usize,
    )
}

fn git_branches(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.git_branches(req_str(p, "target")?, opt_str(p, "repo"))
}

fn shell_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(json!(c.shell_list(None)))
}

fn shell_open(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_shell(caller, p)
}

fn editor_open(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_editor(caller, p)
}

/// 開けるアプリ（HTMLを既定のアプリで開く操作は、スクリプトが動くため人だけ）。
fn app_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    let mut v = c.external_apps()?;
    if let Some(a) = v["apps"].as_array_mut() {
        a.retain(|x| x["kind"] != "default");
    }
    Ok(v)
}

fn app_args(p: &Value) -> Result<(&str, Option<&str>, Option<&str>, Option<&str>)> {
    let app = opt_str(p, "app");
    let kind = opt_str(p, "kind");
    if app == Some("default") {
        return Err(AppError::validation(tr!(
            "既定のアプリで開く操作は yoke-cli からはできません（画面で開いてください）",
            "Opening in the default app isn't available from yoke-cli (open it on screen)"
        )));
    }
    if kind.is_some_and(|k| !matches!(k, "editor" | "terminal" | "finder")) {
        return Err(AppError::validation(tr!(
            "kind は editor・terminal・finder のどれかです",
            "kind must be editor, terminal, or finder"
        )));
    }
    Ok((req_str(p, "target")?, app, kind, opt_str(p, "path")))
}

fn app_open(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let (target, app, kind, path) = app_args(p)?;
    c.open_in_app(target, app, kind, path)
}

fn task_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.task_list(&obj(p))?))
}

fn task_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.task_get(req_str(p, "id")?)
}

fn task_create(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.task_create(
        req_str(p, "projectId")?,
        req_str(p, "title")?,
        p.get("objective").and_then(Value::as_str).unwrap_or(""),
    )
}

fn task_update(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let rev = p
        .get("expectedRevision")
        .and_then(Value::as_i64)
        .ok_or_else(|| {
            AppError::validation(tr!(
                "expectedRevision（今の版）を指定してください",
                "Specify expectedRevision (the current revision)"
            ))
        })?;
    let id = req_str(p, "id")?;
    let mut patch = obj(p.get("patch").unwrap_or(&Value::Null));
    // 起動の設定（DEC-20261205-task-agent-model-mode）：指定した項目だけを今の値に重ねる。エージェントは名前でもよく、"" は既定
    if let Some(l) = patch.get("launch").and_then(Value::as_object).cloned() {
        let mut cur = c.task_get(id)?["launch"].clone();
        if !cur.is_object() {
            cur = json!({});
        }
        for (k, v) in l {
            match k.as_str() {
                "agent" => {
                    cur["profileId"] = match v.as_str() {
                        Some(a) if !a.trim().is_empty() => {
                            json!(c.resolve_agent(&json!({ "name": a }))?)
                        }
                        _ => Value::Null,
                    }
                }
                "model" | "permissionMode" | "effort" | "profileId" => cur[k.as_str()] = v,
                _ => {}
            }
        }
        patch["launch"] = cur;
    }
    c.task_update(id, rev, &patch)
}

fn bookmark_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.bookmark_list(&obj(p))?))
}

fn bookmark_add(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.bookmark_add(req_str(p, "runId")?, req_str(p, "itemId")?)
}

fn bookmark_remove(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.bookmark_remove(req_str(p, "id")?)
}

/// お気に入りの付け外し（DEC-20261205-favorite-tasks）。on を省くと付ける
fn task_set_favorite(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let on = p.get("on").and_then(Value::as_bool).unwrap_or(true);
    c.task_set_favorite(req_str(p, "id")?, on)
}

fn task_archive(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = req_str(p, "id")?;
    let rev = c.task_get(id)?["revision"].as_i64().unwrap_or(0);
    c.task_update(id, rev, &json!({ "archived": true }))
}

fn knowledge_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.knowledge_list(&obj(p))?))
}

fn knowledge_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.knowledge_get(req_str(p, "id")?)
}

fn playbook_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.playbook_list(&obj(p))?))
}

fn playbook_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.playbook_get(&c.resolve_playbook(req_str(p, "playbook")?)?)
}

fn tool_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.tool_list(&obj(p))?))
}

fn tool_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.tool_get(&c.resolve_tool(req_str(p, "tool")?, false)?)
}

fn tool_text<'a>(p: &'a Value, key: &str) -> &'a str {
    p.get(key).and_then(Value::as_str).unwrap_or("")
}

/// ファイルを参照として登録する（写さない・変えない）。登録済みならそれを返す。
fn tool_register(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.tool_register(
        std::path::Path::new(req_str(p, "path")?),
        opt_str(p, "name"),
        tool_text(p, "purpose"),
        tool_text(p, "usage"),
    )
}

/// 指定した項目だけを変える（名前・用途・呼び方・場所）。
fn tool_update(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.tool_update(&c.resolve_tool(req_str(p, "tool")?, false)?, p)
}

fn tool_set_archived(c: &Core, p: &Value, archived: bool) -> Result<Value> {
    let id = c.resolve_tool(req_str(p, "tool")?, !archived)?;
    let t = c.tool_get(&id)?;
    let mut r = c.tool_archive(&id, t["revision"].as_i64().unwrap_or(0), archived)?;
    r["name"] = t["name"].clone();
    Ok(r)
}

fn tool_archive(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    tool_set_archived(c, p, true)
}

fn tool_restore(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    tool_set_archived(c, p, false)
}

fn skill_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.skill_list(&obj(p))?))
}

/// 同梱の yoke-cli スキルをスキルの一覧へ追加する（既にあればそれを返す）。
/// CLIのスキルのフォルダへの配置（~/.claude/skills 等への書き込み）は、差分と配置先を画面で確かめてから行う。
fn skill_install_bundled(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    c.skill_install_bundled()
}

fn skill_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_get(&c.resolve_skill(req_str(p, "skill")?)?)
}

fn skill_file_read(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_file_read(&c.resolve_skill(req_str(p, "skill")?)?, req_str(p, "path")?)
}

fn skill_source_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(json!(c.skill_source_list()?))
}

fn skill_source_candidates(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    Ok(json!(c.skill_source_candidates(opt_str(p, "projectId"))?))
}

/// スキルのフォルダを登録する（ファイルは移動・変更しない）。CLIの既定の場所（候補）ならその種類で、
/// それ以外のフォルダは「既存のフォルダ」（native_reference）として登録する。画面の「その他のフォルダを選択…」と同じ。
fn skill_source_add(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let path = req_str(p, "path")?;
    let dir = std::path::Path::new(path);
    if !dir.is_absolute() {
        return Err(AppError::validation(tr!(
            "フォルダは絶対パスで指定してください",
            "Specify the folder as an absolute path"
        )));
    }
    let project_id = opt_str(p, "projectId");
    let canonical = std::fs::canonicalize(dir).ok();
    let cand = c
        .skill_source_candidates(project_id)?
        .into_iter()
        .find(|x| {
            let cp = x["path"].as_str().unwrap_or("");
            cp == path
                || (canonical.is_some()
                    && std::fs::canonicalize(cp).ok().as_ref() == canonical.as_ref())
        });
    match cand {
        Some(x) => c.skill_source_add_candidate(project_id, x["path"].as_str().unwrap_or(""))?,
        None => {
            let label = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string());
            c.skill_source_add(dir, None, &label, "native_reference", false)?
        }
    };
    let canonical = std::fs::canonicalize(dir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    c.skill_source_list()?
        .into_iter()
        .find(|s| s["canonicalDirectory"] == canonical.as_str())
        .ok_or_else(|| {
            AppError::not_found(tr!(
                "登録したフォルダが見つかりません",
                "The registered folder was not found"
            ))
        })
}

/// 登録の解除（索引から外すだけ。ファイルは削除しない）。
fn skill_source_remove(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = req_str(p, "id")?;
    if !c.skill_source_list()?.iter().any(|s| s["id"] == id) {
        return Err(AppError::not_found(tr!(
            "登録したフォルダが見つかりません",
            "The registered folder was not found"
        )));
    }
    c.skill_source_remove(id)?;
    Ok(json!({ "removed": true, "filesKept": true }))
}

fn skill_scan(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    c.skill_scan()
}

fn skill_create(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_create(
        req_str(p, "name")?,
        req_str(p, "description")?,
        p.get("body").and_then(Value::as_str).unwrap_or(""),
    )
}

fn skill_duplicate(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_duplicate(&c.resolve_skill(req_str(p, "skill")?)?)
}

/// 構造チェック（スクリプトは実行しない）。
fn skill_validate(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_validate(&c.resolve_skill(req_str(p, "skill")?)?)
}

fn adapter_param(p: &Value) -> Result<Adapter> {
    Adapter::parse(req_str(p, "adapter")?).ok_or_else(|| {
        AppError::validation(tr!(
            "adapter は claude_code か codex を指定してください",
            "adapter must be claude_code or codex"
        ))
    })
}

/// 配置のプレビュー（書き込まない）。表示された計画IDで skill_deploy_apply する。
fn skill_deploy_plan(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let target = req_str(p, "target")?;
    let project_id = opt_str(p, "projectId");
    if target == "project" && project_id.is_none() {
        return Err(AppError::validation(tr!(
            "プロジェクトへ配置するときは projectId を指定してください",
            "Specify projectId to deploy to a project"
        )));
    }
    c.skill_deploy_plan(
        &c.resolve_skill(req_str(p, "skill")?)?,
        adapter_param(p)?,
        target,
        project_id,
    )
}

fn skill_deploy_apply(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_deploy_apply(req_str(p, "planId")?)
}

/// 配置コピーを外す（削除ではなくyokeの管理領域へ移す。外部で変更されていれば外さない）。
fn skill_undeploy(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_undeploy(req_str(p, "deploymentId")?)
}

fn skill_archive(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_archive(&c.resolve_skill_in(req_str(p, "skill")?, false)?, true)
}

fn skill_restore(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_archive(&c.resolve_skill_in(req_str(p, "skill")?, true)?, false)
}

/// CLIの設定による有効/無効のプレビュー（書き込まない）。
fn skill_toggle_plan(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let enabled = p.get("enabled").and_then(Value::as_bool).ok_or_else(|| {
        AppError::validation(tr!(
            "enabled（true/false）を指定してください",
            "Specify enabled (true/false)"
        ))
    })?;
    c.skill_toggle_plan(
        &c.resolve_skill(req_str(p, "skill")?)?,
        adapter_param(p)?,
        enabled,
        opt_str(p, "projectId"),
    )
}

fn skill_toggle_apply(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.skill_toggle_apply(req_str(p, "planId")?)
}

/// スキルのファイルを保存する（「yokeで作成」は新しい版、「既存のフォルダ」は原本へ。読み込んだときのhashが必要）。
fn skill_save_file(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let content = p.get("content").and_then(Value::as_str).ok_or_else(|| {
        AppError::validation(tr!("content を指定してください", "Specify content"))
    })?;
    c.skill_save_file(
        &c.resolve_skill(req_str(p, "skill")?)?,
        req_str(p, "path")?,
        content,
        opt_str(p, "expectedHash"),
    )
}

fn default_models(c: &Core) -> Value {
    let get = |a: Adapter| c.default_model(a).map_or(Value::Null, Value::from);
    json!({ "claudeCode": get(Adapter::ClaudeCode), "codex": get(Adapter::Codex) })
}

/// モデルの既定（null はCLIの既定）。
fn default_model_get(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(default_models(c))
}

/// モデルの既定を変える（"" でCLIの既定に戻す）。設定画面と同じ検証。
fn default_model_set(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let adapter = adapter_param(p)?;
    let model = p.get("model").and_then(Value::as_str).ok_or_else(|| {
        AppError::validation(tr!(
            "model を指定してください（\"\" でCLIの既定）",
            "Specify model (\"\" for the CLI default)"
        ))
    })?;
    c.update_settings(&json!({ super::default_model_key(adapter): model.trim() }))?;
    Ok(default_models(c))
}

/// 新しい知識として登録する（既存の知識の上書きはしない。編集は画面で行う）。
/// エージェントからのメモリは、人の承認を通す（変更案。DEC-20261129-memory-proposals）。ルールの登録と、人の操作は今までどおり。
/// runからのメモリの直接の保存は受け付けない（DEC-20261129-memory-proposals）
fn deny_memory_from_run(caller: &Caller, p: &Value) -> Result<()> {
    if matches!(caller, Caller::Run(_))
        && p.get("kind").and_then(Value::as_str).unwrap_or("memory") == "memory"
    {
        return Err(AppError::denied(tr!(
            "セッションからメモリを直接は保存できません。`yoke-cli propose memory` で変更案を出してください（人が画面で確かめて保存します）",
            "Sessions can't save memories directly. Propose one with `yoke-cli propose memory` (a person reviews and saves it on screen)"
        )));
    }
    Ok(())
}

fn knowledge_import(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    deny_memory_from_run(caller, p)?;
    let mut req = obj(p);
    if let Some(m) = req.as_object_mut() {
        m.remove("id");
        m.remove("expectedHash");
    }
    c.knowledge_save(&req)
}

fn session_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let mut filter = obj(p);
    if let Some(agent) = opt_str(p, "agent") {
        filter["profileId"] = json!(c.resolve_agent(&json!({ "name": agent }))?);
    }
    Ok(json!(c.session_list(&filter)?))
}

fn session_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.session_get(req_str(p, "sessionId")?)
}

/// 起動のプレビュー（起動しない）。エージェントは名前でも指定できる。
fn session_plan(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let mut req = obj(p);
    if let Some(agent) = opt_str(p, "agent") {
        req["profileId"] = json!(c.resolve_agent(&json!({ "name": agent }))?);
    }
    Ok(with_quota_note(c.session_plan_launch(&req)?))
}

/// 指示ファイルの診断の対象（プロジェクトと、任意でエージェント）
fn context_target(c: &Core, p: &Value) -> Result<Value> {
    let mut req = json!({ "projectId": req_str(p, "projectId")? });
    if let Some(agent) = opt_str(p, "agent") {
        req["profileId"] = json!(c.resolve_agent(&json!({ "name": agent }))?);
    }
    Ok(req)
}

fn context_check(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.context_check(&context_target(c, p)?)
}

fn context_fix_plan(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let mut req = context_target(c, p)?;
    req["findingId"] = json!(req_str(p, "findingId")?);
    c.context_fix_plan(&req)
}

fn context_fix_apply(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.context_fix_apply(req_str(p, "planId")?)
}

fn session_context(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.run_context(req_str(p, "runId")?)
}

fn session_context_analysis(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.context_analysis(req_str(p, "runId")?)
}

fn context_recent(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.context_recent(p)
}

fn session_handoff_draft(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.session_handoff_draft(req_str(p, "runId")?)
}

fn session_fork_draft(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.session_fork_draft(req_str(p, "runId")?, req_str(p, "itemId")?)
}

fn session_launch(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let request_id = opt_str(p, "requestId")
        .map(str::to_string)
        .unwrap_or_else(|| new_id("cli"));
    c.control_launch(caller, &request_id, req_str(p, "planId")?)
}

/// Claude Code のセッションを、前回の作業フォルダで再開する（plan → launch を1回で）。
fn session_resume(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let sid = req_str(p, "sessionId")?;
    let s = c.session_get(sid)?;
    let task_id = s["taskId"].as_str().unwrap_or("").to_string();
    let plan = c.session_plan_launch(&json!({
        "taskId": task_id,
        "resumeSessionId": sid,
        "profilePolicy": opt_str(p, "profilePolicy").unwrap_or("snapshot"),
        "workspace": c.workspace_of_session(sid)?,
    }))?;
    let plan_id = plan["planId"]
        .as_str()
        .ok_or_else(|| {
            AppError::conflict(tr!(
                "再開の計画を作れませんでした",
                "Couldn't plan the resume"
            ))
        })?
        .to_string();
    c.control_launch(caller, &new_id("cli"), &plan_id)
}

fn session_interrupted(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(json!(c.interrupted_list()?))
}

fn session_resume_interrupted(c: &Core, caller: &Caller, _: &Value) -> Result<Value> {
    Ok(with_quota_note(
        c.interrupted_resume_with(None, |plan_id| {
            c.control_launch(caller, &new_id("cli"), plan_id)
        })?,
    ))
}

fn session_rename(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.session_rename(
        req_str(p, "sessionId")?,
        p.get("name").and_then(Value::as_str).unwrap_or(""),
    )
}

/// 依頼の送信（貼り付け＋Enter。自動化 DEC-20261127-automations と同じ条件）。承認待ち・入力待ちには送らない。
fn session_send(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let run_id = req_str(p, "runId")?;
    let text = p.get("text").and_then(Value::as_str).ok_or_else(|| {
        AppError::validation(tr!(
            "text（送る依頼）を指定してください",
            "Specify text (the request to send)"
        ))
    })?;
    if text.chars().count() > 100_000 {
        return Err(AppError::validation(tr!(
            "長すぎます（10万文字まで）",
            "Too long (up to 100,000 characters)"
        )));
    }
    if let Some(reason) = c.prompt_block_reason(run_id)? {
        return Err(AppError::conflict(reason));
    }
    let before = c.hook_seq(run_id);
    let chars = c.deliver_prompt(run_id, text)?;
    let mut out = with_quota_note(json!({ "runId": run_id, "sent": true, "chars": chars }));
    if let Some(w) = p.get("wait").filter(|w| w.is_object()) {
        let until = w
            .get("until")
            .and_then(Value::as_str)
            .unwrap_or("response_finished");
        out["wait"] = c
            .wait_run(run_id, until, wait_timeout(w)?, Some(before))
            .map_err(|e| AppError {
                message: trf!(
                    "依頼は送りました。{}",
                    "The request was sent. {}",
                    e.message
                ),
                ..e
            })?;
    }
    Ok(out)
}

fn session_stop(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let mode = match opt_str(p, "mode").unwrap_or("graceful") {
        "interrupt" => StopMode::Interrupt,
        "graceful" => StopMode::Graceful,
        "force" => StopMode::Force,
        other => {
            return Err(AppError::validation(trf!(
                "mode は interrupt・graceful・force のどれかです（{other}）",
                "mode must be interrupt, graceful, or force ({other})"
            )));
        }
    };
    let run_id = req_str(p, "runId")?;
    // シェル・エディタのペインは止めない（人が閉じる）
    c.run_ctx(run_id)?;
    c.session_stop(run_id, mode)
}

fn wait_timeout(p: &Value) -> Result<u64> {
    match p.get("timeoutSec") {
        None | Some(Value::Null) => Ok(WAIT_DEFAULT_SECS),
        Some(v) => v
            .as_u64()
            .filter(|n| (1..=WAIT_MAX_SECS).contains(n))
            .ok_or_else(|| {
                AppError::validation(trf!(
                    "timeoutSec は1〜{WAIT_MAX_SECS}秒で指定してください",
                    "timeoutSec must be 1–{WAIT_MAX_SECS} seconds"
                ))
            }),
    }
}

fn session_wait(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let until = opt_str(p, "until").unwrap_or("response_finished");
    c.wait_run(req_str(p, "runId")?, until, wait_timeout(p)?, None)
}

/// 会話ログ（DEC-20261126-chat-view/DEC-20261126-activity-history-per-request）の直近の項目。端末の生出力は返さない。
fn session_tail(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let run_id = req_str(p, "runId")?;
    let limit = p
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(20)
        .clamp(1, 200) as usize;
    let conv = c.conversation_read(run_id, None)?;
    if conv["available"] != json!(true) {
        return Ok(
            json!({ "runId": run_id, "available": false, "reason": conv["reason"], "items": [] }),
        );
    }
    let items: Vec<Value> = conv["items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i["kind"] != "thinking")
        .map(|i| {
            let text = match &i["tool"] {
                Value::Object(t) => format!(
                    "{}: {}",
                    t.get("name").and_then(Value::as_str).unwrap_or(""),
                    t.get("title").and_then(Value::as_str).unwrap_or("")
                ),
                _ => i["text"].as_str().unwrap_or("").to_string(),
            };
            // id はブックマーク（DEC-20261218-chat-bookmarks）に使う
            json!({ "id": i["id"], "kind": i["kind"], "ts": i["ts"], "text": truncate(&text, 8000) })
        })
        .collect();
    let skip = items.len().saturating_sub(limit);
    Ok(json!({ "runId": run_id, "available": true, "omitted": skip, "items": items[skip..] }))
}

fn attention_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(json!(c.attention_list(false)?))
}

/// 使用量の要約。実測トークン・CLI報告の推定費用・アカウントの利用枠は別々の値のまま返す。
fn usage_summary(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let d = c.dashboard_query(&json!({
        "range": { "from": opt_str(p, "from"), "to": opt_str(p, "to") },
        "filters": { "projectId": opt_str(p, "projectId") },
    }))?;
    Ok(json!({
        "range": d["range"],
        "kpis": d["kpis"],
        "coverage": d["coverage"],
        "quotas": d["quotas"],
        "filtersNotApplied": d["filtersNotApplied"],
    }))
}

fn workspace_open(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let run_id = req_str(p, "runId")?;
    c.screen_open(caller, &json!({ "screen": "session", "id": run_id }))?;
    Ok(json!({ "runId": run_id, "opened": true }))
}

fn workspace_arrange(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_arrange(caller, p)
}

// 画面の操作（DEC-20261129-assistant-screen-control）。確かめる内容は app/screen.rs
fn screen_get(c: &Core, caller: &Caller, _: &Value) -> Result<Value> {
    c.screen_get(caller)
}

fn screen_open(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_open(caller, p)
}

fn screen_file(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_file(caller, p)
}

fn screen_changes(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_changes(caller, p)
}

fn screen_issue(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_issue(caller, p)
}

fn screen_new_work(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_new_work(caller, p)
}

fn screen_launch(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_launch(caller, p)
}

fn screen_pane(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_pane(caller, p)
}

fn issue_sources(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.issue_sources(req_str(p, "projectId")?)
}

/// 課題・PRの一覧。source（github/backlog）・repo・pr・project・state・mine・query は画面と同じ。
fn issue_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.issue_list(req_str(p, "projectId")?, &obj(p))
}

fn issue_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.issue_get(req_str(p, "projectId")?, req_str(p, "key")?)
}

fn work_propose(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.work_propose(caller, p).map(with_quota_note_if_launch)
}

fn launch_propose(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.launch_propose(caller, p).map(with_quota_note_if_launch)
}

fn memory_propose(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.memory_propose(caller, p)
}

/// 反映すると起動する案には、利用枠を使う旨を添える。
fn with_quota_note_if_launch(v: Value) -> Value {
    if v["preview"]["usesCliQuota"] == json!(true) {
        with_quota_note(v)
    } else {
        v
    }
}

/// 一覧。mine=true なら呼び出し元のrunが作ったものだけ。
fn proposal_list(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    let mut f = obj(p);
    if p.get("mine").and_then(Value::as_bool).unwrap_or(false) {
        match caller {
            Caller::Run(r) => f["callerRunId"] = json!(r),
            Caller::Human => {
                return Err(AppError::validation(tr!(
                    "--mine は yoke が起動したセッションからだけ使えます",
                    "--mine is available only from sessions started by yoke"
                )));
            }
        }
    }
    Ok(json!(c.proposal_list(&f)?))
}

fn proposal_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.proposal_get(req_str(p, "id")?)
}

fn proposal_wait(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let t = match p.get("timeoutSec") {
        None | Some(Value::Null) => crate::app::proposals::PROPOSAL_WAIT_MAX_SECS,
        Some(v) => v
            .as_u64()
            .filter(|n| (1..=crate::app::proposals::PROPOSAL_WAIT_MAX_SECS).contains(n))
            .ok_or_else(|| {
                AppError::validation(trf!(
                    "timeoutSec は1〜{}秒で指定してください",
                    "timeoutSec must be 1–{} seconds",
                    crate::app::proposals::PROPOSAL_WAIT_MAX_SECS
                ))
            })?,
    };
    c.proposal_wait(req_str(p, "id")?, t)
}

/// 監査記録の対象（IDや名前）。本文・依頼文は記録しない。
pub(crate) fn audit_target(p: &Value) -> Option<String> {
    for k in [
        "runId",
        "sessionId",
        "planId",
        "deploymentId",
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
        if m.level == Level::Read {
            return (m.call)(self, &caller, params);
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
        let always = ALWAYS_CONFIRM.contains(&m.name) || preview.loosens();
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

    /// 確認の画面に出す内容：差分（エージェントの設定・ルール）と、権限に関わる引数の注意。
    fn act_preview(&self, method: &str, caller: &Caller, p: &Value) -> Result<ActPreview> {
        let mut out = ActPreview::default();
        let (before, after) = match method {
            "agent_import" => {
                let a = self.agent_import_prepare(p)?;
                let check = self.profile_check(&a.cfg)?;
                if let Some(e) = check["issues"]
                    .as_array()
                    .and_then(|x| x.iter().find(|i| i["severity"] == "error"))
                {
                    return Err(AppError::validation(
                        e["message"]
                            .as_str()
                            .unwrap_or(tr!("検証エラー", "Validation error"))
                            .to_string(),
                    ));
                }
                out.warnings = permission_values(&a.cfg);
                let before = match &a.existing {
                    Some((id, rev, cfg)) => {
                        out.target = Some(format!("{id}:{rev}"));
                        agent_file::render(&self.agent_file_of(&a.file.name, cfg)?)
                    }
                    None => String::new(),
                };
                (
                    before,
                    agent_file::render(&self.agent_file_of(&a.file.name, &a.cfg)?),
                )
            }
            "agent_archive" => {
                let id = self.resolve_agent(p)?;
                let (rev, _, _) = self.load_profile(&id)?;
                out.target = Some(format!("{id}:{rev}"));
                return Ok(out);
            }
            // 戻すと起動できるようになるので、中身と権限に関わる引数を見せる（DEC-20261130-restore-archived-agents）
            "agent_restore" => {
                let id = self.resolve_archived_agent(p)?;
                let a = self.profile_get(&id)?;
                let cfg: ProfileConfig = serde_json::from_value(a["config"].clone())?;
                out.warnings = permission_values(&cfg);
                out.target = Some(format!("{id}:{}", a["revision"]));
                (
                    String::new(),
                    agent_file::render(
                        &self.agent_file_of(a["name"].as_str().unwrap_or(""), &cfg)?,
                    ),
                )
            }
            "knowledge_import" => {
                deny_memory_from_run(caller, p)?;
                (
                    String::new(),
                    p.get("body")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                )
            }
            "tool_register" => {
                let path = req_str(p, "path")?;
                let d = self.tool_prepare(
                    std::path::Path::new(path),
                    opt_str(p, "name"),
                    tool_text(p, "purpose"),
                    tool_text(p, "usage"),
                )?;
                // 登録するとエージェントの指示に入りうる文と、実行されうるファイルを見せる
                let real = std::fs::canonicalize(&d.path).unwrap_or_else(|_| d.path.clone());
                out.details = vec![
                    (tr!("ファイル", "File").into(), display_path(&d.path)),
                    (tr!("種類", "Kind").into(), d.kind.label().into()),
                    (tr!("名前", "Name").into(), d.name),
                    (tr!("用途", "Purpose").into(), d.purpose),
                    (tr!("呼び方", "Usage").into(), d.usage),
                    (
                        tr!("許可すると", "If you allow this").into(),
                        tr!("ツールの一覧に加わります。エージェントに持たせると、起動時にこの内容が渡ります。ファイルは変更しません", "It's added to the tool list. When an agent has it, this is passed at launch. The file isn't changed")
                            .into(),
                    ),
                ];
                if real != d.path {
                    out.details
                        .insert(1, (tr!("実体", "Actual file").into(), display_path(&real)));
                }
                out.details.retain(|(_, v)| !v.is_empty());
                return Ok(out);
            }
            "tool_update" => {
                let id = self.resolve_tool(req_str(p, "tool")?, false)?;
                let a = self.tool_update_prepare(&id, p)?;
                out.target = Some(format!("{id}:{}", a.revision));
                (a.before, a.after)
            }
            "tool_archive" | "tool_restore" => {
                let id = self.resolve_tool(req_str(p, "tool")?, method == "tool_restore")?;
                let t = self.tool_get(&id)?;
                out.target = Some(format!("{id}:{}", t["revision"]));
                out.details = vec![(
                    tr!("ファイル", "File").into(),
                    t["sourceDisplay"].as_str().unwrap_or("").to_string(),
                )];
                return Ok(out);
            }
            "main_test_start" | "main_test_end" => {
                let st = self.main_test_status(req_str(p, "target")?, opt_str(p, "repo"))?;
                let start = method == "main_test_start";
                let forget = p.get("forget").and_then(Value::as_bool).unwrap_or(false);
                let (ok, why) = if start {
                    (st["canStart"].as_bool() == Some(true), &st["startBlockers"])
                } else {
                    (
                        st["canEnd"].as_bool() == Some(true)
                            && (!st["moved"].as_bool().unwrap_or(false) || forget),
                        &st["endBlockers"],
                    )
                };
                if st["active"].is_null() && !start {
                    return Err(AppError::not_found(tr!(
                        "本線のクローンへ持ち込んだ記録がありません",
                        "There's no record of bringing work into the main clone"
                    )));
                }
                if !ok {
                    let lines: Vec<&str> = why
                        .as_array()
                        .map(|a| a.iter().filter_map(Value::as_str).collect())
                        .unwrap_or_default();
                    return Err(AppError::conflict(if lines.is_empty() {
                        tr!("本線のクローンが、持ち込んだ状態から別の所へ移っています（--forget で記録だけ消せます）", "The main clone has moved away from the state that was brought in (--forget clears only the record)").to_string()
                    } else {
                        lines.join("\n")
                    }));
                }
                let s = |v: &Value| v.as_str().unwrap_or("").to_string();
                let ret = if st["active"].is_null() {
                    s(&st["main"]["branch"])
                } else {
                    s(&st["active"]["returnBranch"])
                };
                let ret = if ret.is_empty() {
                    tr!(
                        "（持ち込む前のコミット）",
                        "(the commit before bringing work in)"
                    )
                    .to_string()
                } else {
                    ret
                };
                out.details = vec![(
                    tr!("本線のクローン", "Main clone").into(),
                    s(&st["main"]["display"]),
                )];
                if start {
                    out.details.push((
                        tr!("持ち込む作業フォルダ", "Working folder to bring in").into(),
                        trf!(
                            "{}（{}）",
                            "{} ({})",
                            s(&st["source"]["display"]),
                            s(&st["source"]["branch"])
                        ),
                    ));
                }
                out.details.push((tr!("戻す先", "Restores to").into(), ret));
                let agents: Vec<&str> = st["main"]["agents"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                if !agents.is_empty() {
                    out.details.push((
                        tr!(
                            "本線で動いているエージェント",
                            "Agents running in the main clone"
                        )
                        .into(),
                        agents.join("\n"),
                    ));
                }
                out.details.push((
                    tr!("許可すると", "If you allow this").into(),
                    if start {
                        tr!("本線のクローンのファイルを、この作業フォルダの今の状態（未コミット・未追跡を含む）に切り替えます（detached）。作業フォルダは変えません。本線に変更があれば何もしません", "Switches the main clone's files to this working folder's current state, including uncommitted and untracked changes (detached). The working folder isn't changed. Nothing happens if the main clone has changes")
                    } else if forget && st["moved"].as_bool() == Some(true) {
                        tr!("本線のクローンには触れず、持ち込んだ記録だけを消します", "Clears only the record without touching the main clone")
                    } else {
                        tr!("本線のクローンを、持ち込む前のブランチへ戻します。持ち込んだ後に本線で変更されたものがあれば何もしません", "Puts the main clone back on the branch it was on. Nothing happens if anything was changed in the main clone afterwards")
                    }
                    .into(),
                ));
                out.details.retain(|(_, v)| !v.is_empty());
                return Ok(out);
            }
            "project_add" => {
                let a = self.project_add_prepare(
                    req_str(p, "path")?,
                    opt_str(p, "name"),
                    &repo_names(p)?,
                )?;
                let repos = if a.repos.is_empty() {
                    tr!(
                        "なし（Gitのリポジトリではありません）",
                        "None (not a Git repository)"
                    )
                    .to_string()
                } else {
                    a.repos
                        .iter()
                        .map(|r| trf!("{}（{}）", "{} ({})", r.rel, display_path(&r.path)))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                out.details = vec![
                    (tr!("プロジェクト名", "Project name").into(), a.name),
                    (tr!("フォルダ", "Folder").into(), display_path(&a.folder)),
                    (tr!("リポジトリ", "Repository").into(), repos),
                    (
                        tr!("許可すると", "If you allow this").into(),
                        tr!("このフォルダの中のファイルの表示と、ここでのセッションの起動ができるようになります。ファイルは変更しません", "Files in this folder can be viewed and sessions can be started here. No files are changed")
                            .into(),
                    ),
                ];
                return Ok(out);
            }
            "project_add_repos" => {
                let id = req_str(p, "id")?;
                let repos =
                    self.project_add_repos_prepare(id, req_str(p, "path")?, &repo_names(p)?)?;
                out.details = vec![
                    (
                        tr!("プロジェクト", "Project").into(),
                        self.project_get(id)?["displayName"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                    ),
                    (
                        tr!("追加するリポジトリ", "Repositories to add").into(),
                        repos
                            .iter()
                            .map(|r| trf!("{}（{}）", "{} ({})", r.rel, display_path(&r.path)))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                    (
                        tr!("許可すると", "If you allow this").into(),
                        tr!("このリポジトリの中のファイルの表示と、ここでのセッションの起動ができるようになります。ファイルは変更しません", "Files in this repository can be viewed and sessions can be started here. No files are changed")
                            .into(),
                    ),
                ];
                return Ok(out);
            }
            "project_update" => {
                if let Some(a) = opt_str(p, "agent") {
                    let id = self.resolve_agent(&json!({ "name": a }))?;
                    let (rev, name, cfg) = self.load_profile(&id)?;
                    out.target = Some(format!("{id}:{rev}"));
                    out.details = vec![(tr!("既定のエージェント", "Default agent").into(), name)];
                    out.warnings = permission_values(&cfg);
                }
                return Ok(out);
            }
            "shell_open" => {
                let o = self.shell_open_prepare(p)?;
                out.details = vec![
                    (tr!("フォルダ", "Folder").into(), display_path(&o.base)),
                    (tr!("開くもの", "Opens").into(), o.program),
                    (
                        tr!("許可すると", "If you allow this").into(),
                        tr!("あなたのシェルを開きます（シェルの設定ファイルが読み込まれます）。コマンドは入力しません", "Opens your shell (its configuration files are loaded). No commands are typed")
                            .into(),
                    ),
                ];
                return Ok(out);
            }
            "editor_open" => {
                let o = self.editor_open_prepare(p)?;
                out.details = vec![
                    (tr!("フォルダ", "Folder").into(), display_path(&o.base)),
                    (tr!("開くもの", "Opens").into(), o.program),
                ];
                if let Some(f) = o.path {
                    out.details.push((tr!("ファイル", "File").into(), f));
                }
                return Ok(out);
            }
            "app_open" => {
                let (target, app, kind, path) = app_args(p)?;
                let (_, app, real) = self.plan_open_in_app(target, app, kind, path)?;
                out.details = vec![
                    (tr!("アプリ", "App").into(), app.label.into()),
                    (tr!("開く場所", "Opens at").into(), display_path(&real)),
                ];
                return Ok(out);
            }
            "session_launch" => {
                let cfg = opt_str(p, "planId")
                    .and_then(|id| self.launch_plan_json(id))
                    .and_then(|pl| serde_json::from_value(pl["config"].clone()).ok());
                if let Some(cfg) = cfg {
                    out.warnings = permission_values(&cfg);
                }
                return Ok(out);
            }
            _ => return Ok(out),
        };
        let diff = line_diff(&before, &after, CONFIRM_DIFF_LINES);
        if diff.truncated {
            return Err(AppError::validation(trf!(
                "大きすぎるため画面で確認できません（差分{CONFIRM_DIFF_LINES}行まで）。人が画面か端末から取り込んでください",
                "Too large to review on screen (up to {CONFIRM_DIFF_LINES} diff lines). A person must import it from the screen or a terminal"
            )));
        }
        out.diff = Some(diff);
        Ok(out)
    }

    fn launch_plan_json(&self, id: &str) -> Option<Value> {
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
            "usesCliQuota": matches!(m.name, "session_launch" | "session_resume" | "session_resume_interrupted" | "session_send"),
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

    /// 確認画面に出す操作の説明（依頼文は先頭だけ）。
    pub(crate) fn describe_act(&self, method: &str, p: &Value) -> String {
        let run_label = |key: &str| {
            opt_str(p, key)
                .map(|r| self.run_label(r))
                .unwrap_or_default()
        };
        let plan = || opt_str(p, "planId").and_then(|id| self.launch_plan_json(id));
        let skill_name = |id: Option<&str>| {
            id.and_then(|id| self.resolve_skill(id).ok())
                .and_then(|id| self.skill_list_name(&id))
                .unwrap_or_default()
        };
        match method {
            "agent_import" => match self.agent_import_prepare(p) {
                Ok(a) => match &a.existing {
                    Some((_, rev, _)) => trf!(
                        "エージェント「{}」を変更（今の版 r{rev}）",
                        "Change agent “{}” (current revision r{rev})",
                        truncate(&a.file.name, 80)
                    ),
                    None => trf!(
                        "エージェント「{}」を新しく登録",
                        "Add agent “{}”",
                        truncate(&a.file.name, 80)
                    ),
                },
                Err(_) => tr!("エージェントを登録", "Add an agent").into(),
            },
            "agent_archive" => {
                let name = self
                    .resolve_agent(p)
                    .and_then(|id| self.load_profile(&id))
                    .map(|x| x.1)
                    .unwrap_or_default();
                trf!(
                    "エージェント「{name}」をアーカイブ（一覧から外す）",
                    "Archive agent “{name}” (removes it from the list)"
                )
            }
            "agent_restore" => {
                let name = self
                    .resolve_archived_agent(p)
                    .and_then(|id| self.profile_get(&id))
                    .map(|a| a["name"].as_str().unwrap_or("").to_string())
                    .unwrap_or_default();
                trf!(
                    "エージェント「{name}」のアーカイブを戻す",
                    "Restore archived agent “{name}”"
                )
            }
            "tool_register" => trf!(
                "ツールを登録：{}",
                "Register a tool: {}",
                display_path(std::path::Path::new(opt_str(p, "path").unwrap_or("")))
            ),
            "tool_update" | "tool_archive" | "tool_restore" => {
                let name = opt_str(p, "tool")
                    .and_then(|k| self.resolve_tool(k, method == "tool_restore").ok())
                    .and_then(|id| self.tool_get(&id).ok())
                    .map(|t| t["name"].as_str().unwrap_or("").to_string())
                    .unwrap_or_default();
                match method {
                    "tool_update" => {
                        trf!("ツール「{name}」を変更", "Change tool “{name}”")
                    }
                    "tool_archive" => trf!(
                        "ツール「{name}」をアーカイブ（一覧から外す）",
                        "Archive tool “{name}” (removes it from the list)"
                    ),
                    _ => trf!(
                        "ツール「{name}」のアーカイブを戻す",
                        "Restore archived tool “{name}”"
                    ),
                }
            }
            "project_add" => trf!(
                "フォルダ {} をプロジェクトとして追加",
                "Add folder {} as a project",
                self.project_add_prepare(
                    opt_str(p, "path").unwrap_or(""),
                    opt_str(p, "name"),
                    &repo_names(p).unwrap_or_default()
                )
                .map(|a| display_path(&a.folder))
                .unwrap_or_default()
            ),
            "project_add_repos" => tr!(
                "リポジトリをプロジェクトに追加",
                "Add repositories to the project"
            )
            .into(),
            "project_update" => tr!(
                "プロジェクトの既定のエージェントを変更",
                "Change the project's default agent"
            )
            .into(),
            "shell_open" | "editor_open" | "app_open" => {
                let target = opt_str(p, "target").unwrap_or("");
                let place = self
                    .open_base(target)
                    .map(|b| self.shell_label(target, &b).0)
                    .unwrap_or_default();
                match opt_str(p, "path") {
                    Some(f) => trf!("「{place}」の {f} を開く", "Open {f} in “{place}”"),
                    None => trf!("「{place}」を開く", "Open “{place}”"),
                }
            }
            "knowledge_import" => trf!(
                "ルール「{}」を保存（{}）",
                "Save rule “{}” ({})",
                truncate(opt_str(p, "title").unwrap_or(""), 200),
                match opt_str(p, "scopeKind") {
                    Some("personal") => tr!("範囲：個人", "scope: personal"),
                    Some("task") => tr!("範囲：タスク", "scope: task"),
                    _ => tr!("範囲：プロジェクト", "scope: project"),
                }
            ),
            "skill_deploy_apply" => match plan() {
                Some(pl) => trf!(
                    "スキル「{}」を{}へ配置：{}",
                    "Deploy skill “{}” to {}: {}",
                    skill_name(pl["skillId"].as_str()),
                    adapter_label(pl["adapter"].as_str()),
                    pl["dest"]
                        .as_str()
                        .map(|d| display_path(std::path::Path::new(d)))
                        .unwrap_or_default()
                ),
                None => tr!(
                    "スキルを配置（計画が見つかりません）",
                    "Deploy a skill (plan not found)"
                )
                .into(),
            },
            "skill_toggle_apply" => match plan() {
                Some(pl) => trf!(
                    "スキル「{}」を{}で{}にする：{}",
                    "Set skill “{}” in {} to {}: {}",
                    skill_name(pl["skillId"].as_str()),
                    adapter_label(pl["adapter"].as_str()),
                    if pl["enabled"] == json!(true) {
                        tr!("有効", "enabled")
                    } else {
                        tr!("無効", "disabled")
                    },
                    pl["target"]
                        .as_str()
                        .map(|d| display_path(std::path::Path::new(d)))
                        .unwrap_or_default()
                ),
                None => tr!(
                    "スキルの有効/無効を変更（計画が見つかりません）",
                    "Enable or disable a skill (plan not found)"
                )
                .into(),
            },
            "skill_undeploy" => {
                let target: Option<String> = opt_str(p, "deploymentId").and_then(|id| {
                    self.db
                        .with(|c| {
                            Ok(c.query_row(
                                "SELECT target_path FROM deployments WHERE id=?1",
                                [id],
                                |r| r.get::<_, String>(0),
                            )
                            .ok())
                        })
                        .ok()
                        .flatten()
                });
                trf!(
                    "スキルの配置を外す：{}",
                    "Undeploy a skill: {}",
                    target
                        .map(|t| display_path(std::path::Path::new(&t)))
                        .unwrap_or_default()
                )
            }
            "skill_archive" | "skill_restore" => {
                let restore = method == "skill_restore";
                let name = opt_str(p, "skill")
                    .and_then(|k| self.resolve_skill_in(k, restore).ok())
                    .and_then(|id| self.skill_list_name(&id))
                    .unwrap_or_default();
                if restore {
                    trf!(
                        "スキル「{name}」のアーカイブを戻す",
                        "Restore archived skill “{name}”"
                    )
                } else {
                    trf!(
                        "スキル「{name}」をアーカイブ（一覧から外す。ファイルは消さない）",
                        "Archive skill “{name}” (removes it from the list; files are kept)"
                    )
                }
            }
            "skill_save_file" => trf!(
                "スキル「{}」の {} を保存（{}文字）",
                "Save {1} of skill “{0}” ({2} characters)",
                skill_name(opt_str(p, "skill")),
                opt_str(p, "path").unwrap_or(""),
                p.get("content")
                    .and_then(Value::as_str)
                    .map(|c| c.chars().count())
                    .unwrap_or(0)
            ),
            "session_launch" => match plan() {
                Some(pl) => {
                    let task = pl["taskId"]
                        .as_str()
                        .and_then(|t| self.task_get(t).ok())
                        .and_then(|t| t["title"].as_str().map(str::to_string))
                        .unwrap_or_default();
                    trf!(
                        "セッションを起動：タスク「{task}」・エージェント「{}」・{}",
                        "Launch a session: task “{task}”, agent “{}”, {}",
                        pl["profileName"].as_str().unwrap_or(tr!("なし", "none")),
                        pl["cwd"]
                            .as_str()
                            .map(|c| display_path(std::path::Path::new(c)))
                            .unwrap_or_default()
                    )
                }
                None => tr!(
                    "セッションを起動（計画が見つかりません）",
                    "Launch a session (plan not found)"
                )
                .into(),
            },
            "session_resume" => {
                let title = opt_str(p, "sessionId")
                    .and_then(|s| self.session_get(s).ok())
                    .map(|s| {
                        s["title"]
                            .as_str()
                            .or(s["taskTitle"].as_str())
                            .unwrap_or("")
                            .to_string()
                    })
                    .unwrap_or_default();
                trf!("セッションを再開：{title}", "Resume a session: {title}")
            }
            "session_resume_interrupted" => {
                let names: Vec<String> = self
                    .interrupted_list()
                    .unwrap_or_default()
                    .iter()
                    .filter(|r| r["resumable"] == json!(true))
                    .map(|r| r["label"].as_str().unwrap_or("").to_string())
                    .collect();
                trf!(
                    "途切れたセッションを再開（{}件）：{}",
                    "Resume interrupted sessions ({}): {}",
                    names.len(),
                    truncate(&names.join(tr!("、", ", ")), 200)
                )
            }
            "session_send" => {
                let text = p.get("text").and_then(Value::as_str).unwrap_or("");
                trf!(
                    "{}へ依頼を送信（{}文字）：{}",
                    "Send a request to {} ({} characters): {}",
                    run_label("runId"),
                    text.chars().count(),
                    truncate(text.trim(), 200)
                )
            }
            "session_stop" => trf!(
                "{}を停止（{}）",
                "Stop {} ({})",
                run_label("runId"),
                opt_str(p, "mode").unwrap_or("graceful")
            ),
            "context_fix_apply" => match plan() {
                Some(pl) => trf!(
                    "指示ファイル {} を直す（{}）",
                    "Fix the instruction file {} ({})",
                    pl["label"].as_str().unwrap_or(""),
                    crate::domain::instruction_check::fix_label(pl["fix"].as_str().unwrap_or(""))
                ),
                None => tr!(
                    "指示ファイルを直す（計画が見つかりません）",
                    "Fix an instruction file (plan not found)"
                )
                .into(),
            },
            other => other.to_string(),
        }
    }

    /// runの表示名（セッションの名前、なければタスク名）。
    pub(crate) fn run_label(&self, run_id: &str) -> String {
        self.db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT COALESCE(s.title, t.title) FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=?1",
                    [run_id],
                    |r| r.get::<_, String>(0),
                )
                .ok())
            })
            .ok()
            .flatten()
            .unwrap_or_else(|| run_id.to_string())
    }

    /// runを起動したエージェント（起動時snapshotのプロファイルIDと、現在の名前）。
    pub(crate) fn run_agent(&self, run_id: &str) -> Result<(Option<String>, Option<String>)> {
        self.db.with(|c| {
            c.query_row(
                "SELECT json_extract(s.profile_snapshot_json,'$.profileId'), p.name FROM runs r JOIN sessions s ON s.id=r.session_id
                 LEFT JOIN profiles p ON p.id=json_extract(s.profile_snapshot_json,'$.profileId') WHERE r.id=?1",
                [run_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))
        })
    }

    /// 稼働中のCLIのrun（シェル・エディタのペインを除く）。
    fn live_cli_runs(&self) -> usize {
        self.supervisor
            .live_runs()
            .iter()
            .filter(|id| !self.is_shell(id))
            .count()
    }

    /// runの起動の段数（人が起動したrunが0）。
    fn launch_depth(&self, run_id: &str) -> Result<i64> {
        self.db.with(|c| {
            Ok(c.query_row(
                "WITH RECURSIVE chain(id, parent, depth) AS (
                    SELECT id, parent_run_id, 0 FROM runs WHERE id=?1
                    UNION ALL SELECT r.id, r.parent_run_id, chain.depth+1 FROM runs r JOIN chain ON r.id=chain.parent WHERE chain.depth < 16
                 ) SELECT COALESCE(max(depth), 0) FROM chain",
                [run_id],
                |r| r.get(0),
            )?)
        })
    }

    /// 起動（runからは同時稼働数と段数の上限を確かめ、親のrunを記録する）。
    pub(crate) fn control_launch(
        &self,
        caller: &Caller,
        request_id: &str,
        plan_id: &str,
    ) -> Result<Value> {
        if let Caller::Run(parent) = caller {
            if self.live_cli_runs() >= MAX_LIVE_RUNS {
                return Err(AppError::denied(trf!(
                    "同時に稼働できるセッションの上限（{MAX_LIVE_RUNS}）に達しています",
                    "Reached the limit of simultaneously running sessions ({MAX_LIVE_RUNS})"
                )));
            }
            let depth = self.launch_depth(parent)? + 1;
            if depth > MAX_LAUNCH_DEPTH {
                return Err(AppError::denied(trf!(
                    "セッションから起動できるのは{MAX_LAUNCH_DEPTH}段までです",
                    "Sessions can launch up to {MAX_LAUNCH_DEPTH} levels deep"
                )));
            }
        }
        let r = self.session_launch(request_id, plan_id)?;
        if let (Caller::Run(parent), Some(run_id)) = (caller, r["runId"].as_str()) {
            self.db.with(|c| {
                c.execute(
                    "UPDATE runs SET parent_run_id=?2 WHERE id=?1",
                    params![run_id, parent],
                )?;
                Ok(())
            })?;
            self.emit("runs", Some(run_id));
        }
        Ok(with_quota_note(r))
    }

    fn hook_seq(&self, run_id: &str) -> Option<i64> {
        self.activity
            .lock()
            .get(run_id)
            .and_then(|a| a.last_hook_seq)
    }

    /// runが状態になるまで待つ。baseline（送信前のhookの連番）があれば、それより後の応答終了だけを数える。
    fn wait_run(
        &self,
        run_id: &str,
        until: &str,
        timeout_sec: u64,
        baseline: Option<Option<i64>>,
    ) -> Result<Value> {
        if !matches!(until, "response_finished" | "exited") {
            return Err(AppError::validation(tr!(
                "until は response_finished か exited です",
                "until must be response_finished or exited"
            )));
        }
        let ctx = self.run_ctx(run_id)?;
        if until == "response_finished" && ctx.adapter != Adapter::ClaudeCode {
            return Err(AppError::unsupported(trf!(
                "{}は応答終了を観測できません（--until exited を使ってください）",
                "Finished responses can't be observed with {} (use --until exited)",
                ctx.adapter.label()
            )));
        }
        let started = Instant::now();
        let deadline = started + Duration::from_secs(timeout_sec);
        loop {
            let ctx = self.run_ctx(run_id)?;
            let live = ctx.process_state.is_live();
            let (state, seq) = self
                .activity
                .lock()
                .get(run_id)
                .map(|a| (activity::effective_activity(a), a.last_hook_seq))
                .unwrap_or((ActivityState::Unknown, None));
            let waited = started.elapsed().as_secs_f64();
            if until == "exited" && !live {
                return Ok(
                    json!({ "runId": run_id, "reached": "exited", "processState": ctx.process_state, "waitedSec": waited }),
                );
            }
            if until == "response_finished" {
                if !live {
                    return Err(AppError::conflict(trf!(
                        "応答終了の前にセッションが終了しました（{}）",
                        "The session ended before the response finished ({})",
                        ctx.process_state.as_str()
                    )));
                }
                if state == ActivityState::ResponseFinished && baseline.is_none_or(|b| b != seq) {
                    return Ok(
                        json!({ "runId": run_id, "reached": "response_finished", "waitedSec": waited }),
                    );
                }
            }
            if Instant::now() >= deadline {
                return Err(AppError::conflict(trf!(
                    "{timeout_sec}秒以内に{}になりませんでした（今の状態：{}）",
                    "Not {} within {timeout_sec} seconds (current state: {})",
                    if until == "exited" {
                        tr!("終了", "exited")
                    } else {
                        tr!("応答終了", "response finished")
                    },
                    if live {
                        state.as_str()
                    } else {
                        ctx.process_state.as_str()
                    }
                ))
                .retryable());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    // ---- エージェントのファイル形式 ----

    /// 名前かIDからエージェント（アーカイブしていないもの）を1つ決める。
    pub(crate) fn resolve_agent(&self, p: &Value) -> Result<String> {
        self.resolve_agent_in(p, false)
    }

    /// 名前かIDから、アーカイブしたエージェントを1つ決める。
    pub(crate) fn resolve_archived_agent(&self, p: &Value) -> Result<String> {
        self.resolve_agent_in(p, true)
    }

    fn resolve_agent_in(&self, p: &Value, archived: bool) -> Result<String> {
        let what = if archived {
            tr!("アーカイブしたエージェント", "Archived agent")
        } else {
            tr!("エージェント", "Agent")
        };
        let key = opt_str(p, "id")
            .or_else(|| opt_str(p, "name"))
            .ok_or_else(|| {
                AppError::validation(tr!(
                    "エージェントの名前かIDを指定してください",
                    "Specify the agent's name or ID"
                ))
            })?;
        let ids: Vec<String> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id FROM profiles WHERE (archived_at IS NOT NULL)=?2 AND (id=?1 OR name=?1) ORDER BY id=?1 DESC",
            )?;
            let v = st
                .query_map(params![key, archived], |r| r.get(0))?
                .collect::<std::result::Result<Vec<String>, _>>()?;
            Ok(v)
        })?;
        match ids.as_slice() {
            [] => Err(AppError::not_found(trf!(
                "{what}「{key}」が見つかりません",
                "{what} “{key}” was not found"
            ))),
            [one] => Ok(one.clone()),
            [first, ..] if first == key => Ok(first.clone()),
            _ => Err(AppError::conflict(trf!(
                "「{key}」という名前の{what}が複数あります。IDで指定してください",
                "{what} “{key}” matches more than one. Specify it by ID"
            ))),
        }
    }

    /// タイトル・名前かIDを、知識・スキルのIDへ。見つからない・同名が複数ならVALIDATION。
    fn resolve_refs(
        &self,
        table: &str,
        label_col: &str,
        what: &str,
        refs: &[String],
    ) -> Result<Vec<String>> {
        // IDはアーカイブ済みでも解決する（紐づけは残す。DEC-20261208-archive-skills・DEC-20261210-keep-links-on-agent-import）。名前・タイトルは有効なものだけ。
        let sql = format!(
            "SELECT id FROM {table} WHERE id=?1 OR ({label_col}=?1 AND archived_at IS NULL) ORDER BY id=?1 DESC"
        );
        let mut out = vec![];
        for r in refs {
            let ids: Vec<String> = self.db.with(|c| {
                let mut st = c.prepare(&sql)?;
                let v = st
                    .query_map([r], |x| x.get(0))?
                    .collect::<std::result::Result<Vec<String>, _>>()?;
                Ok(v)
            })?;
            match ids.as_slice() {
                [] => {
                    return Err(AppError::validation(trf!(
                        "{what}「{r}」が見つかりません",
                        "{what} “{r}” was not found"
                    )));
                }
                [one] => out.push(one.clone()),
                [first, ..] if first == r => out.push(first.clone()),
                _ => {
                    return Err(AppError::validation(trf!(
                        "{what}「{r}」が複数あります。IDで指定してください",
                        "{what} “{r}” matches more than one. Specify it by ID"
                    )));
                }
            }
        }
        Ok(out)
    }

    /// IDを書き出し用の参照へ（有効で同名がなければタイトル・名前、ほかはID）。
    /// アーカイブ済みは名前では取り込めない（同名の別の項目へ付け替わる）ので、常にIDで書く（DEC-20261210-keep-links-on-agent-import）。
    fn ref_labels(&self, table: &str, label_col: &str, ids: &[String]) -> Result<Vec<String>> {
        let one = format!("SELECT {label_col} FROM {table} WHERE id=?1 AND archived_at IS NULL");
        let count =
            format!("SELECT count(*) FROM {table} WHERE archived_at IS NULL AND {label_col}=?1");
        ids.iter()
            .map(|id| {
                self.db.with(|c| {
                    let label: Option<String> = c.query_row(&one, [id], |r| r.get(0)).ok();
                    Ok(match label {
                        Some(l) if c.query_row(&count, [&l], |r| r.get::<_, i64>(0))? == 1 => l,
                        _ => id.clone(),
                    })
                })
            })
            .collect()
    }

    fn agent_export(&self, id: &str) -> Result<Value> {
        let (_, name, cfg) = self.load_profile(id)?;
        let f = self.agent_file_of(&name, &cfg)?;
        Ok(
            json!({ "id": id, "name": name, "fileName": agent_file::file_name(&name), "content": agent_file::render(&f) }),
        )
    }

    fn agent_file_of(&self, name: &str, cfg: &ProfileConfig) -> Result<AgentFile> {
        Ok(AgentFile {
            name: name.to_string(),
            icon: cfg.icon.clone(),
            summary: cfg.summary.clone(),
            adapter: Some(cfg.adapter),
            model: Some(cfg.model.clone().unwrap_or_default()),
            knowledge: Some(self.ref_labels("knowledge_items", "title", &cfg.knowledge_ids)?),
            skills: Some(self.ref_labels("skills", "name", &cfg.skill_ids)?),
            tools: Some(self.ref_labels("tools", "name", &cfg.tool_ids)?),
            args: Some(cfg.extra_argv.clone()),
            context: Some(cfg.cli_context.clone()),
            autocompact: cfg.autocompact_tokens,
            instructions: cfg.instructions.clone().unwrap_or_default(),
            ..Default::default()
        })
    }

    /// 新しく作るエージェントの土台（DEC-20261219-agents-behavior-knowledge-project）。ファイルに context がなければリポジトリの設定まで読み込む
    fn new_agent_config(&self, adapter: Adapter) -> ProfileConfig {
        ProfileConfig {
            cli_context: crate::domain::profile::NEW_AGENT_CLI_CONTEXT.into(),
            ..self.default_profile_config(adapter)
        }
    }

    /// ファイルの内容をエージェントの設定へ。書かれていない項目は base の値を残す。
    fn agent_config_from_file(
        &self,
        f: &AgentFile,
        mut cfg: ProfileConfig,
    ) -> Result<ProfileConfig> {
        let non_empty = |s: &String| Some(s.clone()).filter(|s| !s.is_empty());
        if let Some(a) = f.adapter {
            cfg.adapter = a;
        }
        if let Some(m) = &f.model {
            cfg.model = non_empty(m);
        }
        if let Some(i) = &f.icon {
            cfg.icon = non_empty(i);
        }
        if let Some(s) = &f.summary {
            cfg.summary = non_empty(s);
        }
        if let Some(k) = &f.knowledge {
            cfg.knowledge_ids =
                self.resolve_refs("knowledge_items", "title", tr!("知識", "Knowledge"), k)?;
        }
        if let Some(s) = &f.skills {
            cfg.skill_ids = self.resolve_refs("skills", "name", tr!("スキル", "Skill"), s)?;
        }
        if let Some(t) = &f.tools {
            cfg.tool_ids = self.resolve_refs("tools", "name", tr!("ツール", "Tool"), t)?;
        }
        if let Some(a) = &f.args {
            cfg.extra_argv = a.clone();
        }
        if let Some(c) = &f.context {
            cfg.cli_context = c.clone();
        }
        if let Some(n) = f.autocompact {
            cfg.autocompact_tokens = Some(n);
        }
        cfg.instructions = non_empty(&f.instructions);
        Ok(cfg)
    }

    /// 同じ名前のエージェントがあれば更新して版を1つ増やす。new=true なら同名があればCONFLICT。
    /// 検証は画面からの保存（profile_save）と同じ。
    fn agent_import(&self, p: &Value) -> Result<Value> {
        let a = self.agent_import_prepare(p)?;
        let saved = self.profile_save(
            a.existing.as_ref().map(|e| e.0.as_str()),
            &a.file.name,
            &a.cfg,
            a.existing.as_ref().map(|e| e.1),
        )?;
        let warnings: Vec<Value> = saved["check"]["issues"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|i| i["severity"] == "warning")
            .map(|i| i["message"].clone())
            .collect();
        Ok(json!({
            "id": saved["id"], "name": saved["name"], "revision": saved["revision"],
            "created": a.existing.is_none(), "ignored": a.file.ignored, "notes": a.file.notes, "warnings": warnings,
        }))
    }

    /// 取り込む内容を読み、保存する設定を決める（保存しない）。確認の画面の差分も同じものから作る。
    fn agent_import_prepare(&self, p: &Value) -> Result<AgentImport> {
        let content = p.get("content").and_then(Value::as_str).ok_or_else(|| {
            AppError::validation(tr!(
                "content（ファイルの内容）を指定してください",
                "Specify content (the file contents)"
            ))
        })?;
        let new = p.get("new").and_then(Value::as_bool).unwrap_or(false);
        let f = agent_file::parse(content).map_err(AppError::validation)?;
        let same: Vec<String> = self.db.with(|c| {
            let mut st =
                c.prepare("SELECT id FROM profiles WHERE archived_at IS NULL AND name=?1")?;
            let v = st
                .query_map([&f.name], |r| r.get(0))?
                .collect::<std::result::Result<Vec<String>, _>>()?;
            Ok(v)
        })?;
        if same.len() > 1 {
            return Err(AppError::conflict(trf!(
                "「{}」という名前のエージェントが複数あります。画面で名前を変えてから取り込んでください",
                "More than one agent is named “{}”. Rename one on screen before importing",
                f.name
            )));
        }
        if new && !same.is_empty() {
            return Err(AppError::conflict(trf!(
                "「{}」という名前のエージェントが既にあります（--new を外すと更新します）",
                "An agent named “{}” already exists (drop --new to update it)",
                f.name
            )));
        }
        let existing = match same.into_iter().next() {
            Some(id) => {
                let (rev, _, cfg) = self.load_profile(&id)?;
                Some((id, rev, cfg))
            }
            None => None,
        };
        let base = match &existing {
            Some((_, _, cfg)) => cfg.clone(),
            None => self.new_agent_config(f.adapter.unwrap_or(Adapter::ClaudeCode)),
        };
        let cfg = self.agent_config_from_file(&f, base)?;
        Ok(AgentImport {
            file: f,
            existing,
            cfg,
        })
    }

    // ---- AI向けの同梱物 ----

    /// 「yoke 操作」エージェントのひな形（保存しない。画面の新規作成の初期値にする）。
    pub fn profile_template(&self) -> Result<Value> {
        let f = agent_file::parse(operator_asset()).map_err(AppError::internal)?;
        let base = self.new_agent_config(f.adapter.unwrap_or(Adapter::ClaudeCode));
        let cfg = self.agent_config_from_file(&f, base)?;
        Ok(json!({ "name": f.name, "config": cfg }))
    }

    /// yoke-cli の使い方のスキルをスキルの一覧へ追加する（既にあればそれを返す）。配置はスキル画面で行う。
    pub fn skill_install_bundled(&self) -> Result<Value> {
        const NAME: &str = "yoke-cli";
        let existing: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT id FROM skills WHERE name=?1 AND source_kind='managed' AND archived_at IS NULL",
                [NAME],
                |r| r.get(0),
            )
            .ok())
        })?;
        if let Some(id) = existing {
            return Ok(json!({ "id": id, "created": false }));
        }
        let parsed = parse_skill_md(skill_asset());
        let description = parsed
            .frontmatter
            .as_ref()
            .and_then(|f| f.get("description"))
            .and_then(|d| d.as_str())
            .unwrap_or(tr!(
                "yoke を yoke-cli コマンドで操作する",
                "Operate yoke with the yoke-cli command"
            ))
            .to_string();
        let s = self.skill_create(NAME, &description, parsed.body.trim())?;
        Ok(json!({ "id": s["id"], "created": true }))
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
                "session_stop"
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
