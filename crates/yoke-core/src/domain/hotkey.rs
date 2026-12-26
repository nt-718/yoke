//! どこからでも yoke を呼ぶキー（DEC-20261201-global-hotkey）の検証。純粋関数。
//! 形は `Ctrl+Alt+Shift+Cmd+<キーの位置>`（修飾キーはこの順。キーの位置はWebの KeyboardEvent.code）。空は「使わない」。
//! 登録するとほかのアプリでもそのキーが届かなくなるため、コピーなどの普段のキーを奪う組み合わせは断る。

use yoke_i18n::{tr, trf};

const MODS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Cmd"];

/// 使えるキー（文字・数字・記号・Space・F1〜F20）。矢印・Enter・Tab・Esc・Delete は文字の編集に要るので使わない
pub const KEYS: &[&str] = &[
    "KeyA",
    "KeyB",
    "KeyC",
    "KeyD",
    "KeyE",
    "KeyF",
    "KeyG",
    "KeyH",
    "KeyI",
    "KeyJ",
    "KeyK",
    "KeyL",
    "KeyM",
    "KeyN",
    "KeyO",
    "KeyP",
    "KeyQ",
    "KeyR",
    "KeyS",
    "KeyT",
    "KeyU",
    "KeyV",
    "KeyW",
    "KeyX",
    "KeyY",
    "KeyZ",
    "Digit0",
    "Digit1",
    "Digit2",
    "Digit3",
    "Digit4",
    "Digit5",
    "Digit6",
    "Digit7",
    "Digit8",
    "Digit9",
    "Space",
    "Backquote",
    "Minus",
    "Equal",
    "BracketLeft",
    "BracketRight",
    "Backslash",
    "Semicolon",
    "Quote",
    "Comma",
    "Period",
    "Slash",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "F13",
    "F14",
    "F15",
    "F16",
    "F17",
    "F18",
    "F19",
    "F20",
];

/// yoke と macOS が使っている、修飾キーが2つ以上の組み合わせ
const TAKEN: &[&str] = &[
    "Alt+Cmd+KeyT",
    "Alt+Cmd+KeyE",
    "Ctrl+Cmd+KeyF",
    "Ctrl+Cmd+KeyQ",
    "Ctrl+Cmd+Space",
    "Alt+Cmd+KeyH",
    "Alt+Cmd+KeyM",
    "Alt+Cmd+KeyD",
];

pub fn validate(s: &str) -> Result<(), String> {
    if s.is_empty() {
        return Ok(());
    }
    let parts: Vec<&str> = s.split('+').collect();
    let Some((key, mods)) = parts.split_last() else {
        return Ok(());
    };
    // 修飾キーは決まった順で、1回ずつ
    let mut rest = MODS.iter();
    if !mods.iter().all(|m| rest.any(|x| x == m)) {
        return Err(trf!(
            "キーの指定が不正です: {s}",
            "Invalid key combination: {s}"
        ));
    }
    if !KEYS.contains(key) {
        return Err(tr!(
            "このキーは使えません（文字・数字・記号・Space・F1〜F20）",
            "This key can't be used (letters, digits, symbols, Space, F1–F20)"
        )
        .into());
    }
    // F13〜F20 は普段使われないので、修飾キーなしでもよい
    let spare_fn = key
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| n >= 13);
    let strong = mods.iter().filter(|m| **m != "Shift").count();
    if !spare_fn && !(mods.contains(&"Alt") || strong >= 2) {
        return Err(tr!(
            "⌥ を含めるか、⌃ ⌥ ⌘ のうち2つ以上を組み合わせてください",
            "Include ⌥, or combine at least two of ⌃ ⌥ ⌘"
        )
        .into());
    }
    let screen = mods == ["Ctrl", "Cmd"]
        && key
            .strip_prefix("Digit")
            .is_some_and(|n| ("1"..="8").contains(&n));
    if screen || TAKEN.contains(&s) {
        return Err(tr!(
            "yoke か macOS が使っているキーです",
            "yoke or macOS already uses this combination"
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_combinations_that_do_not_take_everyday_keys() {
        for s in [
            "",
            "Alt+Space",
            "Alt+Shift+KeyY",
            "Ctrl+Alt+Cmd+KeyY",
            "Ctrl+Cmd+KeyY",
            "Alt+Cmd+Digit1",
            "F13",
            "Shift+F19",
            "Alt+F5",
        ] {
            assert_eq!(validate(s), Ok(()), "{s}");
        }
    }

    #[test]
    fn rejects_everyday_reserved_and_malformed_keys() {
        for s in [
            // 普段のキー
            "Cmd+KeyC",
            "Shift+Cmd+KeyP",
            "Cmd+Space",
            "Ctrl+KeyC",
            "Ctrl+Shift+Space",
            "Shift+KeyA",
            "KeyA",
            "F5",
            // yoke・macOS
            "Alt+Cmd+KeyT",
            "Ctrl+Cmd+Digit1",
            "Ctrl+Cmd+Digit8",
            "Ctrl+Cmd+KeyQ",
            // 使えないキー
            "Alt+ArrowLeft",
            "Alt+Enter",
            "Ctrl+Alt+Escape",
            "Alt+F21",
            // 形
            "Cmd+Alt+KeyY",
            "Alt+Alt+KeyY",
            "Option+KeyY",
            "Alt+",
            "Alt",
            "Alt+keyy",
            " Alt+KeyY",
        ] {
            assert!(validate(s).is_err(), "{s}");
        }
    }
}
