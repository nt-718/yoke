//! 課題の参照（GitHub issue/PR・Backlog課題）の解釈と、取得した課題の資料（Markdown）化。純粋関数のみ。
//! 取得そのもの（gh・Backlog API）は adapters::issues が行う。

use serde::Serialize;
use yoke_i18n::{tr, trf};

/// 資料に載せる本文・コメントの上限（文字数）
pub const DOC_BODY_CHARS: usize = 30_000;
pub const DOC_COMMENT_CHARS: usize = 4_000;
pub const DOC_COMMENTS: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum IssueRef {
    /// owner/repo#123、https://github.com/owner/repo/issues/123（pull も同じ番号空間）
    Github {
        owner: String,
        repo: String,
        number: u64,
    },
    /// #123（プロジェクトのリポジトリから owner/repo を補う）
    GithubLocal { number: u64 },
    /// PROJ-123、https://space.backlog.jp/view/PROJ-123
    Backlog { host: Option<String>, key: String },
}

impl IssueRef {
    pub fn label(&self) -> String {
        match self {
            IssueRef::Github {
                owner,
                repo,
                number,
            } => format!("{owner}/{repo}#{number}"),
            IssueRef::GithubLocal { number } => format!("#{number}"),
            IssueRef::Backlog { key, .. } => key.clone(),
        }
    }
}

/// 入力（空白・カンマ・改行区切り）を参照の列にする。解釈できない語は2つ目に返す。
pub fn parse_refs(input: &str) -> (Vec<IssueRef>, Vec<String>) {
    let mut refs: Vec<IssueRef> = vec![];
    let mut unknown: Vec<String> = vec![];
    for tok in input
        .split(|c: char| c.is_whitespace() || c == ',' || c == '、')
        .map(|t| t.trim_matches(|c: char| matches!(c, '<' | '>' | '(' | ')' | '「' | '」')))
        .filter(|t| !t.is_empty())
    {
        match parse_one(tok) {
            Some(r) => {
                if !refs.contains(&r) {
                    refs.push(r);
                }
            }
            None => unknown.push(tok.to_string()),
        }
    }
    (refs, unknown)
}

fn parse_one(tok: &str) -> Option<IssueRef> {
    if let Some(rest) = tok
        .strip_prefix("https://")
        .or_else(|| tok.strip_prefix("http://"))
    {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = host.to_ascii_lowercase();
        let path = path.split(['?', '#']).next().unwrap_or("");
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if host == "github.com" || host == "www.github.com" {
            if parts.len() >= 4 && matches!(parts[2], "issues" | "pull") {
                let number = parts[3].parse().ok().filter(|n| *n > 0)?;
                if valid_gh_name(parts[0]) && valid_gh_name(parts[1]) {
                    return Some(IssueRef::Github {
                        owner: parts[0].to_string(),
                        repo: parts[1].to_string(),
                        number,
                    });
                }
            }
            return None;
        }
        if valid_backlog_host(&host) && parts.len() >= 2 && parts[0] == "view" {
            let key = parts[1].to_string();
            if valid_backlog_key(&key) {
                return Some(IssueRef::Backlog {
                    host: Some(host),
                    key,
                });
            }
        }
        return None;
    }
    if let Some(n) = tok.strip_prefix('#') {
        return n
            .parse()
            .ok()
            .filter(|n| *n > 0)
            .map(|number| IssueRef::GithubLocal { number });
    }
    if let Some((slug, n)) = tok.split_once('#') {
        let (owner, repo) = slug.split_once('/')?;
        let number = n.parse().ok().filter(|n| *n > 0)?;
        if valid_gh_name(owner) && valid_gh_name(repo) {
            return Some(IssueRef::Github {
                owner: owner.to_string(),
                repo: repo.to_string(),
                number,
            });
        }
        return None;
    }
    if valid_backlog_key(tok) {
        return Some(IssueRef::Backlog {
            host: None,
            key: tok.to_string(),
        });
    }
    None
}

/// GitHubのowner・リポジトリ名に使える文字だけ
pub fn valid_gh_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Backlogの課題キー（PROJ-123。プロジェクトキーは英大文字始まり、英大文字・数字・_）
pub fn valid_backlog_key(s: &str) -> bool {
    let Some((proj, num)) = s.rsplit_once('-') else {
        return false;
    };
    let mut pc = proj.chars();
    proj.len() <= 40
        && pc.next().is_some_and(|c| c.is_ascii_uppercase())
        && pc.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && !num.is_empty()
        && num.len() <= 9
        && num.chars().all(|c| c.is_ascii_digit())
}

