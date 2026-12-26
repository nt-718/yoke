use crate::*;

// ---- タブの別ウィンドウ（DEC-20261218-tab-windows）。中身は tab_windows.rs ----

/// 別ウィンドウを開く。開いていれば前に出す（中身は変えない）。bounds は論理座標の {x, y, w, h}。
/// focus `{runId, itemId?}` は、開いているウィンドウの中でその run へ移り、発言へ飛ぶ
#[tauri::command(async)]
pub(crate) fn tab_window_open(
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
pub(crate) fn tab_window_state(windows: State<'_, tab_windows::TabWindows>, id: String) -> Cmd {
    tab_windows::read_state(windows, id)
}

/// 別ウィンドウの中身をメインへ送る
#[tauri::command(async)]
pub(crate) fn tab_window_sync(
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
pub(crate) fn tab_window_return(app: AppHandle, id: String, tab: Value) -> Cmd {
    tab_windows::return_tab(app, id, tab)
}

/// 別ウィンドウを閉じる（中のタブはメインへ戻る）
#[tauri::command(async)]
pub(crate) fn tab_window_close(app: AppHandle, id: String) -> Cmd {
    tab_windows::close_window(app, id)
}

/// 保存した設定をウィンドウへ当てる（設定の変更後に画面から呼ぶ。引数は受け取らない）。
#[tauri::command]
pub(crate) fn ui_apply_appearance(app: AppHandle, state: State<'_, AppState>) -> Cmd {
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
pub(crate) fn window_hide(app: AppHandle) -> Cmd {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    Ok(wrap(Ok(json!({}))))
}

/// アプリごと隠す（前に使っていたアプリへ戻る。DEC-20261201-global-hotkey）。セッションは動き続ける。
#[tauri::command(async)]
pub(crate) fn app_hide(app: AppHandle) -> Cmd {
    #[cfg(target_os = "macos")]
    let _ = app.hide();
    #[cfg(not(target_os = "macos"))]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    Ok(wrap(Ok(json!({}))))
}
