//! 新しいセッションで続けるときの引き継ぎメモ（DEC-20261205-continue-in-new-session）。純粋関数。
//!
//! 会話が長くなったセッションを区切り、同じ作業フォルダの新しいセッションの最初のメッセージにする。
//! AI に要約させず、記録から決まる事実（依頼・途中の指示・最後の返答・変更したファイル）だけを並べる。

use yoke_i18n::{tr, trf};

/// 途中の指示は新しいものから何件まで
pub const LATER_REQUESTS_MAX: usize = 5;
/// 1つの指示の上限（文字数）
pub const REQUEST_CHARS: usize = 600;
/// 最後の返答の上限（文字数）
pub const REPLY_CHARS: usize = 2_500;
/// 変更したファイルの上限
pub const FILES_MAX: usize = 50;
/// 最初のメッセージの上限（画面で直した後も含めて）
pub const MESSAGE_MAX: usize = 20_000;

#[derive(Debug, Default)]
pub struct Input {
    pub task_title: String,
    pub objective: String,
    pub session_label: String,
    pub branch: Option<String>,
    /// 会話の中のユーザーの発言（古い順。最初の依頼を含んでよい）
    pub user_turns: Vec<String>,
    /// 最後の返答
    pub last_reply: Option<String>,
    pub changed_files: Vec<String>,
}

fn same_text(a: &str, b: &str) -> bool {
    let n = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    n(a) == n(b)
}

/// 途中の指示：最初の依頼・スラッシュコマンド・空を除いた、新しいほうから最大5件（古い順で返す）
pub fn later_requests(objective: &str, user_turns: &[String]) -> Vec<String> {
    let mut v: Vec<String> = user_turns
        .iter()
        .enumerate()
        .filter(|(i, t)| {
            let t = t.trim();
            !t.is_empty() && !t.starts_with('/') && !(*i == 0 || same_text(t, objective))
        })
        .map(|(_, t)| crate::util::truncate(t.trim(), REQUEST_CHARS))
        .collect();
    if v.len() > LATER_REQUESTS_MAX {
        v.drain(..v.len() - LATER_REQUESTS_MAX);
    }
    v
}

pub fn text(i: &Input) -> String {
    let mut out = trf!(
        "# 前のセッションからの引き継ぎ（タスク「{}」）\n\n前のセッション（{}）の会話が長くなったため、新しいセッションで続けます。作業フォルダと変更はそのままです。\n",
        "# Handoff from the previous session (task “{}”)\n\nThe previous session ({}) grew long, so the work continues in a new session. The working folder and its changes are unchanged.\n",
        i.task_title.trim(),
        i.session_label.trim()
    );
    if let Some(b) = i.branch.as_deref().filter(|b| !b.is_empty()) {
        out.push_str(&trf!("ブランチ: {b}\n", "Branch: {b}\n"));
    }
    let objective = i.objective.trim();
    if !objective.is_empty() {
        out.push_str(&trf!(
            "\n## 依頼\n\n{objective}\n",
            "\n## Request\n\n{objective}\n"
        ));
    }
    let later = later_requests(objective, &i.user_turns);
    if !later.is_empty() {
        out.push_str(tr!(
            "\n## 途中の指示（古い順）\n\n",
            "\n## Instructions given along the way (oldest first)\n\n"
        ));
        for r in later {
            out.push_str(&format!("- {}\n", r.replace('\n', "\n  ")));
        }
    }
    if let Some(r) = i
        .last_reply
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        out.push_str(&trf!(
            "\n## 前のセッションの最後の返答\n\n{}\n",
            "\n## The previous session's last reply\n\n{}\n",
            crate::util::truncate(r, REPLY_CHARS)
        ));
    }
    if !i.changed_files.is_empty() {
        out.push_str(&trf!(
            "\n## 変更したファイル（{}件）\n\n",
            "\n## Changed files ({})\n\n",
            i.changed_files.len()
        ));
        for f in i.changed_files.iter().take(FILES_MAX) {
            out.push_str(&format!("- {f}\n"));
        }
        if i.changed_files.len() > FILES_MAX {
            out.push_str(&trf!(
                "- ほか{}件\n",
                "- {} more\n",
                i.changed_files.len() - FILES_MAX
            ));
        }
    }
    out.push_str(tr!(
        "\n続きから進めてください。細かい変更は git diff で確認できます。\n",
        "\nPlease continue from here. Check git diff for the details of the changes.\n"
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_requests_skip_first_slash_and_keep_last_five() {
        let turns: Vec<String> = [
            "直して",
            "/compact",
            "テストも",
            "  ",
            "a",
            "b",
            "c",
            "d",
            "e",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            later_requests("直して", &turns),
            vec!["a", "b", "c", "d", "e"]
        );
        let turns: Vec<String> = vec!["最初".into(), "直して".into(), "次".into()];
        // 依頼文と同じ発言は途中の指示に入れない
        assert_eq!(later_requests("直して", &turns), vec!["次"]);
    }

    #[test]
    fn text_lists_facts_in_order() {
        let t = yoke_i18n::with_lang(yoke_i18n::Lang::Ja, || {
            text(&Input {
                task_title: "ログイン".into(),
                objective: "セッション切れを直す".into(),
                session_label: "実装".into(),
                branch: Some("fix/login".into()),
                user_turns: vec!["セッション切れを直す".into(), "テストも足して".into()],
                last_reply: Some("直しました".into()),
                changed_files: (0..52).map(|i| format!("src/f{i}.rs")).collect(),
            })
        });
        let pos = |s: &str| t.find(s).unwrap_or_else(|| panic!("{s} not in {t}"));
        assert!(
            pos("# 前のセッションからの引き継ぎ（タスク「ログイン」）")
                < pos("ブランチ: fix/login")
        );
        assert!(pos("## 依頼") < pos("## 途中の指示"));
        assert!(pos("- テストも足して") < pos("## 前のセッションの最後の返答"));
        assert!(pos("直しました") < pos("## 変更したファイル（52件）"));
        assert!(t.contains("- src/f49.rs\n- ほか2件"));
        assert!(!t.contains("src/f50.rs"));
    }

    #[test]
    fn empty_parts_are_left_out() {
        let t = text(&Input {
            task_title: "t".into(),
            session_label: "s".into(),
            ..Default::default()
        });
        assert!(!t.contains("##"));
    }
}