/// Backlogのスペースのホスト（xxx.backlog.jp / xxx.backlog.com / xxx.backlogtool.com）。任意のホストへは送らない
pub fn valid_backlog_host(host: &str) -> bool {
    let Some((space, domain)) = host.split_once('.') else {
        return false;
    };
    matches!(domain, "backlog.jp" | "backlog.com" | "backlogtool.com")
        && !space.is_empty()
        && space.len() <= 64
        && space
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// 設定・環境変数のスペース指定（"xxx"・"xxx.backlog.jp"・"https://xxx.backlog.jp/"）をホスト名にする
pub fn normalize_backlog_space(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('/');
    let s = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s)
        .to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    let host = if s.contains('.') {
        s
    } else {
        format!("{s}.backlog.jp")
    };
    valid_backlog_host(&host).then_some(host)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueComment {
    pub author: Option<String>,
    pub at: Option<String>,
    pub body: String,
}

/// 取得した課題（表示・資料・AIへの入力の共通形）
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDoc {
    /// "github" | "backlog"
    pub source: String,
    /// 表示用のキー（owner/repo#12、PROJ-12）
    pub key: String,
    pub title: String,
    pub url: String,
    pub state: Option<String>,
    pub kind: Option<String>,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub author: Option<String>,
    pub created_at: Option<String>,
    pub due: Option<String>,
    pub body: String,
    pub comments: Vec<IssueComment>,
    /// GitHubのowner/name（小文字）。リポジトリの推定に使う
    pub repo_slug: Option<String>,
    /// Backlogの課題キー（TASK.mdの課題キーに入れる）
    pub backlog_key: Option<String>,
}

/// 資料のファイル名（issue-PROJ-12.md、issue-owner-repo-12.md）
pub fn doc_file_name(d: &IssueDoc) -> String {
    let safe: String = d
        .key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let safe = safe.trim_matches('-').to_string();
    format!(
        "issue-{}.md",
        if safe.is_empty() { "unknown" } else { &safe }
    )
}

fn cut(s: &str, max: usize) -> (String, bool) {
    if s.chars().count() <= max {
        (s.to_string(), false)
    } else {
        (s.chars().take(max).collect(), true)
    }
}

/// 資料（config/docs/issue-*.md）の本文。取得時点の写しであることを明記する
pub fn issue_markdown(d: &IssueDoc, fetched_at: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {} {}\n\n", d.key, one_line(&d.title)));
    out.push_str(&trf!("- 出典: {}\n", "- Source: {}\n", d.url));
    if let Some(s) = &d.state {
        out.push_str(&trf!("- 状態: {s}\n", "- Status: {s}\n"));
    }
    if let Some(k) = &d.kind {
        out.push_str(&trf!("- 種別: {k}\n", "- Type: {k}\n"));
    }
    if !d.labels.is_empty() {
        out.push_str(&trf!(
            "- ラベル: {}\n",
            "- Labels: {}\n",
            d.labels.join(", ")
        ));
    }
    if !d.assignees.is_empty() {
        out.push_str(&trf!(
            "- 担当: {}\n",
            "- Assignee: {}\n",
            d.assignees.join(", ")
        ));
    }
    if let Some(a) = &d.author {
        out.push_str(&trf!("- 作成者: {a}\n", "- Author: {a}\n"));
    }
    if let Some(due) = &d.due {
        out.push_str(&trf!("- 期限: {due}\n", "- Due: {due}\n"));
    }
    out.push_str(&trf!(
        "- 取得: {fetched_at}（yokeが作成時に取得した写し。最新は出典を確認）\n\n",
        "- Fetched: {fetched_at} (a copy taken by yoke at creation. See the source for the latest)\n\n"
    ));
    out.push_str(tr!("## 本文\n\n", "## Description\n\n"));
    let (body, cut_body) = cut(d.body.trim(), DOC_BODY_CHARS);
    out.push_str(if body.is_empty() {
        tr!("（本文なし）", "(No description)")
    } else {
        &body
    });
    if cut_body {
        out.push_str(tr!(
            "\n\n（本文が長いため途中まで）",
            "\n\n(Truncated because the description is long)"
        ));
    }
    out.push('\n');
    let comments: Vec<&IssueComment> = d
        .comments
        .iter()
        .filter(|c| !c.body.trim().is_empty())
        .collect();
    if !comments.is_empty() {
        out.push_str(tr!("\n## コメント\n", "\n## Comments\n"));
        let skip = comments.len().saturating_sub(DOC_COMMENTS);
        if skip > 0 {
            out.push_str(&trf!(
                "\n（古いコメント{skip}件は省略）\n",
                "\n({skip} older comments omitted)\n"
            ));
        }
        for c in comments.into_iter().skip(skip) {
            let head = [c.author.clone(), c.at.clone()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            let (b, was_cut) = cut(c.body.trim(), DOC_COMMENT_CHARS);
            out.push_str(&format!(
                "\n### {}\n\n{}{}\n",
                if head.is_empty() {
                    tr!("コメント", "Comment").into()
                } else {
                    head
                },
                b,
                if was_cut {
                    tr!("\n\n（途中まで）", "\n\n(Truncated)")
                } else {
                    ""
                }
            ));
        }
    }
    out
}

pub fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_and_backlog_forms() {
        let (refs, unknown) = parse_refs(
            "https://github.com/Acme/web-app/issues/12 acme/api#7, #3\nhttps://github.com/a/b/pull/9?x=1 PROJ_X-45 https://acme.backlog.jp/view/WEB-101#comment-1 「KAN-2」",
        );
        assert_eq!(
            refs,
            vec![
                IssueRef::Github {
                    owner: "Acme".into(),
                    repo: "web-app".into(),
                    number: 12
                },
                IssueRef::Github {
                    owner: "acme".into(),
                    repo: "api".into(),
                    number: 7
                },
                IssueRef::GithubLocal { number: 3 },
                IssueRef::Github {
                    owner: "a".into(),
                    repo: "b".into(),
                    number: 9
                },
                IssueRef::Backlog {
                    host: None,
                    key: "PROJ_X-45".into()
                },
                IssueRef::Backlog {
                    host: Some("acme.backlog.jp".into()),
                    key: "WEB-101".into()
                },
                IssueRef::Backlog {
                    host: None,
                    key: "KAN-2".into()
                },
            ]
        );
        assert!(unknown.is_empty());
    }

    #[test]
    fn rejects_other_hosts_and_malformed() {
        let (refs, unknown) = parse_refs(
            "https://evil.example.com/view/WEB-1 https://github.com/a/b proj-1 #0 a/b#x ../x#1 https://x.backlog.jp.evil.com/view/A-1 hello",
        );
        assert!(refs.is_empty(), "{refs:?}");
        assert_eq!(unknown.len(), 8);
    }

    #[test]
    fn dedups_refs() {
        let (refs, _) = parse_refs("WEB-1 WEB-1 a/b#2 https://github.com/a/b/issues/2");
        assert_eq!(refs.len(), 2);
    }

    #[test]
    fn normalizes_backlog_space() {
        assert_eq!(
            normalize_backlog_space("acme").as_deref(),
            Some("acme.backlog.jp")
        );
        assert_eq!(
            normalize_backlog_space("https://Acme.backlog.com/").as_deref(),
            Some("acme.backlog.com")
        );
        assert_eq!(normalize_backlog_space("acme.example.com"), None);
        assert_eq!(normalize_backlog_space("  "), None);
    }

    fn doc() -> IssueDoc {
        IssueDoc {
            source: "github".into(),
            key: "acme/web#12".into(),
            title: "ログイン\nできない".into(),
            url: "https://github.com/acme/web/issues/12".into(),
            state: Some("OPEN".into()),
            kind: None,
            labels: vec!["bug".into()],
            assignees: vec![],
            author: Some("alice".into()),
            created_at: None,
            due: None,
            body: "手順:\n1. 開く".into(),
            comments: vec![
                IssueComment {
                    author: Some("bob".into()),
                    at: Some("2026-11-01".into()),
                    body: "再現しました".into(),
                },
                IssueComment {
                    author: None,
                    at: None,
                    body: "   ".into(),
                },
            ],
            repo_slug: Some("acme/web".into()),
            backlog_key: None,
        }
    }

    #[test]
    fn markdown_doc_has_source_and_comments() {
        let md = issue_markdown(&doc(), "2026-11-27 10:00");
        assert!(md.starts_with("# acme/web#12 ログイン できない\n"));
        assert!(md.contains("- 出典: https://github.com/acme/web/issues/12"));
        assert!(md.contains("- ラベル: bug"));
        assert!(md.contains("## コメント"));
        assert!(md.contains("### bob · 2026-11-01\n\n再現しました"));
        // 空のコメントは載せない
        assert_eq!(md.matches("### ").count(), 1);
        assert_eq!(doc_file_name(&doc()), "issue-acme-web-12.md");
    }

    #[test]
    fn long_body_is_cut_and_marked() {
        let mut d = doc();
        d.body = "あ".repeat(DOC_BODY_CHARS + 10);
        let md = issue_markdown(&d, "t");
        assert!(md.contains("（本文が長いため途中まで）"));
    }
}
