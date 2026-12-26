//! 指示ファイル（CLAUDE.md・ルール・AGENTS.md）の診断と直し方（DEC-20261205-instruction-file-diagnosis）。純粋関数。
//!
//! 見るもの：起動時に毎回入る大きなファイル、同じファイルの中の重複行、ファイルをまたぐ重複行、
//! 見つからない取り込み（`@path`）、大きな節（見出しの単位）。直し方は yoke が中身から作る
//! （画面からは指摘の ID だけを受け取る）：同じファイルの重複行を消す、見つからない取り込みを消す、
//! 大きな節をライブラリの「必要なときだけ」の知識へ移す。

use super::context_estimate::estimate_tokens;
use serde::Serialize;
use yoke_i18n::{tr, trf};

/// 起動時に毎回入るファイルを「大きい」とする量（概算トークン）
pub const LARGE_FILE_TOKENS: u64 = 5_000;
/// 移す候補にする節の量（概算トークン）。ファイルがこの倍以上のときだけ
pub const BIG_SECTION_TOKENS: u64 = 1_200;
/// 重複を数える行の最短の長さ（文字数）
pub const DUP_MIN_CHARS: usize = 20;

#[derive(Debug, Clone)]
pub struct FileText {
    pub path: String,
    pub label: String,
    pub text: String,
    /// everywhere / parent / repo（DEC-20261205-context-estimate-and-measure）
    pub scope: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// 中身から決まる ID（直すときに同じ指摘かを確かめる）
    pub id: String,
    /// large / duplicate / duplicateAcross / missingImport / bigSection
    pub kind: String,
    pub path: String,
    pub label: String,
    /// 1 から数える行
    pub line: Option<usize>,
    pub message: String,
    /// 重複した行・節の見出し・取り込みの先
    pub detail: Option<String>,
    pub tokens: Option<u64>,
    /// removeDuplicate / removeImport / moveSection。なければ手で直す
    pub fix: Option<String>,
    /// ファイルをまたぐ重複の、先に読まれるファイル
    pub other: Option<String>,
}

fn id_of(parts: &[&str]) -> String {
    crate::util::sha256_hex(parts.join("\u{1f}").as_bytes())[..12].to_string()
}

