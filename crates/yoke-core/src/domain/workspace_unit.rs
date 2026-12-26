//! テーマ（ワークスペース単位）の純粋なロジック。名前の検証、作成するファイルの本文、
//! theme.jsonの互換形式、ブランチの要約。ファイル・Gitには触れない。
//!
//! 構成は ai-secretary の `secretary theme` に合わせる（DEC-20261126-themes）。yokeが作ったテーマも
//! `secretary theme list/remove` で扱え、secretaryが作ったテーマもyokeで読み込める。
//!
//! ```text
//! <作成先>/<slug>/
//!   <slug>.code-workspace   Cursor で開くファイル（config と各リポジトリを1つのウィンドウに）
//!   CLAUDE.md               config/.cursor/rules/workspace/<slug>.mdc へのシンボリックリンク
//!   .claude/                プロジェクトのルートの .claude（権限と hooks の振り分け）のコピー
//!   config/
//!     TASK.md               今やる1件
//!     theme.json            テーマの情報（secretaryと互換）
//!     docs/                 仕様
//!     .cursor/rules/workspace/<slug>.mdc   毎回渡る指示
//!   <リポジトリ名>/          git worktree
//! ```

use serde::{Deserialize, Serialize};
use yoke_i18n::{tr, trf};

pub const MAX_SLUG: usize = 64;
pub const MAX_GOAL_CHARS: usize = 20_000;
pub const MAX_FOCUS_CHARS: usize = 2_000;
pub const MAX_ISSUES: usize = 20;

/// テーマの名前（フォルダ名）。英小文字・数字・`-` `_` `.`、先頭は英小文字か数字。
pub fn validate_slug(s: &str) -> Result<(), String> {
    let msg = tr!(
        "作業フォルダの名前は英小文字・数字・- _ . で付けてください（例: aiscout-strategy）",
        "Name the working folder with lowercase letters, digits, and - _ . (e.g. aiscout-strategy)"
    );
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return Err(msg.into());
    };
    if s.len() > MAX_SLUG {
        return Err(trf!(
            "作業フォルダの名前は{MAX_SLUG}文字以内にしてください",
            "The working folder name must be up to {MAX_SLUG} characters"
        ));
    }
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return Err(msg.into());
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        return Err(msg.into());
    }
    Ok(())
}

/// 課題キー（Backlogの `AI-320` 等）。TASK.mdに1行ずつ書くだけなので、改行と記号を拒否する。
pub fn validate_issue_key(s: &str) -> Result<(), String> {
    if s.is_empty()
        || s.chars().count() > 40
        || !s
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err(trf!(
            "課題キー「{s}」は英数字と - _ だけで指定してください",
            "Issue key “{s}” may contain only letters, digits, - and _"
        ));
    }
    Ok(())
}

/// ブランチ名から作業フォルダ名を作る（画面の slugFromBranch と同じ規則）：英小文字・数字・`-` `_` `.` だけにし、
/// 先頭は英数字、末尾の記号は落とす。60文字まで。
pub fn slug_from_branch(branch: &str) -> String {
    let lower = branch.trim().to_lowercase();
    let mut s = String::new();
    let mut in_bad = false;
    for c in lower.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-') {
            s.push(c);
            in_bad = false;
        } else if !in_bad {
            s.push('-');
            in_bad = true;
        }
    }
    let mut collapsed = String::new();
    for c in s.chars() {
        if c == '-' && collapsed.ends_with('-') {
            continue;
        }
        collapsed.push(c);
    }
    let start = collapsed
        .find(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        .unwrap_or(collapsed.len());
    let trimmed = collapsed[start..].trim_end_matches(['-', '.', '_']);
    let cut: String = trimmed.chars().take(60).collect();
    cut.trim_end_matches(['-', '.', '_']).to_string()
}

