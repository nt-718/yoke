//! エージェントのファイル形式（`yoke-cli agent import/export`）。Claude Code の `.claude/agents/*.md` と同じ
//! frontmatter＋本文の形で、本文は役割の指示（instructions）。純粋関数。
//!
//! 読み込みで書かれていない項目は `None`（更新時は既存の値を残す）。空の値（`model:`）は `Some("")`（値を外す）。

use super::profile::SUMMARY_MAX;
use super::skill_check::parse_skill_md;
use super::types::Adapter;
use yaml_rust2::Yaml;
use yoke_i18n::{tr, trf};

/// yokeが読む frontmatter の項目。これ以外は無視して、無視した項目名を返す。
const KNOWN_KEYS: &[&str] = &[
    "name",
    "icon",
    "summary",
    "description",
    "cli",
    "model",
    "knowledge",
    "skills",
    "yoke-tools",
    "args",
    "context",
    "autocompact",
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AgentFile {
    pub name: String,
    pub icon: Option<String>,
    pub summary: Option<String>,
    pub adapter: Option<Adapter>,
    pub model: Option<String>,
    /// 知識のタイトルかID
    pub knowledge: Option<Vec<String>>,
    /// スキルの名前かID
    pub skills: Option<Vec<String>>,
    /// ツールの名前かID。Claude Code のサブエージェントの `tools`（使ってよい組み込みツール）とは別の項目
    pub tools: Option<Vec<String>>,
    /// 追加の引数（extraArgv）
    pub args: Option<Vec<String>>,
    /// CLIが自分で読み込む文脈（selected / project / all。DEC-20261128-agent-only-knowledge）
    pub context: Option<String>,
    /// 自動で圧縮する量（トークン。0 は CLI の既定。DEC-20261205-auto-compact-threshold）。書かれていなければ設定の既定
    pub autocompact: Option<u64>,
    pub instructions: String,
    /// yokeにない項目（Claude Code の `tools` など）
    pub ignored: Vec<String>,
    /// 読み替えの注意（description を summary として短くした等）
    pub notes: Vec<String>,
}

fn scalar(v: &Yaml) -> Option<String> {
    match v {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Real(r) => Some(r.clone()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

/// 文字列の項目。null・空欄は Some("")。
fn text_field(v: &Yaml, key: &str) -> Result<String, String> {
    match v {
        Yaml::Null => Ok(String::new()),
        other => scalar(other)
            .map(|s| s.trim().to_string())
            .ok_or_else(|| trf!("{key} は文字列で書いてください", "{key} must be a string")),
    }
}

/// 一覧の項目。`[a, b]`・`- a` のほか、Claude Code の `tools: Read, Grep` と同じ「カンマ区切りの1行」も受け付ける。
fn list_field(v: &Yaml, key: &str) -> Result<Vec<String>, String> {
    match v {
        Yaml::Null => Ok(vec![]),
        Yaml::Array(a) => a
            .iter()
            .map(|x| {
                scalar(x).map(|s| s.trim().to_string()).ok_or_else(|| {
                    trf!(
                        "{key} の要素は文字列で書いてください",
                        "Items of {key} must be strings"
                    )
                })
            })
            .filter(|r| r.as_ref().map_or(true, |s| !s.is_empty()))
            .collect(),
        other => {
            let s = scalar(other)
                .ok_or_else(|| trf!("{key} は一覧で書いてください", "{key} must be a list"))?;
            Ok(s.split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect())
        }
    }
}

/// 概要は1行・上限まで。Claude Code の description（複数行・長文が多い）は先頭行を短くして使う。
fn one_line_summary(s: &str, notes: &mut Vec<String>) -> String {
    let first = s
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let shortened = crate::util::truncate(first, SUMMARY_MAX - 1);
    if shortened != s.trim() {
        notes.push(trf!(
            "description を概要として先頭の1行・{SUMMARY_MAX}文字までに短くしました", "description was shortened to its first line, up to {SUMMARY_MAX} characters, as the summary"
        ));
    }
    shortened
}

pub fn parse(text: &str) -> Result<AgentFile, String> {
    let parsed = parse_skill_md(text);
    if let Some(e) = parsed.frontmatter_error {
        return Err(e);
    }
    let Some(fm) = parsed.frontmatter else {
        return Err(tr!(
            "先頭に frontmatter（--- で囲んだ name などの項目）がありません",
            "No frontmatter at the top (fields such as name between --- lines)"
        )
        .into());
    };
    let mut out = AgentFile {
        instructions: parsed.body.trim().to_string(),
        ..Default::default()
    };
    for key in &parsed.keys {
        if !KNOWN_KEYS.contains(&key.as_str()) {
            out.ignored.push(key.clone());
        }
    }
    out.name = match fm.get("name") {
        Some(v) => text_field(v, "name")?,
        None => String::new(),
    };
    if out.name.is_empty() {
        return Err(tr!(
            "name（エージェント名）がありません",
            "name (agent name) is missing"
        )
        .into());
    }
    if let Some(v) = fm.get("icon") {
        out.icon = Some(text_field(v, "icon")?);
    }
    match (fm.get("summary"), fm.get("description")) {
        (Some(v), _) => out.summary = Some(text_field(v, "summary")?),
        (None, Some(v)) => {
            let d = text_field(v, "description")?;
            out.summary = Some(one_line_summary(&d, &mut out.notes));
        }
        (None, None) => {}
    }
    if let Some(v) = fm.get("cli") {
        let s = text_field(v, "cli")?;
        if !s.is_empty() {
            out.adapter = Some(Adapter::parse(&s).ok_or_else(|| {
                trf!(
                    "cli は claude_code か codex で書いてください（{s}）",
                    "cli must be claude_code or codex ({s})"
                )
            })?);
        }
    }
    if let Some(v) = fm.get("model") {
        let m = text_field(v, "model")?;
        // Claude Code のサブエージェントの「親と同じモデル」は yoke では CLI の既定にあたる
        out.model = Some(if m == "inherit" { String::new() } else { m });
    }
    if let Some(v) = fm.get("knowledge") {
        out.knowledge = Some(list_field(v, "knowledge")?);
    }
    if let Some(v) = fm.get("skills") {
        out.skills = Some(list_field(v, "skills")?);
    }
    if let Some(v) = fm.get("yoke-tools") {
        out.tools = Some(list_field(v, "yoke-tools")?);
    }
    if let Some(v) = fm.get("args") {
        out.args = Some(list_field(v, "args")?);
    }
    if let Some(v) = fm.get("context") {
        let c = text_field(v, "context")?;
        if !["selected", "project", "all"].contains(&c.as_str()) {
            return Err(trf!(
                "context は selected・project・all のどれかで書いてください（{c}）",
                "context must be selected, project, or all ({c})"
            ));
        }
        out.context = Some(c);
    }
    if let Some(v) = fm.get("autocompact") {
        let n = match v {
            Yaml::Integer(i) if *i >= 0 => *i as u64,
            _ => {
                return Err(tr!(
                    "autocompact は 0 以上の整数（トークン）で書いてください",
                    "autocompact must be a non-negative integer (tokens)"
                )
                .into());
            }
        };
        if !super::profile::valid_autocompact(n) {
            return Err(trf!(
                "autocompact は {}〜{}（CLI の既定なら 0）で書いてください（{n}）",
                "autocompact must be {}–{} (0 for the CLI default) ({n})",
                super::profile::AUTOCOMPACT_MIN,
                super::profile::AUTOCOMPACT_MAX
            ));
        }
        out.autocompact = Some(n);
    }
    Ok(out)
}

/// YAMLの文字列。JSONの文字列表記はYAMLの二重引用符の表記としてそのまま読める。
fn q(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn list(v: &[String]) -> String {
    format!(
        "[{}]",
        v.iter().map(|s| q(s)).collect::<Vec<_>>().join(", ")
    )
}

/// 書き出し。読み込み直すと同じ内容になる（name・cli・model・knowledge・skills・yoke-tools・args は常に書く）。
pub fn render(f: &AgentFile) -> String {
    let mut s = String::from("---\n");
    s.push_str(&format!("name: {}\n", q(&f.name)));
    if let Some(i) = f.icon.as_deref().filter(|i| !i.is_empty()) {
        s.push_str(&format!("icon: {}\n", q(i)));
    }
    if let Some(m) = f.summary.as_deref().filter(|m| !m.is_empty()) {
        s.push_str(&format!("summary: {}\n", q(m)));
    }
    s.push_str(&format!(
        "cli: {}\n",
        f.adapter.unwrap_or(Adapter::ClaudeCode).as_str()
    ));
    match f.model.as_deref().filter(|m| !m.is_empty()) {
        Some(m) => s.push_str(&format!("model: {}\n", q(m))),
        None => s.push_str("model:\n"),
    }
    s.push_str(&format!(
        "knowledge: {}\n",
        list(f.knowledge.as_deref().unwrap_or(&[]))
    ));
    s.push_str(&format!(
        "skills: {}\n",
        list(f.skills.as_deref().unwrap_or(&[]))
    ));
    s.push_str(&format!(
        "yoke-tools: {}\n",
        list(f.tools.as_deref().unwrap_or(&[]))
    ));
    s.push_str(&format!(
        "args: {}\n",
        list(f.args.as_deref().unwrap_or(&[]))
    ));
    if let Some(c) = f.context.as_deref().filter(|c| !c.is_empty()) {
        s.push_str(&format!("context: {c}\n"));
    }
    if let Some(n) = f.autocompact {
        s.push_str(&format!("autocompact: {n}\n"));
    }
    s.push_str("---\n");
    if !f.instructions.trim().is_empty() {
        s.push('\n');
        s.push_str(f.instructions.trim());
        s.push('\n');
    }
    s
}

/// 書き出すファイル名（エージェント名から。ファイル名に使えない文字は _ にする）。
pub fn file_name(name: &str) -> String {
    let base: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let base = base.trim_matches(|c: char| c == '.' || c.is_whitespace());
    format!("{}.md", if base.is_empty() { "agent" } else { base })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yoke_format_with_body_as_instructions() {
        let f = parse(
            "---\nname: かんりくんAIレビュー\nicon: 🔍\nsummary: 差分をレビューする\ncli: claude_code        # 省略時は claude_code\nmodel:\nknowledge: [規約]\nskills: []\n---\n\n# 役割\n12観点で見る\n",
        )
        .unwrap();
        assert_eq!(f.name, "かんりくんAIレビュー");
        assert_eq!(f.icon.as_deref(), Some("🔍"));
        assert_eq!(f.summary.as_deref(), Some("差分をレビューする"));
        assert_eq!(f.adapter, Some(Adapter::ClaudeCode));
        assert_eq!(f.model.as_deref(), Some(""));
        assert_eq!(f.knowledge, Some(vec!["規約".to_string()]));
        assert_eq!(f.skills, Some(vec![]));
        assert_eq!(f.args, None);
        assert_eq!(f.instructions, "# 役割\n12観点で見る");
        assert!(f.ignored.is_empty());
    }

    #[test]
    fn reads_claude_code_subagent_and_reports_ignored_keys() {
        let f = parse(
            "---\nname: code-reviewer\ndescription: Expert code reviewer.\n  Use proactively after changes.\ntools: Read, Grep, Glob\nmodel: inherit\n---\nYou are a senior reviewer.\n",
        )
        .unwrap();
        assert_eq!(
            f.summary.as_deref(),
            Some("Expert code reviewer. Use proactively after changes.")
        );
        assert_eq!(f.model.as_deref(), Some(""), "inherit は CLI の既定");
        assert_eq!(f.ignored, vec!["tools".to_string()]);
        assert_eq!(f.adapter, None);
        assert_eq!(f.instructions, "You are a senior reviewer.");
    }

    #[test]
    fn long_description_is_shortened_to_one_line() {
        let long = "a".repeat(150);
        let f = parse(&format!(
            "---\nname: x\ndescription: |\n  {long}\n  2行目\n---\n"
        ))
        .unwrap();
        let s = f.summary.unwrap();
        assert!(s.chars().count() <= SUMMARY_MAX);
        assert!(!s.contains('\n'));
        assert_eq!(f.notes.len(), 1);
    }

    #[test]
    fn rejects_missing_name_bad_cli_and_missing_frontmatter() {
        assert!(
            parse("---\nicon: x\n---\nbody")
                .unwrap_err()
                .contains("name")
        );
        assert!(
            parse("---\nname: a\ncli: gemini\n---\n")
                .unwrap_err()
                .contains("claude_code か codex")
        );
        assert!(parse("ただの本文").unwrap_err().contains("frontmatter"));
        assert!(parse("---\nname: a\n").unwrap_err().contains("終了"));
        assert!(
            parse("---\nname: a\nknowledge: {x: 1}\n---\n")
                .unwrap_err()
                .contains("knowledge")
        );
    }

    #[test]
    fn render_round_trips_including_quotes_and_newlines() {
        let f = AgentFile {
            name: "名前: \"引用\" # です".into(),
            icon: Some("🧑‍💻".into()),
            summary: Some("概要".into()),
            adapter: Some(Adapter::Codex),
            model: Some("gpt-5".into()),
            knowledge: Some(vec!["規約, その1".into(), "kn_1".into()]),
            skills: Some(vec!["review".into()]),
            tools: Some(vec!["点検".into()]),
            args: Some(vec!["--allowedTools".into(), "Bash(yoke-cli:*)".into()]),
            autocompact: Some(250_000),
            instructions: "# 役割\n\n- a\n- b".into(),
            ..Default::default()
        };
        let back = parse(&render(&f)).unwrap();
        assert_eq!(back, f);
        // 自動で圧縮する量（DEC-20261205-auto-compact-threshold）：0 は CLI の既定。範囲外・文字は断る
        assert_eq!(
            parse("---\nname: a\nautocompact: 0\n---\n")
                .unwrap()
                .autocompact,
            Some(0)
        );
        assert!(parse("---\nname: a\nautocompact: 5000\n---\n").is_err());
        assert!(parse("---\nname: a\nautocompact: auto\n---\n").is_err());
        let empty = AgentFile {
            name: "x".into(),
            ..Default::default()
        };
        let back = parse(&render(&empty)).unwrap();
        assert_eq!(back.model.as_deref(), Some(""));
        assert_eq!(back.adapter, Some(Adapter::ClaudeCode));
        assert_eq!(back.knowledge, Some(vec![]));
    }

    #[test]
    fn file_name_replaces_path_characters() {
        assert_eq!(file_name("a/b:c"), "a_b_c.md");
        assert_eq!(file_name(" .. "), "agent.md");
        assert_eq!(file_name("レビュー"), "レビュー.md");
    }
}
