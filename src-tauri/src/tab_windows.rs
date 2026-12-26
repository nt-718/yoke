//! タブの別ウィンドウ（DEC-20261218-tab-windows）。ワークスペースのタブを、メインとは別のウィンドウに出す。
//!
//! - 状態の持ち主はメインの画面（保存もメインがする）。別ウィンドウは中身（タブ・選んでいるタブ）を
//!   変えるたびに `tab_window_sync` で送り、メインへは `tab-window:*` のイベントで届ける。
//! - 別ウィンドウを利用者が閉じたら、タブはメインへ戻る（`tab-window:closed`）。アプリの終了で閉じたときは戻さず、
//!   次の起動でメインが同じ位置に開き直す。
//! - ウィンドウのラベルは `tab-<ID>`。ID は画面が作る `w_…`（英数字と `_` だけ）。WebView に渡す権限はメインと同じ。

use serde_json::{Value, json};
use std::collections::HashMap;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use super::{AppState, Cmd, apply_window_look, wrap};
use yoke_core::error::AppError;
use yoke_i18n::tr;

pub const LABEL_PREFIX: &str = "tab-";

/// 画面が作る別ウィンドウの ID か（ラベル・URL に入れるので文字を限る）
pub fn valid_id(id: &str) -> bool {
    id.len() <= 64
        && id.starts_with("w_")
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn label_of(id: &str) -> String {
    format!("{LABEL_PREFIX}{id}")
}

/// ラベルから別ウィンドウの ID（メインなどは None）
pub fn id_of_label(label: &str) -> Option<&str> {
    label.strip_prefix(LABEL_PREFIX).filter(|id| valid_id(id))
}

/// 開くときに渡した中身（別ウィンドウの画面が最初に読む）
#[derive(Default)]
pub struct TabWindows {
    initial: parking_lot::Mutex<HashMap<String, Value>>,
}

fn bad_id() -> AppError {
    AppError::validation(tr!("別ウィンドウの ID が不正です", "Invalid window ID"))
}

fn num(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// 別ウィンドウを開く。開いていれば前に出す（中身は変えない）。bounds は論理座標の {x, y, w, h}
pub fn open_window(
    app: AppHandle,
    id: String,
    title: String,
    tabs: Value,
    bounds: Option<Value>,
    focus: Option<Value>,
) -> Cmd {
    if !valid_id(&id) {
        return Ok(wrap::<Value>(Err(bad_id())));
    }
    let state = app.state::<AppState>();
    let windows = app.state::<TabWindows>();
    let label = label_of(&id);
    if let Some(w) = app.get_webview_window(&label) {
        if w.is_minimized().unwrap_or(false) {
            let _ = w.unminimize();
        }
        let _ = w.show();
        let _ = w.set_focus();
        // そのウィンドウの中で run のペインへ移り、発言へ飛ぶ（ブックマーク。DEC-20261218-chat-bookmarks）
        let run = focus
            .as_ref()
            .and_then(|f| f.get("runId"))
            .and_then(Value::as_str);
        if let Some(run) = run {
            let item = focus
                .as_ref()
                .and_then(|f| f.get("itemId"))
                .and_then(Value::as_str);
            let _ = w.emit_to(
                label.as_str(),
                "tab-window:focus",
                json!({ "id": id, "runId": run, "itemId": item }),
            );
        }
        return Ok(wrap(Ok(json!({ "id": id, "opened": false }))));
    }
    windows.initial.lock().insert(id.clone(), tabs);
    let title: String = title.chars().take(120).collect();
    let mut b = WebviewWindowBuilder::new(
        &app,
        &label,
        WebviewUrl::App(format!("index.html?window={id}").into()),
    )
    .title(if title.trim().is_empty() {
        "yoke".to_string()
    } else {
        title
    })
    .inner_size(1000.0, 700.0)
    .min_inner_size(520.0, 360.0)
    .hidden_title(true)
    .title_bar_style(tauri::TitleBarStyle::Overlay)
    .disable_drag_drop_handler();
    if let Some(v) = &bounds
        && let (Some(x), Some(y), Some(w), Some(h)) =
            (num(v, "x"), num(v, "y"), num(v, "w"), num(v, "h"))
        && w >= 200.0
        && h >= 150.0
    {
        b = b.inner_size(w, h).position(x, y);
    }
    match b.build() {
        Ok(w) => {
            let settings = state.core().settings().unwrap_or_else(|_| json!({}));
            apply_window_look(&w, &settings);
            Ok(wrap(Ok(json!({ "id": id, "opened": true }))))
        }
        Err(e) => {
            windows.initial.lock().remove(&id);
            Ok(wrap::<Value>(Err(AppError::internal(format!(
                "{}: {e}",
                tr!("別ウィンドウを開けません", "Can't open the window")
            )))))
        }
    }
}

/// 別ウィンドウの画面が最初に読む中身（開いたときに渡したもの）
pub fn read_state(windows: State<'_, TabWindows>, id: String) -> Cmd {
    if !valid_id(&id) {
        return Ok(wrap::<Value>(Err(bad_id())));
    }
    Ok(wrap(Ok(windows
        .initial
        .lock()
        .get(&id)
        .cloned()
        .unwrap_or(Value::Null))))
}

/// 別ウィンドウの中身が変わった（メインへ知らせ、メインが保存する）
pub fn sync(
    app: AppHandle,
    windows: State<'_, TabWindows>,
    id: String,
    tabs: Value,
    active: Option<String>,
) -> Cmd {
    if !valid_id(&id) {
        return Ok(wrap::<Value>(Err(bad_id())));
    }
    // 別ウィンドウを読み直したときに同じ中身から始める
    windows
        .initial
        .lock()
        .insert(id.clone(), json!({ "tabs": tabs, "active": active }));
    let _ = app.emit_to(
        "main",
        "tab-window:sync",
        json!({ "id": id, "tabs": tabs, "active": active }),
    );
    Ok(wrap(Ok(json!({}))))
}

/// 別ウィンドウのタブを1つメインへ戻す（「メインのウィンドウに戻す」）。タブの中身ごと渡す
pub fn return_tab(app: AppHandle, id: String, tab: Value) -> Cmd {
    if !valid_id(&id) {
        return Ok(wrap::<Value>(Err(bad_id())));
    }
    if !tab.is_object() {
        return Ok(wrap::<Value>(Err(AppError::validation(tr!(
            "戻すタブの形式が不正です",
            "Invalid tab to return"
        )))));
    }
    let _ = app.emit_to("main", "tab-window:return", json!({ "id": id, "tab": tab }));
    super::bring_to_front(&app);
    Ok(wrap(Ok(json!({}))))
}

/// 別ウィンドウを閉じる（タブがなくなった・⌘W で閉じた）。タブはメインへ戻す
pub fn close_window(app: AppHandle, id: String) -> Cmd {
    if !valid_id(&id) {
        return Ok(wrap::<Value>(Err(bad_id())));
    }
    close(&app, &id);
    Ok(wrap(Ok(json!({}))))
}

/// 閉じたことをメインへ知らせてから閉じる
pub fn close(app: &AppHandle, id: &str) {
    closed(app, id);
    if let Some(w) = app.get_webview_window(&label_of(id)) {
        let _ = w.destroy();
    }
}

/// 利用者が閉じた：タブはメインへ戻る
pub fn closed(app: &AppHandle, id: &str) {
    if let Some(ws) = app.try_state::<TabWindows>() {
        ws.initial.lock().remove(id);
    }
    let _ = app.emit_to("main", "tab-window:closed", json!({ "id": id }));
}

/// 位置・大きさが変わった（論理座標。メインが保存し、次の起動で同じ所に開く）
pub fn moved(window: &tauri::Window, id: &str) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) else {
        return;
    };
    if window.is_minimized().unwrap_or(false) {
        return;
    }
    let _ = window.app_handle().emit_to(
        "main",
        "tab-window:bounds",
        json!({
            "id": id,
            "x": pos.x as f64 / scale, "y": pos.y as f64 / scale,
            "w": size.width as f64 / scale, "h": size.height as f64 / scale,
        }),
    );
}

/// フォーカスのある別ウィンドウの ID（メニューの操作を届ける先）
pub fn focused(app: &AppHandle) -> Option<String> {
    app.webview_windows().into_iter().find_map(|(label, w)| {
        let id = id_of_label(&label)?;
        w.is_focused().unwrap_or(false).then(|| id.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_limited_to_safe_characters() {
        assert!(valid_id("w_abc123"));
        assert!(!valid_id("w_../x"));
        assert!(!valid_id("main"));
        assert!(!valid_id(&format!("w_{}", "a".repeat(80))));
        assert_eq!(id_of_label("tab-w_1"), Some("w_1"));
        assert_eq!(id_of_label("main"), None);
    }
}
