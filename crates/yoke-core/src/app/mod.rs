//! アプリケーションサービス。ドメイン（純粋）とアダプタ（副作用）をつなぐユースケース。

use yoke_i18n::{tr, trf};

pub mod activity_log;
pub mod agents;
pub mod approvals;
pub mod assistant;
pub mod attachments;
pub mod automations;
pub mod bookmarks;
pub mod context;
pub mod control;
pub mod conversation;
pub mod demo;
pub mod editors;
pub mod executions;
pub mod external_apps;
pub mod file_view;
pub mod git;
pub mod interrupted;
pub mod issue_sources;
pub mod issues_view;
pub mod knowledge;
pub mod main_test;
mod maintenance;
pub mod observe;
pub mod playbooks;
pub mod profiles;
pub mod project_files;
pub mod project_repos;
pub mod projects;
pub mod proposals;
mod push;
pub mod remote;
pub mod screen;
pub mod session_mode;
pub mod sessions;
pub mod shells;
pub mod skills;
pub mod slash;
pub mod subagents;
pub mod suggest;
pub mod tools;
pub mod units;
pub mod usage;
pub mod workdocs;

#[cfg(test)]
mod e2e_tests;

use crate::adapters::control::ControlServer;
use crate::adapters::git::Git;
use crate::adapters::ingest::IngestServer;
use crate::adapters::instance::{InstanceError, InstanceLock};
use crate::adapters::pty::{ExitInfo, RunObserver, Supervisor};
use crate::domain::activity::RunActivity;
use crate::error::{AppError, Result};
use crate::persistence::Db;
use parking_lot::Mutex;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Params};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Real,
    Demo,
}

#[derive(Debug, Clone)]
pub struct DataPaths {
    pub root: PathBuf,
    pub db: PathBuf,
    pub knowledge: PathBuf,
    pub skills: PathBuf,
    pub backups: PathBuf,
    pub runtime: PathBuf,
    pub worktrees: PathBuf,
}

impl DataPaths {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            db: root.join("yoke.sqlite"),
            knowledge: root.join("knowledge"),
            skills: root.join("skills"),
            backups: root.join("backups"),
            runtime: root.join("runtime"),
            worktrees: root.join("worktrees"),
        }
    }
    fn ensure(&self) -> Result<()> {
        for d in [
            &self.root,
            &self.knowledge,
            &self.skills,
            &self.backups,
            &self.runtime,
            &self.worktrees,
        ] {
            std::fs::create_dir_all(d)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
            }
        }
        Ok(())
    }
}

/// UIへの通知口（Tauri側で実装）。
pub trait UiSink: Send + Sync + 'static {
    /// ドメインの変更通知（cursor付き）。UIは該当snapshotを再取得する。
    fn changed(&self, cursor: u64, entity: &str, id: Option<&str>);
    /// macOSの通知（設定で有効な場合のみ呼ばれる）。
    fn os_notify(&self, title: &str, body: &str, run_id: Option<&str>);
    /// 押すとタスクの画面を開く通知（任せたことの確認。DEC-20261226-hand-off）
    fn os_notify_task(&self, title: &str, body: &str, _task_id: &str) {
        self.os_notify(title, body, None);
    }
    fn terminal_detached(&self, run_id: &str, reason: &str);
    /// 画面を動かす指示（yoke-cli の screen・workspace。DEC-20261129-assistant-screen-control）。結果は screen_reply で返る。
    fn ui_command(&self, _event: &str, _payload: &Value) {}
}

pub struct NullSink;
impl UiSink for NullSink {
    fn changed(&self, _: u64, _: &str, _: Option<&str>) {}
    fn os_notify(&self, _: &str, _: &str, _: Option<&str>) {}
    fn terminal_detached(&self, _: &str, _: &str) {}
}

pub(crate) struct TokenEntry {
    pub run_id: String,
    /// 終了後の猶予（遅れて届くOTel flush等を受け付ける）
    pub expires: Option<Instant>,
}

