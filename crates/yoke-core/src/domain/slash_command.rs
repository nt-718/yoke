//! チャットの入力欄で使うスラッシュコマンドの候補（DEC-20261128-chat-slash-commands）。純粋関数。
//!
//! - 組み込みのコマンドは、インストール済みのCLIで確認した一覧をデータとして持つ
//!   （Claude Code 2.1.332：本体のコマンド定義の type、Codex 0.148.0：入力欄の補完候補）。
//!   実行時にCLI本体を解析しない（内部形式で版により変わるため）。
//! - カスタムコマンド（`.claude/commands/*.md`）・スキル（`SKILL.md`）は、読んだ本文からこの層で候補にする。
//! - 送信後に端末表示へ切り替えるか（CLIが端末の中に画面を開くか）もここで決める。

use super::skill_check::parse_skill_md;
use super::types::Adapter;
use serde::Serialize;
use yaml_rust2::Yaml;
use yoke_i18n::tr;

/// 確認した版。違う版では「この版で確認した一覧ではない」と画面に出す。
pub const CLAUDE_VERIFIED_VERSION: &str = "2.1.332";
pub const CODEX_VERIFIED_VERSION: &str = "0.148.0";

/// 送ったあとに結果がどこへ出るか。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SlashKind {
    /// 端末の中に画面（選択肢・一覧・ダイアログ）を開く。チャットからは見えないので端末表示へ切り替える
    Ui,
    /// CLIの中で処理され、結果が会話ログに残る（/compact・/clear など）
    Output,
    /// モデルへの依頼として送られる（/init・カスタムコマンド・スキル）
    Prompt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashCommand {
    /// 先頭の / を除いた名前（`engineering:review` のような名前空間付きもある）
    pub name: String,
    pub description: String,
    pub argument_hint: Option<String>,
    pub aliases: Vec<String>,
    pub kind: SlashKind,
    /// 引数を付けたときは画面を開かずに処理する（`/model opus` など）
    pub args_skip_ui: bool,
    /// builtin / project / user / plugin
    pub source: String,
    /// 画面に出す出どころ（「プロジェクトのコマンド」「プラグイン engineering」など）
    pub source_label: String,
}

pub const NAME_MAX: usize = 80;
pub const DESCRIPTION_MAX: usize = 200;
pub const HINT_MAX: usize = 80;

struct B {
    name: &'static str,
    desc: &'static str,
    desc_en: &'static str,
    hint: Option<&'static str>,
    aliases: &'static [&'static str],
    kind: SlashKind,
    args_skip_ui: bool,
}

/// 説明は日英を並べて書く（tools/checks/check-i18n.mjs が tr_b の2つめ・3つめの引数として読む）
const fn tr_b(name: &'static str, desc: &'static str, desc_en: &'static str, kind: SlashKind) -> B {
    B {
        name,
        desc,
        desc_en,
        hint: None,
        aliases: &[],
        kind,
        args_skip_ui: false,
    }
}

impl B {
    const fn hint(mut self, h: &'static str) -> Self {
        self.hint = Some(h);
        self
    }
    const fn aliases(mut self, a: &'static [&'static str]) -> Self {
        self.aliases = a;
        self
    }
    /// 引数付きなら画面を開かない
    const fn args_direct(mut self) -> Self {
        self.args_skip_ui = true;
        self
    }
}

use SlashKind::{Output, Prompt, Ui};

