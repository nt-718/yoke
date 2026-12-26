//! yoke Tauriホスト。WebViewには限定的なドメインコマンドだけを公開する（汎用shell/fs/dialogは公開しない）。
//! フォルダ/ファイル選択はRust側でネイティブダイアログを開き、rendererから任意パスを受け取らない。

mod hotkey;
mod notify;
mod tab_windows;

use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::menu::{
    AboutMetadataBuilder, MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder,
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use yoke_core::adapters::pty::StopMode;
use yoke_core::app::{Core, InitOptions, Mode, UiSink};
use yoke_core::domain::profile::ProfileConfig;
use yoke_core::domain::types::Adapter;
use yoke_core::error::{AppError, Result as CoreResult};
use yoke_i18n::{tr, trf};

/// メインウィンドウを前面に出す。閉じる（非表示）だけでなく、最小化（Dock）からも戻す。
/// 通知のクリック・Dockのクリック・メニュー操作など、利用者が yoke を呼び出したときに使う。
pub(crate) fn bring_to_front(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_minimized().unwrap_or(false) {
            let _ = w.unminimize();
        }
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub struct AppState {
    core: RwLock<Arc<Core>>,
    base_dir: PathBuf,
    quitting: AtomicBool,
    /// 終了してよいかを調べている間（⌘Qの連打で重ねない）
    quit_checking: AtomicBool,
    /// 画面側の未保存の下書き数（本文はメモリにしかないため、終了前に確認する）
    unsaved_drafts: AtomicUsize,
}

impl AppState {
    fn core(&self) -> Arc<Core> {
        self.core.read().clone()
    }
}

struct TauriSink {
    app: AppHandle,
}

impl UiSink for TauriSink {
    fn changed(&self, cursor: u64, entity: &str, id: Option<&str>) {
        if entity == "settings" {
            sync_menu_language(&self.app);
        }
        let _ = self.app.emit(
            "domain:changed",
            json!({ "cursor": cursor, "entity": entity, "id": id }),
        );
    }
    fn os_notify(&self, title: &str, body: &str, run_id: Option<&str>) {
        notify::send(&self.app, title, body, run_id);
    }
    fn terminal_detached(&self, run_id: &str, reason: &str) {
        let _ = self.app.emit(
            "terminal:detached",
            json!({ "runId": run_id, "reason": reason }),
        );
    }
    fn ui_command(&self, event: &str, payload: &Value) {
        if payload["focusWindow"] == true {
            bring_to_front(&self.app);
        }
        let _ = self.app.emit(event, payload);
    }
}

/// CommandResult形式（docs/14-ipc-contract.md）。
fn wrap<T: serde::Serialize>(r: CoreResult<T>) -> Value {
    match r {
        Ok(v) => json!({ "ok": true, "data": v }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

type Cmd = Result<Value, String>;

macro_rules! command {
    ($name:ident ( $($arg:ident : $ty:ty),* ) |$core:ident| $body:expr) => {
        #[tauri::command(async)]
        fn $name(state: State<'_, AppState>, $($arg: $ty),*) -> Cmd {
            let $core = state.core();
            #[allow(clippy::redundant_closure_call)]
            Ok(wrap((|| $body)()))
        }
    };
}

fn bridge_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.join("yoke-bridge");
    p.exists().then_some(p)
}

/// 同梱の yoke-cli（存在しなくても場所を返し、状態は cli_link が判定する）
fn cli_path() -> CoreResult<PathBuf> {
    let exe = std::env::current_exe().map_err(|e| {
        AppError::internal(trf!(
            "実行ファイルの場所を取得できません: {e}",
            "Can't get the executable's location: {e}"
        ))
    })?;
    let exe = exe.canonicalize().unwrap_or(exe);
    exe.parent().map(|d| d.join("yoke-cli")).ok_or_else(|| {
        AppError::internal(tr!(
            "実行ファイルのフォルダを取得できません",
            "Can't get the executable's folder"
        ))
    })
}

fn cli_link_path() -> CoreResult<PathBuf> {
    yoke_core::adapters::cli_link::default_link_path()
        .ok_or_else(|| AppError::internal(tr!("HOME が設定されていません", "HOME is not set")))
}

fn mode_file(base: &Path) -> PathBuf {
    base.join("mode.json")
}

fn read_mode(base: &Path) -> Mode {
    std::fs::read(mode_file(base))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| serde_json::from_value(v["mode"].clone()).ok())
        .unwrap_or(Mode::Real)
}

fn mode_root(base: &Path, mode: Mode) -> PathBuf {
    base.join(match mode {
        Mode::Real => "real",
        Mode::Demo => "demo",
    })
}

fn init_core(app: &AppHandle, base: &Path, mode: Mode) -> CoreResult<Arc<Core>> {
    let core = Core::init(
        InitOptions {
            mode,
            root: mode_root(base, mode),
            bridge_path: bridge_path(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            start_ingest: true,
            start_control: true,
        },
        Arc::new(TauriSink { app: app.clone() }),
    )?;
    if mode == Mode::Demo {
        core.demo_seed_if_empty()?;
    }
    core.start_background();
    Ok(core)
}

/// スマホの画面（DEC-20261224-phone-remote）を始める。画面のファイルは、アプリに同梱した dist から返す（開発中は先に `npm run build:web`）。
/// データを切り替えるときは、前のデータの待ち受けを閉じた後に呼ぶ（同じポートを使うため）。
fn start_remote(app: &AppHandle, core: &Core) {
    let resolver = app.asset_resolver();
    core.remote_start(Arc::new(move |path: &str| {
        resolver
            .get(path.to_string())
            .map(|a| (a.bytes, a.mime_type))
    }));
}

// ---- アプリ・設定 ----

command!(
    app_info()
        | core
        | {
            Ok(json!({
                "mode": core.mode, "version": core.app_version, "dataDir": yoke_core::util::display_path(&core.paths.root),
                "liveRuns": core.live_run_summaries(), "ingest": core.ingest_base().is_some(), "bridge": core.bridge_path.is_some(),
                "lang": yoke_i18n::lang().code(), "platform": std::env::consts::OS, "arch": std::env::consts::ARCH,
            }))
        }
);

#[tauri::command(async)]
fn app_set_mode(app: AppHandle, state: State<'_, AppState>, mode: Mode) -> Cmd {
    let cur = state.core();
    if cur.mode == mode {
        return Ok(wrap(Ok(json!({ "mode": mode }))));
    }
    if !cur.supervisor.live_runs().is_empty() {
        return Ok(wrap::<Value>(Err(AppError::conflict(tr!(
            "稼働中のセッションがあるため切り替えできません。停止してから切り替えてください",
            "Can't switch while a session is running. Stop it first"
        )))));
    }
    // 切替先を開けたのを確かめてから今のデータを手放す（切替先を別のyokeが使っていても、今の画面を続けられる）
    match init_core(&app, &state.base_dir, mode) {
        Ok(c) => {
            if let Err(e) = std::fs::write(
                mode_file(&state.base_dir),
                json!({ "mode": mode }).to_string(),
            ) {
                c.shutdown();
                c.release_instance();
                // 開いた切替先の言語になっているので、今のデータの言語へ戻す
                cur.apply_language();
                return Ok(wrap::<Value>(Err(e.into())));
            }
            hotkey::sync(&app, &c);
            *state.core.write() = c;
            cur.shutdown();
            cur.release_instance();
            start_remote(&app, &state.core());
            sync_menu_language(&app);
            let _ = app.emit("app:mode-changed", json!({ "mode": mode }));
            Ok(wrap(Ok(json!({ "mode": mode }))))
        }
        Err(e) => Ok(wrap::<Value>(Err(e))),
    }
}

/// 終了確認後のアプリ終了。confirm=trueで動いているものをすべて止めてから終了する。
/// confirm=falseは、失うもの（DEC-20261129-quit-confirmation）がなければ終了する。
#[tauri::command(async)]
fn app_quit(app: AppHandle, state: State<'_, AppState>, confirm: bool) -> Cmd {
    let core = state.core();
    let unsaved = state.unsaved_drafts.load(Ordering::SeqCst);
    if !confirm {
        let blockers = core.quit_blockers();
        if !blockers.is_empty() || unsaved > 0 {
            return Ok(wrap(Ok(
                json!({ "quit": false, "blockers": blockers, "unsavedDrafts": unsaved }),
            )));
        }
    }
    state.quitting.store(true, Ordering::SeqCst);
    core.stop_all_for_quit(std::time::Duration::from_secs(6));
    core.shutdown();
    app.exit(0);
    Ok(wrap(Ok(json!({ "quit": true }))))
}

/// 画面側の未保存の下書き数を受け取る（件数のみ。本文は受け取らない）。
#[tauri::command]
fn ui_set_unsaved_drafts(state: State<'_, AppState>, count: usize) -> Cmd {
    state
        .unsaved_drafts
        .store(count.min(10_000), Ordering::SeqCst);
    Ok(wrap(Ok(json!({}))))
}

/// 配色の設定値（"light" / "dark" / "system"）をウィンドウの外観（タイトルバー・WebViewのprefers-color-scheme）へ。DEC-20261127-light-and-system-theme
fn window_theme(pref: &str) -> Option<tauri::Theme> {
    match pref {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    }
}

/// ウィンドウの見た目を設定に合わせる：外観（タイトルバー・WebViewのprefers-color-scheme。システムに合わせるならmacOSに任せる。DEC-20261127-light-and-system-theme）、
/// 背景色（配色テーマの背景。WebViewの描画前に見える色）と背景透過・ぼかし（DEC-20261128-color-themes-and-transparency）・影（DEC-20261205-no-shadow-when-transparent）。
fn apply_window_look(w: &tauri::WebviewWindow, settings: &Value) {
    let pref = settings.get("theme").and_then(Value::as_str).unwrap_or("");
    let _ = w.set_theme(window_theme(pref));
    let light = window_theme(pref)
        .or_else(|| w.theme().ok())
        .is_some_and(|t| t == tauri::Theme::Light);
    let look = yoke_core::domain::appearance::window_look(settings, light);
    let (r, g, b, a) = look.background;
    let _ = w.set_background_color(Some(tauri::window::Color(r, g, b, a)));
    if look.blur {
        use tauri::window::{Effect, EffectState, EffectsBuilder};
        // 後ろのウィンドウ・デスクトップをぼかす素材。ウィンドウが非アクティブでも同じ見た目にする
        let _ = w.set_effects(
            EffectsBuilder::new()
                .effect(Effect::UnderWindowBackground)
                .state(EffectState::Active)
                .build(),
        );
    } else {
        let _ = w.set_effects(None::<tauri::utils::config::WindowEffectsConfig>);
    }
    // ぼかしのない透過では影を付けない。前の表示の文字の形をした影が背景越しに残って見えるため（DEC-20261205-no-shadow-when-transparent）
    let _ = w.set_shadow(look.shadow);
    // タイトルバー（DEC-20261128-hide-window-buttons）：隠すときは内容を上端まで広げ（Overlay）、題名とボタンも隠す。移動は画面側のドラッグ領域で行う
    let _ = w.set_title_bar_style(if look.title_bar_hidden {
        tauri::TitleBarStyle::Overlay
    } else {
        tauri::TitleBarStyle::Visible
    });
    #[cfg(target_os = "macos")]
    set_title_and_buttons_hidden(w, look.title_bar_hidden);
}

/// 題名と閉じる・最小化・全画面のボタンを隠す／戻す（macOS。NSWindowはメインスレッドで操作する）。
/// set_title_bar_style と同じイベントループの順で実行されるため、スタイル変更の後に当たる。
#[cfg(target_os = "macos")]
fn set_title_and_buttons_hidden(w: &tauri::WebviewWindow, hidden: bool) {
    let win = w.clone();
    let _ = w.run_on_main_thread(move || {
        use objc2_app_kit::{NSWindow, NSWindowButton, NSWindowTitleVisibility};
        let Ok(ptr) = win.ns_window() else { return };
        if ptr.is_null() {
            return;
        }
        // SAFETY: Tauriが返す、このウィンドウのNSWindow。メインスレッド上で、ウィンドウが生きている間だけ参照する
        let ns: &NSWindow = unsafe { &*(ptr as *const NSWindow) };
        ns.setTitleVisibility(if hidden {
            NSWindowTitleVisibility::Hidden
        } else {
            NSWindowTitleVisibility::Visible
        });
        for b in [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(button) = ns.standardWindowButton(b) {
                button.setHidden(hidden);
            }
        }
    });
}

// ---- タブの別ウィンドウ（DEC-20261218-tab-windows）。中身は tab_windows.rs ----

/// 別ウィンドウを開く。開いていれば前に出す（中身は変えない）。bounds は論理座標の {x, y, w, h}。
/// focus `{runId, itemId?}` は、開いているウィンドウの中でその run へ移り、発言へ飛ぶ
#[tauri::command(async)]
fn tab_window_open(
    app: AppHandle,
    id: String,
    title: String,
    tabs: Value,
    bounds: Option<Value>,
    focus: Option<Value>,
) -> Cmd {
    tab_windows::open_window(app, id, title, tabs, bounds, focus)
}

/// 別ウィンドウの中身（開いたとき・最後に同期したもの）
#[tauri::command(async)]
fn tab_window_state(windows: State<'_, tab_windows::TabWindows>, id: String) -> Cmd {
    tab_windows::read_state(windows, id)
}

/// 別ウィンドウの中身をメインへ送る
#[tauri::command(async)]
fn tab_window_sync(
    app: AppHandle,
    windows: State<'_, tab_windows::TabWindows>,
    id: String,
    tabs: Value,
    active: Option<String>,
) -> Cmd {
    tab_windows::sync(app, windows, id, tabs, active)
}

/// 別ウィンドウのタブを中身ごとメインへ戻す
#[tauri::command(async)]
fn tab_window_return(app: AppHandle, id: String, tab: Value) -> Cmd {
    tab_windows::return_tab(app, id, tab)
}

/// 別ウィンドウを閉じる（中のタブはメインへ戻る）
#[tauri::command(async)]
fn tab_window_close(app: AppHandle, id: String) -> Cmd {
    tab_windows::close_window(app, id)
}

/// 保存した設定をウィンドウへ当てる（設定の変更後に画面から呼ぶ。引数は受け取らない）。
#[tauri::command]
fn ui_apply_appearance(app: AppHandle, state: State<'_, AppState>) -> Cmd {
    let settings = state.core().settings().unwrap_or_else(|_| json!({}));
    // 別ウィンドウ（DEC-20261218-tab-windows）にも同じ見た目を当てる
    for (label, w) in app.webview_windows() {
        if label == "main" || tab_windows::id_of_label(&label).is_some() {
            apply_window_look(&w, &settings);
        }
    }
    Ok(wrap(Ok(json!({}))))
}

#[tauri::command(async)]
fn window_hide(app: AppHandle) -> Cmd {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    Ok(wrap(Ok(json!({}))))
}

/// アプリごと隠す（前に使っていたアプリへ戻る。DEC-20261201-global-hotkey）。セッションは動き続ける。
#[tauri::command(async)]
fn app_hide(app: AppHandle) -> Cmd {
    #[cfg(target_os = "macos")]
    let _ = app.hide();
    #[cfg(not(target_os = "macos"))]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    Ok(wrap(Ok(json!({}))))
}

#[tauri::command(async)]
fn hotkey_status(app: AppHandle) -> Cmd {
    Ok(wrap(Ok(hotkey::status(&app))))
}

command!(settings_get() | core | core.settings());

#[tauri::command(async)]
fn settings_update(app: AppHandle, state: State<'_, AppState>, patch: Value) -> Cmd {
    let core = state.core();
    let save = || core.update_settings(&patch);
    Ok(wrap(
        match patch.get(hotkey::SETTING).and_then(Value::as_str) {
            Some(key) => hotkey::change(&app, key, save),
            None => save(),
        },
    ))
}

// ログインシェルからPATHを取得する（ユーザーが明示的に押した場合のみ。自動ではsourceしない）。
command!(
    settings_read_shell_path() | core | {
        let _ = &core;
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
        if ![
            "/bin/zsh",
            "/bin/bash",
            "/bin/sh",
            "/opt/homebrew/bin/fish",
            "/usr/local/bin/fish",
            "/opt/homebrew/bin/bash",
        ]
        .contains(&shell.as_str())
        {
            return Err(AppError::unsupported(tr!(
                "このシェルからの取得には対応していません。設定でフォルダを追加してください",
                "Reading from this shell isn't supported. Add folders in Settings"
            )));
        }
        let out = yoke_core::adapters::probe::run_with_timeout(
            Path::new(&shell),
            &["-l", "-c", "printf %s \"$PATH\""],
            std::time::Duration::from_secs(10),
            "/usr/bin:/bin:/usr/sbin:/sbin",
        )
        .map_err(|e| AppError::process(e.to_string()))?;
        let dirs: Vec<String> = out
            .stdout
            .trim()
            .split(':')
            .filter(|d| d.starts_with('/') && Path::new(d).is_dir())
            .map(str::to_string)
            .collect();
        Ok(json!({ "dirs": dirs, "shell": shell }))
    }
);

#[tauri::command(async)]
fn open_external(url: String) -> Cmd {
    let ok = url::Url::parse(&url)
        .ok()
        .filter(|u| matches!(u.scheme(), "https" | "http"));
    match ok {
        Some(u) => {
            let _ = std::process::Command::new("/usr/bin/open")
                .arg(u.as_str())
                .status();
            Ok(wrap(Ok(json!({}))))
        }
        None => Ok(wrap::<Value>(Err(AppError::validation(tr!(
            "http/httpsのリンクだけを開きます",
            "Only http/https links can be opened"
        ))))),
    }
}

// ---- プロジェクト・タスク ----

/// プロジェクトに入れるフォルダをネイティブのダイアログで選ぶ（rendererからパスを受け取らない。返すのは選択IDと候補のリポジトリ名）。
#[tauri::command(async)]
fn project_pick_folder(app: AppHandle, state: State<'_, AppState>, title: Option<String>) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(title.as_deref().unwrap_or(tr!(
            "リポジトリ、またはリポジトリをまとめたフォルダを選択",
            "Choose a repository or a folder containing repositories"
        )))
        .blocking_pick_folder();
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.folder_pick(&p)))
}
command!(project_create(name: String, picks: Value, base_pick_id: Option<String>) |core| core.project_create(&name, &picks, base_pick_id.as_deref()));
command!(project_sources() | core | core.project_sources());
command!(project_plan(name: String, picks: Value, base_pick_id: Option<String>, request: Value) |core| core.project_plan(&name, &picks, base_pick_id.as_deref(), &request));
command!(project_set_home(id: String, unit_id: Option<String>) |core| core.project_set_home(&id, unit_id.as_deref()));
command!(project_add_repos(id: String, pick_id: String, repos: Vec<String>) |core| core.project_add_repos(&id, &pick_id, &repos));
command!(project_add_detected(id: String, repos: Vec<String>) |core| core.project_add_detected(&id, &repos));
command!(project_remove_repo(id: String, repo: String) |core| core.project_remove_repo(&id, &repo));
command!(project_set_base(id: String, pick_id: Option<String>) |core| core.project_set_base(&id, pick_id.as_deref()));
command!(project_list(include_archived: Option<bool>) |core| core.project_list(include_archived.unwrap_or(false)));
command!(project_get(id: String) |core| core.project_get(&id));
command!(project_update(id: String, expected_revision: i64, patch: Value) |core| core.project_update(&id, expected_revision, &patch));
command!(project_archive(id: String) |core| core.project_archive(&id));
command!(project_restore(id: String) |core| core.project_restore(&id));
command!(project_reveal(id: String) |core| {
    let path = core.project_folder(&id)?;
    if !path.is_dir() {
        return Err(AppError::not_found(tr!("フォルダがありません", "The folder doesn't exist")));
    }
    let _ = std::process::Command::new("/usr/bin/open").arg(&path).status();
    Ok(json!({}))
});
// 外部アプリ（許可リストのエディタ・ターミナル・Finder）で作業フォルダ/変更ファイルを開く
command!(external_apps() | core | core.external_apps());
command!(open_in_app(target: String, app: Option<String>, kind: Option<String>, path: Option<String>) |core| core.open_in_app(&target, app.as_deref(), kind.as_deref(), path.as_deref()));
// シェルペイン：登録済みの作業フォルダでログインシェルを開く（コマンド文字列・パスは受け取らない）
command!(shell_open(target: String, rows: Option<u16>, cols: Option<u16>) |core| core.shell_open(&target, rows.unwrap_or(24), cols.unwrap_or(80)));
command!(shell_list(ids: Option<Vec<String>>) |core| Ok(json!(core.shell_list(ids.as_deref()))));
command!(shell_find(target: String, ids: Vec<String>) |core| core.shell_find(&target, &ids));
command!(shell_close(id: String, force: Option<bool>) |core| core.shell_close(&id, force.unwrap_or(false)));
command!(shell_terminate_leftovers(id: String) |core| core.shell_terminate_leftovers(&id));
// エディタペイン（DEC-20261127-editor-pane）：ユーザーのnvim/vimを登録済みの作業フォルダで開く。ファイルは作業フォルダからの相対パスだけ受け取る
command!(editor_open(target: String, rows: Option<u16>, cols: Option<u16>, path: Option<String>, line: Option<u32>) |core| core.editor_open(&target, rows.unwrap_or(24), cols.unwrap_or(80), path.as_deref(), line));
command!(editor_open_file(target: String, path: String, line: Option<u32>) |core| core.editor_open_file(&target, &path, line));
command!(editor_status() | core | core.editor_status());
// チャットのファイル参照（DEC-20261127-open-chat-file-refs）：登録済みの作業フォルダ内で実在するファイルの相対パスだけ返す
command!(file_ref_resolve(target: String, reference: String) |core| core.file_ref_resolve(&target, &reference));
// ファイル表示（DEC-20261129-file-viewers）：作業フォルダの中の Markdown・CSV・PDF・画像だけを読み取り専用で返す
command!(file_view(target: String, path: String, known_rev: Option<String>) |core| core.file_view(&target, &path, known_rev.as_deref()));
// プロジェクトの「ファイル」タブ（DEC-20261129-project-files-tab）：設定されている場所と、フォルダの直下の名前だけを返す
command!(project_places(id: String) |core| core.project_places(&id));
command!(file_tree(target: String, dir: Option<String>) |core| core.file_tree(&target, dir.as_deref()));
command!(file_view_list(target: String) |core| core.file_view_list(&target));
command!(file_ref_exists(target: String, references: Vec<String>) |core| core.file_ref_exists(&target, &references));
// Git操作（DEC-20261127-git-in-app）：対象は登録済みの作業フォルダ＋リポジトリ名。操作は git_op の op で限定する
command!(git_repo_state(workspace_id: String, repo: Option<String>) |core| core.git_repo_state(&workspace_id, repo.as_deref()));
// 本線で試す（DEC-20261203-try-on-main-clone）
command!(main_test_status(workspace_id: String, repo: Option<String>) |core| core.main_test_status(&workspace_id, repo.as_deref()));
command!(main_test_start(workspace_id: String, repo: Option<String>) |core| core.main_test_start(&workspace_id, repo.as_deref()));
command!(main_test_end(workspace_id: String, repo: Option<String>, forget: Option<bool>) |core| core.main_test_end(&workspace_id, repo.as_deref(), forget.unwrap_or(false)));
command!(main_test_list() | core | core.main_test_list());
command!(main_test_repos(workspace_id: String) |core| core.main_test_repos(&workspace_id));
command!(git_log(workspace_id: String, repo: Option<String>, limit: Option<usize>) |core| core.git_log(&workspace_id, repo.as_deref(), limit.unwrap_or(50)));
command!(git_branches(workspace_id: String, repo: Option<String>) |core| core.git_branches(&workspace_id, repo.as_deref()));
// 課題をyoke内で読む（DEC-20261127-issues-in-app）：取得だけ。課題の更新はしない
command!(issue_sources(project_id: String) |core| core.issue_sources(&project_id));
command!(issue_list(project_id: String, request: Value) |core| core.issue_list(&project_id, &request));
command!(issue_get(project_id: String, key: String) |core| core.issue_get(&project_id, &key));
command!(issue_set_backlog_projects(project_id: String, keys: Vec<String>) |core| core.issue_set_backlog_projects(&project_id, &keys));
command!(git_op(workspace_id: String, repo: Option<String>, op: String, args: Option<Value>) |core| core.git_op(&workspace_id, repo.as_deref(), &op, &args.unwrap_or(Value::Null)));
command!(task_create(project_id: String, title: String, objective: Option<String>) |core| core.task_create(&project_id, &title, objective.as_deref().unwrap_or("")));
command!(task_update(id: String, expected_revision: i64, patch: Value) |core| core.task_update(&id, expected_revision, &patch));
command!(task_get(id: String) |core| core.task_get(&id));
command!(task_list(filter: Option<Value>) |core| core.task_list(&filter.unwrap_or(json!({}))));