/// 新しく作るブランチの既定名（secretaryと同じ）。
pub fn default_branch(slug: &str) -> String {
    format!("work/{slug}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckoutMode {
    /// 手元にあるブランチを開く
    Existing,
    /// originにだけあるブランチを取ってきて開く
    Remote,
    /// 分岐元から新しく作る
    New,
    /// ブランチを持たずにそのコミットを開く（同じブランチが別の場所で開かれているときの読む用途）
    Detached,
}

impl CheckoutMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Existing => "existing",
            Self::Remote => "remote",
            Self::New => "new",
            Self::Detached => "detached",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "existing" => Self::Existing,
            "remote" => Self::Remote,
            "new" => Self::New,
            "detached" => Self::Detached,
            _ => return None,
        })
    }
    pub fn describe(self, base: &str) -> String {
        match self {
            Self::Existing => tr!("手元にあるブランチを開く", "Open the local branch").into(),
            Self::Remote => tr!(
                "origin のブランチを取ってきて開く",
                "Fetch the branch from origin and open it"
            )
            .into(),
            Self::New => trf!("{base} から新しく作る", "Create new from {base}"),
            Self::Detached => tr!(
                "ブランチを使わずコミットを開く（読む・レビュー用。コミットは別ブランチで）",
                "Open the commit without a branch (for reading or review; commit on another branch)"
            )
            .into(),
        }
    }
}

/// theme.jsonのリポジトリ1件（secretaryの RepoPlan から problem を除いたもの）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeRepo {
    /// 指定に使った名前（yokeではプロジェクトのルートからの相対パス）
    #[serde(default)]
    pub token: String,
    /// owner/name（originがGitHubでなければフォルダ名）
    #[serde(default)]
    pub slug: String,
    /// 本線のクローンの絶対パス
    pub clone: String,
    /// テーマの中のフォルダ名
    pub folder: String,
    pub branch: String,
    #[serde(default)]
    pub base: String,
    #[serde(default)]
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeMeta {
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub issues: Vec<String>,
    #[serde(default)]
    pub claude_settings: Vec<String>,
    #[serde(default)]
    pub repos: Vec<ThemeRepo>,
    /// yokeが作ったテーマは "yoke"（secretaryは書かない。読む側は無視する）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
}

pub fn theme_json(meta: &ThemeMeta) -> String {
    let mut s = serde_json::to_string_pretty(meta).unwrap_or_else(|_| "{}".into());
    s.push('\n');
    s
}

pub fn parse_theme_json(text: &str) -> Option<ThemeMeta> {
    serde_json::from_str(text).ok()
}

/// ルールの表に載せるブランチの表記。
pub fn branch_label(mode: CheckoutMode, branch: &str, commit: Option<&str>) -> String {
    match mode {
        CheckoutMode::Detached => {
            let at = commit
                .map(|c| format!(" {}", &c[..c.len().min(10)]))
                .unwrap_or_default();
            trf!("（detached: {branch}{at}）", "(detached: {branch}{at})")
        }
        _ => format!("`{branch}`"),
    }
}