pub struct Core {
    pub mode: Mode,
    pub paths: DataPaths,
    pub db: Arc<Db>,
    pub supervisor: Arc<Supervisor>,
    pub sink: Arc<dyn UiSink>,
    pub git: Option<Git>,
    pub bridge_path: Option<PathBuf>,
    pub app_version: String,
    pub(crate) ingest: Mutex<Option<IngestServer>>,
    pub(crate) ingest_base: Mutex<Option<String>>,
    pub(crate) tokens: Mutex<HashMap<String, TokenEntry>>,
    pub(crate) activity: Mutex<HashMap<String, RunActivity>>,
    /// チャットで答えられる承認・質問（メモリのみ。DEC-20261130-chat-approvals-questions）
    pub(crate) approvals: approvals::Approvals,
    pub(crate) ingest_stats: Mutex<HashMap<String, Value>>,
    /// 管理実行の親が、どこまでの履歴を見たか（実行 → seq。メモリのみ。DEC-20261226-task-orchestration）
    pub(crate) exec_seen: Mutex<HashMap<String, i64>>,
    /// まとめ役が次に進まずに止まっている作業（id → そのときの履歴の番号。進めば番号が変わる）
    pub(crate) exec_idle: Mutex<HashMap<String, i64>>,
    /// 始める前の質問に、人が返事を送った作業（id → そのときの履歴の番号）
    pub(crate) exec_answered: Mutex<HashMap<String, i64>>,
    /// 応答の終わりごとの見張り（run → 何回目か。新しい応答が来たら、前の見張りはやめる）
    pub(crate) exec_watch: Mutex<HashMap<String, u64>>,
    /// ワークスペースのシェルペイン（DBには保存しない）
    pub(crate) shells: Mutex<HashMap<String, shells::ShellInfo>>,
    /// 起動の計画に渡した最初のメッセージ（本文はDB・計画に残さない。キーは計画のID＝同じ文の起動が重なっても取り違えない。起動時に取り出す。DEC-20261129-prepare-diff-review）
    pub(crate) pending_prompts: Mutex<HashMap<String, String>>,
    /// ネイティブのダイアログで選んだフォルダ（rendererには選択IDだけを渡す。DBには保存しない）
    pub(crate) picks: Mutex<HashMap<String, project_repos::PickedFolder>>,
    /// 会話表示（CLIの会話ログの読込状態。DBには保存しない）
    pub(crate) conversations: Mutex<HashMap<String, conversation::ConvCache>>,
    /// 次の指示の候補（runごとに最新の1件。メモリのみ）
    pub(crate) suggestions: Mutex<HashMap<String, suggest::Suggestion>>,
    /// hook で観測した権限モード（会話ログがないときの表示用。メモリのみ）
    pub(crate) hook_modes: Mutex<HashMap<String, String>>,
    /// CLIが知らせた今の権限モード（OTLP logs のモードの変化・計画の承認の hook）。会話ログにモードの行が増えるまで使う（メモリのみ。DEC-20261202-plan-approval-in-chat・DEC-20261202-confirm-mode-switch）
    pub(crate) live_modes: Mutex<HashMap<String, session_mode::LiveMode>>,
    /// 作業の資料として選んだファイル（rendererには選択IDだけを渡す。DBには保存しない）
    pub(crate) doc_picks: Mutex<HashMap<String, workdocs::PickedDoc>>,
    /// ユーザーが押して読み込んだシェルの変数（BacklogのAPIキー等。メモリのみ）
    pub(crate) shell_env: Mutex<HashMap<String, String>>,
    /// エディタペインに渡すログインシェルの環境（初回に読む。メモリのみ。DEC-20261127-editor-pane）
    pub(crate) login_env: Mutex<Option<Vec<(String, String)>>>,
    /// Git操作（DEC-20261127-git-in-app）の実行中のリポジトリ
    pub(crate) git_busy: Mutex<std::collections::HashSet<PathBuf>>,
    /// BacklogのプロジェクトID・自分のユーザーID（"スペース|キー" → ID。DEC-20261127-issues-in-app）
    pub(crate) backlog_ids: Mutex<HashMap<String, u64>>,
    /// 自動化のワーカー（発火を順に処理する）
    pub(crate) automation_tx: OnceLock<crossbeam_channel::Sender<automations::AutoMsg>>,
    /// yoke-cli の制御ソケット（docs/15-cli-control-plan.md）
    pub(crate) control_server: Mutex<Option<ControlServer>>,
    pub(crate) control: control::ControlState,
    /// スマホの画面（受信口・登録の途中・変更の知らせ。DEC-20261224-phone-remote）
    pub(crate) remote: remote::RemoteState,
    /// 同じデータフォルダを2つのyokeで開かないためのロック（DEC-20261129-single-instance-per-data）。終了まで持つ
    instance: Mutex<Option<InstanceLock>>,
    cursor: AtomicU64,
    weak: OnceLock<Weak<Core>>,
}

struct ObserverBridge(OnceLock<Weak<Core>>);
impl RunObserver for ObserverBridge {
    fn on_exit(&self, run_id: &str, info: ExitInfo) {
        if let Some(core) = self.0.get().and_then(Weak::upgrade) {
            if core.is_shell(run_id) {
                core.handle_shell_exit(run_id, info);
            } else {
                core.handle_run_exit(run_id, info);
            }
        }
    }
    fn on_output_detached(&self, run_id: &str, reason: &str) {
        if let Some(core) = self.0.get().and_then(Weak::upgrade) {
            core.sink.terminal_detached(run_id, reason);
        }
    }
}

pub struct InitOptions {
    pub mode: Mode,
    pub root: PathBuf,
    pub bridge_path: Option<PathBuf>,
    pub app_version: String,
    pub start_ingest: bool,
    /// yoke-cli の制御ソケット（`<root>/control.sock`）を開く
    pub start_control: bool,
}