// ---- CLI ----

command!(agent_detect() | core | core.agent_detect());
command!(agent_list() | core | core.agent_list());
command!(agent_probe(id: String) |core| core.agent_probe(&id));
command!(agent_select(id: String) |core| { core.agent_select(&id)?; core.agent_list() });

#[tauri::command(async)]
fn agent_register_manual(app: AppHandle, state: State<'_, AppState>, adapter: Adapter) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(trf!(
            "{}の実行ファイルを選択",
            "Choose the {} executable",
            adapter.label()
        ))
        .blocking_pick_file();
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.agent_register_manual(adapter, &p)))
}
command!(codex_account_refresh() | core | core.refresh_codex_account(true));

// ---- セッション ----

command!(session_plan_launch(request: Value) |core| core.session_plan_launch(&request));
command!(session_launch(request_id: String, plan_id: String) |core| core.session_launch(&request_id, &plan_id));
command!(session_list(filter: Option<Value>) |core| core.session_list(&filter.unwrap_or(json!({}))));
command!(session_get(session_id: String) |core| core.session_get(&session_id));
// 新しいセッションで続ける（DEC-20261205-continue-in-new-session）：引き継ぎメモ（書き込まない）
command!(session_handoff_draft(run_id: String) |core| core.session_handoff_draft(&run_id));
command!(session_fork_draft(run_id: String, item_id: String) |core| core.session_fork_draft(&run_id, &item_id));
// 指示ファイルの診断と直し方（DEC-20261205-instruction-file-diagnosis）。直すファイルは yoke が診断から決める（画面からパスを受け取らない）
command!(context_check(request: Value) |core| core.context_check(&request));
command!(context_fix_plan(request: Value) |core| core.context_fix_plan(&request));
command!(context_fix_apply(plan_id: String) |core| core.context_fix_apply(&plan_id));
// 振り返り（DEC-20261205-context-review）
command!(run_context(run_id: String) |core| core.run_context(&run_id));
command!(context_analysis(run_id: String) |core| core.context_analysis(&run_id));
command!(run_guidance(run_id: String) |core| core.run_guidance(&run_id));
// 使っていないスキル（DEC-20261205-unused-skill-notice）
command!(agent_usage(id: String) |core| core.agent_usage(&id));
command!(context_recent(request: Option<Value>) |core| core.context_recent(&request.unwrap_or(json!({}))));
command!(session_rename(session_id: String, name: String) |core| core.session_rename(&session_id, &name));
// 途切れたセッションの一括再開（DEC-20261201-resume-interrupted-sessions）
command!(interrupted_list() | core | core.interrupted_list());
command!(interrupted_resume(run_ids: Vec<String>) |core| core.interrupted_resume(Some(&run_ids)));
command!(interrupted_dismiss() | core | core.interrupted_dismiss());
command!(session_input(run_id: String, data: Option<String>, binary: Option<Vec<u8>>) |core| {
    let bytes = match (data, binary) {
        (Some(d), _) => d.into_bytes(),
        (None, Some(b)) => b,
        _ => return Err(AppError::validation(tr!("入力がありません", "No input"))),
    };
    core.session_input(&run_id, &bytes).map(|_| json!({}))
});
command!(session_resize(run_id: String, rows: u16, cols: u16) |core| core.session_resize(&run_id, rows, cols).map(|_| json!({})));
command!(session_stop(run_id: String, mode: StopMode) |core| core.session_stop(&run_id, mode));
command!(session_ack(run_id: String, bytes: usize) |core| { core.supervisor.ack(&run_id, bytes); Ok(json!({})) });
command!(session_detach(run_id: String) |core| { core.supervisor.detach(&run_id); Ok(json!({})) });
command!(run_terminate_leftovers(run_id: String) |core| core.run_terminate_leftovers(&run_id));
command!(attention_list(include_closed: Option<bool>) |core| core.attention_list(include_closed.unwrap_or(false)));
command!(attention_dismiss(id: String) |core| core.attention_dismiss(&id).map(|_| json!({})));
command!(approval_pending(run_id: String) |core| Ok::<_, AppError>(core.approval_pending(&run_id)));
command!(approval_answer(run_id: String, id: String, answer: yoke_core::app::approvals::AnswerRequest) |core| core.approval_answer(&run_id, &id, answer));
command!(integration_diagnose(run_id: String) |core| core.integration_diagnose(&run_id));