/// 毎回渡る指示（.mdc、CLAUDE.mdはこれへのシンボリックリンク）。secretaryの本文と同じ構成。
/// `clones` はルールに書く本線のクローンの説明（例: "`/Users/me/dev/main/...`"）。
pub fn rule_text(name: &str, rows: &[(String, String, String)], clones: &str) -> String {
    let table = rows
        .iter()
        .map(|(folder, slug, branch)| format!("| `{folder}/` | {slug} | {branch} |"))
        .collect::<Vec<_>>()
        .join("\n");
    trf!(
        "---
description: テーマ「{name}」で毎回守ること（今やる1件、ブランチ、触ってよい範囲、仕様の場所）
alwaysApply: true
---

# テーマ: {name}

yoke で作ったテーマ（ワークスペース単位）。このテーマの作業は、ここにある作業コピーで行う。

## 今やること

- yoke から始めた作業は、起動時に示される計画（`config/plans/`、作業ごとに1つ）に従う。
- 計画が示されないときは、`config/TASK.md` の「Current focus」にある1件だけを実装する。着手する前に必ず開く。
- focus が空なら、Goal 全体から勝手に選ばず、何をやるか人に聞く。
- focus は書き換えない。終わったら人に伝える（次の1件は人が決める）。

## リポジトリとブランチ

| フォルダ | リポジトリ | ブランチ |
| --- | --- | --- |
{table}

- 本線のクローン（{clones}）には触らない。編集・コミット・push は、このテーマの作業コピーで行う。
- ブランチを切り替えたら、この表も書き換える（古いブランチ名が毎回渡ってしまうため）。
- 複数のリポジトリにまたがる変更は、片方だけで終わらせない。
- テーマのルートは git リポジトリではない。git は `git -C <フォルダ>` で呼ぶ。
- 各リポジトリの規約（`CLAUDE.md`、`.cursor/rules`）にも従う。
- 着手する前に、各リポジトリの `.claude/skills/`（あれば）にあるスキルの名前と説明を見て、当たるものを読む（このルートから始めると、スキルの一覧に出ないことがある）。

## 仕様（config/docs/）

仕様を置いたら、何の資料かと、いつ読むかを1行ずつ書く。全部を必読にはしない。

- （まだありません）
",
        "---
description: Always follow this in theme “{name}” (the one thing to do now, branches, what you may touch, where the specs are)
alwaysApply: true
---

# Theme: {name}

A theme (workspace unit) created with yoke. Do this theme's work in the working copies here.

## What to do now

- For work started from yoke, follow the plan named at launch (`config/plans/`, one per piece of work).
- If no plan is named, implement only the one item under \"Current focus\" in `config/TASK.md`. Always open it before you start.
- If the focus is empty, don't pick something from the Goal yourself. Ask a person what to do.
- Don't rewrite the focus. When you finish, tell a person (they decide the next item).

## Repositories and branches

| Folder | Repository | Branch |
| --- | --- | --- |
{table}

- Don't touch the main clones ({clones}). Edit, commit, and push in this theme's working copies.
- When you switch branches, update this table too (otherwise the old branch name is passed every time).
- Don't finish only one side of a change that spans repositories.
- The theme's root is not a git repository. Call git as `git -C <folder>`.
- Follow each repository's conventions (`CLAUDE.md`, `.cursor/rules`) as well.
- Before you start, check the names and descriptions of the skills in each repository's `.claude/skills/` (if any) and read the ones that apply (they may be missing from your skill list when you start from this root).

## Specs (config/docs/)

When you add a spec, write one line on what it is and when to read it. Don't make everything required reading.

- (none yet)
"
    )
}

/// config/TASK.md。課題キーはyokeでは取得しない（Backlog連携なし）ので、キーだけを書く。
pub fn task_text(name: &str, goal: &str, issues: &[String], focus: &str) -> String {
    let mut lines: Vec<String> = vec![
        format!("# TASK: {name}"),
        String::new(),
        "## Goal".into(),
        String::new(),
        if goal.trim().is_empty() {
            tr!(
                "<!-- このテーマで達成すること -->",
                "<!-- What this theme should achieve -->"
            )
            .into()
        } else {
            goal.trim().to_string()
        },
        String::new(),
        "## Backlog".into(),
        String::new(),
    ];
    for k in issues {
        lines.push(format!("- {k}"));
    }
    if issues.is_empty() {
        lines.push(
            tr!(
                "<!-- 紐づく Backlog の課題キー -->",
                "<!-- Related Backlog issue keys -->"
            )
            .into(),
        );
    }
    lines.extend([
        String::new(),
        "## Current focus".into(),
        String::new(),
        if focus.trim().is_empty() {
            tr!(
                "<!-- 今やる1件（課題キーと内容）。空のままだとエージェントは着手しない -->",
                "<!-- The one thing to do now (issue key and content). If empty, the agent won't start -->"
            )
            .into()
        } else {
            focus.trim().to_string()
        },
        String::new(),
        "## Out of scope".into(),
        String::new(),
        tr!("<!-- やらないこと -->", "<!-- What not to do -->").into(),
        String::new(),
        "## Notes".into(),
        String::new(),
        tr!(
            "- focus は自動では変えない（yoke も変えない）。終わったら課題を更新し、次の1件は人が書く。",
            "- The focus isn't changed automatically (not by yoke either). When done, update the issue; a person writes the next item."
        )
        .into(),
        String::new(),
    ]);
    lines.join("\n")
}

