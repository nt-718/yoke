//! Claude Code の権限モード（実行中の切り替えの判定）。純粋な関数だけ。
//!
//! 実行中に切り替える手段は Shift+Tab の循環だけ（公式資料）。循環は
//! `default → acceptEdits → plan →（有効なら）bypassPermissions → auto →（有効なら）→ default`。
//! `bypassPermissions` は起動時に有効化したとき、`auto` は対応モデル・プランのときだけ循環に入る（外からは確かめられない）。
//! そのため切り替えは「1回押す → 着地を確かめる → 目的のモードまで繰り返す」で行う。着地は、CLIが知らせるモードの変化
//! （OTLP logs。DEC-20261202-confirm-mode-switch）か会話ログのモードの行で確かめる。2.1.332 は会話ログにすぐには書かないため、知らせを受け取れないと切り替えない。

/// 切り替えの目的にできるモード。`bypassPermissions`（確認をすべて省く）は目的にしない
pub const TARGETS: [&str; 4] = ["default", "acceptEdits", "plan", "auto"];

/// Shift+Tab を押す回数の上限（循環は最大5モード）
pub const MAX_PRESSES: usize = 5;

/// hook・会話ログ・起動引数の値をそろえる（`manual` は `default` の別名）
pub fn normalize(m: &str) -> Option<&'static str> {
    match m.trim().to_ascii_lowercase().as_str() {
        "default" | "manual" => Some("default"),
        "acceptedits" => Some("acceptEdits"),
        "plan" => Some("plan"),
        "auto" => Some("auto"),
        "bypasspermissions" => Some("bypassPermissions"),
        "dontask" => Some("dontAsk"),
        _ => None,
    }
}

/// 起動引数の `--permission-mode` の値（なければNone）
pub fn initial_mode(argv: &[String]) -> Option<&'static str> {
    argv.iter().enumerate().find_map(|(i, a)| {
        if a == "--permission-mode" {
            argv.get(i + 1).and_then(|v| normalize(v))
        } else {
            a.strip_prefix("--permission-mode=").and_then(normalize)
        }
    })
}

/// 権限の確認をすべて省くモードを有効にして起動したか（循環の途中で bypassPermissions に着くため、ここでは切り替えない）
pub fn launched_with_bypass(argv: &[String]) -> bool {
    argv.iter().any(|a| {
        let flag = a.split('=').next().unwrap_or(a);
        flag == "--dangerously-skip-permissions" || flag == "--allow-dangerously-skip-permissions"
    }) || initial_mode(argv) == Some("bypassPermissions")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// 現在のモードを会話ログで確認できていない（切り替えの着地を確かめられない）
    Unknown,
    /// bypass 付きで起動した
    LaunchedLoose,
    /// 現在が bypassPermissions／dontAsk（循環から外れている）
    OutOfCycle,
    /// モードの変化を受け取れない（着地を確かめられない。DEC-20261202-confirm-mode-switch）
    NoSignal,
}

impl Blocked {
    pub fn code(self) -> &'static str {
        match self {
            Blocked::Unknown => "unknown",
            Blocked::LaunchedLoose => "launchedLoose",
            Blocked::OutOfCycle => "outOfCycle",
            Blocked::NoSignal => "noSignal",
        }
    }
}

/// 切り替えできない理由（Noneなら切り替えられる）。`verified` は確かめられた現在のモード、
/// `live_signal` はモードの変化を受け取れるセッションか
pub fn blocked_reason(
    verified: Option<&str>,
    argv: &[String],
    live_signal: bool,
) -> Option<Blocked> {
    if launched_with_bypass(argv) {
        return Some(Blocked::LaunchedLoose);
    }
    if !live_signal {
        return Some(Blocked::NoSignal);
    }
    match verified {
        None => Some(Blocked::Unknown),
        Some("bypassPermissions") | Some("dontAsk") => Some(Blocked::OutOfCycle),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn normalizes_cli_hook_and_transcript_values() {
        assert_eq!(normalize("manual"), Some("default"));
        assert_eq!(normalize("acceptEdits"), Some("acceptEdits"));
        assert_eq!(normalize("BypassPermissions"), Some("bypassPermissions"));
        assert_eq!(normalize("x"), None);
    }

    #[test]
    fn reads_initial_mode_from_argv() {
        assert_eq!(
            initial_mode(&v(&["claude", "--permission-mode", "plan"])),
            Some("plan")
        );
        assert_eq!(
            initial_mode(&v(&["claude", "--permission-mode=manual"])),
            Some("default")
        );
        assert_eq!(initial_mode(&v(&["claude"])), None);
    }

    #[test]
    fn targets_never_include_bypass() {
        assert!(!TARGETS.contains(&"bypassPermissions"));
        assert!(TARGETS.contains(&"auto"));
    }

    #[test]
    fn blocks_only_when_the_landing_cannot_be_trusted() {
        let plain = v(&["claude", "--model", "sonnet"]);
        // 会話ログで確認できた現在値からは、auto でも切り替えられる（確認つきで繰り返すため）
        for m in ["default", "acceptEdits", "plan", "auto"] {
            assert_eq!(blocked_reason(Some(m), &plain, true), None, "{m}");
        }
        assert_eq!(blocked_reason(None, &plain, true), Some(Blocked::Unknown));
        // モードの変化を受け取れないと、着地を確かめられないので切り替えない（DEC-20261202-confirm-mode-switch）
        assert_eq!(
            blocked_reason(Some("default"), &plain, false),
            Some(Blocked::NoSignal)
        );
        assert_eq!(
            blocked_reason(Some("bypassPermissions"), &plain, true),
            Some(Blocked::OutOfCycle)
        );
        assert_eq!(
            blocked_reason(Some("dontAsk"), &plain, true),
            Some(Blocked::OutOfCycle)
        );
        for argv in [
            v(&["claude", "--dangerously-skip-permissions"]),
            v(&["claude", "--allow-dangerously-skip-permissions"]),
            v(&["claude", "--permission-mode", "bypassPermissions"]),
        ] {
            assert_eq!(
                blocked_reason(Some("default"), &argv, true),
                Some(Blocked::LaunchedLoose),
                "{argv:?}"
            );
        }
        // --permission-mode auto で起動しても、確認つきなので切り替えられる
        assert_eq!(
            blocked_reason(
                Some("auto"),
                &v(&["claude", "--permission-mode", "auto"]),
                true
            ),
            None
        );
    }
}
