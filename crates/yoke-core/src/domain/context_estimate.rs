//! 起動時に CLI が読み込む文脈の見積もり（DEC-20261205-context-estimate-and-measure）。純粋関数だけ。
//!
//! トークンは文字数からの概算（英数字は4文字で1、それ以外は1文字で1）。CLI本体のシステムの指示・
//! ツールの定義は数えない（版と設定で変わり、外から数えられないため）。実際の量は起動後に
//! status line の `context_window.current_usage` で測る。

use serde::Serialize;

/// 文字数からの概算トークン数。英数字・記号（ASCII）は4文字で1、それ以外（日本語など）は1文字で1。
pub fn estimate_tokens(text: &str) -> u64 {
    let mut ascii = 0u64;
    let mut other = 0u64;
    for c in text.chars() {
        if c.is_ascii() {
            ascii += 1;
        } else {
            other += 1;
        }
    }
    ascii.div_ceil(4) + other
}

/// グラフ用に点を間引くとき、残す点の番号（古い順）。keep の点（圧縮の境目）と最初・最後の点は必ず残す（DEC-20261210-context-size-breakdown）
pub fn thin_indices(keep: &[bool], max: usize) -> Vec<usize> {
    let n = keep.len();
    if n <= max {
        return (0..n).collect();
    }
    let mut out: Vec<usize> = (0..n).filter(|&i| keep[i]).collect();
    let room = max.saturating_sub(out.len()).max(2);
    out.extend((0..room).map(|k| k * (n - 1) / (room - 1)));
    out.sort_unstable();
    out.dedup();
    out
}

/// 読み込まれ方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Load {
    /// 起動時に毎回入る
    Start,
    /// 条件つき（paths の付いたルール・サブフォルダの CLAUDE.md など。触ったファイルによって後から入る）
    Conditional,
    /// 文脈の設定で読み込まない
    Skipped,
}

/// 見積もりの1行（ファイル・一覧・yoke が足す指示など）
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextSource {
    /// managed / user / project / local / rule / import / autoMemory / listing / codexDoc / yoke / prompt
    pub kind: String,
    /// 表示用（~/… のパスや「スキルの一覧」など）
    pub label: String,
    /// 実ファイルなら絶対パス
    pub path: Option<String>,
    pub chars: u64,
    pub tokens: u64,
    pub load: Load,
    /// 読み込まれ方の補足（「paths: src/**」「文脈の設定で読み込まない」など）
    pub note: Option<String>,
    /// 影響する範囲：everywhere（~/.claude。全プロジェクト）・parent（作業フォルダより上）・repo・yoke
    pub scope: Option<String>,
}

impl ContextSource {
    pub fn text(kind: &str, label: String, path: Option<String>, text: &str, load: Load) -> Self {
        ContextSource {
            kind: kind.into(),
            label,
            path,
            chars: text.chars().count() as u64,
            tokens: estimate_tokens(text),
            load,
            note: None,
            scope: None,
        }
    }
}

/// 起動時に入る分と、条件つきの分の合計（概算トークン）
pub fn totals(sources: &[ContextSource]) -> (u64, u64) {
    let mut start = 0;
    let mut cond = 0;
    for s in sources {
        match s.load {
            Load::Start => start += s.tokens,
            Load::Conditional => cond += s.tokens,
            Load::Skipped => {}
        }
    }
    (start, cond)
}

/// CLAUDE.md の `@path` の取り込み。コードブロックとインラインコードの中は数えない。
/// メールアドレスのように直前が空白でない `@` は取り込みではない。
pub fn imports(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        let t = line.trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
            continue;
        }
        if t.starts_with("```") {
            fence = Some("```");
            continue;
        }
        if t.starts_with("~~~") {
            fence = Some("~~~");
            continue;
        }
        // インラインコード（`…`）を外す
        let mut plain = String::with_capacity(line.len());
        let mut in_code = false;
        for c in line.chars() {
            if c == '`' {
                in_code = !in_code;
                plain.push(' ');
            } else if in_code {
                plain.push(' ');
            } else {
                plain.push(c);
            }
        }
        let chars: Vec<char> = plain.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '@' && (i == 0 || chars[i - 1].is_whitespace()) {
                let rest: String = chars[i + 1..]
                    .iter()
                    .take_while(|c| !c.is_whitespace())
                    .collect();
                let p = rest.trim_end_matches(['.', ',', ')', ';', ':', '、', '。']);
                if looks_like_path(p) && !out.iter().any(|x: &String| x == p) {
                    out.push(p.to_string());
                }
                i += 1 + rest.chars().count();
                continue;
            }
            i += 1;
        }
    }
    out
}

fn looks_like_path(p: &str) -> bool {
    if p.is_empty() || p.contains("://") || p.starts_with('@') {
        return false;
    }
    // @agent-name・@user のようなメンションは除く（区切りか拡張子のあるものだけ）
    p.contains('/') || p.contains('.') || p.starts_with('~')
}