/// 比べるための行（前後の空白を除き、連続する空白を1つに）。短い行・見出し・表の区切り・記号だけの行は None
fn norm(line: &str) -> Option<String> {
    let t = line.trim();
    let t = t
        .trim_start_matches(['-', '*', '+'])
        .trim_start()
        .to_string();
    if t.chars().count() < DUP_MIN_CHARS
        || t.starts_with('#')
        || t.starts_with("|-")
        || t.starts_with("| -")
    {
        return None;
    }
    if !t.chars().any(|c| c.is_alphanumeric()) {
        return None;
    }
    Some(t.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// コードブロックの外の行（行番号は 0 から, 行）
fn prose_lines(text: &str) -> Vec<(usize, &str)> {
    let mut out = vec![];
    let mut fence: Option<&str> = None;
    for (i, l) in text.lines().enumerate() {
        let t = l.trim_start();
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
        out.push((i, l));
    }
    out
}

/// 見出しの節（見出しの行, 終わりの行（含まない）, 見出しの深さ, 見出しの文）
pub fn sections(text: &str) -> Vec<(usize, usize, usize, String)> {
    let total = text.lines().count();
    let heads: Vec<(usize, usize, String)> = prose_lines(text)
        .into_iter()
        .filter_map(|(i, l)| {
            let t = l.trim_start();
            let level = t.chars().take_while(|c| *c == '#').count();
            (level > 0 && level <= 6 && t[level..].starts_with(' '))
                .then(|| (i, level, t[level..].trim().to_string()))
        })
        .collect();
    heads
        .iter()
        .enumerate()
        .map(|(k, (i, level, title))| {
            let end = heads[k + 1..]
                .iter()
                .find(|(_, l, _)| l <= level)
                .map(|(j, _, _)| *j)
                .unwrap_or(total);
            (*i, end, *level, title.clone())
        })
        .collect()
}

fn slice_lines(text: &str, from: usize, to: usize) -> String {
    text.lines()
        .skip(from)
        .take(to.saturating_sub(from))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn check(files: &[FileText], missing: &[(String, String)]) -> Vec<Finding> {
    let mut out = vec![];
    // ファイルをまたぐ重複：先に読まれるファイル（files の順）を残す
    let mut seen_across: Vec<(String, String)> = vec![]; // (行, ファイルの表示名)
    for f in files {
        let tokens = estimate_tokens(&f.text);
        if tokens >= LARGE_FILE_TOKENS {
            out.push(Finding {
                id: id_of(&["large", &f.path]),
                kind: "large".into(),
                path: f.path.clone(),
                label: f.label.clone(),
                line: None,
                message: trf!(
                    "起動のたびに約{tokens}トークン入ります。使う場面が限られる節は「必要なときだけ」の知識へ移せます",
                    "About {tokens} tokens enter every launch. Sections used only sometimes can move to “only when needed” knowledge"
                ),
                detail: None,
                tokens: Some(tokens),
                fix: None,
                other: None,
            });
        }
        // 大きな節（深さ1〜3。中の節も含めた大きさ）
        if tokens >= BIG_SECTION_TOKENS * 2 {
            let all = sections(&f.text);
            // 文書全体の見出し（同じか上の深さの見出しがほかにない節）は候補にしない
            let sole = |level: usize, start: usize| {
                !all.iter().any(|(s, _, l, _)| *s != start && *l <= level)
            };
            let mut secs: Vec<(usize, usize, usize, String, u64)> = all
                .iter()
                .filter(|(s, _, level, _)| *level <= 3 && !sole(*level, *s))
                .cloned()
                .map(|(s, e, l, t)| {
                    let n = estimate_tokens(&slice_lines(&f.text, s, e));
                    (s, e, l, t, n)
                })
                .filter(|x| x.4 >= BIG_SECTION_TOKENS)
                .collect();
            secs.sort_by_key(|x| std::cmp::Reverse(x.4));
            for (s, _, _, title, n) in secs.into_iter().take(3) {
                out.push(Finding {
                    id: id_of(&["bigSection", &f.path, &title]),
                    kind: "bigSection".into(),
                    path: f.path.clone(),
                    label: f.label.clone(),
                    line: Some(s + 1),
                    message: trf!(
                        "節「{title}」は約{n}トークン。ライブラリの「必要なときだけ」の知識へ移すと、ふだんは名前と説明だけになります",
                        "Section “{title}” is about {n} tokens. Moving it to “only when needed” knowledge leaves just a name and description most of the time"
                    ),
                    detail: Some(title),
                    tokens: Some(n),
                    fix: Some("moveSection".into()),
                    other: None,
                });
            }
        }
        // 同じファイルの中の重複
        let mut first: Vec<(String, usize)> = vec![];
        let mut reported: Vec<String> = vec![];
        for (i, l) in prose_lines(&f.text) {
            let Some(n) = norm(l) else { continue };
            if let Some((_, at)) = first.iter().find(|(x, _)| *x == n) {
                if !reported.contains(&n) {
                    out.push(Finding {
                        id: id_of(&["duplicate", &f.path, &n]),
                        kind: "duplicate".into(),
                        path: f.path.clone(),
                        label: f.label.clone(),
                        line: Some(i + 1),
                        message: trf!("{}行目と同じ行があります", "Same line as line {}", at + 1),
                        detail: Some(crate::util::truncate(&n, 80)),
                        tokens: Some(estimate_tokens(&n)),
                        fix: Some("removeDuplicate".into()),
                        other: None,
                    });
                    reported.push(n.clone());
                }
            } else {
                first.push((n, i));
            }
        }
        // ファイルをまたぐ重複
        for (n, i) in &first {
            if let Some((_, other)) = seen_across.iter().find(|(x, _)| x == n) {
                out.push(Finding {
                    id: id_of(&["duplicateAcross", &f.path, n]),
                    kind: "duplicateAcross".into(),
                    path: f.path.clone(),
                    label: f.label.clone(),
                    line: Some(i + 1),
                    message: trf!(
                        "{other} にも同じ行があり、2回入ります",
                        "The same line is also in {other}, so it enters twice"
                    ),
                    detail: Some(crate::util::truncate(n, 80)),
                    tokens: Some(estimate_tokens(n)),
                    fix: None,
                    other: Some(other.clone()),
                });
            }
        }
        for (n, _) in first {
            if !seen_across.iter().any(|(x, _)| *x == n) {
                seen_across.push((n, f.label.clone()));
            }
        }
    }
    for (path, target) in missing {
        let Some(f) = files.iter().find(|f| f.path == *path) else {
            continue;
        };
        let line = f
            .text
            .lines()
            .position(|l| l.contains(&format!("@{target}")))
            .map(|i| i + 1);
        out.push(Finding {
            id: id_of(&["missingImport", path, target]),
            kind: "missingImport".into(),
            path: path.clone(),
            label: f.label.clone(),
            line,
            message: trf!(
                "@{target} が見つかりません（CLI は黙って飛ばします）",
                "@{target} isn't found (the CLI skips it silently)"
            ),
            detail: Some(target.clone()),
            tokens: None,
            fix: line.map(|_| "removeImport".into()),
            other: None,
        });
    }
    out
}

/// 移す節（知識の題名・本文）
#[derive(Debug, Clone, PartialEq)]
pub struct MovedSection {
    pub title: String,
    pub body: String,
}

/// 直した後の中身。指摘が今の中身に当てはまらなければ None
pub fn apply_fix(text: &str, f: &Finding) -> Option<(String, Option<MovedSection>)> {
    let trailing_nl = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().collect();
    let join = |v: Vec<&str>| {
        let mut s = v.join("\n");
        if trailing_nl {
            s.push('\n');
        }
        s
    };
    match f.fix.as_deref()? {
        "removeDuplicate" => {
            let target = f.detail.as_deref()?;
            let target = target.strip_suffix('…').unwrap_or(target);
            let prose: Vec<usize> = prose_lines(text).into_iter().map(|(i, _)| i).collect();
            let mut kept_first = false;
            let mut removed = 0;
            let v: Vec<&str> = lines
                .iter()
                .enumerate()
                .filter(|(i, l)| {
                    let same = prose.contains(i) && norm(l).is_some_and(|n| n.starts_with(target));
                    if !same {
                        return true;
                    }
                    if !kept_first {
                        kept_first = true;
                        return true;
                    }
                    removed += 1;
                    false
                })
                .map(|(_, l)| *l)
                .collect();
            (removed > 0).then(|| (join(v), None))
        }
        "removeImport" => {
            let target = f.detail.as_deref()?;
            let token = format!("@{target}");
            let idx = lines.iter().position(|l| l.contains(&token))?;
            let rest = lines[idx].replacen(&token, "", 1);
            let mut v: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            if rest.trim().is_empty() {
                v.remove(idx);
            } else {
                v[idx] = rest.trim_end().to_string();
            }
            Some((join(v.iter().map(String::as_str).collect()), None))
        }
        "moveSection" => {
            let title = f.detail.as_deref()?;
            let (s, e, _, t) = sections(text).into_iter().find(|(_, _, _, t)| t == title)?;
            let body = slice_lines(text, s + 1, e).trim().to_string();
            let v: Vec<&str> = lines
                .iter()
                .enumerate()
                .filter(|(i, _)| *i < s || *i >= e)
                .map(|(_, l)| *l)
                .collect();
            Some((join(v), Some(MovedSection { title: t, body })))
        }
        _ => None,
    }
}

/// 直し方の名前（画面のボタン・確認の文）
pub fn fix_label(fix: &str) -> String {
    match fix {
        "removeDuplicate" => tr!("重複を消す", "Remove the duplicate").into(),
        "removeImport" => tr!("取り込みを消す", "Remove the import").into(),
        "moveSection" => tr!("ライブラリへ移す", "Move to the library").into(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, text: &str) -> FileText {
        FileText {
            path: path.into(),
            label: path.into(),
            text: text.into(),
            scope: Some("repo".into()),
        }
    }

    #[test]
    fn finds_duplicates_within_and_across_files() {
        let a = file(
            "/a/CLAUDE.md",
            "# A\n- テストは必ず npm test で確認する\n本文\n- テストは必ず  npm test で確認する\n```\n- テストは必ず npm test で確認する\n```\n",
        );
        let b = file(
            "/b/CLAUDE.md",
            "テストは必ず npm test で確認する\n短い\n短い\n",
        );
        let got = check(&[a.clone(), b], &[]);
        let kinds: Vec<(&str, &str)> = got
            .iter()
            .map(|f| (f.kind.as_str(), f.path.as_str()))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("duplicate", "/a/CLAUDE.md"),
                ("duplicateAcross", "/b/CLAUDE.md")
            ]
        );
        assert_eq!(got[0].line, Some(4));
        assert_eq!(got[1].other.as_deref(), Some("/a/CLAUDE.md"));
        // 重複を消す：最初の行とコードブロックの中は残す
        let (fixed, moved) = apply_fix(&a.text, &got[0]).unwrap();
        assert!(moved.is_none());
        assert_eq!(
            fixed,
            "# A\n- テストは必ず npm test で確認する\n本文\n```\n- テストは必ず npm test で確認する\n```\n"
        );
        assert!(
            apply_fix(&fixed, &got[0]).is_none(),
            "直した後は当てはまらない"
        );
    }

    #[test]
    fn missing_import_is_removed_from_its_line() {
        let a = file(
            "/a/CLAUDE.md",
            "intro\n@docs/gone.md\nsee @x/missing.md here\n",
        );
        let got = check(
            std::slice::from_ref(&a),
            &[
                ("/a/CLAUDE.md".into(), "docs/gone.md".into()),
                ("/a/CLAUDE.md".into(), "x/missing.md".into()),
            ],
        );
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].line, Some(2));
        let (t1, _) = apply_fix(&a.text, &got[0]).unwrap();
        assert_eq!(t1, "intro\nsee @x/missing.md here\n");
        let (t2, _) = apply_fix(&t1, &got[1]).unwrap();
        assert_eq!(t2, "intro\nsee  here\n");
    }

    #[test]
    fn large_files_and_big_sections_can_move() {
        let big = "あ".repeat(1_800);
        let text = format!(
            "# 全体\n短い前置き\n## テストの書き方\n{big}\n### 細かい点\n{big}\n## 小さい節\nx\n## デプロイ\n{big}\n"
        );
        let a = file("/r/CLAUDE.md", &text);
        let got = check(std::slice::from_ref(&a), &[]);
        assert_eq!(got[0].kind, "large");
        let secs: Vec<&str> = got
            .iter()
            .filter(|f| f.kind == "bigSection")
            .map(|f| f.detail.as_deref().unwrap())
            .collect();
        // 中の節を含めた大きさの順。ファイル全体（# 全体）は候補にしない
        assert_eq!(secs, vec!["テストの書き方", "細かい点", "デプロイ"]);
        let f = got
            .iter()
            .find(|f| f.detail.as_deref() == Some("デプロイ"))
            .unwrap();
        let (fixed, moved) = apply_fix(&text, f).unwrap();
        let moved = moved.unwrap();
        assert_eq!(moved.title, "デプロイ");
        assert_eq!(moved.body, big);
        assert!(fixed.ends_with("## 小さい節\nx\n"), "{fixed}");
        assert!(!fixed.contains("## デプロイ"));
    }

    #[test]
    fn sections_follow_heading_levels_outside_code() {
        let t = "# A\n```\n# not heading\n```\n## B\nb\n# C\n";
        let s = sections(t);
        assert_eq!(
            s.iter()
                .map(|x| (x.0, x.1, x.3.as_str()))
                .collect::<Vec<_>>(),
            vec![(0, 6, "A"), (4, 6, "B"), (6, 7, "C")]
        );
    }
}
