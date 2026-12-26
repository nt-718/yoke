//! 作業の計画（DEC-20261212-live-work-plan）：作業フォルダの `config/plans/<タスクID>.md`。純粋関数。
//!
//! - AI が最初に「今やっていること（Now）」「残り（Next）」を書き、進めながら更新する。人も書き換えてよい。
//! - yoke は起動時に雛形を置くだけで、中身は書き換えない。読むのは表示（ペインの見出し・一覧）のため。
//! - 見出しは TASK.md と同じく英語で固定する（言語の設定で読めなくならないように）。中身は自由。
//! - タスクごとに1つなので、既定の作業フォルダを複数の作業で共有しても混ざらない。

use serde::Serialize;
use yoke_i18n::{tr, trf};

/// 作業フォルダのルートから見た計画の置き場
pub const DIR: &str = "config/plans";

/// 計画のファイル（作業フォルダのルートからの相対パス）。ID の記号は `_` に置き換える。
pub fn file_rel(task_id: &str) -> String {
    let safe: String = task_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{DIR}/{safe}.md")
}

/// 計画の初期値（プレイブックの段と終わりの条件。DEC-20261216-playbooks）
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seed {
    /// Next の前に置く説明（HTML コメントにする）
    pub note: String,
    /// Next に入れる段（`- [ ] ` は付けない）
    pub next: Vec<String>,
    /// `## Done when` に書く全体の終わりの条件（空なら節を作らない）
    pub done_when: String,
}

/// 起動時に置く雛形。Goal にタスクの依頼文を書き、Now・Next・Done は記入例のコメントだけにする。
pub fn skeleton(title: &str, objective: &str) -> String {
    skeleton_with(title, objective, None)
}

/// プレイブックの段を Next に入れた雛形（DEC-20261216-playbooks）。seed がなければ `skeleton` と同じ。
pub fn skeleton_with(title: &str, objective: &str, seed: Option<&Seed>) -> String {
    let title = title.trim();
    let goal = objective.trim();
    let mut lines: Vec<String> = vec![
        format!("# PLAN: {}", if title.is_empty() { "-" } else { title }),
        String::new(),
        tr!(
            "<!-- この作業の計画。AI が最初に書き、進めながら更新する。人が書き換えたら AI はそれに従う。 -->",
            "<!-- The plan for this work. The AI writes it first and keeps it updated. If a person edits it, the AI follows. -->"
        )
        .into(),
        String::new(),
        "## Goal".into(),
        String::new(),
        if goal.is_empty() {
            tr!("<!-- この作業で達成すること -->", "<!-- What this work should achieve -->").into()
        } else {
            goal.to_string()
        },
        String::new(),
        "## Now".into(),
        String::new(),
        tr!("<!-- 今やっていること（1件） -->", "<!-- What you're doing now (one item) -->").into(),
        String::new(),
        "## Next".into(),
        String::new(),
        tr!(
            "<!-- 残り。1行に1件（- [ ] 内容） -->",
            "<!-- What's left. One item per line (- [ ] item) -->"
        )
        .into(),
    ];
    if let Some(seed) = seed.filter(|s| !s.next.is_empty()) {
        if !seed.note.trim().is_empty() {
            lines.push(format!(
                "<!-- {} -->",
                seed.note.trim().replace("-->", "—>")
            ));
        }
        lines.extend(
            seed.next
                .iter()
                .map(|n| format!("- [ ] {}", n.replace('\n', " ").trim())),
        );
    }
    lines.extend([
        String::new(),
        "## Done".into(),
        String::new(),
        tr!(
            "<!-- 済んだこと（- [x] 内容） -->",
            "<!-- What's done (- [x] item) -->"
        )
        .into(),
        String::new(),
    ]);
    if let Some(seed) = seed.filter(|s| !s.done_when.trim().is_empty()) {
        lines.extend([
            "## Done when".into(),
            String::new(),
            seed.done_when.trim().to_string(),
            String::new(),
        ]);
    }
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines.join("\n")
}

/// 読んだ計画。項目は行頭の `- ` `* ` `1. ` `[ ]` `[x]` を外した本文。
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Plan {
    pub now: Vec<String>,
    pub next: Vec<String>,
    pub done: Vec<String>,
}

impl Plan {
    /// まだ何も書かれていない（雛形のまま）
    pub fn is_blank(&self) -> bool {
        self.now.is_empty() && self.next.is_empty() && self.done.is_empty()
    }
}

/// HTML コメント（記入例）を除く。閉じていなければ最後まで除く。
fn strip_comments(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("<!--") {
        out.push_str(&rest[..i]);
        match rest[i..].find("-->") {
            Some(j) => rest = &rest[i + j + 3..],
            None => rest = "",
        }
    }
    out.push_str(rest);
    out
}