/// ルールの frontmatter に `paths:` がある（触ったファイルが合うときだけ読み込まれる）
pub fn rule_paths(text: &str) -> Option<Vec<String>> {
    let parsed = super::skill_check::parse_skill_md(text);
    let fm = parsed.frontmatter?;
    let v = fm.get("paths")?;
    let list: Vec<String> = match v {
        yaml_rust2::Yaml::Array(a) => a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        yaml_rust2::Yaml::String(s) => s
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        _ => vec![],
    };
    Some(list)
}

/// スキル・コマンド・サブエージェントの一覧に入る文（名前と説明）。frontmatter がなければ名前だけ。
pub fn listing_text(fallback_name: &str, text: &str) -> String {
    let parsed = super::skill_check::parse_skill_md(text);
    let get = |k: &str| {
        parsed
            .frontmatter
            .as_ref()
            .and_then(|m| m.get(k))
            .and_then(|v| v.as_str())
            .map(str::to_string)
    };
    let name = get("name").unwrap_or_else(|| fallback_name.to_string());
    match get("description") {
        Some(d) => format!("- {name}: {d}"),
        None => format!("- {name}"),
    }
}

/// auto memory の MEMORY.md は先頭の200行だけが起動時に入る
pub const AUTO_MEMORY_LINES: usize = 200;