/// 端末出力の購読。frameは [seq(8byte BE)][bytes]。購読解除してもCLIは終了しない。
#[tauri::command(async)]
fn session_attach(
    state: State<'_, AppState>,
    run_id: String,
    on_output: Channel<InvokeResponseBody>,
) -> Cmd {
    let core = state.core();
    let ch = on_output.clone();
    let info = core.supervisor.attach(
        &run_id,
        Box::new(move |seq, bytes| {
            let mut frame = Vec::with_capacity(bytes.len() + 8);
            frame.extend_from_slice(&seq.to_be_bytes());
            frame.extend_from_slice(bytes);
            ch.send(InvokeResponseBody::Raw(frame)).is_ok()
        }),
    );
    Ok(wrap(match info {
        Some(i) => Ok(serde_json::to_value(i).unwrap_or_default()),
        None => Err(AppError::not_found(tr!(
            "このセッションの端末はこのアプリの起動中には存在しません（終了済み・再起動前のセッション）",
            "This session's terminal doesn't exist in this app run (it ended or predates a restart)"
        ))),
    }))
}

// ---- Git ----

command!(git_changes(workspace_id: String) |core| core.git_changes(&workspace_id));
command!(git_diff(workspace_id: String, path: String, kind: String, repo: Option<String>) |core| core.git_diff(&workspace_id, &path, &kind, repo.as_deref()));
command!(project_repos(project_id: String) |core| core.project_repos(&project_id));
command!(project_repo_branches(project_id: String, repo: String) |core| core.project_repo_branches(&project_id, &repo));
command!(unit_list(project_id: String) |core| core.unit_list(&project_id));
command!(unit_move_targets(id: String) |core| core.unit_move_targets(&id));
command!(unit_move(id: String, project_id: String) |core| core.unit_move(&id, &project_id));
command!(unit_get(id: String) |core| core.unit_get(&id));
command!(unit_plan(project_id: String, request: Value) |core| core.unit_plan(&project_id, &request));
command!(unit_create(plan_id: String) |core| core.unit_create(&plan_id));
command!(unit_attach_docs(unit_id: String, pick_ids: Vec<String>) |core| core.unit_attach_docs(&unit_id, &pick_ids));

