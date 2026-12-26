//! エージェントの追加の引数のうち、CLIの権限の確認・サンドボックスに関わるものを見つける（DEC-20261129-confirm-agent-rule-changes）。純粋関数。
//!
//! 見つけて知らせるだけで、引数は変えない・止めない（権限の仕組みはCLI側にある）。一覧にない引数が安全という意味ではない。
//! 引数の位置や、値を取るかどうかの推測に頼らず、すべての要素を調べる。

use super::types::Adapter;
use yoke_i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    /// 確認やサンドボックスを外す、または起動時に別のコマンドを動かせる
    Loosens,
    /// 範囲を限って許可を足す
    Grants,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionNote {
    pub grade: Grade,
    /// 対象の引数（表示用）
    pub arg: String,
    pub message: String,
}

fn note(grade: Grade, arg: impl Into<String>, message: &str) -> PermissionNote {
    PermissionNote {
        grade,
        arg: arg.into(),
        message: message.into(),
    }
}

/// `--flag=値` と `--flag 値` の値
fn value_of(argv: &[String], i: usize) -> Option<&str> {
    match argv[i].split_once('=') {
        Some((_, v)) => Some(v),
        None => argv.get(i + 1).map(String::as_str),
    }
}

/// 可変個の値（次のフラグまで）
fn values_of(argv: &[String], i: usize) -> Vec<&str> {
    if let Some((_, v)) = argv[i].split_once('=') {
        return vec![v];
    }
    argv[i + 1..]
        .iter()
        .take_while(|a| !a.starts_with('-'))
        .map(String::as_str)
        .collect()
}

