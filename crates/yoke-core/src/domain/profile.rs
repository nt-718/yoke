//! 実行プロファイルの検証と、CLI能力に対する解決。起動時に解決結果をsnapshotとして保存する。

use super::permission;
use super::types::{Adapter, Capabilities, Tri};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use yoke_i18n::{tr, trf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationSettings {
    /// hooksによる状態取得
    pub activity_events: bool,
    /// status line（context・CLI報告の推定費用・利用枠）
    pub statusline: bool,
    /// OpenTelemetryによるトークン/費用の累積
    pub telemetry: bool,
    /// 既存status lineがある場合の扱い: "wrap"（元の表示を保つ） / "skip"（連携しない）
    #[serde(default = "default_statusline_mode")]
    pub statusline_mode: String,
}

fn default_statusline_mode() -> String {
    "wrap".into()
}

impl Default for IntegrationSettings {
    fn default() -> Self {
        Self {
            activity_events: true,
            statusline: true,
            telemetry: true,
            statusline_mode: default_statusline_mode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileConfig {
    pub adapter: Adapter,
    pub model: Option<String>,
    #[serde(default)]
    pub extra_argv: Vec<String>,
    #[serde(default)]
    pub knowledge_ids: Vec<String>,
    #[serde(default)]
    pub skill_ids: Vec<String>,
    /// 起動時に場所と使い方を伝えるツール（DEC-20261202-tools-and-library）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_ids: Vec<String>,
    /// existing_cwd / new_worktree / ask
    #[serde(default = "default_wd")]
    pub working_directory_policy: String,
    #[serde(default)]
    pub integration_settings: IntegrationSettings,
    /// Keychain参照名のみ（値は保存しない）
    #[serde(default)]
    pub secret_references: Vec<String>,
    #[serde(default)]
    pub notes: Option<String>,
    /// 役割の指示（エージェントごとのAGENT.mdにあたるMarkdown）。起動時にそのセッションだけへ渡す。
    /// リポジトリへは書き込まない（同じ作業フォルダで別のエージェントと衝突しないように）。DEC-20261127-agent-role-instructions
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    /// アイコン（絵文字や1〜2文字）。タブ・ペイン・一覧でエージェントを見分ける。DEC-20261127-agent-icon-and-bio
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// 概要（1行。例「差分のレビュー用」）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// CLIが自分で読み込む文脈（DEC-20261128-agent-only-knowledge）。selected＝選んだ知識・スキルだけ（個人・リポジトリの設定、CLAUDE.md、
    /// MCP、auto memory を読み込まない）、project＝作業フォルダと親フォルダの CLAUDE.md・ルールとリポジトリの設定は読み込む
    /// （ホームの ~/.claude/CLAUDE.md とルールも親として読まれる。DEC-20261205-context-estimate-and-measure）、all＝CLIのまま
    #[serde(default = "default_cli_context")]
    pub cli_context: String,
    /// 自動で圧縮する量（トークン。DEC-20261205-auto-compact-threshold）。None は設定の既定、0 は CLI の既定（渡さない）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autocompact_tokens: Option<u64>,
}

/// 自動で圧縮する量の下限（Claude Code の --autocompact は 10万以上）
pub const AUTOCOMPACT_MIN: u64 = 100_000;
/// 上限（100万の窓より少し上まで）
pub const AUTOCOMPACT_MAX: u64 = 2_000_000;

/// 0（CLI の既定）か下限〜上限
pub fn valid_autocompact(n: u64) -> bool {
    n == 0 || (AUTOCOMPACT_MIN..=AUTOCOMPACT_MAX).contains(&n)
}

/// 効く量と出どころ（agent / setting）。0 は渡さない
pub fn autocompact_for(cfg: &ProfileConfig, setting: u64) -> (u64, &'static str) {
    match cfg.autocompact_tokens {
        Some(n) => (n, "agent"),
        None => (setting, "setting"),
    }
}

/// 起動の引数と、渡さないときの理由。追加の引数で同じ指定があればそちらを使う
pub fn autocompact_args(
    adapter: Adapter,
    tokens: u64,
    known_flags: &BTreeSet<String>,
    extra_argv: &[String],
) -> (Vec<String>, Option<String>) {
    if tokens == 0 {
        return (vec![], None);
    }
    match adapter {
        Adapter::ClaudeCode => {
            if extra_argv
                .iter()
                .any(|a| a == "--autocompact" || a.starts_with("--autocompact="))
            {
                return (
                    vec![],
                    Some(
                        tr!(
                            "追加の引数の --autocompact を使います",
                            "Uses --autocompact from Additional arguments"
                        )
                        .into(),
                    ),
                );
            }
            if !known_flags.contains("--autocompact") {
                return (
                    vec![],
                    Some(tr!("この CLI は --autocompact に対応していないため、自動で圧縮する量を渡しません", "This CLI doesn't support --autocompact, so the auto-compact size isn't passed").into()),
                );
            }
            (vec!["--autocompact".into(), tokens.to_string()], None)
        }
        Adapter::Codex => {
            if extra_argv
                .iter()
                .any(|a| a.trim_start().starts_with("model_auto_compact_token_limit"))
            {
                return (
                    vec![],
                    Some(
                        tr!(
                            "追加の引数の model_auto_compact_token_limit を使います",
                            "Uses model_auto_compact_token_limit from Additional arguments"
                        )
                        .into(),
                    ),
                );
            }
            (
                vec![
                    "-c".into(),
                    format!("model_auto_compact_token_limit={tokens}"),
                ],
                None,
            )
        }
    }
}

pub fn default_cli_context() -> String {
    CLI_CONTEXT_SELECTED.into()
}

/// 新しく作るエージェントの既定（DEC-20261219-agents-behavior-knowledge-project）：プロジェクトの CLAUDE.md・スキルは誰が担当しても効かせる。
/// 上の `default_cli_context` は、項目のない保存済みの設定を読むときの値で、これまでどおり変えない
pub const NEW_AGENT_CLI_CONTEXT: &str = CLI_CONTEXT_PROJECT;

pub const CLI_CONTEXT_SELECTED: &str = "selected";
pub const CLI_CONTEXT_PROJECT: &str = "project";
pub const CLI_CONTEXT_ALL: &str = "all";

/// 読み込む文脈の値として正しいか（selected・project・all）
pub fn valid_cli_context(s: &str) -> bool {
    [CLI_CONTEXT_SELECTED, CLI_CONTEXT_PROJECT, CLI_CONTEXT_ALL].contains(&s)
}

/// エージェントなしの起動で CLI に読ませる文脈の既定（DEC-20261212-agentless-repo-settings）。
/// CLAUDE.md とリポジトリの設定は残し、個人のスキル・プラグイン・MCP・auto memory を外す
pub const AGENTLESS_CLI_CONTEXT_DEFAULT: &str = CLI_CONTEXT_PROJECT;

/// Claude Code の引数（DEC-20261128-agent-only-knowledge）。all ならなし。
pub fn claude_context_args(cli_context: &str) -> Vec<String> {
    match cli_context {
        CLI_CONTEXT_SELECTED => vec![
            "--setting-sources".into(),
            String::new(),
            "--strict-mcp-config".into(),
        ],
        CLI_CONTEXT_PROJECT => vec![
            "--setting-sources".into(),
            "project,local".into(),
            "--strict-mcp-config".into(),
        ],
        _ => vec![],
    }
}

/// 文脈を絞るときに Claude Code へ渡す環境変数（auto memory を読まない・書かない）。
pub const CLAUDE_DISABLE_AUTO_MEMORY_ENV: &str = "CLAUDE_CODE_DISABLE_AUTO_MEMORY";

/// アイコンの上限（文字数。絵文字の結合文字列を含めて数える）
pub const ICON_MAX_CHARS: usize = 8;
/// 概要の上限（文字数）
pub const SUMMARY_MAX: usize = 100;

/// 役割の指示の上限（文字数）
pub const INSTRUCTIONS_MAX: usize = 20_000;

impl ProfileConfig {
    /// 空白だけの指示は無いものとして扱う。
    pub fn instructions_text(&self) -> Option<&str> {
        self.instructions
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
}

/// 起動時にCLIへ渡す追加の指示（役割の指示＋選択したルール・メモリ＋ツールの一覧）。どれも無ければNone。
pub fn system_text(
    cfg: &ProfileConfig,
    agent_name: Option<&str>,
    knowledge_pack: &str,
    tools_text: &str,
) -> Option<String> {
    let mut out = String::new();
    if let Some(ins) = cfg.instructions_text() {
        match agent_name {
            Some(n) if !n.trim().is_empty() => out.push_str(&trf!(
                "# あなたの役割（yokeのエージェント「{}」）\n\n",
                "# Your role (yoke agent “{}”)\n\n",
                n.trim()
            )),
            _ => out.push_str(tr!(
                "# あなたの役割（yokeのエージェント定義）\n\n",
                "# Your role (yoke agent definition)\n\n"
            )),
        }
        out.push_str(ins);
        out.push_str("\n\n");
    }
    if !knowledge_pack.trim().is_empty() {
        out.push_str(tr!(
            "# yokeで選択されたプロジェクト知識\n\n",
            "# Project knowledge selected in yoke\n\n"
        ));
        out.push_str(knowledge_pack.trim_end());
        out.push_str("\n\n");
    }
    if !tools_text.trim().is_empty() {
        out.push_str(tr!(
            "# 使えるツール（yokeで選択）\n\n",
            "# Tools you can use (selected in yoke)\n\n"
        ));
        out.push_str(tools_text);
    }
    let t = out.trim_end();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

/// Codexの `-c developer_instructions=<TOMLの文字列>` の引数。値はTOMLとして正しく引用する。
pub fn codex_instructions_arg(text: &str) -> String {
    format!(
        "developer_instructions={}",
        toml_edit::Value::from(text.to_string()).to_string().trim()
    )
}

fn default_wd() -> String {
    "ask".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileIssue {
    /// error / warning / info
    pub severity: String,
    pub message: String,
    /// 注意の種類。権限を緩める・許可を足す引数は permission（DEC-20261129-confirm-agent-rule-changes）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// 出どころ。"task" はタスクの起動の設定（人が画面で選んだ権限モード）から来た注意。
    /// 「開始」はこれだけでは起動内容の確認を挟まない（DEC-20261218-auto-mode-without-confirm）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

/// 権限に関わる引数の注意の種類
pub const CATEGORY_PERMISSION: &str = "permission";

/// 追加の引数のうち、権限を緩める（warning）・許可を足す（info）もの。
pub fn permission_issues(cfg: &ProfileConfig) -> Vec<ProfileIssue> {
    permission::notes(cfg.adapter, &cfg.extra_argv)
        .into_iter()
        .map(|n| ProfileIssue {
            severity: match n.grade {
                permission::Grade::Loosens => "warning",
                permission::Grade::Grants => "info",
            }
            .into(),
            message: trf!("{}（{}）", "{} ({})", n.message, n.arg.trim()),
            category: Some(CATEGORY_PERMISSION.into()),
            origin: None,
        })
        .collect()
}

fn issue(sev: &str, msg: impl Into<String>) -> ProfileIssue {
    ProfileIssue {
        severity: sev.into(),
        message: msg.into(),
        category: None,
        origin: None,
    }
}

/// 秘密値らしき引数の検出（保存を拒否する）。
pub fn looks_like_secret(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    let prefixes = [
        "sk-",
        "sk_live",
        "ghp_",
        "gho_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "akia",
    ];
    if prefixes.iter().any(|p| lower.starts_with(p)) {
        return true;
    }
    if let Some((k, v)) = lower.split_once('=') {
        let k = k.trim_start_matches('-');
        if [
            "api-key",
            "api_key",
            "apikey",
            "token",
            "password",
            "secret",
            "auth-token",
        ]
        .iter()
        .any(|s| k.contains(s))
            && !v.is_empty()
        {
            return true;
        }
    }
    lower.contains("bearer ")
}

/// 引数のうち、アプリの連携と衝突するもの。
fn reserved_flags(adapter: Adapter) -> &'static [&'static str] {
    match adapter {
        Adapter::ClaudeCode => &[
            "--settings",
            "--resume",
            "-r",
            "--continue",
            "-c",
            "--print",
            "-p",
            "--model",
        ],
        Adapter::Codex => &[
            "--model",
            "-m",
            "resume",
            "exec",
            "e",
            "app-server",
            "--profile",
            "-p",
        ],
    }
}

pub fn validate(cfg: &ProfileConfig, known_flags: Option<&BTreeSet<String>>) -> Vec<ProfileIssue> {
    let mut out = vec![];
    let mut prev_is_flag_with_value = false;
    for (i, a) in cfg.extra_argv.iter().enumerate() {
        if looks_like_secret(a) {
            out.push(issue(
                "error",
                trf!(
                    "引数{}は秘密値の可能性があります。秘密値はKeychain参照として登録してください",
                    "Argument {} may be a secret. Register secrets as Keychain references",
                    i + 1
                ),
            ));
        }
        if a.contains('\0') {
            out.push(issue(
                "error",
                tr!(
                    "引数にNUL文字は使えません",
                    "Arguments can't contain NUL characters"
                ),
            ));
        }
        let flag = a.split('=').next().unwrap_or(a);
        // 長いフラグは、値を取らないフラグの後ろに置かれた場合も見逃さない
        if reserved_flags(cfg.adapter).contains(&flag)
            && (flag.starts_with("--") || !prev_is_flag_with_value)
        {
            out.push(issue("error", trf!("「{flag}」はyokeの起動設定（モデル指定・resume・連携設定）と衝突します。エージェントの専用の項目を使ってください", "“{flag}” conflicts with yoke's launch settings (model, resume, integration). Use the agent's dedicated fields")));
        }
        if flag.starts_with('-') {
            if let Some(known) = known_flags
                && !known.contains(flag)
            {
                out.push(issue(
                    "warning",
                    trf!(
                        "「{flag}」は検出したCLIのヘルプにありません（不明なフラグ）",
                        "“{flag}” is not in the detected CLI's help (unknown flag)"
                    ),
                ));
            }
            prev_is_flag_with_value = !a.contains('=');
        } else {
            prev_is_flag_with_value = false;
        }
    }
    out.extend(permission_issues(cfg));
    if let Some(n) = cfg.autocompact_tokens
        && !valid_autocompact(n)
    {
        out.push(issue(
            "error",
            trf!(
                "自動で圧縮する量は {AUTOCOMPACT_MIN}〜{AUTOCOMPACT_MAX} トークン（CLI の既定なら 0）にしてください",
                "The auto-compact size must be {AUTOCOMPACT_MIN}–{AUTOCOMPACT_MAX} tokens (0 for the CLI default)"
            ),
        ));
    }
    // Codexの役割の指示は -c developer_instructions で渡すので、追加の引数での指定と衝突する
    if cfg.adapter == Adapter::Codex
        && cfg.instructions_text().is_some()
        && cfg
            .extra_argv
            .iter()
            .any(|a| a.trim_start().starts_with("developer_instructions"))
    {
        out.push(issue(
            "error",
            tr!("追加の引数の developer_instructions は「役割の指示」と衝突します。役割の指示の欄を使ってください", "developer_instructions in Additional arguments conflicts with Role instructions. Use the Role instructions field"),
        ));
    }
    if let Some(icon) = cfg.icon.as_deref().map(str::trim).filter(|s| !s.is_empty())
        && (icon.chars().count() > ICON_MAX_CHARS
            || icon.chars().any(|c| c.is_control() || c.is_whitespace()))
    {
        out.push(issue(
            "error",
            tr!(
                "アイコンは絵文字1つか短い文字（空白なし）にしてください",
                "The icon must be one emoji or short text (no spaces)"
            ),
        ));
    }
    if let Some(sm) = cfg
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if sm.chars().count() > SUMMARY_MAX {
            out.push(issue(
                "error",
                trf!(
                    "概要は{SUMMARY_MAX}文字以内にしてください",
                    "The summary must be up to {SUMMARY_MAX} characters"
                ),
            ));
        }
        if sm.chars().any(char::is_control) {
            out.push(issue(
                "error",
                tr!("概要は1行で書いてください", "The summary must be one line"),
            ));
        }
    }
    if let Some(ins) = cfg.instructions_text() {
        let n = ins.chars().count();
        if n > INSTRUCTIONS_MAX {
            out.push(issue(
                "error",
                trf!(
                    "役割の指示が長すぎます（{n}文字）。{INSTRUCTIONS_MAX}文字以内にしてください", "The role instructions are too long ({n} characters). Keep them within {INSTRUCTIONS_MAX} characters"
                ),
            ));
        }
        if ins.contains('\0') {
            out.push(issue(
                "error",
                tr!(
                    "役割の指示にNUL文字は使えません",
                    "Role instructions can't contain NUL characters"
                ),
            ));
        }
    }
    if let Some(m) = &cfg.model
        && (m.trim().is_empty() || m.contains(char::is_whitespace))
    {
        out.push(issue(
            "error",
            tr!(
                "モデル名に空白は使えません",
                "The model name can't contain spaces"
            ),
        ));
    }
    if !valid_cli_context(&cfg.cli_context) {
        out.push(issue(
            "error",
            tr!("読み込む文脈の指定が不正です", "Invalid context to load"),
        ));
    }
    if cfg.cli_context != CLI_CONTEXT_ALL
        && cfg.extra_argv.iter().any(|a| {
            a == "--setting-sources"
                || a.starts_with("--setting-sources=")
                || a == "--strict-mcp-config"
                || a == "--bare"
        })
    {
        out.push(issue(
            "error",
            tr!("追加の引数の --setting-sources・--strict-mcp-config・--bare は「読み込む文脈」と衝突します。「CLIの設定をすべて読み込む」にするか、引数を外してください", "--setting-sources, --strict-mcp-config, and --bare in Additional arguments conflict with Context to load. Set it to Everything or remove the arguments"),
        ));
    }
    if !["existing_cwd", "new_worktree", "ask"].contains(&cfg.working_directory_policy.as_str()) {
        out.push(issue(
            "error",
            tr!(
                "作業フォルダの選び方が不正です",
                "Invalid working folder selection"
            ),
        ));
    }
    if !["wrap", "skip"].contains(&cfg.integration_settings.statusline_mode.as_str()) {
        out.push(issue(
            "error",
            tr!(
                "status line連携方式が不正です",
                "Invalid status line integration mode"
            ),
        ));
    }
    if cfg.adapter == Adapter::Codex {
        let i = &cfg.integration_settings;
        if i.activity_events || i.statusline || i.telemetry {
            out.push(issue(
                "info",
                tr!("Codexのhooks・status line・OTel連携には対応していません。端末の操作とアカウント情報だけを扱います", "Hooks, status line, and OTel integration aren't supported for Codex. Only the terminal and account information are handled"),
            ));
        }
        if cfg.instructions_text().is_some()
            || !cfg.knowledge_ids.is_empty()
            || !cfg.tool_ids.is_empty()
        {
            out.push(issue(
                "info",
                tr!("Codexへは役割の指示・知識・ツールを -c developer_instructions で渡します（このCLIでの反映は実機未確認）", "Role instructions, knowledge, and tools are passed to Codex with -c developer_instructions (not yet verified with this CLI)"),
            ));
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedItem {
    pub key: String,
    pub requested: bool,
    pub applied: bool,
    pub reason: Option<String>,
}

/// 「常に渡す」の層で渡す知識があれば、解決表の知識を「渡す」にする（DEC-20261205-layered-knowledge）
pub fn mark_layered_knowledge(items: &mut [ResolvedItem], layered: usize, agent: usize) {
    if layered == 0 {
        return;
    }
    if let Some(k) = items.iter_mut().find(|i| i.key == "knowledge") {
        k.requested = true;
        k.applied = true;
        k.reason = Some(trf!(
            "常に渡す知識 {layered}件・エージェントの知識 {agent}件",
            "Always-passed knowledge: {layered}, agent knowledge: {agent}"
        ));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedProfile {
    pub profile_id: Option<String>,
    pub profile_revision: Option<i64>,
    pub config: ProfileConfig,
    pub items: Vec<ResolvedItem>,
    /// 起動時点の知識/スキルの版（id, revision）
    pub knowledge_revisions: Vec<(String, i64)>,
    pub skill_revisions: Vec<(String, i64)>,
    #[serde(default)]
    pub tool_revisions: Vec<(String, i64)>,
    /// 知識の層と渡し方（{id, layer, delivery}。DEC-20261205-layered-knowledge）
    #[serde(default)]
    pub knowledge_layers: Vec<serde_json::Value>,
    pub resolved_at: String,
}

fn cap(caps: &Capabilities, key: &str) -> (Tri, Option<String>) {
    caps.get(key)
        .map(|c| (c.value, c.reason.clone()))
        .unwrap_or((Tri::Unknown, Some(tr!("未診断", "not diagnosed").into())))
}

/// 要求された連携をCLI能力へ解決する。unsupportedは隠さず理由を付ける。
pub fn resolve_items(
    cfg: &ProfileConfig,
    caps: &Capabilities,
    integration_available: bool,
) -> Vec<ResolvedItem> {
    let mut items = vec![];
    let i = &cfg.integration_settings;
    let mut push = |key: &str, requested: bool, cap_key: &str, extra_block: Option<&str>| {
        if !requested {
            items.push(ResolvedItem {
                key: key.into(),
                requested,
                applied: false,
                reason: Some(tr!("エージェントの設定で無効", "Off in the agent's settings").into()),
            });
            return;
        }
        if let Some(b) = extra_block {
            items.push(ResolvedItem {
                key: key.into(),
                requested,
                applied: false,
                reason: Some(b.into()),
            });
            return;
        }
        let (v, reason) = cap(caps, cap_key);
        let applied = v != Tri::False;
        let reason = match v {
            Tri::True => None,
            Tri::Unknown => Some(trf!(
                "能力未確認のため試行し、受信で確認します（{}）",
                "Capability not verified; will try and confirm on receipt ({})",
                reason.unwrap_or_default()
            )),
            Tri::False => reason.or(Some(tr!("CLIが未対応", "Not supported by the CLI").into())),
        };
        items.push(ResolvedItem {
            key: key.into(),
            requested,
            applied,
            reason,
        });
    };
    let block = if integration_available {
        None
    } else {
        Some(tr!(
            "ローカル受信口またはbridgeが利用できません",
            "The local receiver or bridge is unavailable"
        ))
    };
    match cfg.adapter {
        Adapter::ClaudeCode => {
            push("activityEvents", i.activity_events, "activityEvents", block);
            push("contextUsage", i.statusline, "contextUsage", block);
            push("sessionTokenUsage", i.telemetry, "sessionTokenUsage", block);
        }
        Adapter::Codex => {
            let unsupported = Some(tr!(
                "Codexのセッションの詳細連携には対応していません（同じスレッドを公式に購読する方法が未実装）",
                "Detailed integration isn't supported for Codex sessions (officially subscribing to the same thread isn't implemented)"
            ));
            push(
                "activityEvents",
                i.activity_events,
                "activityEvents",
                unsupported,
            );
            push("contextUsage", i.statusline, "contextUsage", unsupported);
            push(
                "sessionTokenUsage",
                i.telemetry,
                "sessionTokenUsage",
                unsupported,
            );
        }
    }
    items.push(ResolvedItem {
        key: "model".into(),
        requested: cfg.model.is_some(),
        applied: cfg.model.is_some(),
        reason: if cfg.model.is_none() {
            Some(tr!("CLIの既定モデルを使用", "Uses the CLI's default model").into())
        } else {
            None
        },
    });
    let how = match cfg.adapter {
        Adapter::ClaudeCode => {
            tr!(
                "--append-system-promptでこのセッションにのみ渡します（読込確認ではありません）",
                "Passed to this session only with --append-system-prompt (not a load confirmation)"
            )
        }
        Adapter::Codex => {
            tr!(
                "-c developer_instructions でこのセッションにのみ渡します（このCLIでの反映は実機未確認）",
                "Passed to this session only with -c developer_instructions (not yet verified with this CLI)"
            )
        }
    };
    let has_ins = cfg.instructions_text().is_some();
    items.push(ResolvedItem {
        key: "instructions".into(),
        requested: has_ins,
        applied: has_ins,
        reason: Some(if has_ins {
            how.into()
        } else {
            tr!("役割の指示なし", "No role instructions").into()
        }),
    });
    items.push(ResolvedItem {
        key: "knowledge".into(),
        requested: !cfg.knowledge_ids.is_empty(),
        applied: !cfg.knowledge_ids.is_empty(),
        reason: Some(how.into()),
    });
    // ツール（DEC-20261202-tools-and-library）：名前・用途・呼び方・場所だけを伝える。実行の許可はCLIの確認のまま
    items.push(ResolvedItem {
        key: "tools".into(),
        requested: !cfg.tool_ids.is_empty(),
        applied: !cfg.tool_ids.is_empty(),
        reason: Some(how.into()),
    });
    // 読み込む文脈（DEC-20261128-agent-only-knowledge）：個人・リポジトリの設定、CLAUDE.md、MCP、auto memory を読み込まない
    let (cv, creason) = cap(caps, crate::domain::types::SESSION_ISOLATION);
    let isolate = cfg.cli_context != CLI_CONTEXT_ALL;
    let what = if cfg.cli_context == CLI_CONTEXT_PROJECT {
        // ホームは作業フォルダの親なので、~/.claude/CLAUDE.md とルールは親フォルダとして読まれる（DEC-20261205-context-estimate-and-measure で確認）
        tr!(
            "作業フォルダと親フォルダの CLAUDE.md・ルール、リポジトリの .claude の設定（許可・hooks を含む）とスキルを読み込みます（ホームの ~/.claude/CLAUDE.md とルールも親フォルダとして読まれます）。個人のスキル・プラグイン・hooks・MCPサーバー・auto memory は読み込みません",
            "Loads CLAUDE.md and rules in the working folder and its parent folders, plus the repository's .claude settings (including permissions and hooks) and skills (~/.claude/CLAUDE.md and its rules also load as a parent folder). Doesn't load personal skills, plugins, hooks, MCP servers, or auto memory"
        )
    } else {
        tr!(
            "CLAUDE.md・個人とリポジトリの設定（スキル・プラグイン・hooks）・MCPサーバー・auto memory を読み込みません。Claude Code に組み込みのスキルは残ります",
            "Doesn't load CLAUDE.md, personal or repository settings (skills, plugins, hooks), MCP servers, or auto memory. Skills built into Claude Code remain"
        )
    };
    let (context_applied, context_reason) = match (cfg.adapter, isolate, cv) {
        (_, false, _) => (
            false,
            tr!(
                "CLIの設定・CLAUDE.md・MCPをそのまま読み込みます",
                "Loads the CLI's settings, CLAUDE.md, and MCP as they are"
            )
            .to_string(),
        ),
        (Adapter::ClaudeCode, true, Tri::True) => (true, what.to_string()),
        (Adapter::ClaudeCode, true, Tri::Unknown) => (
            true,
            trf!(
                "{what}（CLIの対応は未診断）",
                "{what} (CLI support not diagnosed)"
            ),
        ),
        (_, true, _) => (
            false,
            trf!(
                "絞り込めません（{}）。CLIの設定をそのまま読み込みます",
                "Can't be narrowed ({}). The CLI's settings are loaded as they are",
                creason.unwrap_or_else(|| tr!("CLIが未対応", "Not supported by the CLI").into())
            ),
        ),
    };
    items.push(ResolvedItem {
        key: "context".into(),
        requested: isolate,
        applied: context_applied,
        reason: Some(context_reason),
    });
    // スキル（DEC-20261128-agent-skills-per-session）：Claude Code は --plugin-dir でそのセッションだけに読み込む。選択外のスキルを禁止するものではない
    let (sv, sreason) = cap(caps, crate::domain::types::SESSION_SKILLS);
    let skills_requested = !cfg.skill_ids.is_empty();
    let (skills_applied, skills_reason) = match (cfg.adapter, sv) {
        (Adapter::ClaudeCode, Tri::True) => (
            skills_requested,
            tr!("--plugin-dir でこのセッションだけに読み込みます（スキル名は yoke-agent:<名前>。CLIのスキルのフォルダに配置したスキルも引き続き使われます）", "Loaded for this session only with --plugin-dir (skill names are yoke-agent:<name>. Skills deployed to the CLI's skills folder are still used)").to_string(),
        ),
        (Adapter::ClaudeCode, Tri::Unknown) => (
            skills_requested,
            tr!("--plugin-dir で読み込みます（CLIの対応は未診断。CLIの診断で確認できます）", "Loaded with --plugin-dir (CLI support not diagnosed; run CLI diagnostics to check)").to_string(),
        ),
        (_, _) => (
            false,
            trf!(
                "起動時には追加しません（{}）。CLIのスキルのフォルダへ配置したスキルが使われます", "Not added at launch ({}). Skills deployed to the CLI's skills folder are used",
                sreason.unwrap_or_else(|| tr!("CLIが未対応", "Not supported by the CLI").into())
            ),
        ),
    };
    items.push(ResolvedItem {
        key: "skills".into(),
        requested: skills_requested,
        applied: skills_applied,
        reason: Some(skills_reason),
    });
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_text_headings_follow_the_language() {
        let mut p = base();
        p.instructions = Some("Read only.".into());
        let t = yoke_i18n::with_lang(yoke_i18n::Lang::En, || {
            system_text(&p, Some("Reviewer"), "## A\n\nbody", "")
        });
        assert_eq!(
            t.unwrap(),
            "# Your role (yoke agent “Reviewer”)\n\nRead only.\n\n# Project knowledge selected in yoke\n\n## A\n\nbody"
        );
    }

    #[test]
    fn autocompact_prefers_agent_then_setting_and_respects_extra_args() {
        let mut p = base();
        assert_eq!(autocompact_for(&p, 200_000), (200_000, "setting"));
        p.autocompact_tokens = Some(0);
        assert_eq!(autocompact_for(&p, 200_000), (0, "agent"));
        let known: BTreeSet<String> = ["--autocompact".to_string()].into();
        assert_eq!(
            autocompact_args(Adapter::ClaudeCode, 300_000, &known, &[]).0,
            vec!["--autocompact", "300000"]
        );
        assert!(
            autocompact_args(Adapter::ClaudeCode, 0, &known, &[])
                .0
                .is_empty()
        );
        let (a, note) = autocompact_args(Adapter::ClaudeCode, 300_000, &BTreeSet::new(), &[]);
        assert!(a.is_empty() && note.is_some(), "古いCLIには渡さない");
        let (a, note) = autocompact_args(
            Adapter::ClaudeCode,
            300_000,
            &known,
            &["--autocompact=auto".into()],
        );
        assert!(a.is_empty() && note.is_some(), "追加の引数を優先");
        assert_eq!(
            autocompact_args(Adapter::Codex, 250_000, &BTreeSet::new(), &[]).0,
            vec!["-c", "model_auto_compact_token_limit=250000"]
        );
        assert!(
            autocompact_args(
                Adapter::Codex,
                250_000,
                &BTreeSet::new(),
                &["model_auto_compact_token_limit=1".into()]
            )
            .0
            .is_empty()
        );
        p.autocompact_tokens = Some(50_000);
        assert!(validate(&p, None).iter().any(|i| i.severity == "error"));
        p.autocompact_tokens = Some(150_000);
        assert!(validate(&p, None).iter().all(|i| i.severity != "error"));
        assert!(
            valid_autocompact(0) && !valid_autocompact(99_999) && !valid_autocompact(2_000_001)
        );
    }

    fn base() -> ProfileConfig {
        serde_json::from_str(include_str!("../../../../examples/profile.json")).unwrap()
    }

    #[test]
    fn example_profile_parses_and_validates() {
        let p = base();
        assert_eq!(p.adapter, Adapter::ClaudeCode);
        assert!(validate(&p, None).iter().all(|i| i.severity != "error"));
    }

    #[test]
    fn permission_args_are_reported_and_reserved_flags_cannot_hide() {
        let mut p = base();
        p.extra_argv = vec!["--dangerously-skip-permissions".into()];
        let i = permission_issues(&p);
        assert_eq!(i.len(), 1);
        assert_eq!(i[0].severity, "warning");
        assert_eq!(i[0].category.as_deref(), Some(CATEGORY_PERMISSION));
        assert!(validate(&p, None).contains(&i[0]));
        p.extra_argv = vec!["--allowedTools".into(), "Bash(yoke-cli:*)".into()];
        assert_eq!(permission_issues(&p)[0].severity, "info");
        // 値を取らないフラグの後ろに置いた予約済みのフラグも断る
        p.extra_argv = vec!["--verbose".into(), "--settings".into(), "{}".into()];
        assert!(validate(&p, None).iter().any(|i| i.severity == "error"));
    }

    #[test]
    fn secrets_and_reserved_flags_are_rejected() {
        let mut p = base();
        p.extra_argv = vec!["--api-key=sk-abc".into()];
        assert!(validate(&p, None).iter().any(|i| i.severity == "error"));
        p.extra_argv = vec!["--settings".into(), "x.json".into()];
        assert!(
            validate(&p, None)
                .iter()
                .any(|i| i.message.contains("--settings"))
        );
        let known: BTreeSet<String> = ["--add-dir".to_string()].into_iter().collect();
        p.extra_argv = vec!["--add-dir".into(), "../lib".into(), "--bogus".into()];
        let issues = validate(&p, Some(&known));
        assert!(
            issues
                .iter()
                .any(|i| i.severity == "warning" && i.message.contains("--bogus"))
        );
        assert!(
            !issues
                .iter()
                .any(|i| i.severity == "warning" && i.message.contains("--add-dir")),
            "知っているフラグは不明としない（権限の注意はinfo）"
        );
    }

    #[test]
    fn instructions_are_validated_and_combined_with_knowledge() {
        let mut p = base();
        p.instructions = None;
        assert!(
            system_text(&p, Some("レビュー専用"), "", "").is_none(),
            "指示も知識もなければ渡さない"
        );
        p.instructions = Some("  \n ".into());
        assert!(p.instructions_text().is_none(), "空白だけは無し");
        p.instructions = Some("差分だけをレビューする。\nコードは書き換えない。".into());
        let t = system_text(&p, Some("レビュー専用"), "## ルールA\n\n本文\n\n", "").unwrap();
        assert!(t.starts_with("# あなたの役割（yokeのエージェント「レビュー専用」）"));
        assert!(t.contains("コードは書き換えない。"));
        assert!(t.contains("# yokeで選択されたプロジェクト知識") && t.ends_with("本文"));
        let mut no_ins = base();
        no_ins.instructions = None;
        let only_t = system_text(&no_ins, None, " ", "## T\n\n- x").unwrap();
        assert_eq!(only_t, "# 使えるツール（yokeで選択）\n\n## T\n\n- x");
        let both = system_text(&no_ins, None, "## K\n\nx\n\n", "## T").unwrap();
        assert!(
            both.ends_with("## K\n\nx\n\n# 使えるツール（yokeで選択）\n\n## T"),
            "{both}"
        );
        let only_k = system_text(&no_ins, None, "## K\n\nx", "").unwrap();
        assert!(only_k.starts_with("# yokeで選択されたプロジェクト知識"));
        p.instructions = Some("あ".repeat(INSTRUCTIONS_MAX + 1));
        assert!(
            validate(&p, None)
                .iter()
                .any(|i| i.severity == "error" && i.message.contains("役割の指示"))
        );
        p.adapter = Adapter::Codex;
        p.instructions = Some("x".into());
        p.extra_argv = vec!["-c".into(), "developer_instructions=\"y\"".into()];
        assert!(validate(&p, None).iter().any(|i| i.severity == "error"));
        let items = resolve_items(&p, &Capabilities::new(), true);
        let ins = items.iter().find(|i| i.key == "instructions").unwrap();
        assert!(
            ins.applied
                && ins
                    .reason
                    .as_deref()
                    .unwrap()
                    .contains("developer_instructions")
        );
    }

    #[test]
    fn icon_and_summary_are_short_single_line() {
        let mut p = base();
        p.icon = Some("🧑‍💻".into()); // ZWJで結合した絵文字
        p.summary = Some("差分のレビュー用".into());
        assert!(validate(&p, None).iter().all(|i| i.severity != "error"));
        p.icon = Some("ab cd".into());
        assert!(
            validate(&p, None)
                .iter()
                .any(|i| i.message.contains("アイコン"))
        );
        p.icon = Some("あいうえおかきくけ".into());
        assert!(
            validate(&p, None)
                .iter()
                .any(|i| i.message.contains("アイコン"))
        );
        p.icon = Some("  ".into());
        p.summary = Some("1行目\n2行目".into());
        let issues = validate(&p, None);
        assert!(
            !issues.iter().any(|i| i.message.contains("アイコン")),
            "空白だけのアイコンは無し"
        );
        assert!(issues.iter().any(|i| i.message.contains("1行")));
        p.summary = Some("長".repeat(SUMMARY_MAX + 1));
        assert!(
            validate(&p, None)
                .iter()
                .any(|i| i.message.contains("概要"))
        );
    }

    #[test]
    fn codex_instructions_arg_is_valid_toml_string() {
        let text = "役割: \"引用\" と 'single'\n改行\\バックスラッシュ\t";
        let arg = codex_instructions_arg(text);
        let (k, v) = arg.split_once('=').unwrap();
        assert_eq!(k, "developer_instructions");
        let doc: toml_edit::DocumentMut = format!("x = {v}").parse().unwrap();
        assert_eq!(doc["x"].as_str(), Some(text), "TOMLとして読み戻せる: {v}");
        // 古いプロファイル（instructionsなし）は読み込め、保存時に項目を増やさない
        let old: ProfileConfig =
            serde_json::from_value(serde_json::json!({ "adapter": "codex", "model": null }))
                .unwrap();
        assert!(old.instructions.is_none());
        assert!(
            serde_json::to_value(&old)
                .unwrap()
                .get("instructions")
                .is_none()
        );
    }

    #[test]
    fn codex_items_are_unsupported_with_reason() {
        let mut p = base();
        p.adapter = Adapter::Codex;
        let items = resolve_items(&p, &Capabilities::new(), true);
        let a = items.iter().find(|i| i.key == "activityEvents").unwrap();
        assert!(!a.applied && a.reason.is_some());
    }
}