// ---- 課題から作業を始める（DEC-20261127-start-from-issue）。AIはユーザーのClaude Code（非対話モード）、課題はgh・Backlog API ----
command!(ai_work_sources() | core | core.ai_work_sources());
command!(ai_work_load_shell_env() | core | core.ai_work_load_shell_env());
command!(unit_attach_issues(project_id: String, unit_id: String, issues: Vec<String>) |core| core.unit_attach_issues(&project_id, &unit_id, &issues));

// ---- 自動化（DEC-20261127-automations） ----
command!(automation_list() | core | core.automation_list());
command!(automation_get(id: String) |core| core.automation_get(&id));
command!(automation_create(request: Value) |core| core.automation_create(&request));
command!(automation_update(id: String, expected_revision: i64, request: Value) |core| core.automation_update(&id, expected_revision, &request));
command!(automation_set_enabled(id: String, enabled: bool) |core| core.automation_set_enabled(&id, enabled));
command!(automation_delete(id: String) |core| core.automation_delete(&id));
command!(automation_run_now(id: String) |core| core.automation_run_now(&id));
command!(automation_firings(filter: Value) |core| core.automation_firings(&filter));

/// 作業の資料を選ぶ（複数可）。rendererには選択IDと名前だけを返す（DEC-20261126-new-work）
#[tauri::command(async)]
fn docs_pick_files(app: AppHandle, state: State<'_, AppState>) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(tr!(
            "作業の資料を選択（仕様・設計メモなど）",
            "Choose documents for the work (specs, design notes, etc.)"
        ))
        .blocking_pick_files();
    let paths: Vec<PathBuf> = picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.into_path().ok())
        .collect();
    if paths.is_empty() {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    }
    Ok(wrap(core.docs_pick(&paths)))
}
command!(unit_import(project_id: String, slug: String) |core| core.unit_import(&project_id, &slug));
command!(unit_check_remove(id: String) |core| core.unit_check_remove(&id));
command!(unit_remove(id: String) |core| core.unit_remove(&id));
command!(worktree_list(project_id: String) |core| core.worktree_list(&project_id));
command!(worktree_plan(project_id: String, name: String, branch: String, base: Option<String>) |core| core.worktree_plan(&project_id, &name, &branch, base.as_deref()));
command!(worktree_create(plan_id: String) |core| core.worktree_create(&plan_id));
command!(worktree_check_remove(worktree_id: String) |core| core.worktree_check_remove(&worktree_id));
command!(worktree_remove(worktree_id: String) |core| core.worktree_remove(&worktree_id));