/// Cursor / VS Code で開く `.code-workspace`。
pub fn code_workspace(folders: &[String]) -> String {
    let mut list = vec![serde_json::json!({ "path": "config" })];
    list.extend(folders.iter().map(|f| serde_json::json!({ "path": f })));
    let mut s =
        serde_json::to_string_pretty(&serde_json::json!({ "folders": list, "settings": {} }))
            .unwrap_or_default();
    s.push('\n');
    s
}

/// TASK.md の Current focus の最初の1行。HTMLコメント（記入例）は空とみなす（secretaryと同じ）。
pub fn read_focus(task_md: &str) -> String {
    let mut in_focus = false;
    let mut body = String::new();
    for line in task_md.lines() {
        if line.starts_with("## ") {
            if in_focus {
                break;
            }
            in_focus = line.trim_end() == "## Current focus";
            continue;
        }
        if in_focus {
            body.push_str(line);
            body.push('\n');
        }
    }
    let mut out = String::new();
    let mut rest = body.as_str();
    while let Some(i) = rest.find("<!--") {
        out.push_str(&rest[..i]);
        match rest[i..].find("-->") {
            Some(j) => rest = &rest[i + j + 3..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_string()
}

/// 作業一覧などに出すブランチの要約。全リポジトリで同じならそのブランチ名、違えば「フォルダ: ブランチ」を並べる。
pub fn branch_summary(items: &[(String, String)]) -> Option<String> {
    let first = items.first()?;
    if items.iter().all(|(_, b)| b == &first.1) {
        return Some(first.1.clone());
    }
    Some(
        items
            .iter()
            .map(|(f, b)| format!("{f}: {b}"))
            .collect::<Vec<_>>()
            .join(tr!("・", " · ")),
    )
}

/// 画面に出すブランチ（DEC-20261205-show-branch-and-folder）。今のブランチ（`now`）が読めればそれを出し、記録した値と違うときは記録も返す
/// （ホバーで「作成時」として出す）。読めないとき（未取得・detached・フォルダがない）は記録した値を出す。
pub fn branch_shown(recorded: Option<&str>, now: Option<&str>) -> (Option<String>, Option<String>) {
    match now {
        Some(n) if recorded.is_some_and(|r| r != n) => {
            (Some(n.to_string()), recorded.map(str::to_string))
        }
        Some(n) => (Some(n.to_string()), None),
        None => (recorded.map(str::to_string), None),
    }
}

/// originのURLから owner/name（小文字）を取り出す。GitHub以外はNone。
pub fn github_slug(url: &str) -> Option<String> {
    let i = url.find("github.com")?;
    let rest = &url[i + "github.com".len()..];
    let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix('/'))?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let mut parts = rest.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    Some(format!("{owner}/{name}").to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_texts_follow_the_language_and_stay_readable() {
        use yoke_i18n::{Lang, with_lang};
        for l in [Lang::Ja, Lang::En] {
            let (task, rule, det) = with_lang(l, || {
                (
                    task_text("x", "", &[], ""),
                    rule_text("x", &[], "`/dev/main/...`"),
                    branch_label(CheckoutMode::Detached, "main", Some("0123456789abcdef")),
                )
            });
            // 記入例（コメント）は空とみなす。見出しは言語で変えない
            assert_eq!(read_focus(&task), "");
            assert!(task.contains("## Goal") && task.contains("## Current focus"));
            assert!(rule.starts_with("---\ndescription: ") && rule.contains("alwaysApply: true"));
            assert!(rule.contains("`/dev/main/...`") && rule.contains("config/TASK.md"));
            assert!(
                rule.contains("`.claude/skills/`"),
                "各リポジトリのスキルを見るよう伝える"
            );
            assert!(det.contains("detached: main 0123456789"), "{det}");
        }
        with_lang(Lang::En, || {
            let all = task_text("x", "", &[], "") + &rule_text("x", &[], "c");
            assert!(all.is_ascii() || !all.chars().any(|c| ('\u{3000}'..='\u{9fff}').contains(&c)));
        });
    }

    #[test]
    fn slug_from_branch_matches_the_screen() {
        // src/features/projects/newWorkDraft.test.ts と同じ例
        assert_eq!(slug_from_branch("fix/login-session"), "fix-login-session");
        assert_eq!(slug_from_branch("Feature/ABC_123"), "feature-abc_123");
        assert_eq!(slug_from_branch("  feat//search  "), "feat-search");
        assert_eq!(slug_from_branch("-x/"), "x");
        assert_eq!(slug_from_branch(".hidden."), "hidden");
        assert_eq!(slug_from_branch("ログイン修正"), "");
        assert_eq!(slug_from_branch(&"a".repeat(80)).len(), 60);
        assert!(validate_slug(&slug_from_branch("work/AI-320 ログイン")).is_ok());
    }

    #[test]
    fn slug_rules_match_secretary() {
        for ok in ["aiscout-strategy", "a", "0x", "a.b_c-d"] {
            assert!(validate_slug(ok).is_ok(), "{ok}");
        }
        for ng in [
            "",
            "-a",
            ".a",
            "_a",
            "Abc",
            "a b",
            "テーマ",
            "a/b",
            "..",
            &"a".repeat(65),
        ] {
            assert!(validate_slug(ng).is_err(), "{ng}");
        }
        assert!(validate_issue_key("AI-320").is_ok());
        assert!(validate_issue_key("AI-320\n- x").is_err());
        assert!(validate_issue_key("").is_err());
    }

    #[test]
    fn theme_json_is_compatible_with_secretary() {
        // secretaryが書くtheme.json（2026-11時点の theme.py の create）
        let secretary = r#"{
  "slug": "aiscout",
  "name": "aiscout",
  "created_at": "2026-11-20T10:00:00+09:00",
  "issues": ["AI-320"],
  "claude_settings": [".claude/settings.json"],
  "repos": [
    {"token": "ccpm", "slug": "hrcloud-inc/careercloudproductionmaster", "clone": "/x/ccpm", "folder": "careercloudproductionmaster",
     "branch": "work/aiscout", "base": "origin/master", "mode": "new"}
  ]
}"#;
        let m = parse_theme_json(secretary).unwrap();
        assert_eq!(m.repos[0].folder, "careercloudproductionmaster");
        assert_eq!(m.created_by, None);
        // yokeが書くものはsecretaryの読むキーをすべて持つ
        let mine = ThemeMeta {
            created_by: Some("yoke".into()),
            ..m
        };
        let v: serde_json::Value = serde_json::from_str(&theme_json(&mine)).unwrap();
        for k in [
            "slug",
            "name",
            "created_at",
            "issues",
            "claude_settings",
            "repos",
        ] {
            assert!(v.get(k).is_some(), "{k}");
        }
        for k in ["token", "slug", "clone", "folder", "branch", "base", "mode"] {
            assert!(v["repos"][0].get(k).is_some(), "repos.{k}");
        }
        assert_eq!(v["created_by"], "yoke");
        // 未知のキーがあっても読める
        assert!(parse_theme_json(r#"{"slug":"x","repos":[],"extra":1}"#).is_some());
        assert!(parse_theme_json("not json").is_none());
    }

    #[test]
    fn rule_and_task_text_have_the_same_sections_as_secretary() {
        let rows = vec![
            (
                "careercloud-unittest".to_string(),
                "hrcloud-inc/careercloud-unittest".to_string(),
                branch_label(CheckoutMode::New, "work/x", None),
            ),
            (
                "kanrikun-ai".to_string(),
                "kanrikun-ai".to_string(),
                branch_label(
                    CheckoutMode::Detached,
                    "feature/y",
                    Some("0123456789abcdef"),
                ),
            ),
        ];
        let r = rule_text("x", &rows, "`/Users/me/dev/main/...`");
        assert!(r.starts_with("---\ndescription: テーマ「x」"));
        assert!(r.contains("alwaysApply: true"));
        assert!(
            r.contains("| `careercloud-unittest/` | hrcloud-inc/careercloud-unittest | `work/x` |")
        );
        assert!(r.contains("（detached: feature/y 0123456789）"));
        assert!(r.contains("本線のクローン（`/Users/me/dev/main/...`）には触らない"));
        assert!(
            r.contains("`config/plans/`"),
            "計画が示されたらそちらに従う（DEC-20261212-live-work-plan）"
        );
        let t = task_text("x", "  E2Eテストのレビュー \n", &["AI-1".into()], "");
        assert!(t.contains("## Goal\n\nE2Eテストのレビュー\n"));
        assert!(t.contains("- AI-1"));
        assert_eq!(read_focus(&t), "", "記入例のコメントだけならfocusは空");
        let t2 = task_text("x", "", &[], "AI-1 の画面を直す");
        assert_eq!(read_focus(&t2), "AI-1 の画面を直す");
        assert!(t2.contains("<!-- このテーマで達成すること -->"));
    }

    #[test]
    fn read_focus_ignores_comments_and_stops_at_next_section() {
        let md = "# T\n\n## Current focus\n\n<!-- 例\n複数行 -->\n\n  今やる1件  \n次の行\n\n## Out of scope\n\nやらない\n";
        assert_eq!(read_focus(md), "今やる1件");
        assert_eq!(read_focus("## Current focus\n<!-- 閉じない"), "");
        assert_eq!(read_focus("no section"), "");
    }

    #[test]
    fn code_workspace_lists_config_then_repos() {
        let v: serde_json::Value =
            serde_json::from_str(&code_workspace(&["a".into(), "b".into()])).unwrap();
        assert_eq!(v["folders"][0]["path"], "config");
        assert_eq!(v["folders"][2]["path"], "b");
    }

    #[test]
    fn branch_shown_prefers_now_and_keeps_recorded_when_different() {
        assert_eq!(
            branch_shown(Some("yoke/a"), Some("yoke/a")),
            (Some("yoke/a".into()), None)
        );
        assert_eq!(
            branch_shown(Some("yoke/a"), Some("feat/b")),
            (Some("feat/b".into()), Some("yoke/a".into()))
        );
        assert_eq!(
            branch_shown(Some("yoke/a"), None),
            (Some("yoke/a".into()), None)
        );
        assert_eq!(
            branch_shown(None, Some("main")),
            (Some("main".into()), None)
        );
        assert_eq!(branch_shown(None, None), (None, None));
    }

    #[test]
    fn branch_summary_collapses_same_branch() {
        assert_eq!(branch_summary(&[]), None);
        let same = vec![("a".into(), "work/x".into()), ("b".into(), "work/x".into())];
        assert_eq!(branch_summary(&same).unwrap(), "work/x");
        let diff = vec![
            ("a".into(), "work/x".into()),
            ("b".into(), "feature/y".into()),
        ];
        assert_eq!(branch_summary(&diff).unwrap(), "a: work/x・b: feature/y");
    }

    #[test]
    fn github_slug_parses_ssh_and_https() {
        assert_eq!(
            github_slug("git@github.com:HRCloud-inc/kanrikun-ai.git").unwrap(),
            "hrcloud-inc/kanrikun-ai"
        );
        assert_eq!(github_slug("https://github.com/o/r/").unwrap(), "o/r");
        assert_eq!(github_slug("https://github.com/o/r/extra"), None);
        assert_eq!(github_slug("https://gitlab.com/o/r.git"), None);
    }

    #[test]
    fn checkout_mode_round_trips() {
        for m in [
            CheckoutMode::Existing,
            CheckoutMode::Remote,
            CheckoutMode::New,
            CheckoutMode::Detached,
        ] {
            assert_eq!(CheckoutMode::parse(m.as_str()), Some(m));
        }
        assert!(
            CheckoutMode::New
                .describe("origin/main")
                .contains("origin/main")
        );
        assert_eq!(CheckoutMode::parse("x"), None);
    }
}