/// Claude Code 2.1.332 の対話モードで使える主なコマンド。
/// type が local-jsx（端末に画面を描く）→Ui、local→Output、prompt→Prompt。
/// 引数があれば画面を出さずに処理するもの（本体の immediate 判定が引数ありで真）は args_direct。
/// 使う場面の少ないもの・yokeのPTY管理と衝突するもの（/background・/teleport 等）は載せない（入力すれば送れる）。
const CLAUDE: &[B] = &[
    tr_b(
        "add-dir",
        "作業フォルダを追加する",
        "Add a working directory",
        Ui,
    )
    .hint("<path>")
    .args_direct(),
    tr_b(
        "branch",
        "この時点から会話を分岐する",
        "Branch the conversation from here",
        Ui,
    )
    .hint("[name]"),
    tr_b(
        "btw",
        "作業を止めずに横から質問する",
        "Ask a side question without interrupting",
        Ui,
    )
    .hint("[question]"),
    tr_b(
        "clear",
        "会話を空にして新しく始める（前の会話は /resume で開ける）",
        "Clear the conversation and start fresh (reopen the previous one with /resume)",
        Output,
    ),
    tr_b(
        "code-review",
        "今の差分やPRのバグをレビューする",
        "Review the current diff or a PR for bugs",
        Prompt,
    )
    .hint("[level] [target]"),
    tr_b(
        "compact",
        "これまでの会話を要約してコンテキストを空ける",
        "Summarize the conversation to free up context",
        Output,
    )
    .hint("[instructions]"),
    tr_b("config", "設定を開く", "Open settings", Ui)
        .hint("[key=value]")
        .aliases(&["settings"])
        .args_direct(),
    tr_b(
        "context",
        "コンテキストの内訳を表示する",
        "Show the context breakdown",
        Ui,
    ),
    tr_b(
        "copy",
        "直前の応答をクリップボードへコピーする",
        "Copy the last response to the clipboard",
        Ui,
    )
    .hint("[N]"),
    tr_b(
        "diff",
        "コミットしていない変更とターンごとの差分を見る",
        "View uncommitted changes and per-turn diffs",
        Ui,
    ),
    tr_b(
        "doctor",
        "インストールと設定を診断する",
        "Diagnose the installation and settings",
        Ui,
    ),
    tr_b(
        "effort",
        "モデルの推論の労力を設定する",
        "Set the model's reasoning effort",
        Ui,
    )
    .hint("[level]")
    .args_direct(),
    tr_b("exit", "CLIを終了する", "Quit the CLI", Output).aliases(&["quit"]),
    tr_b(
        "export",
        "会話をファイルかクリップボードへ書き出す",
        "Export the conversation to a file or the clipboard",
        Ui,
    )
    .hint("[filename]")
    .args_direct(),
    tr_b("fast", "高速モードを切り替える", "Toggle fast mode", Ui)
        .hint("[on|off]")
        .args_direct(),
    tr_b(
        "feedback",
        "Anthropicへフィードバック・不具合を送る",
        "Send feedback or a bug report to Anthropic",
        Ui,
    )
    .aliases(&["bug"]),
    tr_b(
        "goal",
        "止まる前に確認する目標を設定する",
        "Set a goal to check before stopping",
        Ui,
    )
    .hint("[<condition> | clear]")
    .args_direct(),
    tr_b(
        "help",
        "ヘルプとコマンドの一覧",
        "Help and the list of commands",
        Ui,
    ),
    tr_b("hooks", "フックの設定を見る", "View hook settings", Ui),
    tr_b(
        "ide",
        "IDE連携の管理と状態",
        "Manage IDE integrations and status",
        Ui,
    ),
    tr_b(
        "init",
        "コードベースを調べて CLAUDE.md を作る",
        "Explore the codebase and create CLAUDE.md",
        Prompt,
    ),
    tr_b(
        "insights",
        "これまでのセッションを分析したレポートを作る",
        "Create a report analyzing past sessions",
        Prompt,
    ),
    tr_b(
        "login",
        "Anthropicのアカウントでログインする",
        "Log in with an Anthropic account",
        Ui,
    ),
    tr_b(
        "logout",
        "Anthropicのアカウントからログアウトする",
        "Log out of the Anthropic account",
        Ui,
    ),
    tr_b("mcp", "MCPサーバーを管理する", "Manage MCP servers", Ui)
        .hint("[enable|disable [<server>|all]]")
        .args_direct(),
    tr_b(
        "memory",
        "CLAUDE.md とメモリの設定を編集する",
        "Edit CLAUDE.md and memory settings",
        Ui,
    ),
    tr_b("model", "使うモデルを選ぶ", "Choose the model", Ui)
        .hint("[model]")
        .args_direct(),
    tr_b(
        "output-style",
        "出力スタイルを一覧・切り替える",
        "List and switch output styles",
        Ui,
    )
    .hint("[style]")
    .args_direct(),
    tr_b(
        "permissions",
        "ツールの許可・拒否のルールを管理する",
        "Manage tool allow and deny rules",
        Ui,
    )
    .aliases(&["allowed-tools"]),
    tr_b(
        "plan",
        "プランモードにする・プランを見る",
        "Enter plan mode or view the plan",
        Ui,
    )
    .hint("[description]")
    .args_direct(),
    tr_b("plugin", "プラグインを管理する", "Manage plugins", Ui)
        .aliases(&["plugins", "marketplace"]),
    tr_b(
        "recap",
        "セッションの1行の要約を作る",
        "Create a one-line session summary",
        Output,
    ),
    tr_b(
        "release-notes",
        "リリースノートを見る",
        "View release notes",
        Ui,
    ),
    tr_b(
        "reload-plugins",
        "変更したプラグインをこのセッションに反映する",
        "Apply changed plugins to this session",
        Output,
    ),
    tr_b(
        "reload-skills",
        "追加・変更したスキルをこのセッションに反映する",
        "Apply added or changed skills to this session",
        Output,
    ),
    tr_b(
        "rename",
        "会話の名前を変える",
        "Rename the conversation",
        Ui,
    )
    .hint("[name]")
    .args_direct(),
    tr_b(
        "resume",
        "前の会話を再開する",
        "Resume a previous conversation",
        Ui,
    ),
    tr_b(
        "rewind",
        "会話・コードを前の時点へ戻す",
        "Rewind the conversation or code to an earlier point",
        Ui,
    )
    .aliases(&["checkpoint", "undo"]),
    tr_b("skills", "使えるスキルの一覧", "List available skills", Ui),
    tr_b(
        "status",
        "版・アカウント・モデル・MCPサーバーの状態",
        "Version, account, model, and MCP server status",
        Ui,
    ),
    tr_b(
        "statusline",
        "status line を設定する",
        "Set up the status line",
        Prompt,
    ),
    tr_b(
        "tasks",
        "このセッションのバックグラウンドの作業を見る",
        "View this session's background tasks",
        Ui,
    ),
    tr_b("theme", "CLIの配色を変える", "Change the CLI's theme", Ui),
    tr_b(
        "usage",
        "料金・プランの利用枠を見る",
        "View cost and plan usage limits",
        Ui,
    )
    .aliases(&["cost", "stats"]),
    tr_b(
        "version",
        "このセッションのCLIの版",
        "The CLI version of this session",
        Ui,
    ),
];