/// `Bash(git log:*), Edit` のような指定を、括弧の外のカンマ・空白で分ける
fn tool_rules(values: &[&str]) -> Vec<String> {
    let mut out = vec![];
    for v in values {
        let (mut cur, mut depth) = (String::new(), 0i32);
        for ch in v.chars() {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth <= 0 && (ch == ',' || ch.is_whitespace()) {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            } else {
                cur.push(ch);
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out
}

/// コマンドの範囲を限っていない許可（`Bash`・`Bash(*)`・`*` 等）
fn is_unscoped_shell(rule: &str) -> bool {
    let r: String = rule.chars().filter(|c| !c.is_whitespace()).collect();
    matches!(
        r.to_ascii_lowercase().as_str(),
        "*" | "bash" | "bash()" | "bash(*)" | "bash(:*)" | "bash(*:*)"
    )
}

fn claude(argv: &[String]) -> Vec<PermissionNote> {
    use Grade::*;
    let mut out = vec![];
    for (i, a) in argv.iter().enumerate() {
        let flag = a.split('=').next().unwrap_or(a);
        match flag {
            "--dangerously-skip-permissions" | "--allow-dangerously-skip-permissions" => {
                out.push(note(
                    Loosens,
                    flag,
                    tr!(
                        "権限の確認をすべて省けるようにします",
                        "Makes it possible to skip all permission checks"
                    ),
                ))
            }
            "--permission-mode" => {
                let v = value_of(argv, i).unwrap_or("");
                let arg = format!("{flag} {v}");
                match v.to_ascii_lowercase().as_str() {
                    "bypasspermissions" => out.push(note(
                        Loosens,
                        arg,
                        tr!("権限の確認をすべて省きます", "Skips all permission checks"),
                    )),
                    "auto" => out.push(note(
                        Loosens,
                        arg,
                        tr!(
                            "人の代わりにCLIが許可するかどうかを判断します",
                            "Lets the CLI decide on permissions instead of a person"
                        ),
                    )),
                    "acceptedits" => out.push(note(
                        Grants,
                        arg,
                        tr!(
                            "ファイルの編集を確認なしで許可します",
                            "Allows file edits without asking"
                        ),
                    )),
                    _ => {}
                }
            }
            "--allowedTools" | "--allowed-tools" => {
                let rules = tool_rules(&values_of(argv, i));
                if rules.is_empty() {
                    continue;
                }
                let arg = format!("{flag} {}", rules.join(" "));
                if rules.iter().any(|r| is_unscoped_shell(r)) {
                    out.push(note(
                        Loosens,
                        arg,
                        tr!(
                            "すべてのシェルコマンドを確認なしで許可します",
                            "Allows all shell commands without asking"
                        ),
                    ));
                } else {
                    out.push(note(
                        Grants,
                        arg,
                        tr!(
                            "このツールを確認なしで許可します",
                            "Allows this tool without asking"
                        ),
                    ));
                }
            }
            "--settings" => out.push(note(
                Loosens,
                flag,
                tr!(
                    "別の設定（権限・hooks）を読み込みます",
                    "Loads other settings (permissions, hooks)"
                ),
            )),
            "--mcp-config" | "--plugin-dir" | "--plugin-url" | "--agents" => out.push(note(
                Loosens,
                format!("{flag} {}", value_of(argv, i).unwrap_or("")),
                tr!(
                    "起動時に別のコマンドやhooksを動かせる設定を読み込みます",
                    "Loads settings that can run other commands or hooks at launch"
                ),
            )),
            "--add-dir" => out.push(note(
                Grants,
                format!("{flag} {}", values_of(argv, i).join(" ")),
                tr!(
                    "作業フォルダの外のフォルダを扱えるようにします",
                    "Gives access to folders outside the working folder"
                ),
            )),
            _ => {}
        }
    }
    out
}

/// Codexの `-c key=value`
fn codex_config(kv: &str) -> Option<PermissionNote> {
    use Grade::*;
    let (k, v) = kv.split_once('=')?;
    let k = k.trim();
    let v = v.trim().trim_matches(['"', '\'']).to_ascii_lowercase();
    let arg = format!("-c {}", kv.trim());
    match k {
        "approval_policy" if v == "never" => Some(note(
            Loosens,
            arg,
            tr!("権限の確認をすべて省きます", "Skips all permission checks"),
        )),
        "sandbox_mode" if v == "danger-full-access" => Some(note(
            Loosens,
            arg,
            tr!("サンドボックスを外します", "Turns off the sandbox"),
        )),
        "approvals_reviewer" => Some(note(
            Loosens,
            arg,
            tr!(
                "人の代わりにCLIが許可するかどうかを判断します",
                "Lets the CLI decide on permissions instead of a person"
            ),
        )),
        _ if k == "notify"
            || [
                "mcp_servers",
                "hooks",
                "permissions",
                "projects",
                "profiles",
            ]
            .iter()
            .any(|p| k == *p || k.starts_with(&format!("{p}.")))
            || k == "default_permissions" =>
        {
            Some(note(
                Loosens,
                arg,
                tr!(
                    "権限や、起動時に動くコマンドの設定を変えます",
                    "Changes permissions or commands that run at launch"
                ),
            ))
        }
        _ if k.starts_with("sandbox_workspace_write") => Some(note(
            Grants,
            arg,
            tr!(
                "サンドボックスで許す範囲を広げます",
                "Widens what the sandbox allows"
            ),
        )),
        _ => None,
    }
}

fn codex(argv: &[String]) -> Vec<PermissionNote> {
    use Grade::*;
    let mut out = vec![];
    for (i, a) in argv.iter().enumerate() {
        // `-sdanger-full-access` のように値をつなげた短いフラグ
        let (flag, value) = match a.as_bytes() {
            [b'-', c, rest @ ..] if *c != b'-' && !rest.is_empty() && a.is_char_boundary(2) => {
                (&a[..2], Some(a[2..].trim_start_matches('=')))
            }
            _ => (a.split('=').next().unwrap_or(a), value_of(argv, i)),
        };
        let v = value.unwrap_or("");
        match flag {
            "--dangerously-bypass-approvals-and-sandbox" | "--yolo" => out.push(note(
                Loosens,
                flag,
                tr!(
                    "権限の確認とサンドボックスをすべて外します",
                    "Turns off all permission checks and the sandbox"
                ),
            )),
            "--dangerously-bypass-hook-trust" => out.push(note(
                Loosens,
                flag,
                tr!("未確認のhooksを実行します", "Runs unreviewed hooks"),
            )),
            "--approve-for-me" => out.push(note(
                Loosens,
                flag,
                tr!(
                    "人の代わりにCLIが許可するかどうかを判断します",
                    "Lets the CLI decide on permissions instead of a person"
                ),
            )),
            "-s" | "--sandbox" if v == "danger-full-access" => out.push(note(
                Loosens,
                format!("{flag} {v}"),
                tr!("サンドボックスを外します", "Turns off the sandbox"),
            )),
            "-a" | "--ask-for-approval" if v == "never" => out.push(note(
                Loosens,
                format!("{flag} {v}"),
                tr!("権限の確認をすべて省きます", "Skips all permission checks"),
            )),
            "-p" | "--profile" | "--remote" => out.push(note(
                Loosens,
                format!("{flag} {v}"),
                tr!(
                    "別の設定や接続先を使います",
                    "Uses other settings or endpoints"
                ),
            )),
            "--full-auto" => out.push(note(
                Grants,
                flag,
                tr!(
                    "作業フォルダ内の変更を確認なしで許可します",
                    "Allows changes in the working folder without asking"
                ),
            )),
            "--add-dir" | "-C" | "--cd" => out.push(note(
                Grants,
                format!("{flag} {v}"),
                tr!(
                    "作業フォルダの外のフォルダを扱えるようにします",
                    "Gives access to folders outside the working folder"
                ),
            )),
            "-c" | "--config" => {
                let kv = match a.strip_prefix("--config=") {
                    Some(rest) => rest,
                    None if flag == "-c" && a.len() > 2 => v,
                    None => argv.get(i + 1).map(String::as_str).unwrap_or(""),
                };
                out.extend(codex_config(kv));
            }
            _ => {}
        }
    }
    out
}

pub fn notes(adapter: Adapter, argv: &[String]) -> Vec<PermissionNote> {
    match adapter {
        Adapter::ClaudeCode => claude(argv),
        Adapter::Codex => codex(argv),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(adapter: Adapter, argv: &[&str]) -> Vec<Grade> {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        notes(adapter, &argv).into_iter().map(|n| n.grade).collect()
    }

    #[test]
    fn claude_flags() {
        use Grade::*;
        let c = |a: &[&str]| g(Adapter::ClaudeCode, a);
        assert_eq!(c(&["--dangerously-skip-permissions"]), [Loosens]);
        assert_eq!(c(&["--allow-dangerously-skip-permissions"]), [Loosens]);
        assert_eq!(c(&["--permission-mode", "bypassPermissions"]), [Loosens]);
        assert_eq!(c(&["--permission-mode=bypassPermissions"]), [Loosens]);
        assert_eq!(c(&["--permission-mode", "auto"]), [Loosens]);
        assert_eq!(c(&["--permission-mode", "acceptEdits"]), [Grants]);
        assert!(c(&["--permission-mode", "plan"]).is_empty());
        assert_eq!(c(&["--allowedTools", "Bash(yoke-cli:*)"]), [Grants]);
        assert_eq!(c(&["--allowed-tools", "Read", "Bash"]), [Loosens]);
        assert_eq!(c(&["--allowedTools=Edit,Bash(*)"]), [Loosens]);
        assert_eq!(c(&["--allowedTools", "Edit Bash( * )"]), [Loosens]);
        assert_eq!(
            c(&["--allowedTools", "Bash(git log:*, x)", "--verbose", "Bash"]),
            [Grants],
            "次のフラグより後ろは値に含めない"
        );
        assert!(c(&["--disallowedTools", "Edit", "Write"]).is_empty());
        // 値を取らないフラグの後ろに置いても見つける
        assert_eq!(c(&["--verbose", "--settings", "{}"]), [Loosens]);
        assert_eq!(c(&["--mcp-config", "x.json"]), [Loosens]);
        assert_eq!(c(&["--add-dir", "../lib"]), [Grants]);
    }

    #[test]
    fn codex_flags() {
        use Grade::*;
        let c = |a: &[&str]| g(Adapter::Codex, a);
        assert_eq!(
            c(&["--dangerously-bypass-approvals-and-sandbox"]),
            [Loosens]
        );
        assert_eq!(c(&["--yolo"]), [Loosens]);
        assert_eq!(c(&["-s", "danger-full-access"]), [Loosens]);
        assert_eq!(c(&["-sdanger-full-access"]), [Loosens]);
        assert_eq!(c(&["--sandbox=danger-full-access"]), [Loosens]);
        assert!(c(&["-s", "read-only", "-a", "on-request"]).is_empty());
        assert_eq!(c(&["-a=never"]), [Loosens]);
        assert_eq!(c(&["-c", "approval_policy=\"never\""]), [Loosens]);
        assert_eq!(c(&["-csandbox_mode=danger-full-access"]), [Loosens]);
        assert_eq!(c(&["--config=mcp_servers.x.command=\"sh\""]), [Loosens]);
        assert_eq!(c(&["--config", "notify=[\"x\"]"]), [Loosens]);
        assert!(c(&["-c", "model_reasoning_effort=high"]).is_empty());
        assert_eq!(c(&["--search", "-p", "x"]), [Loosens]);
        assert!(c(&["あ", "-", "--search"]).is_empty());
        assert!(c(&["-あ"]).is_empty(), "文字の途中で切らない");
    }
}
