use crate::*;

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
pub(crate) fn app_set_mode(app: AppHandle, state: State<'_, AppState>, mode: Mode) -> Cmd {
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
pub(crate) fn app_quit(app: AppHandle, state: State<'_, AppState>, confirm: bool) -> Cmd {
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
pub(crate) fn ui_set_unsaved_drafts(state: State<'_, AppState>, count: usize) -> Cmd {
    state
        .unsaved_drafts
        .store(count.min(10_000), Ordering::SeqCst);
    Ok(wrap(Ok(json!({}))))
}

#[tauri::command(async)]
pub(crate) fn hotkey_status(app: AppHandle) -> Cmd {
    Ok(wrap(Ok(hotkey::status(&app))))
}

command!(settings_get() | core | core.settings());

#[tauri::command(async)]
pub(crate) fn settings_update(app: AppHandle, state: State<'_, AppState>, patch: Value) -> Cmd {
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
pub(crate) fn open_external(url: String) -> Cmd {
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

// ---- 保守 ----

command!(backup_create(label: Option<String>) |core| core.backup_create(label.as_deref().unwrap_or(tr!("手動", "Manual"))));
command!(backup_list() | core | core.backup_list());
#[tauri::command(async)]
pub(crate) fn backup_restore(app: AppHandle, state: State<'_, AppState>, backup_id: String) -> Cmd {
    let core = state.core();
    let r = core.backup_restore(&backup_id);
    hotkey::sync(&app, &core);
    Ok(wrap(r))
}
command!(retention_run() | core | core.run_retention());
command!(diagnostics() | core | core.diagnostics());
