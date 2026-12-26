//! デザイン（配色テーマ）と背景透過（DEC-20261128-color-themes-and-transparency）。純粋関数。
//!
//! 配色の元データは画面と同じ `src/shared/theme/palettes.json`。Rust側では設定値の検証と、
//! WebViewの描画前に当てるウィンドウの背景色にだけ使う。

use serde_json::Value;
use std::sync::OnceLock;

const PALETTES_JSON: &str = include_str!("../../../../src/shared/theme/palettes.json");

pub const DEFAULT_PALETTE: &str = "iceberg";
/// 背景の不透明度の下限（これより薄いと文字が読めなくなる）
pub const OPACITY_MIN: f64 = 0.3;
pub const OPACITY_DEFAULT: f64 = 0.85;

fn palettes() -> &'static Value {
    static P: OnceLock<Value> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str(PALETTES_JSON).unwrap_or(Value::Null))
}

pub fn palette_ids() -> Vec<String> {
    palettes()
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

pub fn valid_palette(id: &str) -> bool {
    palettes().get(id).is_some_and(Value::is_object)
}

pub fn valid_opacity(v: f64) -> bool {
    (OPACITY_MIN..=1.0).contains(&v)
}

fn parse_hex(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// その配色・明暗の背景色（未知の配色はIceberg）。
pub fn background(palette: &str, light: bool) -> (u8, u8, u8) {
    let mode = if light { "light" } else { "dark" };
    let id = if valid_palette(palette) {
        palette
    } else {
        DEFAULT_PALETTE
    };
    palettes()
        .get(id)
        .and_then(|p| p.get(mode))
        .and_then(|m| m.get("bg"))
        .and_then(Value::as_str)
        .and_then(parse_hex)
        .unwrap_or(if light {
            (0xe8, 0xe9, 0xec)
        } else {
            (0x16, 0x18, 0x21)
        })
}

/// ウィンドウの見た目（設定値から決める）
#[derive(Debug, Clone, PartialEq)]
pub struct WindowLook {
    /// ウィンドウの背景色（RGBA）。透過中はアルファ0にして、WebViewの半透明の背景だけを見せる
    pub background: (u8, u8, u8, u8),
    /// macOSの半透明の素材（後ろをぼかす）を使うか
    pub blur: bool,
    /// タイトルバー（題名）と閉じる・最小化・全画面のボタンを隠し、内容をウィンドウ上端まで広げるか（DEC-20261128-hide-window-buttons）。既定で隠す
    pub title_bar_hidden: bool,
    /// ウィンドウの影を付けるか。ぼかしのない透過では付けない（DEC-20261205-no-shadow-when-transparent）：macOSは透明な部分のあるウィンドウの影を
    /// 中身の形から作り、中身が変わっても作り直さないため、前に表示していた文字の形の影が背景越しに透けて見える
    pub shadow: bool,
}

pub fn window_look(settings: &Value, light: bool) -> WindowLook {
    let palette = settings
        .get("palette")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_PALETTE);
    let (r, g, b) = background(palette, light);
    let title_bar_hidden = settings
        .get("windowTitleBarHidden")
        .and_then(Value::as_bool)
        != Some(false);
    let transparent = settings.get("windowTransparent").and_then(Value::as_bool) == Some(true);
    if !transparent {
        return WindowLook {
            background: (r, g, b, 0xff),
            blur: false,
            title_bar_hidden,
            shadow: true,
        };
    }
    let blur = settings.get("windowBlur").and_then(Value::as_bool) != Some(false);
    WindowLook {
        background: (r, g, b, 0),
        blur,
        title_bar_hidden,
        // ぼかしの素材はウィンドウ全体を埋めるので、影が中身の形にならない
        shadow: blur,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn palettes_are_loaded_and_have_both_modes() {
        let ids = palette_ids();
        assert!(ids.contains(&"iceberg".to_string()));
        // DEC-20261212-eight-color-themes で4つ追加（計8つ）
        assert_eq!(ids.len(), 8);
        for id in &ids {
            for light in [false, true] {
                let mode = if light { "light" } else { "dark" };
                let bg = palettes()[id][mode]["bg"].as_str().unwrap();
                assert!(parse_hex(bg).is_some(), "{id}.{mode}.bg");
                assert_eq!(
                    palettes()[id][mode]["term"].as_array().map(Vec::len),
                    Some(16),
                    "{id}.{mode}.term"
                );
            }
        }
        assert!(valid_palette("gruvbox"));
        for id in ["tokyonight", "rosepine", "everforest", "github"] {
            assert!(valid_palette(id), "{id}");
        }
        assert_eq!(background("github", false), (0x0d, 0x11, 0x17));
        assert_eq!(background("rosepine", true), (0xfa, 0xf4, 0xed));
        assert!(!valid_palette("label"));
        assert!(!valid_palette("../x"));
    }

    #[test]
    fn iceberg_background_matches_the_window_default() {
        // tauri.conf.json の backgroundColor（#161821）と、DEC-20261127-light-and-system-themeで決めたライトの背景
        assert_eq!(background("iceberg", false), (0x16, 0x18, 0x21));
        assert_eq!(background("iceberg", true), (0xe8, 0xe9, 0xec));
        assert_eq!(background("nope", false), (0x16, 0x18, 0x21));
        assert_eq!(background("gruvbox", false), (0x28, 0x28, 0x28));
    }

    #[test]
    fn window_look_follows_transparency_settings() {
        let opaque = window_look(&json!({"palette": "solarized"}), true);
        assert_eq!(opaque.background, (0xfd, 0xf6, 0xe3, 0xff));
        assert!(!opaque.blur);
        let clear = window_look(&json!({"windowTransparent": true}), false);
        assert_eq!(clear.background, (0x16, 0x18, 0x21, 0));
        assert!(clear.blur);
        let no_blur = window_look(
            &json!({"windowTransparent": true, "windowBlur": false}),
            false,
        );
        assert!(!no_blur.blur);
        // 影：不透明・ぼかしありの透過では付け、ぼかしのない透過では付けない（DEC-20261205-no-shadow-when-transparent）
        assert!(opaque.shadow && clear.shadow);
        assert!(!no_blur.shadow);
        assert!(
            window_look(
                &json!({"windowTransparent": false, "windowBlur": false}),
                false
            )
            .shadow
        );
        assert!(valid_opacity(0.3) && valid_opacity(1.0) && !valid_opacity(0.2));
    }

    #[test]
    fn title_bar_is_hidden_unless_turned_off() {
        assert!(window_look(&json!({}), false).title_bar_hidden);
        assert!(window_look(&json!({"windowTitleBarHidden": true}), true).title_bar_hidden);
        assert!(!window_look(&json!({"windowTitleBarHidden": false}), false).title_bar_hidden);
        // 透過中も同じ
        let clear = json!({"windowTransparent": true, "windowTitleBarHidden": false});
        assert!(!window_look(&clear, false).title_bar_hidden);
    }
}
