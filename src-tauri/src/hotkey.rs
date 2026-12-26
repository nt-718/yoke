//! どこからでも yoke を呼ぶキー（DEC-20261201-global-hotkey）。登録・解除はここだけで行い、WebViewにはプラグインのAPIを公開しない
//! （capabilities に global-shortcut の許可を足さない）。WebViewからは設定 `globalHotkey` の変更として届く。
//!
//! 押したときの行き先（対応待ちへ移るか、隠すか）は、画面の状態を知っているWebViewが決める。

use crate::bring_to_front;
use parking_lot::Mutex;
use serde_json::{Value, json};
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use yoke_core::app::Core;
use yoke_core::domain::hotkey::validate;
use yoke_core::error::{AppError, Result};
use yoke_i18n::trf;

pub(crate) const SETTING: &str = "globalHotkey";

#[derive(Default)]
struct Current {
    /// 登録できているキー
    accelerator: Option<String>,
    /// 保存したキーを登録できなかった理由
    error: Option<String>,
}

/// 登録の状態。登録はメインスレッドの処理を待つので、メインスレッド（キーを押したとき）からは触らない。
#[derive(Default)]
pub(crate) struct Hotkey(Mutex<Current>);

pub(crate) fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _, event| {
            if event.state == ShortcutState::Pressed {
                pressed(app);
            }
        })
        .build()
}

fn pressed(app: &AppHandle) {
    let front = app.get_webview_window("main").is_some_and(|w| {
        w.is_visible().unwrap_or(false)
            && !w.is_minimized().unwrap_or(false)
            && w.is_focused().unwrap_or(false)
    });
    if !front {
        // ⌘H などでアプリごと隠れているとき
        #[cfg(target_os = "macos")]
        let _ = app.show();
        bring_to_front(app);
    }
    let _ = app.emit("hotkey:pressed", json!({ "front": front }));
}

/// 登録を差し替える。登録できなければ、前のキーを残す（呼ばれなくなるより、今までどおり効く方がよい）。
fn switch(app: &AppHandle, cur: &mut Current, to: &str) -> Result<()> {
    if cur.accelerator.as_deref().unwrap_or("") == to {
        return Ok(());
    }
    // unregister_all は使わない：プラグインの内部のロックを持ったままメインスレッドを待つため、
    // 同時にキーを押されると止まる（2.4.1）
    let gs = app.global_shortcut();
    if !to.is_empty() {
        gs.register(to).map_err(|e| {
            AppError::conflict(trf!(
                "このキーを登録できません: {e}",
                "Can't register this key: {e}"
            ))
        })?;
    }
    if let Some(old) = cur.accelerator.take()
        && let Err(e) = gs.unregister(old.as_str())
    {
        log::warn!("hotkey unregister {old}: {e}");
    }
    cur.accelerator = (!to.is_empty()).then(|| to.to_string());
    Ok(())
}

/// 設定の変更：登録できたときだけ保存する。保存に失敗したら登録も戻す。
pub(crate) fn change(
    app: &AppHandle,
    to: &str,
    save: impl FnOnce() -> Result<Value>,
) -> Result<Value> {
    validate(to).map_err(AppError::validation)?;
    let state = app.state::<Hotkey>();
    let mut cur = state.0.lock();
    let before = cur.accelerator.clone().unwrap_or_default();
    switch(app, &mut cur, to)?;
    match save() {
        Ok(v) => {
            cur.error = None;
            Ok(v)
        }
        Err(e) => {
            let _ = switch(app, &mut cur, &before);
            Err(e)
        }
    }
}

/// 保存したキーに合わせる（起動・モードの切替・バックアップの復元のとき）。
pub(crate) fn sync(app: &AppHandle, core: &Core) {
    let want = core
        .settings()
        .ok()
        .and_then(|s| s[SETTING].as_str().map(str::to_string))
        .unwrap_or_default();
    let state = app.state::<Hotkey>();
    let mut cur = state.0.lock();
    let r = validate(&want)
        .map_err(AppError::validation)
        .and_then(|()| switch(app, &mut cur, &want));
    cur.error = r.err().map(|e| e.message);
    if let Some(e) = &cur.error {
        log::warn!("hotkey {want}: {e}");
        // 別のモードで使っていたキーを残さない
        let _ = switch(app, &mut cur, "");
    }
}

pub(crate) fn status(app: &AppHandle) -> Value {
    let state = app.state::<Hotkey>();
    let cur = state.0.lock();
    json!({ "registered": cur.accelerator, "error": cur.error })
}

#[cfg(test)]
mod tests {
    use tauri_plugin_global_shortcut::Shortcut;
    use yoke_core::domain::hotkey::{KEYS, validate};

    /// 設定で許すキーは、すべて登録の形として読める（別のキーと取り違えない）
    #[test]
    fn every_allowed_key_is_a_shortcut() {
        let mut seen = std::collections::HashSet::new();
        for k in KEYS {
            for m in ["Alt", "Alt+Shift", "Ctrl+Alt+Shift+Cmd"] {
                let s = format!("{m}+{k}");
                let parsed: Shortcut = s.parse().unwrap_or_else(|e| panic!("{s}: {e}"));
                assert!(seen.insert(parsed.id()), "{s}");
            }
        }
        validate("F13").unwrap();
        assert!("F13".parse::<Shortcut>().is_ok());
    }
}