// ---- Usage ----

command!(dashboard_query(request: Value) |core| core.dashboard_query(&request));
command!(usage_query(request: Value) |core| core.usage_query(&request));
command!(quota_list() | core | core.quota_cards());

// ---- 知識 ----

command!(knowledge_list(filter: Option<Value>) |core| core.knowledge_list(&filter.unwrap_or(json!({}))));
command!(knowledge_get(id: String) |core| core.knowledge_get(&id));
command!(knowledge_save(request: Value) |core| core.knowledge_save(&request));
command!(knowledge_archive(id: String, expected_revision: i64, archived: bool) |core| core.knowledge_archive(&id, expected_revision, archived));
command!(knowledge_history(id: String) |core| core.knowledge_history(&id));
command!(knowledge_revision(id: String, revision: i64) |core| core.knowledge_revision(&id, revision));
command!(knowledge_restore(id: String, revision: i64, expected_hash: String) |core| core.knowledge_restore(&id, revision, &expected_hash));
command!(knowledge_conflict(id: String, base_revision: i64) |core| core.knowledge_conflict(&id, base_revision));
command!(knowledge_copy_to_managed(id: String) |core| core.knowledge_copy_to_managed(&id));
command!(knowledge_native_locations(project_id: Option<String>) |core| core.knowledge_native_locations(project_id.as_deref()));
command!(knowledge_register_location(project_id: Option<String>, path: String) |core| core.knowledge_register_location(project_id.as_deref(), &path));

#[tauri::command(async)]
fn knowledge_register_native(app: AppHandle, state: State<'_, AppState>, request: Value) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(tr!(
            "参照登録する既存ファイル（Markdown等）を選択",
            "Choose an existing file to reference (Markdown, etc.)"
        ))
        .blocking_pick_file();
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.knowledge_register_native(&p, &request)))
}
command!(deployment_plan(request: Value) |core| core.deployment_plan(&request));
command!(deployment_apply(plan_id: String) |core| core.deployment_apply(&plan_id));
command!(deployment_list(artifact_id: Option<String>) |core| core.deployment_list(artifact_id.as_deref()));
command!(context_pack(ids: Vec<String>) |core| core.context_pack(&ids));
command!(context_pack_send(run_id: String, ids: Vec<String>) |core| core.context_pack_send(&run_id, &ids));
command!(session_paste_objective(run_id: String) |core| core.session_paste_objective(&run_id));
command!(run_activity(run_id: String) |core| core.run_activity(&run_id));
command!(session_mode_get(run_id: String) |core| core.session_mode_get(&run_id));
command!(session_mode_set(run_id: String, mode: String) |core| core.session_mode_set(&run_id, &mode));
command!(prompt_suggestion_get(run_id: String) |core| core.prompt_suggestion_get(&run_id));
command!(conversation_read(run_id: String, known_rev: Option<u64>) |core| core.conversation_read(&run_id, known_rev));
command!(session_now() | core | core.session_now());
command!(conversation_agents(run_id: String) |core| core.conversation_agents(&run_id));
command!(conversation_agent_read(run_id: String, agent_id: String, known_rev: Option<u64>) |core| core.conversation_agent_read(&run_id, &agent_id, known_rev));
command!(session_send_prompt(run_id: String, text: String, attachments: Option<Vec<String>>) |core| core.session_send_prompt_with(&run_id, &text, attachments.as_deref().unwrap_or(&[])));
command!(session_attach_data(run_id: String, data: String, name: Option<String>) |core| core.session_attach_data(&run_id, &data, name.as_deref()));
command!(session_attachment_remove(run_id: String, id: String) |core| core.session_attachment_remove(&run_id, &id).map(|_| json!({ "removed": true })));
command!(conversation_image(run_id: String, item_id: String, index: u32) |core| core.conversation_image(&run_id, &item_id, index));

/// 画像・ファイルを選んで添付する（DEC-20261128-chat-image-input・DEC-20261205-chat-file-attachments）。パスはネイティブのダイアログから受け取り、画面からは受け取らない。
/// Claude Code は画像とファイル（CSV・テキスト・PDF など）、Codex は画像だけ。
#[tauri::command(async)]
fn session_pick_attachments(app: AppHandle, state: State<'_, AppState>, run_id: String) -> Cmd {
    let core = state.core();
    let exts = match core.attachable_exts(&run_id) {
        Ok(e) => e,
        Err(e) => return Ok(wrap::<Value>(Err(e))),
    };
    let picked = app
        .dialog()
        .file()
        .set_title(tr!("添付するファイルを選択", "Choose files to attach"))
        .add_filter(tr!("添付できるファイル", "Attachable files"), &exts)
        .blocking_pick_files();
    let Some(files) = picked else {
        return Ok(wrap(Ok(json!({ "cancelled": true, "attachments": [] }))));
    };
    let mut out = vec![];
    let mut errors = vec![];
    for f in files {
        let Ok(p) = f.into_path() else { continue };
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        match core.session_attach_path(&run_id, &p) {
            Ok(a) => out.push(a),
            Err(e) => errors.push(json!({ "name": name, "message": e.message })),
        }
    }
    Ok(wrap(Ok(
        json!({ "cancelled": false, "attachments": out, "errors": errors }),
    )))
}
command!(session_slash_commands(run_id: String) |core| core.session_slash_commands(&run_id));
command!(session_subagents(run_id: String) |core| core.session_subagents(&run_id));
command!(task_set_favorite(id: String, on: bool) |core| core.task_set_favorite(&id, on));

// ---- スキル ----

command!(skill_source_candidates(project_id: Option<String>) |core| core.skill_source_candidates(project_id.as_deref()));
command!(skill_source_add_candidate(project_id: Option<String>, path: String) |core| core.skill_source_add_candidate(project_id.as_deref(), &path));
command!(skill_source_list() | core | core.skill_source_list());
command!(skill_source_remove(id: String) |core| core.skill_source_remove(&id).map(|_| json!({})));
command!(skill_scan() | core | core.skill_scan());
command!(skill_list(filter: Option<Value>) |core| core.skill_list(&filter.unwrap_or(json!({}))));
command!(skill_get(id: String) |core| core.skill_get(&id));
command!(skill_file_read(id: String, path: String) |core| core.skill_file_read(&id, &path));
command!(skill_validate(id: String) |core| core.skill_validate(&id));
command!(skill_create(name: String, description: String, body: Option<String>) |core| core.skill_create(&name, &description, body.as_deref().unwrap_or("")));
command!(skill_duplicate(id: String) |core| core.skill_duplicate(&id));
command!(skill_save_file(id: String, path: String, content: String, expected_hash: Option<String>) |core| core.skill_save_file(&id, &path, &content, expected_hash.as_deref()));
command!(skill_deploy_plan(id: String, adapter: Adapter, target: String, project_id: Option<String>) |core| core.skill_deploy_plan(&id, adapter, &target, project_id.as_deref()));
command!(skill_deploy_apply(plan_id: String) |core| core.skill_deploy_apply(&plan_id));
command!(skill_undeploy(deployment_id: String) |core| core.skill_undeploy(&deployment_id));
command!(skill_archive(id: String, archived: bool) |core| core.skill_archive(&id, archived));
command!(skill_toggle_plan(id: String, adapter: Adapter, enabled: bool, project_id: Option<String>) |core| core.skill_toggle_plan(&id, adapter, enabled, project_id.as_deref()));
command!(skill_toggle_apply(plan_id: String) |core| core.skill_toggle_apply(&plan_id));