impl Core {
    pub fn init(opts: InitOptions, sink: Arc<dyn UiSink>) -> Result<Arc<Core>> {
        let paths = DataPaths::new(&opts.root);
        paths.ensure()?;
        // DBを開く前に確かめる。復旧処理は、ほかのyokeが管理中のセッションまで管理外にしてしまう（DEC-20261129-single-instance-per-data）
        let instance = InstanceLock::acquire(&paths.root).map_err(|e| match e {
            InstanceError::InUse(pid) => AppError::conflict(trf!(
                "別のyoke{}が同じデータを使っています。稼働中のセッションの記録が壊れるため、同時には開けません。先に起動したyokeを終了してください（開発用は YOKE_DATA_DIR で保存先を分けられます）",
                "Another yoke{} is using the same data. Opening it twice would break the records of running sessions, so quit the yoke that started first (for development, set YOKE_DATA_DIR to use a separate location)",
                pid.map(|p| trf!("（PID {p}）", " (PID {p})"))
                    .unwrap_or_default()
            )),
            InstanceError::Io(e) => e.into(),
        })?;
        let db = Arc::new(Db::open(&paths.db, &paths.backups)?);
        let observer = Arc::new(ObserverBridge(OnceLock::new()));
        let supervisor = Supervisor::new(observer.clone());
        let core = Arc::new(Core {
            mode: opts.mode,
            paths,
            db,
            supervisor,
            sink,
            git: Git::detect(),
            bridge_path: opts.bridge_path.filter(|p| p.exists()),
            app_version: opts.app_version,
            ingest: Mutex::new(None),
            ingest_base: Mutex::new(None),
            tokens: Mutex::new(HashMap::new()),
            activity: Mutex::new(HashMap::new()),
            approvals: approvals::Approvals::default(),
            ingest_stats: Mutex::new(HashMap::new()),
            exec_seen: Mutex::new(HashMap::new()),
            exec_idle: Mutex::new(HashMap::new()),
            exec_answered: Mutex::new(HashMap::new()),
            exec_watch: Mutex::new(HashMap::new()),
            shells: Mutex::new(HashMap::new()),
            pending_prompts: Mutex::new(HashMap::new()),
            picks: Mutex::new(HashMap::new()),
            conversations: Mutex::new(HashMap::new()),
            suggestions: Mutex::new(HashMap::new()),
            hook_modes: Mutex::new(HashMap::new()),
            live_modes: Mutex::new(HashMap::new()),
            doc_picks: Mutex::new(HashMap::new()),
            shell_env: Mutex::new(HashMap::new()),
            login_env: Mutex::new(None),
            git_busy: Mutex::new(std::collections::HashSet::new()),
            backlog_ids: Mutex::new(HashMap::new()),
            automation_tx: OnceLock::new(),
            control_server: Mutex::new(None),
            control: control::ControlState::default(),
            remote: remote::RemoteState::default(),
            instance: Mutex::new(Some(instance)),
            cursor: AtomicU64::new(1),
            weak: OnceLock::new(),
        });
        let _ = observer.0.set(Arc::downgrade(&core));
        let _ = core.weak.set(Arc::downgrade(&core));
        core.seed_settings()?;
        core.apply_language();
        // 最初から入れておくプレイブックとルール（失敗しても起動は続ける）
        if let Err(e) = core.sync_default_playbooks() {
            log::warn!("default playbooks failed: {e:?}");
        }
        if let Err(e) = core.sync_default_rules() {
            log::warn!("default rules failed: {e:?}");
        }
        // v2以前のプロジェクトのリポジトリを登録フォルダから補う（失敗しても起動は続ける）
        if let Err(e) = core.backfill_project_repos() {
            log::warn!("project repos backfill failed: {e:?}");
        }
        core.recover_after_restart()?;
        core.sweep_gone_leftovers()?;
        core.recover_write_journal()?;
        if opts.start_ingest && opts.mode == Mode::Real {
            match IngestServer::start(core.clone()) {
                Ok(srv) => {
                    *core.ingest_base.lock() = Some(srv.base_url());
                    *core.ingest.lock() = Some(srv);
                }
                Err(e) => log::error!("ingest server failed to start: {e}"),
            }
        }
        if opts.start_control {
            let bridge = Arc::new(control::ControlBridge(Arc::downgrade(&core)));
            match ControlServer::start(&core.paths.root.join("control.sock"), bridge) {
                Ok(srv) => *core.control_server.lock() = Some(srv),
                Err(e) => log::error!("control socket failed to start: {e}"),
            }
        }
        Ok(core)
    }

    pub(crate) fn try_arc(&self) -> Option<Arc<Core>> {
        self.weak.get().and_then(Weak::upgrade)
    }