/// Codex 0.148.0 の入力欄の補完候補（/ に続けて頭文字を入れて確認）。
/// Codexはほとんどの結果を端末にだけ描き、rollout（会話ログ）に残さないため、多くをUiにする。
const CODEX: &[B] = &[
    tr_b(
        "model",
        "モデルと推論の労力を選ぶ",
        "Choose the model and reasoning effort",
        Ui,
    ),
    tr_b(
        "permissions",
        "Codexに許可する操作を選ぶ",
        "Choose what Codex is allowed to do",
        Ui,
    ),
    tr_b(
        "review",
        "今の変更をレビューして問題を探す",
        "Review current changes for problems",
        Ui,
    ),
    tr_b(
        "compact",
        "会話を要約してコンテキストの上限を避ける",
        "Summarize the conversation to avoid the context limit",
        Output,
    ),
    tr_b(
        "init",
        "Codex向けの指示を書いた AGENTS.md を作る",
        "Create AGENTS.md with instructions for Codex",
        Prompt,
    ),
    tr_b(
        "new",
        "会話の途中で新しいチャットを始める",
        "Start a new chat",
        Output,
    ),
    tr_b(
        "clear",
        "端末を消して新しいチャットを始める",
        "Clear the terminal and start a new chat",
        Output,
    ),
    tr_b(
        "resume",
        "保存した会話を再開する",
        "Resume a saved conversation",
        Ui,
    ),
    tr_b(
        "fork",
        "今の会話を複製する",
        "Fork the current conversation",
        Ui,
    ),
    tr_b("rename", "スレッドの名前を変える", "Rename the thread", Ui),
    tr_b("plan", "プランモードにする", "Enter plan mode", Ui),
    tr_b(
        "goal",
        "長い作業の目標を設定・確認する",
        "Set or check the goal of a long task",
        Ui,
    ),
    tr_b(
        "side",
        "使い捨ての複製で横から会話する",
        "Side chat in a disposable fork",
        Ui,
    ),
    tr_b(
        "diff",
        "git diff を見る（追跡していないファイルを含む）",
        "View git diff (including untracked files)",
        Ui,
    ),
    tr_b("mention", "ファイルを指定する", "Mention a file", Ui),
    tr_b(
        "status",
        "セッションの設定とトークンの使用量",
        "Session settings and token usage",
        Ui,
    ),
    tr_b(
        "mcp",
        "設定したMCPツールの一覧（/mcp verbose で詳細）",
        "List configured MCP tools (/mcp verbose for details)",
        Ui,
    ),
    tr_b("skills", "スキルを使う", "Use skills", Ui),
    tr_b(
        "memories",
        "メモリの使い方と作成を設定する",
        "Configure memory use and creation",
        Ui,
    ),
    tr_b(
        "copy",
        "直前の応答をMarkdownでコピーする",
        "Copy the last response as Markdown",
        Ui,
    ),
    tr_b(
        "export",
        "会話をMarkdownで書き出す",
        "Export the conversation as Markdown",
        Ui,
    ),
    tr_b(
        "statusline",
        "status line に出す項目を設定する",
        "Choose status line items",
        Ui,
    ),
    tr_b(
        "personality",
        "Codexの話し方を選ぶ",
        "Choose Codex's personality",
        Ui,
    ),
    tr_b(
        "approve",
        "自動レビューで拒否された操作を1回だけ再試行する",
        "Retry once an operation denied by auto review",
        Ui,
    ),
    tr_b(
        "archive",
        "このセッションをアーカイブして終了する",
        "Archive this session and quit",
        Output,
    ),
    tr_b("plugins", "プラグインを見る", "View plugins", Ui),
    tr_b("logout", "Codexからログアウトする", "Log out of Codex", Ui),
    tr_b(
        "feedback",
        "保守担当へログを送る",
        "Send logs to the maintainers",
        Ui,
    ),
    tr_b("quit", "Codexを終了する", "Quit Codex", Output).aliases(&["exit"]),
];