#[tauri::command(async)]
fn skill_source_add_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
    adapter: Option<Adapter>,
) -> Cmd {
    let core = state.core();
    let picked = app
        .dialog()
        .file()
        .set_title(tr!(
            "スキルのフォルダ（SKILL.mdを含むフォルダの親）を選択",
            "Choose a skills folder (the parent of folders containing SKILL.md)"
        ))
        .blocking_pick_folder();
    let Some(p) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    let label = trf!(
        "手動登録: {}",
        "Added manually: {}",
        yoke_core::util::display_path(&p)
    );
    Ok(wrap(core.skill_source_add(
        &p,
        adapter,
        &label,
        "native_reference",
        false,
    )))
}

// ---- プレイブック（DEC-20261216-playbooks） ----

// チャットのブックマーク（DEC-20261218-chat-bookmarks）
command!(bookmark_list(filter: Value) |core| core.bookmark_list(&filter));
command!(bookmark_add(run_id: String, item_id: String) |core| core.bookmark_add(&run_id, &item_id));
command!(bookmark_remove(id: String) |core| core.bookmark_remove(&id));
command!(playbook_list(filter: Option<Value>) |core| core.playbook_list(&filter.unwrap_or(json!({}))));
command!(playbook_get(id: String) |core| core.playbook_get(&id));
command!(playbook_create(value: Value) |core| core.playbook_create(&value));
command!(playbook_save(id: String, value: Value, expected_revision: i64) |core| core.playbook_save(&id, &value, expected_revision));
command!(playbook_archive(id: String, expected_revision: i64, archived: bool) |core| core.playbook_archive(&id, expected_revision, archived));

// ---- ツール（DEC-20261202-tools-and-library） ----
// パスはネイティブのファイル選択から受け取り、画面からは受け取らない。

command!(tool_list(filter: Option<Value>) |core| core.tool_list(&filter.unwrap_or(json!({}))));
command!(tool_get(id: String) |core| core.tool_get(&id));
command!(tool_read(id: String) |core| core.tool_read(&id));
command!(tool_save(id: String, patch: Value, expected_revision: i64) |core| core.tool_save(&id, &patch, expected_revision));
command!(tool_archive(id: String, expected_revision: i64, archived: bool) |core| core.tool_archive(&id, expected_revision, archived));

fn pick_tool_file(app: &AppHandle) -> Option<PathBuf> {
    app.dialog()
        .file()
        .set_title(tr!(
            "スクリプトか OpenAPI のファイルを選択",
            "Choose a script or OpenAPI file"
        ))
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
}

#[tauri::command(async)]
fn tool_register_dialog(app: AppHandle, state: State<'_, AppState>) -> Cmd {
    let core = state.core();
    let Some(p) = pick_tool_file(&app) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.tool_register(&p, None, "", "")))
}

#[tauri::command(async)]
fn tool_relink_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    expected_revision: i64,
) -> Cmd {
    let core = state.core();
    let Some(p) = pick_tool_file(&app) else {
        return Ok(wrap(Ok(json!({ "cancelled": true }))));
    };
    Ok(wrap(core.tool_relink(&id, &p, expected_revision)))
}

// ---- プロファイル ----

command!(profile_list(include_archived: Option<bool>) |core| core.profile_list_with(include_archived.unwrap_or(false)));
command!(profile_get(id: String) |core| core.profile_get(&id));
command!(profile_check(config: ProfileConfig) |core| core.profile_check(&config));
command!(profile_save(id: Option<String>, name: String, config: ProfileConfig, expected_revision: Option<i64>) |core| core.profile_save(id.as_deref(), &name, &config, expected_revision));
command!(profile_archive(id: String) |core| core.profile_archive(&id).map(|_| json!({})));
command!(profile_restore(id: String) |core| core.profile_restore(&id));
command!(profile_template() | core | core.profile_template());
command!(skill_install_bundled() | core | core.skill_install_bundled());

// ---- yoke-cli（制御ソケット） ----

command!(control_confirm_list() | core | Ok::<_, AppError>(core.control_confirm_list()));
command!(screen_reply(id: String, ok: bool, data: Value, message: Option<String>) |core| core.screen_reply(&id, ok, data, message.as_deref()));
command!(control_confirm_answer(id: String, allow: bool, remember: bool) |core| core.control_confirm_answer(&id, allow, remember));
command!(control_audit_list(limit: Option<i64>) |core| core.control_audit_list(limit.unwrap_or(100)));
// アシスタントと変更案（DEC-20261128-hide-window-buttons）。反映・却下は画面からだけ（制御ソケットには出さない）
command!(assistant_state() | core | core.assistant_state());
command!(assistant_start(request: Value) |core| core.assistant_start(&request));
command!(proposal_list(filter: Option<Value>) |core| Ok::<_, AppError>(json!(core.proposal_list(&filter.unwrap_or(json!({})))?)));
command!(proposal_apply(id: String, expected_revision: i64) |core| core.proposal_apply(&id, expected_revision));
command!(proposal_apply_memory(id: String, expected_revision: i64, title: String, body: String, agent_ids: Vec<String>) |core| core.proposal_apply_memory(&id, expected_revision, &title, &body, &agent_ids));
command!(proposal_reject(id: String, reason: Option<String>) |core| core.proposal_reject(&id, reason.as_deref()));
command!(proposal_edit(id: String, expected_revision: i64, patch: Value) |core| core.proposal_edit(&id, expected_revision, &patch));
command!(proposal_handoff(id: String) |core| core.proposal_handoff(&id));
command!(
    cli_link_status()
        | _core
        | Ok::<_, AppError>(yoke_core::adapters::cli_link::status(
            &cli_path()?,
            &cli_link_path()?
        ))
);
command!(
    cli_link_install()
        | _core
        | yoke_core::adapters::cli_link::install(&cli_path()?, &cli_link_path()?)
);

// ---- スマホの画面（DEC-20261224-phone-remote）。登録・許可・解除はこの画面の操作だけ（yoke-cli・スマホの口には作らない） ----

command!(remote_status() | core | core.remote_status());
command!(remote_tailscale() | core | core.remote_tailscale());
command!(remote_pair_begin() | core | core.remote_pair_begin());
command!(remote_pair_cancel() | core | core.remote_pair_cancel());
command!(remote_pair_answer(id: String, allow: bool) |core| core.remote_pair_answer(&id, allow));
command!(remote_device_revoke(id: String) |core| core.remote_device_revoke(&id));

// ---- 保守 ----

command!(backup_create(label: Option<String>) |core| core.backup_create(label.as_deref().unwrap_or(tr!("手動", "Manual"))));
command!(backup_list() | core | core.backup_list());
#[tauri::command(async)]
fn backup_restore(app: AppHandle, state: State<'_, AppState>, backup_id: String) -> Cmd {
    let core = state.core();
    let r = core.backup_restore(&backup_id);
    hotkey::sync(&app, &core);
    Ok(wrap(r))
}
command!(retention_run() | core | core.run_retention());
command!(diagnostics() | core | core.diagnostics());

/// 最後に作ったメニューの言語（Lang::code。作る前は空）
static MENU_LANG: Mutex<&str> = Mutex::new("");

/// 表示言語（DEC-20261130-english-support）が変わっていたら、ネイティブメニューを作り直す
fn sync_menu_language(app: &AppHandle) {
    let code = yoke_i18n::lang().code();
    {
        let mut cur = MENU_LANG.lock();
        if cur.is_empty() || *cur == code {
            return;
        }
        *cur = code;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(e) = build_menu(&handle).and_then(|m| handle.set_menu(m)) {
            log::warn!("menu rebuild failed: {e}");
        }
    });
}

