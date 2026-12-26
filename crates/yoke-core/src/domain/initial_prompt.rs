//! 起動時の最初のメッセージ（DEC-20261126-request-as-first-message）。タスクの依頼文を、CLIの位置引数（`--` の後）として渡す。
//! PTYへのキー入力ではないため、CLIの起動画面・信頼確認と競合しない（受け取るタイミングはCLIが決める）。
//! 送るかどうかの判定だけを行い、DB・プロセスには触れない。

use super::types::{Capabilities, Tri};
use yoke_i18n::{tr, trf};

/// 送る本文：CRLFをLFにし、改行・タブ以外の制御文字（エスケープシーケンスの開始等）を除き、前後の空白を除く。
pub fn clean_text(s: &str) -> String {
    let kept: String = s
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect();
    kept.trim().to_string()
}

pub struct Input<'a> {
    /// 起動ダイアログで「依頼文を最初のメッセージとして送る」を選んだか
    pub requested: bool,
    /// タスクの目的（DBの値）
    pub objective: &'a str,
    /// 同じ会話の再開（--resume）か
    pub resume: bool,
    pub caps: &'a Capabilities,
    /// プロファイルの追加引数
    pub extra_argv: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// この本文を送る
    Send(String),
    /// 送らない。理由はUIへ出す（送ることを選んでいなければNone）
    Skip(Option<String>),
}

pub fn decide(i: &Input) -> Decision {
    if !i.requested {
        return Decision::Skip(None);
    }
    let skip = |r: &str| Decision::Skip(Some(r.to_string()));
    if i.resume {
        return skip(tr!("同じ会話の再開です", "resuming the same conversation"));
    }
    let text = clean_text(i.objective);
    if text.is_empty() {
        return skip(tr!("依頼文が空です", "the request is empty"));
    }
    match i.caps.get("initialPrompt") {
        Some(c) if c.value == Tri::True => {}
        Some(c) => {
            return Decision::Skip(Some(c.reason.clone().unwrap_or_else(|| {
                tr!(
                    "CLIが起動時の引数での指示に対応していません",
                    "the CLI doesn't support a prompt argument at launch"
                )
                .into()
            })));
        }
        None => {
            return skip(tr!(
                "能力が未確認です（設定のCLI診断をやり直してください）",
                "the capability isn't verified (run CLI diagnostics again in Settings)"
            ));
        }
    }
    if i.extra_argv.iter().any(|a| a == "--") {
        return skip(tr!(
            "エージェントの追加の引数に -- があります",
            "the agent's additional arguments contain --"
        ));
    }
    if looks_like_subcommand(&text) {
        return skip(tr!(
            "英数字の1語だけの依頼文は、CLIのサブコマンドとして解釈されるおそれがあります",
            "a single alphanumeric word may be interpreted as a CLI subcommand"
        ));
    }
    Decision::Send(text)
}

/// 起動引数の末尾に付ける要素。`--` の後に置き、`-` で始まる本文もオプションとして読ませない。
pub fn argv(text: &str) -> [String; 2] {
    ["--".to_string(), text.to_string()]
}

/// 表示・保存用の引数（本文は出さない）。
pub fn public_label(chars: usize) -> String {
    trf!("<依頼文 {chars}文字>", "<request, {chars} characters>")
}

/// `update` のような英数字1語は、`--` の後でもサブコマンドとして扱うCLIがある（commander）。
pub fn looks_like_subcommand(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && cs.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
}

/// 圧縮の後に戻す依頼の上限（文字数。DEC-20261205-reinject-first-request）
pub const RECALL_MAX: usize = 4_000;

/// 圧縮の後に会話へ戻す文（DEC-20261205-reinject-first-request）。依頼が空なら None。長い依頼は先頭だけ
pub fn recall_text(task_title: &str, request: &str) -> Option<String> {
    let body = clean_text(request);
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    let cut = crate::util::truncate(body, RECALL_MAX);
    Some(yoke_i18n::trf!(
        "# yoke：このセッションの最初の依頼（タスク「{}」）\n\n会話は圧縮されました。次の依頼から始まった作業です。\n\n{cut}\n",
        "# yoke: this session's first request (task “{}”)\n\nThe conversation was compacted. The work started from this request.\n\n{cut}\n",
        task_title.trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::Capability;

    fn caps(v: Option<Tri>) -> Capabilities {
        let mut m = Capabilities::new();
        if let Some(v) = v {
            m.insert(
                "initialPrompt".into(),
                Capability::new(v, Some("help".to_string()), None, "t"),
            );
        }
        m
    }

    fn run(objective: &str, resume: bool, c: &Capabilities, extra: &[&str]) -> Decision {
        let extra: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        decide(&Input {
            requested: true,
            objective,
            resume,
            caps: c,
            extra_argv: &extra,
        })
    }

    #[test]
    fn sends_cleaned_objective_including_leading_dash_and_newlines() {
        let c = caps(Some(Tri::True));
        assert_eq!(
            run("  - 先頭がハイフン\r\n2行目\x1b[31m\t \n", false, &c, &[]),
            Decision::Send("- 先頭がハイフン\n2行目[31m".into())
        );
        assert_eq!(argv("-x"), ["--".to_string(), "-x".to_string()]);
        assert_eq!(public_label(12), "<依頼文 12文字>");
    }

    #[test]
    fn skips_with_reason() {
        let yes = caps(Some(Tri::True));
        let r = |d: Decision| match d {
            Decision::Skip(Some(r)) => r,
            other => panic!("{other:?}"),
        };
        assert!(r(run("調べて", true, &yes, &[])).contains("再開"));
        assert!(r(run(" \n\t", false, &yes, &[])).contains("空"));
        assert_eq!(
            r(run("調べて", false, &caps(Some(Tri::False)), &[])),
            "help"
        );
        assert!(r(run("調べて", false, &caps(None), &[])).contains("CLI診断"));
        assert!(r(run("調べて", false, &yes, &["--add-dir", "x", "--"])).contains("--"));
        for word in ["update", "doctor", "mcp", "setup-token", "v1.2"] {
            assert!(r(run(word, false, &yes, &[])).contains("1語"), "{word}");
        }
    }

    #[test]
    fn non_command_like_text_is_sent() {
        let yes = caps(Some(Tri::True));
        for t in ["update the README", "/review", "開始", "-h", "fix: login"] {
            assert_eq!(run(t, false, &yes, &[]), Decision::Send(t.into()), "{t}");
        }
    }

    #[test]
    fn not_requested_has_no_reason() {
        let d = decide(&Input {
            requested: false,
            objective: "調べて",
            resume: false,
            caps: &caps(Some(Tri::True)),
            extra_argv: &[],
        });
        assert_eq!(d, Decision::Skip(None));
    }

    #[test]
    fn recall_text_wraps_the_request_and_skips_empty() {
        assert_eq!(recall_text("t", "  \n "), None);
        let t = yoke_i18n::with_lang(yoke_i18n::Lang::Ja, || {
            recall_text("ログイン", "直して").unwrap()
        });
        assert!(t.starts_with("# yoke：このセッションの最初の依頼（タスク「ログイン」）"));
        assert!(t.trim_end().ends_with("直して"));
        let long = "あ".repeat(RECALL_MAX + 10);
        let t = recall_text("t", &long).unwrap();
        assert!(t.chars().count() < RECALL_MAX + 200);
    }
}