/// 行頭のリストの印とチェックボックスを外す
fn item_text(line: &str) -> String {
    let mut t = line.trim();
    for p in ["- ", "* ", "+ "] {
        if let Some(r) = t.strip_prefix(p) {
            t = r.trim_start();
            break;
        }
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0
        && let Some(r) = t[digits..]
            .strip_prefix(". ")
            .or(t[digits..].strip_prefix(") "))
    {
        t = r.trim_start();
    }
    for p in ["[ ]", "[x]", "[X]", "[~]", "[-]", "[>]"] {
        if let Some(r) = t.strip_prefix(p) {
            t = r.trim_start();
            break;
        }
    }
    t.to_string()
}

fn items(body: &str) -> Vec<String> {
    strip_comments(body)
        .lines()
        .map(item_text)
        .filter(|l| !l.is_empty())
        .collect()
}

/// 計画を読む。Now・Next・Done 以外の節（Goal・自由に足した節）は表示しない。
pub fn parse(md: &str) -> Plan {
    let mut plan = Plan::default();
    let mut section: Option<&str> = None;
    let mut bodies: [String; 3] = Default::default();
    for line in md.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            section = match h.trim().to_ascii_lowercase().as_str() {
                "now" => Some("now"),
                "next" => Some("next"),
                "done" => Some("done"),
                _ => None,
            };
            continue;
        }
        if line.starts_with("# ") {
            section = None;
            continue;
        }
        let i = match section {
            Some("now") => 0,
            Some("next") => 1,
            Some("done") => 2,
            _ => continue,
        };
        bodies[i].push_str(line);
        bodies[i].push('\n');
    }
    plan.now = items(&bodies[0]);
    plan.next = items(&bodies[1]);
    plan.done = items(&bodies[2]);
    plan
}

/// 起動時に渡す指示（作業場所の案内の後ろに足す）。`rel` は作業フォルダのルートからのパス。
/// 文はエージェントへの指示なので、判定には使わない。
pub fn instructions(rel: &str) -> String {
    trf!(
        "# この作業の計画（yoke）

この作業の計画は `{rel}`（作業フォルダのルートから）です。今やっていることと残りを、人が画面で見ています。

- 着手する前に開く。Now と Next が空なら、まず計画を書き、人の確認を待たずにそのまま進める。
  - Now：今やっていること（1件）。Next：残り（1行に1件、`- [ ]`）。Done：済んだこと（`- [x]`）。
  - 大きすぎる項目は、確かめられる大きさに分ける。
- 1件終えるたびに更新する：Now を Done へ移し、Next の先頭を Now にする。やることが増えた・変わったら Next を直す。
- 人が書き換えていたら、それに従う。
- この作業では、`config/TASK.md` の Current focus ではなく、この計画に従う（TASK.md の Goal は背景として読む）。
- 全部終えたら Now を空にして、何をしたかを人に伝える。",
        "# The plan for this work (yoke)

The plan for this work is `{rel}` (from the working folder's root). A person is watching what you're doing now and what's left on screen.

- Open it before you start. If Now and Next are empty, write the plan first, then go ahead without waiting for a person to confirm.
  - Now: what you're doing now (one item). Next: what's left (one per line, `- [ ]`). Done: what's done (`- [x]`).
  - Split items that are too big into pieces you can check.
- Update it each time you finish an item: move Now to Done and make the top of Next the new Now. If work is added or changes, fix Next.
- If a person has edited it, follow their edits.
- For this work, follow this plan instead of the Current focus in `config/TASK.md` (read TASK.md's Goal as background).
- When everything is done, empty Now and tell the person what you did.",
        rel = rel
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_comes_from_the_task_id() {
        assert_eq!(file_rel("task_01ab"), "config/plans/task_01ab.md");
        assert_eq!(file_rel("../x/y"), "config/plans/___x_y.md");
    }

    #[test]
    fn skeleton_is_blank_until_written() {
        for lang in [yoke_i18n::Lang::Ja, yoke_i18n::Lang::En] {
            yoke_i18n::with_lang(lang, || {
                let s = skeleton("ログインのテスト", "login のテストを足す");
                assert!(s.starts_with("# PLAN: ログインのテスト\n"), "{s}");
                assert!(s.contains("## Goal\n\nlogin のテストを足す\n"), "{s}");
                assert!(s.contains("## Now") && s.contains("## Next") && s.contains("## Done"));
                assert!(parse(&s).is_blank(), "{s}");
                assert!(!s.contains("\n\n\n"), "{s}");
            });
        }
    }

    #[test]
    fn parse_reads_now_next_done_and_strips_markers() {
        let md = "# PLAN: t\n\n## Goal\n\n- ゴールは数えない\n\n## Now\n\n<!-- 例 -->\n- [ ] session の境界値テスト\n\n## Next\n\n- [ ] 統合テストの確認\n1. CI で通す\n* [x] 印が違っても読む\n\n## Done\n\n- [x] login のテストを追加\n\n## Notes\n\n- 数えない\n";
        let p = parse(md);
        assert_eq!(p.now, vec!["session の境界値テスト"]);
        assert_eq!(
            p.next,
            vec!["統合テストの確認", "CI で通す", "印が違っても読む"]
        );
        assert_eq!(p.done, vec!["login のテストを追加"]);
    }

    #[test]
    fn parse_accepts_lowercase_headings_and_unclosed_comments() {
        let p = parse("## now\nやる\n## next\n<!-- 閉じない\n- 消える\n");
        assert_eq!(p.now, vec!["やる"]);
        assert!(p.next.is_empty());
        assert!(parse("").is_blank());
    }

    #[test]
    fn instructions_name_the_file_and_override_the_focus() {
        for lang in [yoke_i18n::Lang::Ja, yoke_i18n::Lang::En] {
            yoke_i18n::with_lang(lang, || {
                let t = instructions("config/plans/task_1.md");
                assert!(t.contains("`config/plans/task_1.md`"), "{t}");
                assert!(
                    t.contains("config/TASK.md") && t.contains("Current focus"),
                    "{t}"
                );
            });
        }
    }
}