    /// バックグラウンド処理（外部変更の検知、保持期間、アカウント情報の更新）。
    pub fn start_background(self: &Arc<Self>) {
        self.start_automation_worker();
        let weak = Arc::downgrade(self);
        std::thread::Builder::new()
            .name("yoke-maint".into())
            .spawn(move || {
                let mut tick: u64 = 0;
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    let Some(core) = weak.upgrade() else { break };
                    tick += 1;
                    let _ = core.scan_external_changes();
                    core.expire_tokens();
                    core.permission_sweep();
                    let _ = core.sweep_gone_leftovers();
                    // 自動化：予定時刻・承認待ちの継続（15秒ごと。初回は起動直後）
                    if tick % 3 == 1 {
                        core.automation_request_tick();
                    }
                    if tick % 120 == 1 {
                        let _ = core.run_retention();
                    }
                    // Codex のアカウント情報：Codex を使っているときだけ自動で取る（DEC-20261128-prune-weak-features）
                    if core.mode == Mode::Real
                        && tick % 180 == 6
                        && core.setting_bool("codexAccountAutoRefresh", true)
                        && core.codex_in_use()
                    {
                        let _ = core.refresh_codex_account(false);
                    }
                }
            })
            .ok();
    }

    pub fn shutdown(&self) {
        if let Some(srv) = self.ingest.lock().take() {
            srv.shutdown();
        }
        if let Some(srv) = self.control_server.lock().take() {
            srv.shutdown();
        }
        self.remote_shutdown();
    }

    /// データフォルダを手放す（デモ/実データの切替）。`shutdown` の後に呼ぶ。
    /// アプリの終了では呼ばない：停止処理が終わってプロセスが消えるまでロックを持つ。
    pub fn release_instance(&self) {
        self.instance.lock().take();
    }

    pub fn emit(&self, entity: &str, id: Option<&str>) {
        let c = self.cursor.fetch_add(1, Ordering::SeqCst);
        self.sink.changed(c, entity, id);
        self.remote.changes.push(entity, id);
    }

    pub fn ingest_base(&self) -> Option<String> {
        self.ingest_base.lock().clone()
    }

    // ---- settings ----

    fn seed_settings(&self) -> Result<()> {
        let defaults = default_settings();
        self.db.with(|c| {
            for (k, v) in defaults.as_object().unwrap() {
                c.execute(
                    "INSERT OR IGNORE INTO settings(key, value_json) VALUES(?1, ?2)",
                    rusqlite::params![k, v.to_string()],
                )?;
            }
            Ok(())
        })
    }

    pub fn settings(&self) -> Result<Value> {
        let mut m = Map::new();
        self.db.with(|c| {
            let mut st = c.prepare("SELECT key, value_json FROM settings")?;
            let rows =
                st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for r in rows {
                let (k, v) = r?;
                m.insert(k, serde_json::from_str(&v).unwrap_or(Value::Null));
            }
            Ok(())
        })?;
        Ok(Value::Object(m))
    }

    pub fn setting(&self, key: &str) -> Option<Value> {
        self.db
            .with(|c| {
                Ok(
                    c.query_row("SELECT value_json FROM settings WHERE key=?1", [key], |r| {
                        r.get::<_, String>(0)
                    })
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok()),
                )
            })
            .ok()
            .flatten()
    }

    pub fn setting_bool(&self, key: &str, default: bool) -> bool {
        self.setting(key)
            .and_then(|v| v.as_bool())
            .unwrap_or(default)
    }

    pub fn timezone(&self) -> chrono_tz::Tz {
        self.setting("timezone")
            .and_then(|v| v.as_str().and_then(crate::domain::period::parse_tz))
            .unwrap_or(chrono_tz::Asia::Tokyo)
    }

    pub fn extra_path_dirs(&self) -> Vec<PathBuf> {
        self.setting("extraPathDirs")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_str().map(PathBuf::from))
            .filter(|p| p.is_absolute())
            .collect()
    }

    /// 設定のモデルの既定（DEC-20261128-default-model）。空ならNone（CLIの既定）。
    pub fn default_model(&self, adapter: crate::domain::types::Adapter) -> Option<String> {
        let key = default_model_key(adapter);
        self.setting(key)
            .or_else(|| default_settings().get(key).cloned())
            .and_then(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
    }

    /// エージェントなしの起動で CLI に読ませる文脈（DEC-20261212-agentless-repo-settings）。未設定・不正な値なら既定（project）
    pub fn agentless_cli_context(&self) -> String {
        self.setting("agentlessCliContext")
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|s| crate::domain::profile::valid_cli_context(s))
            .unwrap_or_else(|| crate::domain::profile::AGENTLESS_CLI_CONTEXT_DEFAULT.into())
    }

    pub fn update_settings(&self, patch: &Value) -> Result<Value> {
        let obj = patch.as_object().ok_or_else(|| {
            AppError::validation(tr!(
                "設定はオブジェクトで指定してください",
                "Settings must be an object"
            ))
        })?;
        let defaults = default_settings();
        let old_tz = self.timezone();
        for (k, v) in obj {
            let Some(d) = defaults.get(k) else {
                return Err(AppError::validation(trf!(
                    "未知の設定: {k}",
                    "Unknown setting: {k}"
                )));
            };
            if std::mem::discriminant(d) != std::mem::discriminant(v)
                && !(d.is_number() && v.is_number())
            {
                return Err(AppError::validation(trf!(
                    "設定 {k} の型が不正です",
                    "Invalid type for setting {k}"
                )));
            }
            match k.as_str() {
                "timezone" => {
                    if crate::domain::period::parse_tz(v.as_str().unwrap_or("")).is_none() {
                        return Err(AppError::validation(tr!(
                            "タイムゾーン名が不正です（例: Asia/Tokyo）",
                            "Invalid time zone name (e.g. Asia/Tokyo)"
                        )));
                    }
                }
                "extraPathDirs" => {
                    for p in v.as_array().unwrap() {
                        let s = p.as_str().unwrap_or("");
                        if !Path::new(s).is_absolute() {
                            return Err(AppError::validation(tr!(
                                "PATHに追加するフォルダは絶対パスで指定してください",
                                "Folders added to PATH must be absolute paths"
                            )));
                        }
                    }
                }
                "sourceRoots" => {
                    let list = v.as_array().unwrap();
                    if list.len() > 32 {
                        return Err(AppError::validation(tr!(
                            "本線の置き場は32個までです",
                            "Up to 32 main clone locations"
                        )));
                    }
                    for p in list {
                        let s = p.as_str().unwrap_or("").trim();
                        let abs = Path::new(s).is_absolute() || s.starts_with("~/");
                        if !abs || s.split('/').any(|c| c == "..") {
                            return Err(AppError::validation(tr!(
                                "本線の置き場は絶対パスか ~/ から始まるパスで指定してください",
                                "Main clone locations must be absolute paths or start with ~/"
                            )));
                        }
                    }
                }
                "workspaceUnitsRoot" => {
                    let s = v.as_str().unwrap_or("").trim();
                    let abs = Path::new(s).is_absolute() || s.starts_with("~/");
                    if !s.is_empty() && !(abs && !s.split('/').any(|c| c == "..")) {
                        return Err(AppError::validation(tr!(
                            "作業フォルダの作成先は絶対パスか ~/ から始まるパスで指定してください（空なら ~/dev/worktrees）",
                            "The location for working folders must be an absolute path or start with ~/ (default ~/dev/worktrees)"
                        )));
                    }
                }
                "defaultEditor" | "defaultTerminalApp" => {
                    let id = v.as_str().unwrap_or("");
                    let want = if k == "defaultEditor" {
                        crate::adapters::external_apps::AppKind::Editor
                    } else {
                        crate::adapters::external_apps::AppKind::Terminal
                    };
                    if !id.is_empty()
                        && !crate::adapters::external_apps::find(id).is_some_and(|a| a.kind == want)
                    {
                        return Err(AppError::validation(trf!(
                            "{k} に指定できないアプリです",
                            "This app can't be used for {k}"
                        )));
                    }
                }
                "theme" => {
                    if !matches!(v.as_str(), Some("system" | "dark" | "light")) {
                        return Err(AppError::validation(tr!(
                            "配色は system・dark・light のどれかで指定してください",
                            "theme must be one of: system, dark, light"
                        )));
                    }
                }
                "language" => {
                    if !matches!(v.as_str(), Some("system" | "ja" | "en")) {
                        return Err(AppError::validation(yoke_i18n::tr!(
                            "言語は system・ja・en のどれかで指定してください",
                            "language must be one of: system, ja, en"
                        )));
                    }
                }
                "palette" => {
                    if !crate::domain::appearance::valid_palette(v.as_str().unwrap_or("")) {
                        return Err(AppError::validation(trf!(
                            "デザインは {} のどれかで指定してください",
                            "palette must be one of: {}",
                            crate::domain::appearance::palette_ids().join(tr!("・", ", "))
                        )));
                    }
                }
                "autocompactTokens" => {
                    let n = v.as_i64().unwrap_or(-1);
                    if n < 0 || !crate::domain::profile::valid_autocompact(n as u64) {
                        return Err(AppError::validation(trf!(
                            "自動で圧縮する量は {}〜{} トークン（CLI の既定なら 0）で指定してください",
                            "The auto-compact size must be {}–{} tokens (0 for the CLI default)",
                            crate::domain::profile::AUTOCOMPACT_MIN,
                            crate::domain::profile::AUTOCOMPACT_MAX
                        )));
                    }
                }
                "agentlessCliContext" => {
                    if !crate::domain::profile::valid_cli_context(v.as_str().unwrap_or("")) {
                        return Err(AppError::validation(tr!(
                            "エージェントなしで読み込む文脈は selected・project・all のどれかで指定してください",
                            "agentlessCliContext must be one of: selected, project, all"
                        )));
                    }
                }
                "contextWarnTokens" => {
                    let n = v.as_i64().unwrap_or(-1);
                    if n != 0 && !(10_000..=2_000_000).contains(&n) {
                        return Err(AppError::validation(tr!(
                            "会話の量の目安は 10000〜2000000 トークン（使わないなら 0）で指定してください",
                            "The conversation size guide must be 10000–2000000 tokens (0 to turn it off)"
                        )));
                    }
                }
                "windowOpacity" => {
                    if !crate::domain::appearance::valid_opacity(v.as_f64().unwrap_or(0.0)) {
                        return Err(AppError::validation(trf!(
                            "背景の不透明度は {}〜1 で指定してください",
                            "The background opacity must be {}–1",
                            crate::domain::appearance::OPACITY_MIN
                        )));
                    }
                }
                "backlogSpace" => {
                    let s = v.as_str().unwrap_or("").trim();
                    if !s.is_empty()
                        && crate::domain::issue_ref::normalize_backlog_space(s).is_none()
                    {
                        return Err(AppError::validation(tr!(
                            "Backlogのスペースは example.backlog.jp の形で指定してください",
                            "Set the Backlog space as example.backlog.jp"
                        )));
                    }
                }
                "issueBacklogProjects" => {
                    let ok = v.as_object().unwrap().values().all(|ks| {
                        ks.as_array().is_some_and(|a| {
                            a.len() <= 20
                                && a.iter().all(|k| {
                                    k.as_str().is_some_and(
                                        crate::adapters::issues::valid_backlog_project_key,
                                    )
                                })
                        })
                    });
                    if !ok {
                        return Err(AppError::validation(tr!(
                            "Backlogのプロジェクトキーは英大文字で始まり、英大文字・数字・_ で指定してください（例: CC）",
                            "Backlog project keys start with an uppercase letter and use uppercase letters, digits, and _ (e.g. CC)"
                        )));
                    }
                }
                remote::PORT_KEY => {
                    if !crate::domain::remote::valid_port(v.as_f64().unwrap_or(0.0)) {
                        return Err(AppError::validation(tr!(
                            "ポートは 1024〜65535 の数字で指定してください",
                            "The port must be a number from 1024 to 65535"
                        )));
                    }
                }
                remote::PUBLIC_HOST_KEY => {
                    let s = v.as_str().unwrap_or("").trim();
                    if !s.is_empty() && crate::domain::remote::normalize_public_host(s).is_none() {
                        return Err(AppError::validation(tr!(
                            "公開先の名前は mac.example.ts.net の形で指定してください（https で開ける名前）",
                            "Set the public name like mac.example.ts.net (a name that opens over https)"
                        )));
                    }
                }
                "globalHotkey" => {
                    crate::domain::hotkey::validate(v.as_str().unwrap_or(""))
                        .map_err(AppError::validation)?;
                }
                "paneEditor" => {
                    crate::adapters::editor::validate_setting(v.as_str().unwrap_or(""))
                        .map_err(AppError::validation)?;
                }
                control::ALLOWED_AGENTS_KEY => {
                    let a = v.as_array().unwrap();
                    if a.len() > 200
                        || !a
                            .iter()
                            .all(|x| x.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 64))
                    {
                        return Err(AppError::validation(tr!(
                            "確認なしで許可するエージェントはIDの一覧で指定してください",
                            "Agents allowed without confirmation must be a list of IDs"
                        )));
                    }
                }
                "aiDraftModel" | "assistantModel" | "defaultModelClaude" | "defaultModelCodex" => {
                    let s = v.as_str().unwrap_or("").trim();
                    if !s.is_empty() && !crate::domain::types::valid_model(s) {
                        return Err(AppError::validation(tr!(
                            "モデル名に使えない文字があります（例: sonnet、opus、haiku）",
                            "The model name has invalid characters (e.g. sonnet, opus, haiku)"
                        )));
                    }
                }
                "retentionRawDays" | "retentionDailyDays" | "backupGenerations"
                | "quotaStaleMinutes" | "terminalFontSize" => {
                    let n = v.as_f64().unwrap_or(0.0);
                    if !(1.0..=3650.0).contains(&n) {
                        return Err(AppError::validation(trf!(
                            "{k} の値が範囲外です",
                            "The value of {k} is out of range"
                        )));
                    }
                }
                _ => {}
            }
        }
        self.db.tx(|tx| {
            for (k, v) in obj {
                tx.execute("INSERT INTO settings(key, value_json) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json", rusqlite::params![k, v.to_string()])?;
            }
            Ok(())
        })?;
        if old_tz != self.timezone() {
            self.rebuild_rollups()?;
            self.automation_reschedule_all()?;
        }
        // 画面・メニューが新しい言語で読み直せるよう、通知の前に切り替える
        self.apply_language();
        if obj.contains_key("language")
            && let Err(e) = self.sync_default_playbooks()
        {
            log::warn!("default playbooks failed: {e:?}");
        }
        if obj
            .keys()
            .any(|k| k == remote::ENABLED_KEY || k == remote::PORT_KEY)
        {
            self.remote_sync();
        }
        self.emit("settings", None);
        self.settings()
    }

    /// 設定の言語（DEC-20261130-english-support）をこのプロセスの表示言語にする
    pub fn apply_language(&self) {
        let pref = self.setting("language");
        let pref = pref.as_ref().and_then(Value::as_str).unwrap_or("system");
        let l = yoke_i18n::resolve(pref, yoke_i18n::system());
        if yoke_i18n::lang() != l {
            // 読み取った会話にはyokeの文（「中断しました」など）が入っている。新しい言語で読み直す
            self.conversations.lock().clear();
        }
        yoke_i18n::set_lang(l);
        // yoke-cli は設定のDBを読まないため、制御ソケットの隣に書く
        let file = self.paths.root.join(yoke_i18n::LANG_FILE);
        if std::fs::read_to_string(&file).ok().as_deref() != Some(l.code())
            && let Err(e) = std::fs::write(&file, l.code())
        {
            log::warn!("language file: {e}");
        }
    }
}