fn builtin_list(table: &[B], label: &str) -> Vec<SlashCommand> {
    table
        .iter()
        .map(|x| SlashCommand {
            name: x.name.into(),
            description: match yoke_i18n::lang() {
                yoke_i18n::Lang::Ja => x.desc,
                yoke_i18n::Lang::En => x.desc_en,
            }
            .into(),
            argument_hint: x.hint.map(|h| match h {
                "[instructions]" => tr!("[要約の指示]", "[summary instructions]").to_string(),
                _ => h.to_string(),
            }),
            aliases: x.aliases.iter().map(|a| a.to_string()).collect(),
            kind: x.kind,
            args_skip_ui: x.args_skip_ui,
            source: "builtin".into(),
            source_label: label.into(),
        })
        .collect()
}

pub fn builtins(adapter: Adapter) -> Vec<SlashCommand> {
    match adapter {
        Adapter::ClaudeCode => {
            builtin_list(CLAUDE, tr!("Claude Codeの組み込み", "Claude Code built-in"))
        }
        Adapter::Codex => builtin_list(CODEX, tr!("Codexの組み込み", "Codex built-in")),
    }
}

pub fn verified_version(adapter: Adapter) -> &'static str {
    match adapter {
        Adapter::ClaudeCode => CLAUDE_VERIFIED_VERSION,
        Adapter::Codex => CODEX_VERIFIED_VERSION,
    }
}

/// `codex-cli 0.148.0`・`2.1.332 (Claude Code)` などから版の数字（x.y.z）を取り出す。
pub fn version_number(s: &str) -> Option<String> {
    s.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .find(|t| t.split('.').count() >= 2 && t.split('.').all(|p| !p.is_empty()))
        .map(str::to_string)
}

/// コマンド名として受け付ける文字（英数字・`-`・`_`・`.`・名前空間の `:`）。
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= NAME_MAX
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        && !name.starts_with([':', '.', '-'])
        && !name.ends_with(':')
}

/// 表示用の1行：制御文字を空白にし、連続する空白を詰めて長さを切る。
fn one_line(s: &str, max: usize) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let joined = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    crate::util::truncate(&joined, max)
}

