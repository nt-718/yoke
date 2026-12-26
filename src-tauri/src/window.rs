use super::*;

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
pub(crate) fn apply_window_look(w: &tauri::WebviewWindow, settings: &Value) {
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

/// 最後に作ったメニューの言語（Lang::code。作る前は空）
pub(crate) static MENU_LANG: Mutex<&str> = Mutex::new("");

/// 表示言語（DEC-20261130-english-support）が変わっていたら、ネイティブメニューを作り直す
pub(crate) fn sync_menu_language(app: &AppHandle) {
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

pub(crate) fn build_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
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
pub(crate) fn request_quit(app: &AppHandle) {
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