fn build_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let quit = MenuItemBuilder::with_id("yoke-quit", tr!("yokeを終了", "Quit yoke"))
        .accelerator("CmdOrCtrl+Q")
        .build(app)?;
    let close = MenuItemBuilder::with_id("yoke-close", tr!("ウィンドウを閉じる", "Close Window"))
        .accelerator("CmdOrCtrl+Shift+W")
        .build(app)?;
    // ワークスペース操作。WebViewへイベントで渡し、画面側の状態（タブ・ペイン）で処理する。
    let ws_item = |id: &str, label: &str, accel: &str| {
        MenuItemBuilder::with_id(id, label)
            .accelerator(accel)
            .build(app)
    };
    let workspace = SubmenuBuilder::new(app, tr!("ワークスペース", "Workspace"))
        .item(&ws_item(
            "ws-new-tab",
            tr!("新しいタブ", "New Tab"),
            "CmdOrCtrl+T",
        )?)
        .item(&ws_item(
            "ws-split-row",
            tr!("右に分割", "Split Right"),
            "CmdOrCtrl+D",
        )?)
        .item(&ws_item(
            "ws-split-col",
            tr!("下に分割", "Split Down"),
            "CmdOrCtrl+Shift+D",
        )?)
        .item(&ws_item(
            "ws-zoom",
            tr!("ペインを最大化／元に戻す", "Maximize / Restore Pane"),
            "CmdOrCtrl+Shift+Enter",
        )?)
        .separator()
        .item(&ws_item(
            "ws-next-tab",
            tr!("次のタブ", "Next Tab"),
            "CmdOrCtrl+Shift+BracketRight",
        )?)
        .item(&ws_item(
            "ws-prev-tab",
            tr!("前のタブ", "Previous Tab"),
            "CmdOrCtrl+Shift+BracketLeft",
        )?)
        .item(&ws_item(
            "ws-next-page-tab",
            tr!("ページの次のタブ", "Next Tab in Page"),
            "Alt+CmdOrCtrl+BracketRight",
        )?)
        .item(&ws_item(
            "ws-prev-page-tab",
            tr!("ページの前のタブ", "Previous Tab in Page"),
            "Alt+CmdOrCtrl+BracketLeft",
        )?)
        .item(&ws_item(
            "ws-hints",
            tr!(
                "ヒント（画面の項目をキーで押す）",
                "Hints (Press an Item by Key)"
            ),
            "CmdOrCtrl+L",
        )?)
        .item(&ws_item(
            "ws-next-attention",
            tr!("次の対応待ちへ", "Next Needing Attention"),
            "CmdOrCtrl+J",
        )?)
        .item(&ws_item(
            "ws-shell",
            tr!("シェルを開く（右に分割）", "Open Shell (Split Right)"),
            "Alt+CmdOrCtrl+T",
        )?)
        .item(&ws_item(
            "ws-editor",
            tr!("エディタを開く（右に分割）", "Open Editor (Split Right)"),
            "Alt+CmdOrCtrl+E",
        )?)
        .separator()
        .item(&ws_item(
            "ws-close",
            tr!("ペイン／タブを閉じる", "Close Pane / Tab"),
            "CmdOrCtrl+W",
        )?)
        .item(&ws_item(
            "ws-reopen-closed",
            tr!("閉じたタブを開き直す", "Reopen Closed Tab"),
            "CmdOrCtrl+Shift+T",
        )?)
        .build()?;
    let app_menu = SubmenuBuilder::new(app, "yoke")
        .item(&PredefinedMenuItem::about(
            app,
            Some(tr!("yokeについて", "About yoke")),
            Some(
                AboutMetadataBuilder::new()
                    .name(Some("yoke"))
                    .version(Some(env!("CARGO_PKG_VERSION")))
                    .build(),
            ),
        )?)
        .separator()
        .item(&PredefinedMenuItem::hide(
            app,
            Some(tr!("yokeを隠す", "Hide yoke")),
        )?)
        .item(&PredefinedMenuItem::hide_others(
            app,
            Some(tr!("ほかを隠す", "Hide Others")),
        )?)
        .separator()
        .item(&quit)
        .build()?;
    let edit = SubmenuBuilder::new(app, tr!("編集", "Edit"))
        .item(&PredefinedMenuItem::undo(
            app,
            Some(tr!("取り消す", "Undo")),
        )?)
        .item(&PredefinedMenuItem::redo(
            app,
            Some(tr!("やり直す", "Redo")),
        )?)
        .separator()
        .item(&PredefinedMenuItem::cut(app, Some(tr!("カット", "Cut")))?)
        .item(&PredefinedMenuItem::copy(app, Some(tr!("コピー", "Copy")))?)
        .item(&PredefinedMenuItem::paste(
            app,
            Some(tr!("ペースト", "Paste")),
        )?)
        .item(&PredefinedMenuItem::select_all(
            app,
            Some(tr!("すべてを選択", "Select All")),
        )?)
        .separator()
        // チャット・端末の検索（DEC-20261201-chat-terminal-search）。画面側でフォーカス中のペインの検索バーを開く
        .item(&ws_item("ws-find", tr!("検索", "Find"), "CmdOrCtrl+F")?)
        .build()?;
    let window = SubmenuBuilder::new(app, tr!("ウインドウ", "Window"))
        .item(&PredefinedMenuItem::minimize(
            app,
            Some(tr!("しまう", "Minimize")),
        )?)
        // タイトルバーのボタンを隠したとき（DEC-20261128-hide-window-buttons）も、拡大・フルスクリーンをメニューとキー（⌃⌘F）で使えるようにする
        .item(&PredefinedMenuItem::maximize(
            app,
            Some(tr!("拡大／縮小", "Zoom")),
        )?)
        .item(&PredefinedMenuItem::fullscreen(
            app,
            Some(tr!("フルスクリーンにする", "Enter Full Screen")),
        )?)
        .item(&close)
        .build()?;
    MenuBuilder::new(app)
        .items(&[&app_menu, &edit, &workspace, &window])
        .build()
}

/// 終了の要求。失うもの（DEC-20261129-quit-confirmation）がなければそのまま終了し、あれば画面で確認する。
/// nvimへの問い合わせと停止を待つ間も画面が固まらないよう、別スレッドで行う。
fn request_quit(app: &AppHandle) {
    if app
        .state::<AppState>()
        .quit_checking
        .swap(true, Ordering::SeqCst)
    {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        quit_or_confirm(&app);
        app.state::<AppState>()
            .quit_checking
            .store(false, Ordering::SeqCst);
    });
}

fn quit_or_confirm(app: &AppHandle) {
    let state = app.state::<AppState>();
    let core = state.core();
    let blockers = core.quit_blockers();
    let unsaved = state.unsaved_drafts.load(Ordering::SeqCst);
    if blockers.is_empty() && unsaved == 0 {
        state.quitting.store(true, Ordering::SeqCst);
        // 待機中のシェル・未保存のないエディタを止める
        core.stop_all_for_quit(std::time::Duration::from_secs(6));
        core.shutdown();
        app.exit(0);
        return;
    }
    bring_to_front(app);
    let _ = app.emit(
        "app:quit-requested",
        json!({ "blockers": blockers, "unsavedDrafts": unsaved }),
    );
}