/// CLIごとのモデルの既定の設定キー（DEC-20261128-default-model）
pub fn default_model_key(adapter: crate::domain::types::Adapter) -> &'static str {
    match adapter {
        crate::domain::types::Adapter::ClaudeCode => "defaultModelClaude",
        crate::domain::types::Adapter::Codex => "defaultModelCodex",
    }
}

pub fn default_settings() -> Value {
    let mut v = json!({
        "timezone": crate::domain::period::DEFAULT_TIMEZONE,
        "notificationsEnabled": false,
        "notifyApproval": true,
        "notifyInput": true,
        "notifyError": true,
        "notifyQuota": true,
        "quotaThresholds": [80, 95],
        "quotaStaleMinutes": 15,
        "terminalFontSize": 13,
        "terminalFontFamily": "SF Mono, Menlo, Monaco, monospace",
        "terminalScreenReader": false,
        "uiScale": 1.0,
        "theme": "system",
        "language": "system",
        "palette": crate::domain::appearance::DEFAULT_PALETTE,
        "windowTransparent": false,
        "windowOpacity": crate::domain::appearance::OPACITY_DEFAULT,
        "windowBlur": true,
        "windowTitleBarHidden": true,
        "retentionRawDays": 30,
        "retentionDailyDays": 180,
        "backupGenerations": 5,
        "extraPathDirs": [],
        "codexAccountAutoRefresh": true,
        "closeHidesWindow": true,
        "shellPanesEnabled": true,
        "paneEditor": "",
        "issueBacklogProjects": {},
        "defaultEditor": "",
        "defaultTerminalApp": "",
        "workspaceUnitsRoot": "",
        "backlogSpace": "",
        // 使わない（DEC-20261129-ai-entry-and-library）。保存済みの値が残っていても設定の保存が「未知の設定」で失敗しないよう残す
        "aiDraftModel": "",
        "controlActAllowedAgents": [],
        "assistantModel": "",
        "assistantAgentId": "",
        "defaultIntegration": { "activityEvents": true, "statusline": true, "telemetry": true, "statuslineMode": "wrap" }
    });
    // モデルの既定（DEC-20261128-default-model）：エージェントにモデルがないとき起動時に --model で渡す。空はCLIの既定
    // （json! の再帰の上限に当たるため、ここで足す）
    v["controlOpenAllowedAgents"] = json!([]);
    // 次の指示の候補：追加のモデル呼び出しが発生するので既定はオフ
    v["promptSuggestEnabled"] = json!(false);
    v["promptSuggestModel"] = json!("haiku");
    // どこからでも yoke を呼ぶキー（DEC-20261201-global-hotkey）。空は使わない
    v["globalHotkey"] = json!("");
    // 端末の ⌥ をメタキー（Esc＋キー）として送る（DEC-20261201-terminal-option-as-meta）。日本語・記号の入力を変えないよう既定はオフ
    v["terminalOptionAsMeta"] = json!(false);
    v["defaultModelClaude"] = json!("sonnet");
    v["defaultModelCodex"] = json!("");
    // 作業場所の案内（本線のクローンでは作業フォルダを作る・作業フォルダでは本線で試す）をセッションに渡す（DEC-20261203-try-on-main-clone）
    v["workspaceGuide"] = json!(true);
    // 本線のクローンの置き場（DEC-20261203-read-only-main-clone）。絶対パスか ~/。プロジェクトの作成で、ここのリポジトリから選ぶ
    v["sourceRoots"] = json!([]);
    // 会話の量の目安（トークン。DEC-20261205-context-gauge-warning）。超えたらペインの ctx の色を変える。0 は使わない
    v["contextWarnTokens"] = json!(CONTEXT_WARN_DEFAULT);
    // 自動で圧縮する量の既定（トークン。DEC-20261205-auto-compact-threshold）。0 は CLI の既定（渡さない）。エージェントで変えられる
    v["autocompactTokens"] = json!(0);
    // エージェントなしの起動で CLI に読ませる文脈（DEC-20261212-agentless-repo-settings）。selected・project・all
    v["agentlessCliContext"] = json!(crate::domain::profile::AGENTLESS_CLI_CONTEXT_DEFAULT);
    // スマホの画面（DEC-20261224-phone-remote）。待ち受けは 127.0.0.1 だけで、既定はオフ
    v[remote::ENABLED_KEY] = json!(false);
    v[remote::PORT_KEY] = json!(crate::domain::remote::DEFAULT_PORT);
    v[remote::PUBLIC_HOST_KEY] = json!("");
    v
}