fn yaml_text(v: Option<&Yaml>) -> Option<String> {
    match v? {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Real(r) => Some(r.clone()),
        Yaml::Array(a) => Some(
            a.iter()
                .filter_map(|x| yaml_text(Some(x)))
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => None,
    }
}

fn yaml_false(v: Option<&Yaml>) -> bool {
    match v {
        Some(Yaml::Boolean(b)) => !*b,
        Some(Yaml::String(s)) => s.eq_ignore_ascii_case("false"),
        _ => false,
    }
}

/// frontmatter の `key: 値` の行を、YAMLとして解釈せずにそのまま読む（前後の引用符は外す）。
/// 値が空・ブロック（| や >）なら None。
fn raw_value(text: &str, key: &str) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    for l in lines {
        if l.trim_end() == "---" {
            return None;
        }
        let Some(rest) = l.strip_prefix(key).and_then(|r| r.strip_prefix(':')) else {
            continue;
        };
        let v = rest.trim();
        if v.is_empty() || v.starts_with('|') || v.starts_with('>') {
            return None;
        }
        for q in ['"', '\''] {
            if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
                return Some(v[1..v.len() - 1].to_string());
            }
        }
        return Some(v.to_string());
    }
    None
}

/// 本文の最初の空でない行（見出しの # は外す）。frontmatterに説明がないときの説明。
fn first_body_line(body: &str) -> Option<String> {
    body.lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// カスタムコマンド（`.claude/commands/<name>.md`）の本文から候補を作る。
/// 説明は frontmatter の description、なければ本文の最初の行。引数は argument-hint。
pub fn command_from_md(
    name: &str,
    text: &str,
    source: &str,
    source_label: &str,
) -> Option<SlashCommand> {
    if !valid_name(name) {
        return None;
    }
    let parsed = parse_skill_md(text);
    let fm = parsed.frontmatter.unwrap_or_default();
    // 説明は複数行の書き方（| や >）もあるのでYAMLの文字列を優先し、引数の書式は書かれたとおりの行を優先する
    // （`argument-hint: [issue-number]` はYAMLでは配列、`[a] [b]` はYAMLとして不正なため）
    let description = match fm.get("description") {
        Some(Yaml::String(s)) => Some(s.clone()),
        _ => raw_value(text, "description"),
    }
    .or_else(|| first_body_line(&parsed.body))
    .unwrap_or_default();
    let hint = raw_value(text, "argument-hint")
        .or_else(|| yaml_text(fm.get("argument-hint")))
        .map(|h| one_line(&h, HINT_MAX))
        .filter(|h| !h.is_empty());
    Some(SlashCommand {
        name: name.into(),
        description: one_line(&description, DESCRIPTION_MAX),
        argument_hint: hint,
        aliases: vec![],
        kind: Prompt,
        args_skip_ui: false,
        source: source.into(),
        source_label: source_label.into(),
    })
}

/// スキル（`<dir>/SKILL.md`）から候補を作る。`user-invocable: false` は / から呼べないので出さない。
/// 名前は frontmatter の name、なければフォルダ名。`prefix` はプラグインの名前空間（`plugin:`）。
pub fn skill_command(
    dir_name: &str,
    text: &str,
    prefix: Option<&str>,
    source: &str,
    source_label: &str,
) -> Option<SlashCommand> {
    let parsed = parse_skill_md(text);
    let fm = parsed.frontmatter.unwrap_or_default();
    if yaml_false(fm.get("user-invocable")) {
        return None;
    }
    let base = yaml_text(fm.get("name"))
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| dir_name.to_string());
    let name = match prefix {
        Some(p) => format!("{p}:{base}"),
        None => base,
    };
    let mut cmd = command_from_md(&name, text, source, source_label)?;
    let has_description = matches!(fm.get("description"), Some(Yaml::String(_)))
        || raw_value(text, "description").is_some();
    if !has_description {
        // スキルの本文の1行目は説明として不自然なことが多いので、なければ空にする
        cmd.description = String::new();
    }
    Some(cmd)
}

/// 名前が同じものは先に来たものを残す（呼び出し側が優先順に並べる）。
pub fn dedupe(list: Vec<SlashCommand>) -> Vec<SlashCommand> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .filter(|c| seen.insert(c.name.to_ascii_lowercase()))
        .collect()
}

