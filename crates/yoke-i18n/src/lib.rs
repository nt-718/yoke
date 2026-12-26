//! 表示言語（日本語・英語）。文言は呼び出す場所に日英を並べて書く（DEC-20261130-english-support）。
//!
//! - [`tr!`]：値を埋め込まない文言。`&'static str` を返す。
//! - [`trf!`]：値を埋め込む文言。`format!` と同じ書式で `String` を返す。
//!
//! 英語の書き忘れと、日英で引数が食い違う書式はコンパイルエラーになる。
//! 言語はプロセスで1つ。アプリ本体は設定から、yoke-cli は本体が書いたファイルから決める。

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ja,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ja => "ja",
            Lang::En => "en",
        }
    }

    /// "ja"・"en" だけを受け付ける（設定・ファイルの値）
    pub fn parse(s: &str) -> Option<Lang> {
        match s.trim() {
            "ja" => Some(Lang::Ja),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// OSのロケール（"ja-JP"・"ja_JP.UTF-8"・"en-US"）。日本語以外はすべて英語にする
    pub fn from_locale(s: &str) -> Lang {
        let head = s.split(['-', '_', '.', '@']).next().unwrap_or("");
        if head.eq_ignore_ascii_case("ja") {
            Lang::Ja
        } else {
            Lang::En
        }
    }

    fn to_u8(self) -> u8 {
        match self {
            Lang::Ja => 0,
            Lang::En => 1,
        }
    }

    fn from_u8(v: u8) -> Lang {
        if v == 1 { Lang::En } else { Lang::Ja }
    }
}

/// 設定値（"system"・"ja"・"en"）とOSの言語から表示言語を決める
pub fn resolve(pref: &str, system: Lang) -> Lang {
    Lang::parse(pref).unwrap_or(system)
}

/// 本体が制御ソケットの隣に書く、今の言語（"ja"・"en"）のファイル名。yoke-cli が読む
pub const LANG_FILE: &str = "language";

static CURRENT: AtomicU8 = AtomicU8::new(0);
static SYSTEM: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static OVERRIDE: Cell<Option<Lang>> = const { Cell::new(None) };
}

pub fn lang() -> Lang {
    OVERRIDE
        .with(Cell::get)
        .unwrap_or_else(|| Lang::from_u8(CURRENT.load(Ordering::Relaxed)))
}

pub fn set_lang(l: Lang) {
    CURRENT.store(l.to_u8(), Ordering::Relaxed);
}

/// OSの言語。本体が起動時に1回だけ設定する（設定しなければ日本語）
pub fn system() -> Lang {
    Lang::from_u8(SYSTEM.load(Ordering::Relaxed))
}

pub fn set_system(l: Lang) {
    SYSTEM.store(l.to_u8(), Ordering::Relaxed);
}

/// このスレッドで f の間だけ言語を変える（ほかのスレッドへは影響しない。テスト用）
pub fn with_lang<T>(l: Lang, f: impl FnOnce() -> T) -> T {
    struct Reset(Option<Lang>);
    impl Drop for Reset {
        fn drop(&mut self) {
            OVERRIDE.with(|o| o.set(self.0));
        }
    }
    let _reset = Reset(OVERRIDE.with(|o| o.replace(Some(l))));
    f()
}

/// tr! に書式の {…} を書いたとき（trf! との取り違え）をコンパイル時に見つける
#[doc(hidden)]
pub const fn has_brace(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' {
            return true;
        }
        i += 1;
    }
    false
}

/// 値を埋め込まない文言：`tr!("設定", "Settings")`
#[macro_export]
macro_rules! tr {
    ($ja:literal, $en:literal $(,)?) => {{
        const _: () = assert!(
            !$crate::has_brace($ja) && !$crate::has_brace($en),
            "tr! does not format; use trf!"
        );
        match $crate::lang() {
            $crate::Lang::Ja => $ja,
            $crate::Lang::En => $en,
        }
    }};
}

/// 値を埋め込まず、{ } を文字として含む文言（JSONの形の説明など）
#[macro_export]
macro_rules! tr_raw {
    ($ja:literal, $en:literal $(,)?) => {
        match $crate::lang() {
            $crate::Lang::Ja => $ja,
            $crate::Lang::En => $en,
        }
    };
}

/// 値を埋め込む文言：`trf!("{n}件", "{n} items")`。引数は `format!` と同じ（`{0}` で順序を変えられる）
#[macro_export]
macro_rules! trf {
    ($ja:literal, $en:literal $(, $($arg:tt)*)?) => {
        match $crate::lang() {
            $crate::Lang::Ja => format!($ja $(, $($arg)*)?),
            $crate::Lang::En => format!($en $(, $($arg)*)?),
        }
    };
}

/// 英語の複数形：`plural(n, "session", "sessions")` → "1 session" / "3 sessions"
pub fn plural(n: impl Into<i128>, one: &str, many: &str) -> String {
    let n = n.into();
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_and_preference_resolve() {
        for l in ["ja", "ja-JP", "ja_JP.UTF-8", "JA-Latn"] {
            assert_eq!(Lang::from_locale(l), Lang::Ja, "{l}");
        }
        for l in ["en-US", "en", "zh-Hans-JP", "jam", "C", ""] {
            assert_eq!(Lang::from_locale(l), Lang::En, "{l}");
        }
        assert_eq!(resolve("system", Lang::En), Lang::En);
        assert_eq!(resolve("system", Lang::Ja), Lang::Ja);
        assert_eq!(resolve("ja", Lang::En), Lang::Ja);
        assert_eq!(resolve("en", Lang::Ja), Lang::En);
        // 知らない値はシステムに合わせる
        assert_eq!(resolve("fr", Lang::En), Lang::En);
    }

    #[test]
    fn macros_follow_the_language_and_reorder_arguments() {
        let (n, name) = (2, "api");
        assert_eq!(tr!("設定", "Settings"), "設定");
        assert_eq!(trf!("{n}件", "{n} items"), "2件");
        with_lang(Lang::En, || {
            assert_eq!(tr!("設定", "Settings"), "Settings");
            assert_eq!(tr_raw!("形 {a}", "shape {a}"), "shape {a}");
            assert_eq!(trf!("{n}件", "{n} items"), "2 items");
            assert_eq!(trf!("{}の{}", "{1} of {0}", name, "main"), "main of api");
            assert_eq!(plural(1, "session", "sessions"), "1 session");
            assert_eq!(plural(0, "session", "sessions"), "0 sessions");
        });
        // 抜けたら元の言語へ戻る
        assert_eq!(tr!("設定", "Settings"), "設定");
    }

    #[test]
    fn override_is_limited_to_the_thread() {
        with_lang(Lang::En, || {
            let other = std::thread::spawn(lang).join().unwrap();
            assert_eq!(other, Lang::Ja);
        });
    }
}
