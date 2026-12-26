//! SKILL.mdの構造検査。LLMや外部コマンド・補助スクリプトを実行しない。
//! 未知のメタデータは削除せず、CLIごとの非対応として診断する。

use super::types::Adapter;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yaml_rust2::{Yaml, YamlLoader};
use yoke_i18n::{tr, trf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    pub adapter: Option<Adapter>,
}

fn diag(
    severity: Severity,
    code: &str,
    message: impl Into<String>,
    adapter: Option<Adapter>,
) -> Diagnostic {
    Diagnostic {
        severity,
        code: code.into(),
        message: message.into(),
        adapter,
    }
}

/// ファイルシステム走査の結果（アダプタ側で収集）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleFile {
    pub rel_path: String,
    pub size: u64,
    pub is_symlink: bool,
    /// symlinkの解決先がスキルのルート外
    pub escapes_root: bool,
    pub executable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityNote {
    pub adapter: Adapter,
    /// compatible / partial / incompatible
    pub status: String,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillCheck {
    pub name: Option<String>,
    pub description: Option<String>,
    pub frontmatter_keys: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub compatibility: Vec<CompatibilityNote>,
    /// 補助スクリプト（存在のみ表示し実行しない）
    pub scripts: Vec<String>,
    pub body_line_count: usize,
}

/// Claude Codeが文書化しているfrontmatterキー（docs.claude.com skills, 2026-11確認）。
pub const CLAUDE_KEYS: &[&str] = &[
    "name",
    "description",
    "when_to_use",
    "argument-hint",
    "arguments",
    "disable-model-invocation",
    "user-invocable",
    "allowed-tools",
    "disallowed-tools",
    "model",
    "effort",
    "context",
    "agent",
    "background",
    "hooks",
    "paths",
    "shell",
    "metadata",
    "license",
    "compatibility",
];
/// Codexが文書化しているfrontmatterキー（name/descriptionのみ）。
pub const CODEX_KEYS: &[&str] = &["name", "description"];

pub struct ParsedSkill {
    pub frontmatter: Option<BTreeMap<String, Yaml>>,
    pub keys: Vec<String>,
    pub body: String,
    pub frontmatter_error: Option<String>,
}

pub fn parse_skill_md(text: &str) -> ParsedSkill {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().unwrap_or("");
    if first.trim_end() != "---" {
        return ParsedSkill {
            frontmatter: None,
            keys: vec![],
            body: text.to_string(),
            frontmatter_error: None,
        };
    }
    let mut fm = String::new();
    let mut consumed = first.len();
    let mut closed = false;
    for l in lines {
        consumed += l.len();
        if l.trim_end() == "---" {
            closed = true;
            break;
        }
        fm.push_str(l);
    }
    if !closed {
        return ParsedSkill {
            frontmatter: None,
            keys: vec![],
            body: text.to_string(),
            frontmatter_error: Some(
                tr!(
                    "frontmatterの終了（---）がありません",
                    "The frontmatter has no closing ---"
                )
                .into(),
            ),
        };
    }
    let body = text[consumed..].to_string();
    match YamlLoader::load_from_str(&fm) {
        Ok(docs) => {
            let doc = docs
                .into_iter()
                .next()
                .unwrap_or(Yaml::Hash(Default::default()));
            match doc {
                Yaml::Hash(h) => {
                    let mut map = BTreeMap::new();
                    let mut keys = vec![];
                    for (k, v) in h {
                        let key = match k {
                            Yaml::String(s) => s,
                            other => format!("{other:?}"),
                        };
                        keys.push(key.clone());
                        map.insert(key, v);
                    }
                    ParsedSkill {
                        frontmatter: Some(map),
                        keys,
                        body,
                        frontmatter_error: None,
                    }
                }
                Yaml::Null | Yaml::BadValue => ParsedSkill {
                    frontmatter: Some(BTreeMap::new()),
                    keys: vec![],
                    body,
                    frontmatter_error: None,
                },
                _ => ParsedSkill {
                    frontmatter: None,
                    keys: vec![],
                    body,
                    frontmatter_error: Some(
                        tr!(
                            "frontmatterがキーと値の形式ではありません",
                            "The frontmatter is not key-value pairs"
                        )
                        .into(),
                    ),
                },
            }
        }
        Err(e) => ParsedSkill {
            frontmatter: None,
            keys: vec![],
            body,
            frontmatter_error: Some(trf!("YAMLの構文エラー: {e}", "YAML syntax error: {e}")),
        },
    }
}

fn yaml_str(map: &BTreeMap<String, Yaml>, key: &str) -> Option<String> {
    match map.get(key)? {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Real(r) => Some(r.clone()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

fn bad_name_char(c: char) -> bool {
    c.is_control()
        || matches!(c, '<' | '>' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

/// 本文中の相対参照（Markdownリンク）を抽出する。
pub fn body_references(body: &str) -> Vec<String> {
    let mut refs = vec![];
    let bytes = body.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b']'
            && bytes[i + 1] == b'('
            && let Some(end) = body[i + 2..].find(')')
        {
            let target = body[i + 2..i + 2 + end].trim();
            let target = target.split_whitespace().next().unwrap_or("");
            let target = target.split('#').next().unwrap_or("");
            if !target.is_empty()
                && !target.contains("://")
                && !target.starts_with("mailto:")
                && !target.starts_with('#')
            {
                refs.push(target.to_string());
            }
            i += 2 + end;
            continue;
        }
        i += 1;
    }
    refs.sort();
    refs.dedup();
    refs
}

fn normalize_rel(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = vec![];
    if path.starts_with('/') || path.starts_with('~') {
        return None;
    }
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

pub fn check_skill(dir_name: &str, skill_md: &str, files: &[BundleFile]) -> SkillCheck {
    let parsed = parse_skill_md(skill_md);
    let mut d = vec![];
    let mut name = None;
    let mut description = None;
    let mut claude_notes = vec![];
    let mut codex_notes = vec![];
    let mut claude_status = "compatible";
    let mut codex_status = "compatible";

    if let Some(err) = &parsed.frontmatter_error {
        d.push(diag(
            Severity::Error,
            "frontmatter.invalid",
            err.clone(),
            None,
        ));
        claude_status = "incompatible";
        codex_status = "incompatible";
    }
    match &parsed.frontmatter {
        None if parsed.frontmatter_error.is_none() => {
            d.push(diag(
                Severity::Error,
                "frontmatter.missing",
                tr!(
                    "frontmatter（1行目の---）がありません。Codexはname/descriptionを必須とします",
                    "No frontmatter (--- on line 1). Codex requires name and description"
                ),
                Some(Adapter::Codex),
            ));
            d.push(diag(
                Severity::Warning,
                "frontmatter.missing",
                tr!("frontmatterがありません。Claude Codeはフォルダ名と本文1行目で補います", "No frontmatter. Claude Code falls back to the folder name and the first line of the body"),
                Some(Adapter::ClaudeCode),
            ));
            codex_status = "incompatible";
            claude_status = "partial";
        }
        None => {}
        Some(fm) => {
            name = yaml_str(fm, "name");
            description = yaml_str(fm, "description");
            match &name {
                None => {
                    d.push(diag(
                        Severity::Error,
                        "name.missing",
                        tr!(
                            "nameがありません（Codexでは必須）",
                            "name is missing (required by Codex)"
                        ),
                        Some(Adapter::Codex),
                    ));
                    d.push(diag(
                        Severity::Info,
                        "name.missing",
                        trf!(
                            "nameがないためClaude Codeではフォルダ名「{dir_name}」を使います",
                            "name is missing, so Claude Code uses the folder name “{dir_name}”"
                        ),
                        Some(Adapter::ClaudeCode),
                    ));
                    codex_status = "incompatible";
                }
                Some(n) => {
                    if n.chars().any(bad_name_char) {
                        d.push(diag(
                            Severity::Error,
                            "name.invalid_chars",
                            tr!("nameに制御文字・双方向制御文字・<>は使えません", "name can't contain control characters, bidirectional controls, or <>"),
                            None,
                        ));
                        claude_status = "incompatible";
                    }
                    let spec_ok = !n.is_empty()
                        && n.len() <= 64
                        && n.chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                        && !n.starts_with('-')
                        && !n.ends_with('-');
                    if !spec_ok {
                        d.push(diag(Severity::Warning, "name.format", tr!("共通仕様の推奨形式（小文字英数字とハイフン、64文字以内）ではありません", "Not in the recommended format (lowercase letters, digits, and hyphens, up to 64 characters)"), None));
                    }
                    if n != dir_name {
                        d.push(diag(
                            Severity::Warning,
                            "name.dir_mismatch",
                            trf!(
                                "nameとフォルダ名「{dir_name}」が異なります",
                                "name differs from the folder name “{dir_name}”"
                            ),
                            None,
                        ));
                    }
                }
            }
            match &description {
                None => {
                    d.push(diag(
                        Severity::Error,
                        "description.missing",
                        tr!(
                            "descriptionがありません（Codexでは必須）",
                            "description is missing (required by Codex)"
                        ),
                        Some(Adapter::Codex),
                    ));
                    d.push(diag(
                        Severity::Warning,
                        "description.missing",
                        tr!(
                            "descriptionがありません。Claude Codeは本文の最初の行で代用します",
                            "description is missing. Claude Code uses the first line of the body"
                        ),
                        Some(Adapter::ClaudeCode),
                    ));
                    codex_status = "incompatible";
                    if claude_status == "compatible" {
                        claude_status = "partial";
                    }
                }
                Some(desc) => {
                    if desc.trim().is_empty() {
                        d.push(diag(
                            Severity::Error,
                            "description.empty",
                            tr!("descriptionが空です", "description is empty"),
                            None,
                        ));
                    }
                    if desc.chars().count() > 1024 {
                        d.push(diag(
                            Severity::Warning,
                            "description.long",
                            tr!(
                                "descriptionが1024文字を超えています（共通仕様の上限）",
                                "description exceeds 1024 characters (the common spec's limit)"
                            ),
                            None,
                        ));
                    }
                }
            }
            if let Some(c) = yaml_str(fm, "compatibility")
                && c.chars().count() > 500
            {
                d.push(diag(
                    Severity::Warning,
                    "compatibility.long",
                    tr!(
                        "compatibilityが500文字を超えています",
                        "compatibility exceeds 500 characters"
                    ),
                    Some(Adapter::ClaudeCode),
                ));
            }
            for k in &parsed.keys {
                if !CLAUDE_KEYS.contains(&k.as_str()) {
                    d.push(diag(
                        Severity::Info,
                        "key.unknown_claude",
                        trf!(
                            "「{k}」はClaude Codeの文書化されたキーではありません（保持します）",
                            "“{k}” is not a documented Claude Code key (kept)"
                        ),
                        Some(Adapter::ClaudeCode),
                    ));
                    claude_notes.push(trf!("未対応キー: {k}", "Unsupported key: {k}"));
                }
                if !CODEX_KEYS.contains(&k.as_str()) {
                    d.push(diag(
                        Severity::Info,
                        "key.unsupported_codex",
                        trf!(
                            "「{k}」はCodexでは解釈されない可能性があります（保持します）",
                            "“{k}” may not be interpreted by Codex (kept)"
                        ),
                        Some(Adapter::Codex),
                    ));
                    codex_notes.push(trf!("非対応の可能性: {k}", "Possibly unsupported: {k}"));
                    if codex_status == "compatible" {
                        codex_status = "partial";
                    }
                }
            }
            for k in [
                "hooks",
                "context",
                "agent",
                "allowed-tools",
                "disallowed-tools",
                "model",
                "paths",
                "shell",
            ] {
                if parsed.keys.iter().any(|x| x == k) {
                    codex_notes.push(trf!(
                        "Claude固有の「{k}」はCodexで同じ挙動になりません",
                        "Claude-specific “{k}” doesn't behave the same in Codex"
                    ));
                }
            }
            if parsed.keys.iter().any(|k| k == "allowed-tools") {
                d.push(diag(
                    Severity::Info,
                    "allowed_tools.not_policy",
                    tr!("allowed-toolsはアプリ全体の権限制御ではありません。権限はCLIの正式な設定で管理してください", "allowed-tools is not app-wide permission control. Manage permissions in the CLI's own settings"),
                    None,
                ));
            }
        }
    }

    // 本文の参照
    let file_set: std::collections::BTreeSet<&str> =
        files.iter().map(|f| f.rel_path.as_str()).collect();
    for r in body_references(&parsed.body) {
        match normalize_rel(&r) {
            None => d.push(diag(
                Severity::Error,
                "ref.outside_root",
                trf!(
                    "参照「{r}」がスキルのルート外を指しています",
                    "Reference “{r}” points outside the skill's root"
                ),
                None,
            )),
            Some(norm) => {
                let is_dir = files
                    .iter()
                    .any(|f| f.rel_path.starts_with(&format!("{norm}/")));
                if !file_set.contains(norm.as_str()) && !is_dir {
                    d.push(diag(
                        Severity::Warning,
                        "ref.missing",
                        trf!(
                            "参照先「{r}」が見つかりません",
                            "Referenced file “{r}” was not found"
                        ),
                        None,
                    ));
                }
            }
        }
    }
    // bundle
    let mut scripts = vec![];
    for f in files {
        if f.is_symlink && f.escapes_root {
            d.push(diag(
                Severity::Error,
                "bundle.symlink_escape",
                trf!(
                    "「{}」はルート外を指すsymlinkです（配置しません）",
                    "“{}” is a symlink pointing outside the root (not deployed)",
                    f.rel_path
                ),
                None,
            ));
        }
        if f.rel_path.split('/').any(|p| p == "..") {
            d.push(diag(
                Severity::Error,
                "bundle.path_escape",
                trf!("「{}」に..が含まれています", "“{}” contains ..", f.rel_path),
                None,
            ));
        }
        if f.rel_path.starts_with("scripts/") || f.executable {
            scripts.push(f.rel_path.clone());
        }
    }
    if !scripts.is_empty() {
        d.push(diag(
            Severity::Info,
            "bundle.scripts",
            trf!(
                "補助スクリプト{}件（構造チェックでは実行しません）",
                "Helper scripts: {} (not run by the structure check)",
                scripts.len()
            ),
            None,
        ));
    }
    let body_lines = parsed.body.lines().count();
    if body_lines > 500 {
        d.push(diag(
            Severity::Info,
            "body.long",
            tr!(
                "SKILL.mdが500行を超えています（Claude Codeの推奨は500行未満）",
                "SKILL.md exceeds 500 lines (Claude Code recommends fewer than 500)"
            ),
            Some(Adapter::ClaudeCode),
        ));
    }
    if d.iter()
        .any(|x| x.severity == Severity::Error && x.adapter.is_none())
    {
        claude_status = "incompatible";
        codex_status = "incompatible";
    }

    SkillCheck {
        name,
        description,
        frontmatter_keys: parsed.keys.clone(),
        diagnostics: d,
        compatibility: vec![
            CompatibilityNote {
                adapter: Adapter::ClaudeCode,
                status: claude_status.into(),
                notes: claude_notes,
            },
            CompatibilityNote {
                adapter: Adapter::Codex,
                status: codex_status.into(),
                notes: codex_notes,
            },
        ],
        scripts,
        body_line_count: body_lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(p: &str) -> BundleFile {
        BundleFile {
            rel_path: p.into(),
            size: 1,
            is_symlink: false,
            escapes_root: false,
            executable: false,
        }
    }

    #[test]
    fn valid_skill_passes() {
        let md = "---\nname: project-review\ndescription: レビューする。\n---\n本文 [ref](references/a.md)\n";
        let r = check_skill("project-review", md, &[f("SKILL.md"), f("references/a.md")]);
        assert_eq!(r.name.as_deref(), Some("project-review"));
        assert!(
            r.diagnostics.iter().all(|d| d.severity != Severity::Error),
            "{:?}",
            r.diagnostics
        );
        assert_eq!(r.compatibility[1].status, "compatible");
    }

    #[test]
    fn unknown_keys_are_reported_not_removed() {
        let md = "---\nname: a\ndescription: b\nhooks: {}\nx-custom: 1\n---\nbody\n";
        let r = check_skill("a", md, &[f("SKILL.md")]);
        assert!(r.frontmatter_keys.contains(&"x-custom".to_string()));
        assert!(r.diagnostics.iter().any(|d| d.code == "key.unknown_claude"));
        assert_eq!(r.compatibility[1].status, "partial");
    }

    #[test]
    fn missing_frontmatter_and_bad_yaml() {
        let r = check_skill("a", "just text", &[]);
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code == "frontmatter.missing")
        );
        let r = check_skill("a", "---\nname: [unclosed\n---\n", &[]);
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code == "frontmatter.invalid")
        );
        let r = check_skill("a", "---\nname: a\n", &[]);
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code == "frontmatter.invalid")
        );
    }

    #[test]
    fn escaping_refs_and_symlinks_are_errors_and_scripts_listed() {
        let md = "---\nname: a\ndescription: b\n---\n[x](../../etc/passwd) [y](scripts/run.sh)\n";
        let mut link = f("assets/link");
        link.is_symlink = true;
        link.escapes_root = true;
        let r = check_skill("a", md, &[f("SKILL.md"), f("scripts/run.sh"), link]);
        assert!(r.diagnostics.iter().any(|d| d.code == "ref.outside_root"));
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code == "bundle.symlink_escape")
        );
        assert_eq!(r.scripts, vec!["scripts/run.sh".to_string()]);
    }
}