/// 会話の量の目安の既定（トークン）
pub const CONTEXT_WARN_DEFAULT: i64 = 200_000;

// ---- 汎用の行→JSON変換（読取モデル用） ----

fn camel(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut up = false;
    for c in s.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

const BOOL_COLS: &[&str] = &[
    "read_only",
    "weak",
    "managed",
    "stop_requested",
    "selected",
    "auto_apply",
];

/// SELECT結果をJSON配列へ。列名はcamelCaseへ、`*_json`列は解釈して接尾辞を外す。
pub fn query_json<P: Params>(c: &Connection, sql: &str, params: P) -> Result<Vec<Value>> {
    let mut st = c.prepare_cached(sql)?;
    let names: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
    let mut rows = st.query(params)?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            let v = match r.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(x) => {
                    if BOOL_COLS.contains(&n.as_str()) {
                        Value::Bool(x != 0)
                    } else {
                        json!(x)
                    }
                }
                ValueRef::Real(x) => json!(x),
                ValueRef::Text(t) => {
                    let s = String::from_utf8_lossy(t).to_string();
                    if n.ends_with("_json") {
                        serde_json::from_str(&s).unwrap_or(Value::Null)
                    } else {
                        Value::String(s)
                    }
                }
                ValueRef::Blob(_) => Value::Null,
            };
            let key = camel(n.strip_suffix("_json").unwrap_or(n));
            m.insert(key, v);
        }
        out.push(Value::Object(m));
    }
    Ok(out)
}