/// 入力が / で始まるコマンドなら（名前, 引数）を返す。`/` だけ・名前に使えない文字なら None。
pub fn split_command(text: &str) -> Option<(&str, &str)> {
    let t = text.trim_start();
    let rest = t.strip_prefix('/')?;
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let (name, args) = rest.split_at(end);
    valid_name(name).then_some((name, args.trim()))
}

/// 送ったあとに端末表示へ切り替えるか。組み込みの Ui のコマンドで、引数があれば直接処理するものは除く。
/// 一覧にないコマンドは切り替えない（カスタムはモデルへの依頼、知らないものはCLIが「Unknown command」を出す）。
pub fn needs_terminal<'a>(list: &'a [SlashCommand], text: &str) -> Option<&'a SlashCommand> {
    let (name, args) = split_command(text)?;
    let cmd = list.iter().find(|c| {
        c.name.eq_ignore_ascii_case(name) || c.aliases.iter().any(|a| a.eq_ignore_ascii_case(name))
    })?;
    let ui = cmd.kind == Ui && !(cmd.args_skip_ui && !args.is_empty());
    ui.then_some(cmd)
}

/// チャットの入力欄の `@` で指名するサブエージェント（DEC-20261205-mention-subagents）。送るときは `@agent-<name>`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subagent {
    pub name: String,
    pub description: String,
    /// project・user・plugin・builtin
    pub source: String,
    pub source_label: String,
}

/// 組み込みのサブエージェントを確認した Claude Code の版（偽のAPIに届いた依頼のエージェント一覧で確認）。
pub const SUBAGENT_VERIFIED_VERSION: &str = "2.1.335";

/// 組み込みのサブエージェント（Claude Code 2.1.335）。説明は短く言い換えたもの。
pub fn builtin_subagents() -> Vec<Subagent> {
    let label = tr!("組み込み", "Built-in");
    [
        (
            "general-purpose",
            tr!(
                "調べもの・コード探し・複数の手順の作業",
                "Research, code search and multi-step tasks"
            ),
        ),
        (
            "Explore",
            tr!(
                "読むだけの広い検索（多くのファイルを見て結論だけ返す）",
                "Read-only broad search that returns only the conclusion"
            ),
        ),
        (
            "Plan",
            tr!("実装の計画を立てる", "Designs an implementation plan"),
        ),
        (
            "claude",
            tr!(
                "ほかに合うものがない作業の汎用",
                "Catch-all for tasks that fit nothing else"
            ),
        ),
        (
            "claude-code-guide",
            tr!(
                "Claude Code・Agent SDK・API の使い方の質問",
                "Questions about Claude Code, the Agent SDK and the API"
            ),
        ),
        (
            "statusline-setup",
            tr!(
                "Claude Code の status line の設定",
                "Sets up the Claude Code status line"
            ),
        ),
    ]
    .into_iter()
    .map(|(name, d)| Subagent {
        name: name.into(),
        description: d.into(),
        source: "builtin".into(),
        source_label: label.into(),
    })
    .collect()
}

/// サブエージェントの定義（`agents/**/*.md`）から候補を作る。`name` と `description` が必須（Claude Code の文書）。
/// 名前は `@agent-<name>` で送れる文字（英数字・`-`・`_`・`.`）に限る。`:` はプラグインの名前空間なので、
/// 定義の名前には使えない。`prefix` はプラグインの名前空間（`plugin` や `plugin:サブフォルダ`）。
pub fn subagent_from_md(
    text: &str,
    prefix: Option<&str>,
    source: &str,
    source_label: &str,
) -> Option<Subagent> {
    let parsed = parse_skill_md(text);
    let fm = parsed.frontmatter.unwrap_or_default();
    let base = yaml_text(fm.get("name"))
        .or_else(|| raw_value(text, "name"))?
        .trim()
        .to_string();
    let ok = !base.is_empty()
        && base.chars().count() <= 256
        && !base.starts_with(['-', '.'])
        && base
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !ok {
        return None;
    }
    let description = match fm.get("description") {
        Some(Yaml::String(s)) => Some(s.clone()),
        _ => raw_value(text, "description"),
    }
    .filter(|d| !d.trim().is_empty())?;
    Some(Subagent {
        name: match prefix {
            Some(p) => format!("{p}:{base}"),
            None => base,
        },
        description: one_line(&description, DESCRIPTION_MAX),
        source: source.into(),
        source_label: source_label.into(),
    })
}

