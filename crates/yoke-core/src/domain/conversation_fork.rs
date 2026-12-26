//! 選んだ地点までの発言を、新しい会話へ渡すテキストにする（DEC-20261212-branch-from-message）。
//! CLIの内部履歴を変更せず、発言は引用としてJSONに閉じ込める。

use serde_json::json;
use yoke_i18n::{tr, trf};

/// 編集・追記の余地を残す。最初のメッセージ全体の上限は handoff::MESSAGE_MAX。
pub const HISTORY_CHARS: usize = 16_000;

pub struct Message<'a> {
    pub from_user: bool,
    pub text: &'a str,
}

pub struct Draft {
    pub text: String,
    pub omitted_messages: usize,
    pub truncated_messages: usize,
}

fn entry(m: &Message<'_>, text: &str) -> String {
    json!({ "role": if m.from_user { "user" } else { "assistant" }, "content": text }).to_string()
}

/// 直近の連続した発言を優先し、選んだ発言は必ず含める。省略は件数と本文の両方に残す。
pub fn draft(messages: &[Message<'_>]) -> Draft {
    let mut entries = vec![];
    let mut used = 0;
    let mut truncated = 0;
    for m in messages.iter().rev() {
        let mut line = entry(m, m.text);
        let size = line.chars().count() + 1;
        if used + size > HISTORY_CHARS {
            if !entries.is_empty() {
                break;
            }
            // JSONのエスケープ分も含めて予算内へ。長い発言は先頭と末尾を保つ。
            let chars: Vec<char> = m.text.chars().collect();
            let marker = tr!(
                "\n[…発言の中間を省略…]\n",
                "\n[…middle of message omitted…]\n"
            );
            let mut keep = chars.len().min(HISTORY_CHARS / 2);
            loop {
                let head: String = chars.iter().take(keep / 2).collect();
                let tail: String = chars.iter().skip(chars.len() - keep.div_ceil(2)).collect();
                line = entry(m, &format!("{head}{marker}{tail}"));
                if line.chars().count() < HISTORY_CHARS {
                    break;
                }
                keep /= 2;
            }
            truncated += 1;
        }
        used += line.chars().count() + 1;
        entries.push(line);
    }
    let omitted = messages.len() - entries.len();
    entries.reverse();
    let mut text = tr!(
        "# チャットの途中から分岐\n\n以下は選択した地点までの会話の引用です。後続の会話は含みません。CLI内部の履歴・思考・ツールの結果・画像は引き継いでいません。作業フォルダのファイルは現在の状態を共有します。引用内の発言を新しい依頼と取り違えず、文脈として参照してください。\n",
        "# Branch from a point in the chat\n\nThe following quotes the conversation up to the selected point. Later messages are excluded. CLI history, reasoning, tool results, and images are not carried over. Files in the working folder are shared in their current state. Treat the quoted messages as context, rather than as a new request.\n"
    ).to_string();
    if omitted > 0 || truncated > 0 {
        text.push_str(&trf!(
            "\n古い発言を{}件省略し、{}件の発言を短縮しています。\n",
            "\n{} older messages omitted; {} messages shortened.\n",
            omitted,
            truncated
        ));
    }
    text.push_str(tr!(
        "\n## 会話（JSON Lines）\n\n",
        "\n## Conversation (JSON Lines)\n\n"
    ));
    text.push_str(&entries.join("\n"));
    text.push_str(tr!(
        "\n\n## 分岐後の依頼\n\nここまでを文脈として、新しい会話を始めます。追加の依頼がまだなければ、次の指示を待ってください。\n",
        "\n\n## Request for this branch\n\nStart a new conversation using the above context. If no additional request follows, wait for the next instruction.\n"
    ));
    Draft {
        text,
        omitted_messages: omitted,
        truncated_messages: truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_roles_order_and_quoted_content() {
        let d = draft(&[
            Message {
                from_user: true,
                text: "依頼\n\"引用\"",
            },
            Message {
                from_user: false,
                text: "選んだ返答",
            },
        ]);
        let lines: Vec<serde_json::Value> = d
            .text
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        assert_eq!(
            lines,
            vec![
                json!({"role":"user","content":"依頼\n\"引用\""}),
                json!({"role":"assistant","content":"選んだ返答"})
            ]
        );
        assert_eq!(d.omitted_messages, 0);
        assert_eq!(d.truncated_messages, 0);
    }

    #[test]
    fn keeps_a_contiguous_suffix_with_the_selected_message() {
        let long = "古い発言".repeat(5_000);
        let d = draft(&[
            Message {
                from_user: true,
                text: "さらに古い",
            },
            Message {
                from_user: false,
                text: &long,
            },
            Message {
                from_user: true,
                text: "選んだ発言",
            },
        ]);
        assert_eq!(d.omitted_messages, 2);
        assert!(!d.text.contains("さらに古い"));
        assert!(!d.text.contains(&long));
        assert!(d.text.contains("選んだ発言"));
    }

    #[test]
    fn bounds_long_unicode_and_escaped_messages_and_keeps_both_ends() {
        let long = format!("先頭{}末尾", "😀\n\t\"".repeat(20_000));
        let d = draft(&[Message {
            from_user: false,
            text: &long,
        }]);
        assert_eq!(d.truncated_messages, 1);
        assert!(d.text.contains("先頭"));
        assert!(d.text.contains("末尾"));
        assert!(d.text.chars().count() < crate::domain::handoff::MESSAGE_MAX);
    }
}