pub fn query_one_json<P: Params>(c: &Connection, sql: &str, params: P) -> Result<Option<Value>> {
    Ok(query_json(c, sql, params)?.into_iter().next())
}

/// 冪等化：同じrequestIdの操作は保存済みの結果を返す。
pub fn idempotent<F>(
    core: &Core,
    request_id: &str,
    operation: &str,
    request: &Value,
    f: F,
) -> Result<Value>
where
    F: FnOnce() -> Result<Value>,
{
    if request_id.is_empty() || request_id.len() > 128 {
        return Err(AppError::validation(tr!(
            "requestIdが不正です",
            "Invalid requestId"
        )));
    }
    let hash = crate::util::sha256_hex(request.to_string().as_bytes());
    let existing: Option<(String, String, Option<String>)> = core.db.with(|c| {
        Ok(c.query_row(
            "SELECT request_hash, state, result_json FROM operation_requests WHERE request_id=?1",
            [request_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok())
    })?;
    if let Some((h, state, result)) = existing {
        if h != hash {
            return Err(AppError::conflict(tr!(
                "同じrequestIdで異なる内容の操作が要求されました",
                "A different operation was requested with the same requestId"
            )));
        }
        return match state.as_str() {
            "completed" => Ok(result
                .and_then(|r| serde_json::from_str(&r).ok())
                .unwrap_or(Value::Null)),
            "pending" => Err(AppError::conflict(tr!(
                "同じ操作を処理中です",
                "The same operation is in progress"
            ))
            .retryable()),
            _ => Err(AppError::conflict(tr!(
                "この操作は以前に失敗しました。新しい操作として再実行してください",
                "This operation failed before. Run it again as a new operation"
            ))),
        };
    }
    let now = crate::util::now_str();
    core.db.with(|c| {
        c.execute(
            "INSERT INTO operation_requests(request_id, operation, request_hash, state, created_at, updated_at) VALUES(?1,?2,?3,'pending',?4,?4)",
            rusqlite::params![request_id, operation, hash, now],
        )?;
        Ok(())
    })?;
    let res = f();
    let now = crate::util::now_str();
    core.db.with(|c| {
        match &res {
            Ok(v) => c.execute(
                "UPDATE operation_requests SET state='completed', result_json=?2, updated_at=?3 WHERE request_id=?1",
                rusqlite::params![request_id, v.to_string(), now],
            )?,
            Err(_) => c.execute("UPDATE operation_requests SET state='failed', updated_at=?2 WHERE request_id=?1", rusqlite::params![request_id, now])?,
        };
        Ok(())
    })?;
    res
}

/// plan（期限・hash付き）を保存する。
pub fn save_plan(core: &Core, kind: &str, plan: &Value, ttl_minutes: i64) -> Result<String> {
    let id = crate::util::new_id("plan");
    let now = crate::util::now();
    let expires = crate::util::ts(&(now + chrono::Duration::minutes(ttl_minutes)));
    let hash = crate::util::sha256_hex(plan.to_string().as_bytes());
    core.db.with(|c| {
        c.execute(
            "INSERT INTO plans(id, kind, plan_json, plan_hash, expires_at, created_at) VALUES(?1,?2,?3,?4,?5,?6)",
            rusqlite::params![id, kind, plan.to_string(), hash, expires, crate::util::ts(&now)],
        )?;
        Ok(())
    })?;
    Ok(id)
}

/// planを1回だけ取り出す。期限切れ・使用済み・種別違いはエラー。
pub fn take_plan(core: &Core, id: &str, kind: &str) -> Result<Value> {
    core.db.tx(|tx| {
        let row: Option<(String, String, String, Option<String>, String)> = tx
            .query_row(
                "SELECT kind, plan_json, expires_at, consumed_at, plan_hash FROM plans WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .ok();
        let Some((k, json, expires, consumed, hash)) = row else {
            return Err(AppError::not_found(tr!(
                "計画が見つかりません。もう一度プレビューしてください",
                "The plan was not found. Preview again"
            )));
        };
        if k != kind {
            return Err(AppError::validation(tr!(
                "計画の種類が一致しません",
                "The plan is of a different kind"
            )));
        }
        if consumed.is_some() {
            return Err(AppError::conflict(tr!(
                "この計画は既に実行されています",
                "This plan has already been run"
            )));
        }
        if crate::util::parse_ts(&expires).is_none_or(|e| e < crate::util::now()) {
            return Err(AppError::conflict(tr!(
                "計画の有効期限が切れました。もう一度プレビューしてください",
                "The plan has expired. Preview again"
            )));
        }
        if crate::util::sha256_hex(json.as_bytes()) != hash {
            return Err(AppError::internal(tr!(
                "計画の整合性を確認できません",
                "The plan's integrity can't be verified"
            )));
        }
        tx.execute(
            "UPDATE plans SET consumed_at=?2 WHERE id=?1",
            rusqlite::params![id, crate::util::now_str()],
        )?;
        Ok(serde_json::from_str(&json)?)
    })
}

impl crate::adapters::ingest::IngestHandler for Core {
    fn authorize(&self, token: &str) -> Option<String> {
        let tokens = self.tokens.lock();
        tokens
            .iter()
            .find(|(t, _)| crate::util::ct_eq(t, token))
            .and_then(|(_, e)| match e.expires {
                Some(exp) if exp < Instant::now() => None,
                _ => Some(e.run_id.clone()),
            })
    }
    fn handle_json(
        &self,
        run_id: &str,
        kind: crate::adapters::ingest::IngestKind,
        seq: Option<i64>,
        body: Value,
    ) -> std::result::Result<(), String> {
        use crate::adapters::ingest::IngestKind;
        let r = match kind {
            IngestKind::Hook => self.ingest_hook(run_id, seq, &body),
            IngestKind::Statusline => self.ingest_statusline(run_id, seq, &body),
            IngestKind::Permission
            | IngestKind::Decision
            | IngestKind::OtlpMetrics
            | IngestKind::OtlpLogs => Ok(()),
        };
        self.bump_stat(
            run_id,
            match kind {
                IngestKind::Hook => "hook",
                IngestKind::Statusline => "statusline",
                IngestKind::Permission | IngestKind::Decision => "permission",
                IngestKind::OtlpMetrics => "otel",
                IngestKind::OtlpLogs => "otelLogs",
            },
            r.is_ok(),
        );
        r.map_err(|e| e.message)
    }
    fn handle_permission(
        &self,
        run_id: &str,
        seq: Option<i64>,
        body: Value,
    ) -> std::result::Result<Option<String>, String> {
        let r = self.permission_register(run_id, seq, &body);
        self.bump_stat(run_id, "hook", r.is_ok());
        r.map_err(|e| e.message)
    }
    fn poll_decision(&self, run_id: &str, id: &str) -> crate::adapters::ingest::Poll {
        self.permission_poll(run_id, id)
    }
    fn handle_otlp(&self, run_id: &str, body: &[u8]) -> std::result::Result<(), String> {
        let r = self.ingest_otlp(run_id, body);
        self.bump_stat(run_id, "otel", r.is_ok());
        r.map_err(|e| e.message)
    }
    fn handle_otlp_logs(&self, run_id: &str, body: &[u8]) -> std::result::Result<(), String> {
        let r = self.ingest_otlp_logs(run_id, body);
        self.bump_stat(run_id, "otelLogs", r.is_ok());
        r.map_err(|e| e.message)
    }
    fn rejected(&self, reason: &str) {
        let mut s = self.ingest_stats.lock();
        let e = s.entry("_rejected".into()).or_insert_with(|| json!({}));
        let n = e.get(reason).and_then(Value::as_i64).unwrap_or(0);
        e[reason] = json!(n + 1);
    }
}

impl Core {
    fn bump_stat(&self, run_id: &str, channel: &str, ok: bool) {
        let mut s = self.ingest_stats.lock();
        let e = s.entry(run_id.to_string()).or_insert_with(|| json!({}));
        let key = format!("{channel}{}", if ok { "" } else { "Errors" });
        let n = e.get(&key).and_then(Value::as_i64).unwrap_or(0);
        e[&key] = json!(n + 1);
        e[format!("{channel}LastAt")] = json!(crate::util::now_str());
    }

    pub(crate) fn expire_tokens(&self) {
        let now = Instant::now();
        let expired: Vec<String> = {
            let mut t = self.tokens.lock();
            let ids: Vec<String> = t
                .iter()
                .filter(|(_, e)| e.expires.is_some_and(|x| x < now))
                .map(|(_, e)| e.run_id.clone())
                .collect();
            t.retain(|_, e| !e.expires.is_some_and(|x| x < now));
            ids
        };
        for run_id in expired {
            // 終了したrunの一時ファイル（アプリが作成したもの）のみ削除
            let dir = self.paths.runtime.join(&run_id);
            if dir.starts_with(&self.paths.runtime) {
                let _ = std::fs::remove_dir_all(dir);
            }
            self.activity.lock().remove(&run_id);
        }
    }
}