/// 名前が同じサブエージェントは先に来たものを残す（呼び出し側が優先順に並べる。大文字・小文字は区別する）。
pub fn dedupe_subagents(list: Vec<Subagent>) -> Vec<Subagent> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .filter(|a| seen.insert(a.name.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subagent_needs_name_and_description_and_a_mentionable_name() {
        let ok = "---\nname: code-reviewer\ndescription: Reviews code\ntools: Read\n---\nBody\n";
        let a = subagent_from_md(ok, None, "project", "P").unwrap();
        assert_eq!(
            (a.name.as_str(), a.description.as_str()),
            ("code-reviewer", "Reviews code")
        );
        assert_eq!(
            subagent_from_md(ok, Some("my-plugin:review"), "plugin", "P")
                .unwrap()
                .name,
            "my-plugin:review:code-reviewer"
        );
        // 説明がない・名前がない・`:` を含む・先頭が `-`・空白を含むものは出さない
        for bad in [
            "---\nname: x\n---\n",
            "---\ndescription: d\n---\n",
            "---\nname: a:b\ndescription: d\n---\n",
            "---\nname: -x\ndescription: d\n---\n",
            "---\nname: two words\ndescription: d\n---\n",
            "no frontmatter",
        ] {
            assert!(
                subagent_from_md(bad, None, "project", "P").is_none(),
                "{bad}"
            );
        }
        // 説明は1行に詰める
        let multi = "---\nname: m\ndescription: |\n  line one\n  line two\n---\n";
        assert_eq!(
            subagent_from_md(multi, None, "user", "U")
                .unwrap()
                .description,
            "line one line two"
        );
    }

    #[test]
    fn subagent_dedupe_keeps_the_first() {
        let mk = |n: &str, s: &str| Subagent {
            name: n.into(),
            description: String::new(),
            source: s.into(),
            source_label: String::new(),
        };
        let v = dedupe_subagents(vec![
            mk("a", "project"),
            mk("a", "user"),
            mk("Explore", "user"),
            mk("Explore", "builtin"),
        ]);
        assert_eq!(
            v.iter().map(|a| a.source.as_str()).collect::<Vec<_>>(),
            ["project", "user"]
        );
    }

    #[test]
    fn builtin_descriptions_follow_the_language_and_are_all_translated() {
        let ja = |s: &str| s.chars().any(|c| ('\u{3040}'..='\u{9fff}').contains(&c));
        for x in CLAUDE.iter().chain(CODEX) {
            assert!(ja(x.desc) || x.desc == x.desc_en, "{}: {}", x.name, x.desc);
            assert!(!x.desc_en.is_empty() && !ja(x.desc_en), "{}", x.name);
        }
    }

    #[test]
    fn builtins_have_valid_unique_names() {
        for a in [Adapter::ClaudeCode, Adapter::Codex] {
            let list = builtins(a);
            assert!(list.len() > 20);
            let n = list.len();
            assert_eq!(dedupe(list.clone()).len(), n, "重複: {a:?}");
            for c in &list {
                assert!(valid_name(&c.name), "{}", c.name);
                assert!(!c.description.is_empty(), "{}", c.name);
                for al in &c.aliases {
                    assert!(valid_name(al));
                }
            }
        }
    }

    #[test]
    fn version_numbers() {
        assert_eq!(
            version_number("2.1.332 (Claude Code)").as_deref(),
            Some("2.1.332")
        );
        assert_eq!(
            version_number("codex-cli 0.148.0").as_deref(),
            Some("0.148.0")
        );
        assert_eq!(version_number("unknown"), None);
        assert_eq!(version_number("v1."), None);
    }

    #[test]
    fn names_are_restricted() {
        assert!(valid_name("compact"));
        assert!(valid_name("engineering:code-review"));
        assert!(valid_name("my_cmd.v2"));
        assert!(!valid_name(""));
        assert!(!valid_name("a b"));
        assert!(!valid_name(":x"));
        assert!(!valid_name("x:"));
        assert!(!valid_name("x;rm"));
        assert!(!valid_name("日本語"));
        assert!(!valid_name(&"a".repeat(NAME_MAX + 1)));
    }

    #[test]
    fn command_md_uses_frontmatter_or_first_line() {
        let c = command_from_md(
            "fix-issue",
            "---\ndescription: 課題を直す\nargument-hint: [issue-number]\n---\n本文",
            "project",
            "プロジェクトのコマンド",
        )
        .unwrap();
        assert_eq!(c.description, "課題を直す");
        assert_eq!(c.argument_hint.as_deref(), Some("[issue-number]"));
        assert_eq!(c.kind, SlashKind::Prompt);
        // YAMLとして不正な書き方（文書の例）でも、書かれたとおりに出す
        let c = command_from_md(
            "x",
            "---\nargument-hint: [pr-number] [priority]\ndescription: \"PRを直す\"\n---\n",
            "user",
            "",
        )
        .unwrap();
        assert_eq!(c.argument_hint.as_deref(), Some("[pr-number] [priority]"));
        assert_eq!(c.description, "PRを直す");
        let c = command_from_md(
            "x",
            "---\ndescription: |\n  1行目\n  2行目\n---\n",
            "user",
            "",
        )
        .unwrap();
        assert_eq!(c.description, "1行目 2行目");
        let c = command_from_md("review", "\n# レビューする\n\n詳しく\x1bを", "user", "").unwrap();
        assert_eq!(c.description, "レビューする");
        assert!(command_from_md("bad name", "x", "user", "").is_none());
        let long = format!("---\ndescription: {}\n---\n", "あ".repeat(500));
        let c = command_from_md("x", &long, "user", "").unwrap();
        assert_eq!(c.description.chars().count(), DESCRIPTION_MAX + 1);
    }

    #[test]
    fn skills_respect_user_invocable_and_prefix() {
        let s = skill_command(
            "dir",
            "---\nname: code-review\ndescription: 差分を見る\n---\n",
            Some("engineering"),
            "plugin",
            "プラグイン engineering",
        )
        .unwrap();
        assert_eq!(s.name, "engineering:code-review");
        assert_eq!(s.description, "差分を見る");
        let s = skill_command("my-skill", "本文だけ", None, "user", "").unwrap();
        assert_eq!(s.name, "my-skill");
        assert_eq!(s.description, "");
        assert!(
            skill_command(
                "x",
                "---\nname: x\nuser-invocable: false\n---\n",
                None,
                "user",
                ""
            )
            .is_none()
        );
        assert!(skill_command("x", "---\nname: \"a b\"\n---\n", None, "user", "").is_none());
    }

    #[test]
    fn split_and_terminal_decision() {
        assert_eq!(split_command("/model opus"), Some(("model", "opus")));
        assert_eq!(split_command("  /help\n"), Some(("help", "")));
        assert_eq!(split_command("/"), None);
        assert_eq!(split_command("help"), None);
        assert_eq!(split_command("/パス"), None);
        let list = builtins(Adapter::ClaudeCode);
        assert_eq!(
            needs_terminal(&list, "/help").map(|c| c.name.as_str()),
            Some("help")
        );
        assert!(needs_terminal(&list, "/model").is_some());
        assert!(
            needs_terminal(&list, "/model opus").is_none(),
            "引数付きは画面を開かない"
        );
        assert!(needs_terminal(&list, "/compact 要点だけ").is_none());
        assert!(needs_terminal(&list, "/init").is_none());
        assert!(needs_terminal(&list, "/cost").is_some(), "別名");
        assert!(needs_terminal(&list, "/unknown-xyz").is_none());
        assert!(needs_terminal(&list, "普通のメッセージ").is_none());
        let codex = builtins(Adapter::Codex);
        assert!(needs_terminal(&codex, "/status").is_some());
        assert!(needs_terminal(&codex, "/compact").is_none());
    }

    #[test]
    fn dedupe_keeps_first() {
        let mut list = builtins(Adapter::ClaudeCode);
        let custom = command_from_md("help", "上書き", "project", "").unwrap();
        list.insert(0, custom);
        let out = dedupe(list);
        assert_eq!(out.iter().filter(|c| c.name == "help").count(), 1);
        assert_eq!(out[0].source, "project");
    }
}
