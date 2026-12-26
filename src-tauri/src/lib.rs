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
use yoke_core::app::executions::Caller as ExecutionCaller;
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
        notify::send(
            &self.app,
            title,
            body,
            "navigate:run",
            json!({ "runId": run_id }),
        );
    }
    fn os_notify_task(&self, title: &str, body: &str, task_id: &str) {
        notify::send(
            &self.app,
            title,
            body,
            "navigate:task",
            json!({ "taskId": task_id }),
        );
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
        pub(crate) fn $name(state: State<'_, AppState>, $($arg: $ty),*) -> Cmd {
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

mod commands;
mod window;
use window::{MENU_LANG, apply_window_look, build_menu, request_quit, sync_menu_language};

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
            commands::settings::app_info,
            commands::settings::app_set_mode,
            commands::settings::app_quit,
            commands::settings::ui_set_unsaved_drafts,
            commands::windows::ui_apply_appearance,
            commands::windows::window_hide,
            commands::windows::app_hide,
            commands::settings::hotkey_status,
            commands::settings::settings_get,
            commands::settings::settings_update,
            commands::settings::settings_read_shell_path,
            commands::settings::open_external,
            commands::projects::project_pick_folder,
            commands::projects::project_create,
            commands::projects::project_sources,
            commands::projects::project_plan,
            commands::projects::project_set_home,
            commands::projects::project_add_repos,
            commands::projects::project_add_detected,
            commands::projects::project_remove_repo,
            commands::projects::project_set_base,
            commands::projects::project_list,
            commands::projects::project_get,
            commands::projects::project_update,
            commands::projects::project_archive,
            commands::projects::project_restore,
            commands::projects::external_apps,
            commands::projects::open_in_app,
            commands::projects::file_ref_resolve,
            commands::projects::file_ref_exists,
            commands::projects::file_view,
            commands::projects::file_view_list,
            commands::projects::project_places,
            commands::projects::file_tree,
            commands::projects::shell_open,
            commands::projects::shell_list,
            commands::projects::shell_find,
            commands::projects::shell_close,
            commands::projects::shell_terminate_leftovers,
            commands::projects::editor_open,
            commands::projects::editor_open_file,
            commands::projects::editor_status,
            commands::projects::git_repo_state,
            commands::projects::main_test_status,
            commands::projects::main_test_start,
            commands::projects::main_test_end,
            commands::projects::main_test_repos,
            commands::projects::git_log,
            commands::projects::git_branches,
            commands::projects::git_op,
            commands::projects::issue_sources,
            commands::projects::issue_list,
            commands::projects::issue_get,
            commands::projects::issue_set_backlog_projects,
            commands::projects::task_create,
            commands::projects::task_update,
            commands::projects::task_get,
            commands::projects::task_list,
            commands::agents::agent_detect,
            commands::agents::agent_list,
            commands::agents::agent_probe,
            commands::agents::agent_select,
            commands::agents::agent_register_manual,
            commands::agents::codex_account_refresh,
            commands::sessions::session_plan_launch,
            commands::sessions::session_launch,
            commands::sessions::session_list,
            commands::sessions::session_handoff_draft,
            commands::sessions::session_fork_draft,
            commands::sessions::context_check,
            commands::sessions::context_fix_plan,
            commands::sessions::context_fix_apply,
            commands::sessions::run_context,
            commands::sessions::context_analysis,
            commands::sessions::run_guidance,
            commands::sessions::agent_usage,
            commands::sessions::context_recent,
            commands::sessions::session_rename,
            commands::sessions::interrupted_list,
            commands::sessions::interrupted_resume,
            commands::sessions::interrupted_dismiss,
            commands::sessions::session_input,
            commands::sessions::session_resize,
            commands::sessions::session_stop,
            commands::sessions::session_ack,
            commands::sessions::session_detach,
            commands::sessions::session_attach,
            commands::sessions::run_terminate_leftovers,
            commands::sessions::attention_list,
            commands::sessions::attention_dismiss,
            commands::sessions::approval_pending,
            commands::sessions::approval_answer,
            commands::sessions::integration_diagnose,
            commands::projects::git_changes,
            commands::projects::git_diff,
            commands::projects::project_repos,
            commands::projects::project_repo_branches,
            commands::projects::unit_list,
            commands::projects::unit_move_targets,
            commands::projects::unit_move,
            commands::projects::unit_plan,
            commands::projects::unit_create,
            commands::automation::unit_import,
            commands::automation::unit_check_remove,
            commands::automation::unit_remove,
            commands::automation::worktree_list,
            commands::automation::worktree_plan,
            commands::automation::worktree_create,
            commands::automation::worktree_check_remove,
            commands::automation::worktree_remove,
            commands::automation::dashboard_query,
            commands::automation::usage_query,
            commands::automation::quota_list,
            commands::knowledge::knowledge_list,
            commands::knowledge::knowledge_get,
            commands::knowledge::knowledge_save,
            commands::knowledge::knowledge_archive,
            commands::knowledge::knowledge_history,
            commands::knowledge::knowledge_revision,
            commands::knowledge::knowledge_restore,
            commands::knowledge::knowledge_conflict,
            commands::knowledge::knowledge_copy_to_managed,
            commands::knowledge::knowledge_native_locations,
            commands::knowledge::knowledge_register_location,
            commands::knowledge::knowledge_register_native,
            commands::knowledge::deployment_plan,
            commands::knowledge::deployment_apply,
            commands::knowledge::context_pack,
            commands::knowledge::context_pack_send,
            commands::knowledge::session_paste_objective,
            commands::knowledge::run_activity,
            commands::knowledge::conversation_read,
            commands::knowledge::session_now,
            commands::knowledge::conversation_agents,
            commands::knowledge::conversation_agent_read,
            commands::knowledge::prompt_suggestion_get,
            commands::knowledge::session_mode_get,
            commands::knowledge::session_mode_set,
            commands::projects::unit_attach_docs,
            commands::automation::docs_pick_files,
            commands::projects::ai_work_sources,
            commands::projects::ai_work_load_shell_env,
            commands::projects::unit_attach_issues,
            commands::automation::automation_list,
            commands::automation::automation_get,
            commands::automation::automation_create,
            commands::automation::automation_update,
            commands::automation::automation_set_enabled,
            commands::automation::automation_delete,
            commands::automation::automation_run_now,
            commands::automation::automation_firings,
            commands::knowledge::session_send_prompt,
            commands::knowledge::session_attach_data,
            commands::knowledge::session_attachment_remove,
            commands::knowledge::session_pick_attachments,
            commands::knowledge::conversation_image,
            commands::knowledge::session_slash_commands,
            commands::knowledge::session_subagents,
            commands::knowledge::task_set_favorite,
            commands::library::skill_source_candidates,
            commands::library::skill_source_add_candidate,
            commands::library::skill_source_list,
            commands::library::skill_source_add_dialog,
            commands::library::skill_scan,
            commands::library::skill_list,
            commands::library::skill_get,
            commands::library::skill_file_read,
            commands::library::skill_validate,
            commands::library::skill_create,
            commands::library::skill_duplicate,
            commands::library::skill_save_file,
            commands::library::skill_deploy_plan,
            commands::library::skill_deploy_apply,
            commands::library::skill_undeploy,
            commands::library::skill_archive,
            commands::library::skill_toggle_plan,
            commands::library::skill_toggle_apply,
            commands::agents::profile_list,
            commands::agents::profile_get,
            commands::agents::profile_check,
            commands::agents::profile_save,
            commands::agents::profile_archive,
            commands::agents::profile_restore,
            commands::agents::profile_template,
            commands::agents::skill_install_bundled,
            commands::library::bookmark_list,
            commands::windows::tab_window_open,
            commands::windows::tab_window_state,
            commands::windows::tab_window_sync,
            commands::windows::tab_window_return,
            commands::windows::tab_window_close,
            commands::library::bookmark_add,
            commands::library::bookmark_remove,
            commands::library::playbook_list,
            commands::library::playbook_get,
            commands::library::playbook_create,
            commands::library::playbook_save,
            commands::library::playbook_archive,
            commands::executions::execution_list,
            commands::executions::executions_active,
            commands::executions::execution_get,
            commands::executions::execution_for_run,
            commands::executions::execution_events,
            commands::executions::execution_artifact,
            commands::executions::execution_start,
            commands::executions::execution_pause,
            commands::executions::execution_resume,
            commands::executions::execution_cancel,
            commands::executions::execution_decide,
            commands::library::tool_list,
            commands::library::tool_get,
            commands::library::tool_read,
            commands::library::tool_save,
            commands::library::tool_archive,
            commands::library::tool_register_dialog,
            commands::library::tool_relink_dialog,
            commands::control::control_confirm_list,
            commands::control::control_confirm_answer,
            commands::control::screen_reply,
            commands::control::control_audit_list,
            commands::control::assistant_state,
            commands::control::assistant_start,
            commands::control::proposal_list,
            commands::control::proposal_apply,
            commands::control::proposal_apply_memory,
            commands::control::proposal_reject,
            commands::control::proposal_edit,
            commands::control::proposal_handoff,
            commands::control::cli_link_status,
            commands::control::cli_link_install,
            commands::settings::backup_create,
            commands::settings::backup_list,
            commands::settings::backup_restore,
            commands::control::remote_status,
            commands::control::remote_tailscale,
            commands::control::remote_pair_begin,
            commands::control::remote_pair_cancel,
            commands::control::remote_pair_answer,
            commands::control::remote_device_revoke,
            commands::settings::retention_run,
            commands::settings::diagnostics,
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