pub fn auto_memory_head(text: &str) -> String {
    text.lines()
        .take(AUTO_MEMORY_LINES)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Claude Code の `~/.claude/projects/<slug>` の slug（英数字以外を `-` に）
pub fn project_slug(path: &str) -> String {
    path.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Codex の AGENTS.md の合計の上限（`project_doc_max_bytes` の既定。超えた分は切り捨てられる）
pub const CODEX_DOC_MAX_BYTES: u64 = 32 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thin_indices_keeps_edges_and_marks() {
        assert_eq!(thin_indices(&[false; 3], 5), vec![0, 1, 2]);
        let mut keep = vec![false; 100];
        keep[37] = true;
        let v = thin_indices(&keep, 6);
        assert!(v.contains(&0) && v.contains(&99) && v.contains(&37));
        assert!(v.len() <= 6);
        assert!(v.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn tokens_count_ascii_by_four_and_others_by_one() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        assert_eq!(estimate_tokens("日本語"), 3);
        assert_eq!(estimate_tokens("ab日本"), 3);
    }

    #[test]
    fn imports_skip_code_and_mentions() {
        let t = "見て @docs/a.md と @~/x/b.md。\nmail me a@b.com\n`@inline/c.md`\n```\n@fenced/d.md\n```\n@agent-review\n@e.md\n@docs/a.md";
        assert_eq!(imports(t), vec!["docs/a.md", "~/x/b.md", "e.md"]);
        assert!(imports("~~~\n@x/y.md\n~~~").is_empty());
        assert!(imports("see https://x.com/@y.md").is_empty());
    }

    #[test]
    fn rule_paths_from_frontmatter() {
        assert_eq!(
            rule_paths("---\npaths:\n  - \"src/**\"\n  - lib/*.rs\n---\nbody"),
            Some(vec!["src/**".to_string(), "lib/*.rs".to_string()])
        );
        assert_eq!(
            rule_paths("---\npaths: src/**, test/**\n---\nx"),
            Some(vec!["src/**".to_string(), "test/**".to_string()])
        );
        assert_eq!(rule_paths("no frontmatter"), None);
        assert_eq!(rule_paths("---\nname: a\n---\nx"), None);
    }

    #[test]
    fn listing_uses_name_and_description() {
        assert_eq!(
            listing_text(
                "dir",
                "---\nname: review\ndescription: 差分を見る\n---\n本文"
            ),
            "- review: 差分を見る"
        );
        assert_eq!(listing_text("dir", "本文だけ"), "- dir");
    }

    #[test]
    fn auto_memory_keeps_first_lines() {
        let t: String = (0..250).map(|i| format!("l{i}\n")).collect();
        let h = auto_memory_head(&t);
        assert_eq!(h.lines().count(), AUTO_MEMORY_LINES);
        assert!(h.ends_with("l199"));
    }

    #[test]
    fn slug_and_totals() {
        assert_eq!(project_slug("/Users/a/dev/my_app"), "-Users-a-dev-my-app");
        let s = vec![
            ContextSource::text("project", "a".into(), None, "abcd", Load::Start),
            ContextSource::text("rule", "b".into(), None, "日本", Load::Conditional),
            ContextSource::text("user", "c".into(), None, "abcdabcd", Load::Skipped),
        ];
        assert_eq!(totals(&s), (1, 2));
    }
}

/// 会話ログ（Claude Code の jsonl）の中の、大きかったツールの出力（DEC-20261205-context-review）
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolOutput {
    pub tool: String,
    /// 呼び方の要約（Bash はコマンド、Read はファイルなど）
    pub summary: String,
    pub chars: u64,
    pub tokens: u64,
}

/// ツールごとの合計
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolTotal {
    pub tool: String,
    pub count: u64,
    pub chars: u64,
    pub tokens: u64,
}

pub(crate) fn input_summary(name: &str, input: &serde_json::Value) -> String {
    let pick = |k: &str| input.get(k).and_then(|v| v.as_str()).map(str::to_string);
    let s = match name {
        "Bash" => pick("command"),
        "Read" | "Write" | "Edit" | "NotebookEdit" => {
            pick("file_path").or_else(|| pick("notebook_path"))
        }
        "Grep" | "Glob" => pick("pattern"),
        "WebFetch" => pick("url"),
        "WebSearch" => pick("query"),
        "Agent" | "Task" => pick("description"),
        _ => None,
    }
    .or_else(|| {
        input
            .as_object()
            .and_then(|m| m.values().find_map(|v| v.as_str().map(str::to_string)))
    })
    .unwrap_or_default();
    crate::util::truncate(&s.replace('\n', " "), 120)
}

/// ツールの結果の文字数（画像は数えない）
fn result_text_len(content: &serde_json::Value) -> u64 {
    match content {
        serde_json::Value::String(s) => s.chars().count() as u64,
        serde_json::Value::Array(a) => a
            .iter()
            .filter_map(|x| x.get("text").and_then(|t| t.as_str()))
            .map(|t| t.chars().count() as u64)
            .sum(),
        _ => 0,
    }
}

/// jsonl の行から、大きい順のツールの出力（上位 `top` 件）とツールごとの合計（多い順）
pub fn tool_outputs<'a>(
    lines: impl Iterator<Item = &'a str>,
    top: usize,
) -> (Vec<ToolOutput>, Vec<ToolTotal>) {
    use std::collections::HashMap;
    let mut calls: HashMap<String, (String, String)> = HashMap::new();
    let mut outs: Vec<ToolOutput> = vec![];
    for line in lines {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(content) = v
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_array())
        else {
            continue;
        };
        for c in content {
            match c.get("type").and_then(|t| t.as_str()) {
                Some("tool_use") => {
                    let id = c
                        .get("id")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let name = c
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let summary =
                        input_summary(&name, c.get("input").unwrap_or(&serde_json::Value::Null));
                    calls.insert(id, (name, summary));
                }
                Some("tool_result") => {
                    let id = c.get("tool_use_id").and_then(|x| x.as_str()).unwrap_or("");
                    let (tool, summary) = calls
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| ("?".into(), String::new()));
                    let content = c.get("content").unwrap_or(&serde_json::Value::Null);
                    let chars = result_text_len(content);
                    let tokens = match content {
                        serde_json::Value::String(s) => estimate_tokens(s),
                        serde_json::Value::Array(a) => a
                            .iter()
                            .filter_map(|x| x.get("text").and_then(|t| t.as_str()))
                            .map(estimate_tokens)
                            .sum(),
                        _ => 0,
                    };
                    outs.push(ToolOutput {
                        tool,
                        summary,
                        chars,
                        tokens,
                    });
                }
                _ => {}
            }
        }
    }
    let mut totals: Vec<ToolTotal> = vec![];
    for o in &outs {
        match totals.iter_mut().find(|t| t.tool == o.tool) {
            Some(t) => {
                t.count += 1;
                t.chars += o.chars;
                t.tokens += o.tokens;
            }
            None => totals.push(ToolTotal {
                tool: o.tool.clone(),
                count: 1,
                chars: o.chars,
                tokens: o.tokens,
            }),
        }
    }
    totals.sort_by_key(|t| std::cmp::Reverse(t.tokens));
    outs.sort_by_key(|o| std::cmp::Reverse(o.tokens));
    outs.truncate(top);
    (outs, totals)
}

#[cfg(test)]
mod tool_output_tests {
    use super::*;

    #[test]
    fn tool_outputs_pair_calls_and_results() {
        let lines = [
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"npm test\n--verbose"}},{"type":"tool_use","id":"t2","name":"Read","input":{"file_path":"/a/b.rs"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t2","content":[{"type":"text","text":"0123456789abcdef"},{"type":"image","source":{}}]}]}}"#,
            r#"{"type":"user","message":{"content":"plain text"}}"#,
            "not json",
        ];
        let (top, totals) = tool_outputs(lines.iter().copied(), 1);
        assert_eq!(
            top,
            vec![ToolOutput {
                tool: "Read".into(),
                summary: "/a/b.rs".into(),
                chars: 16,
                tokens: 4
            }]
        );
        assert_eq!(
            totals
                .iter()
                .map(|t| (t.tool.as_str(), t.count))
                .collect::<Vec<_>>(),
            vec![("Read", 1), ("Bash", 1)]
        );
        let (all, _) = tool_outputs(lines.iter().copied(), 10);
        assert_eq!(all[1].summary, "npm test --verbose");
    }
}