/// データを開けないとき（別のyokeが使用中など）：理由を知らせて終了する（DEC-20261129-single-instance-per-data）。
fn refuse_to_start(app: &AppHandle, message: &str) -> ! {
    let title = tr!("yokeを起動できません", "Can't start yoke");
    eprintln!("{title}: {message}");
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    // setup はメインスレッドで動く。tauri-plugin-dialog の blocking_show はメインスレッドで使えない
    #[cfg(target_os = "macos")]
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(title)
        .set_description(message)
        .show();
    std::process::exit(1)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .try_init();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(hotkey::plugin())
        .manage(hotkey::Hotkey::default())
        .setup(|app| {
            // YOKE_DATA_DIR: 検証・開発用に保存先を切り替える（実データと分離するため）
            let base = match std::env::var_os("YOKE_DATA_DIR") {
                Some(d) if std::path::Path::new(&d).is_absolute() => std::path::PathBuf::from(d),
                _ => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&base)?;
            // 表示言語の「システムに合わせる」（DEC-20261130-english-support）。Coreが設定を読む前に決める
            if let Some(l) = sys_locale::get_locale() {
                yoke_i18n::set_system(yoke_i18n::Lang::from_locale(&l));
            }
            let mode = read_mode(&base);
            // データを開けないときの知らせも利用者の言語で出す（先に起動したyokeが書いた言語。なければシステム）
            let written =
                std::fs::read_to_string(mode_root(&base, mode).join(yoke_i18n::LANG_FILE));
            yoke_i18n::set_lang(yoke_i18n::resolve(
                written.as_deref().unwrap_or("").trim(),
                yoke_i18n::system(),
            ));
            let core = match init_core(app.handle(), &base, mode) {
                Ok(c) => c,
                Err(e) => refuse_to_start(app.handle(), &e.message),
            };
            // 保存した配色・デザイン・背景透過をウィンドウへ先に当てる（WebViewの描画前に、タイトルバーと背景色を合わせてちらつきを防ぐ）
            if let Some(w) = app.get_webview_window("main") {
                apply_window_look(&w, &core.settings().unwrap_or_else(|_| json!({})));
            }
            hotkey::sync(app.handle(), &core);
            start_remote(app.handle(), &core);
            app.manage(tab_windows::TabWindows::default());
            app.manage(AppState {
                core: RwLock::new(core),
                base_dir: base,
                quitting: AtomicBool::new(false),
                quit_checking: AtomicBool::new(false),
                unsaved_drafts: AtomicUsize::new(0),
            });
            let menu = build_menu(app.handle())?;
            app.set_menu(menu)?;
            *MENU_LANG.lock() = yoke_i18n::lang().code();
            app.on_menu_event(|app, ev| match ev.id().as_ref() {
                "yoke-quit" => request_quit(app),
                "yoke-close" => {
                    // 別ウィンドウ（DEC-20261218-tab-windows）が前なら、それを閉じる（タブはメインへ戻る）
                    if let Some(w) = tab_windows::focused(app) {
                        tab_windows::close(app, &w);
                    } else if let Some(w) = app.get_webview_window("main") {
                        let _ = w.hide();
                    }
                }
                id if id.starts_with("ws-") => {
                    // 別ウィンドウ（DEC-20261218-tab-windows）が前なら、その画面だけが受け取る（to で宛先を示す）。
                    // ⌘Wで閉じるペインがなければ、メインの画面はウィンドウを隠す（window_hide）・別ウィンドウは閉じる
                    let to = tab_windows::focused(app);
                    if to.is_none() {
                        bring_to_front(app);
                    }
                    let _ = app.emit(
                        "menu:workspace",
                        json!({ "action": &id[3..], "to": to.as_deref().unwrap_or("main") }),
                    );
                }
                _ => {}
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            // 別ウィンドウ（DEC-20261218-tab-windows）：利用者が閉じたらタブをメインへ戻す（終了中は戻さず、次の起動で開き直す）。位置はメインが覚える
            if let Some(id) = tab_windows::id_of_label(window.label()).map(str::to_string) {
                match event {
                    WindowEvent::CloseRequested { .. } => {
                        let state = window.app_handle().state::<AppState>();
                        if !state.quitting.load(Ordering::SeqCst) {
                            tab_windows::closed(window.app_handle(), &id);
                        }
                    }
                    WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                        tab_windows::moved(window, &id)
                    }
                    _ => {}
                }
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                // ウィンドウを閉じてもアプリと稼働中のセッションは動き続ける（Dockから再表示）
                let state = window.app_handle().state::<AppState>();
                if !state.quitting.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                    let _ = window.app_handle().emit("app:window-hidden", json!({}));
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            app_set_mode,
            app_quit,
            ui_set_unsaved_drafts,
            ui_apply_appearance,
            window_hide,
            app_hide,
            hotkey_status,
            settings_get,
            settings_update,
            settings_read_shell_path,
            open_external,
            project_pick_folder,
            project_create,
            project_sources,
            project_plan,
            project_set_home,
            project_add_repos,
            project_add_detected,
            project_remove_repo,
            project_set_base,
            project_list,
            project_get,
            project_update,
            project_archive,
            project_restore,
            project_reveal,
            external_apps,
            open_in_app,
            file_ref_resolve,
            file_ref_exists,
            file_view,
            file_view_list,
            project_places,
            file_tree,
            shell_open,
            shell_list,
            shell_find,
            shell_close,
            shell_terminate_leftovers,
            editor_open,
            editor_open_file,
            editor_status,
            git_repo_state,
            main_test_status,
            main_test_start,
            main_test_end,
            main_test_list,
            main_test_repos,
            git_log,
            git_branches,
            git_op,
            issue_sources,
            issue_list,
            issue_get,
            issue_set_backlog_projects,
            task_create,
            task_update,
            task_get,
            task_list,
            agent_detect,
            agent_list,
            agent_probe,
            agent_select,
            agent_register_manual,
            codex_account_refresh,
            session_plan_launch,
            session_launch,
            session_list,
            session_get,
            session_handoff_draft,
            session_fork_draft,
            context_check,
            context_fix_plan,
            context_fix_apply,
            run_context,
            context_analysis,
            run_guidance,
            agent_usage,
            context_recent,
            session_rename,
            interrupted_list,
            interrupted_resume,
            interrupted_dismiss,
            session_input,
            session_resize,
            session_stop,
            session_ack,
            session_detach,
            session_attach,
            run_terminate_leftovers,
            attention_list,
            attention_dismiss,
            approval_pending,
            approval_answer,
            integration_diagnose,
            git_changes,
            git_diff,
            project_repos,
            project_repo_branches,
            unit_list,
            unit_move_targets,
            unit_move,
            unit_get,
            unit_plan,
            unit_create,
            unit_import,
            unit_check_remove,
            unit_remove,
            worktree_list,
            worktree_plan,
            worktree_create,
            worktree_check_remove,
            worktree_remove,
            dashboard_query,
            usage_query,
            quota_list,
            knowledge_list,
            knowledge_get,
            knowledge_save,
            knowledge_archive,
            knowledge_history,
            knowledge_revision,
            knowledge_restore,
            knowledge_conflict,
            knowledge_copy_to_managed,
            knowledge_native_locations,
            knowledge_register_location,
            knowledge_register_native,
            deployment_plan,
            deployment_apply,
            deployment_list,
            context_pack,
            context_pack_send,
            session_paste_objective,
            run_activity,
            conversation_read,
            session_now,
            conversation_agents,
            conversation_agent_read,
            prompt_suggestion_get,
            session_mode_get,
            session_mode_set,
            unit_attach_docs,
            docs_pick_files,
            ai_work_sources,
            ai_work_load_shell_env,
            unit_attach_issues,
            automation_list,
            automation_get,
            automation_create,
            automation_update,
            automation_set_enabled,
            automation_delete,
            automation_run_now,
            automation_firings,
            session_send_prompt,
            session_attach_data,
            session_attachment_remove,
            session_pick_attachments,
            conversation_image,
            session_slash_commands,
            session_subagents,
            task_set_favorite,
            skill_source_candidates,
            skill_source_add_candidate,
            skill_source_list,
            skill_source_remove,
            skill_source_add_dialog,
            skill_scan,
            skill_list,
            skill_get,
            skill_file_read,
            skill_validate,
            skill_create,
            skill_duplicate,
            skill_save_file,
            skill_deploy_plan,
            skill_deploy_apply,
            skill_undeploy,
            skill_archive,
            skill_toggle_plan,
            skill_toggle_apply,
            profile_list,
            profile_get,
            profile_check,
            profile_save,
            profile_archive,
            profile_restore,
            profile_template,
            skill_install_bundled,
            bookmark_list,
            tab_window_open,
            tab_window_state,
            tab_window_sync,
            tab_window_return,
            tab_window_close,
            bookmark_add,
            bookmark_remove,
            playbook_list,
            playbook_get,
            playbook_create,
            playbook_save,
            playbook_archive,
            tool_list,
            tool_get,
            tool_read,
            tool_save,
            tool_archive,
            tool_register_dialog,
            tool_relink_dialog,
            control_confirm_list,
            control_confirm_answer,
            screen_reply,
            control_audit_list,
            assistant_state,
            assistant_start,
            proposal_list,
            proposal_apply,
            proposal_apply_memory,
            proposal_reject,
            proposal_edit,
            proposal_handoff,
            cli_link_status,
            cli_link_install,
            backup_create,
            backup_list,
            backup_restore,
            remote_status,
            remote_tailscale,
            remote_pair_begin,
            remote_pair_cancel,
            remote_pair_answer,
            remote_device_revoke,
            retention_run,
            diagnostics,
        ])
        .build(tauri::generate_context!())
        .expect("error while building yoke");
    app.run(|app, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            let state = app.state::<AppState>();
            if code.is_none()
                && !state.quitting.load(Ordering::SeqCst)
                && (!state.core().supervisor.live_runs().is_empty()
                    || state.unsaved_drafts.load(Ordering::SeqCst) > 0)
            {
                api.prevent_exit();
                request_quit(app);
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => bring_to_front(app),
        RunEvent::Exit => {
            let state = app.state::<AppState>();
            state
                .core()
                .stop_all_for_quit(std::time::Duration::from_secs(3));
        }
        _ => {}
    });
}
