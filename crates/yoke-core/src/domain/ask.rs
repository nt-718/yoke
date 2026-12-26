//! 人に決めてもらうこと（DEC-20261226-hand-off）。承認を求める工程の担当が、結果と一緒に出す。純粋関数。
//!
//! 画面・通知・アシスタントは、この1つの形から出す。おすすめと引き換えを先に見せ、開くものをそろえておく。

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use yoke_i18n::{tr, trf};

const TITLE_MAX: usize = 120;
const TEXT_MAX: usize = 600;
const QUESTIONS_MAX: usize = 5;
const OPTIONS_MAX: usize = 5;
const OPTION_MAX: usize = 80;
const OPEN_MAX: usize = 8;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Ask {
    /// 決めてほしいこと（1文の問い）
    pub title: String,
    pub recommend: String,
    pub why: String,
    /// おすすめを選ぶと失うもの・増える手間
    pub tradeoff: String,
    /// まだ確かめていないこと
    pub unverified: Vec<String>,
    pub questions: Vec<Question>,
    pub open: Vec<OpenItem>,
}

/// あわせて決めること。選ぶだけで答えられる形にする
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Question {
    pub text: String,
    pub note: String,
    pub options: Vec<String>,
    /// おすすめの選択肢（options の1つと同じ文字）。人の好みを聞くだけなら空
    pub recommended: String,
}

/// 見てもらうもの。作業場所の中の相対パス
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct OpenItem {
    pub label: String,
    pub path: String,
}

fn too_long(name: &str, s: &str, max: usize) -> Option<String> {
    (s.chars().count() > max).then(|| {
        trf!(
            "{name} は{max}文字までです",
            "{name} can be up to {max} characters"
        )
    })
}

impl Ask {
    pub fn is_empty(&self) -> bool {
        self.title.trim().is_empty()
    }

    /// 人に見せられる形か。直すところを1つ返す
    pub fn problem(&self) -> Option<String> {
        if self.is_empty() {
            return Some(
                tr!(
                    "ask.title に、決めてほしいことを1文の問いで書いてください",
                    "Write what you need decided as a one-sentence question in ask.title"
                )
                .into(),
            );
        }
        let texts = [
            ("ask.title", &self.title, TITLE_MAX),
            ("ask.recommend", &self.recommend, TEXT_MAX),
            ("ask.why", &self.why, TEXT_MAX),
            ("ask.tradeoff", &self.tradeoff, TEXT_MAX),
        ];
        if let Some(p) = texts.iter().find_map(|(n, s, m)| too_long(n, s, *m)) {
            return Some(p);
        }
        if let Some(p) = self
            .unverified
            .iter()
            .find_map(|s| too_long("ask.unverified", s, TEXT_MAX))
        {
            return Some(p);
        }
        if self.questions.len() > QUESTIONS_MAX || self.open.len() > OPEN_MAX {
            return Some(trf!(
                "ask.questions は{QUESTIONS_MAX}件、ask.open は{OPEN_MAX}件までです。自分で決められることは決めて、summary に書いてください",
                "Keep ask.questions to {QUESTIONS_MAX} and ask.open to {OPEN_MAX}. Decide what you can yourself and note it in summary"
            ));
        }
        self.questions
            .iter()
            .find_map(Question::problem)
            .or_else(|| {
                self.open
                    .iter()
                    .any(|o| o.label.trim().is_empty() || o.path.trim().is_empty())
                    .then(|| {
                        tr!(
                            "ask.open には label と path を書いてください",
                            "Give each ask.open item a label and a path"
                        )
                        .into()
                    })
            })
    }

    /// 人の返事を、次の担当へそのまま渡せる行にする。`choices` は質問ごとの選択肢の番号。
    /// 答えのない質問があれば、その問いを Err で返す（`complete` のときだけ）
    pub fn reply(
        &self,
        choices: &[Option<usize>],
        note: &str,
        complete: bool,
    ) -> Result<Vec<String>, String> {
        let mut out = vec![];
        for (i, q) in self.questions.iter().enumerate() {
            match choices
                .get(i)
                .copied()
                .flatten()
                .and_then(|n| q.options.get(n))
            {
                Some(a) => out.push(format!("{} → {a}", q.text)),
                None if complete => return Err(q.text.clone()),
                None => {}
            }
        }
        if !note.trim().is_empty() {
            out.push(note.trim().to_string());
        }
        Ok(out)
    }
}

impl Question {
    fn problem(&self) -> Option<String> {
        if self.text.trim().is_empty() {
            return Some(
                tr!(
                    "ask.questions の text が空です",
                    "ask.questions has an empty text"
                )
                .into(),
            );
        }
        let distinct: BTreeSet<&str> = self.options.iter().map(|s| s.trim()).collect();
        if !(2..=OPTIONS_MAX).contains(&self.options.len())
            || distinct.len() != self.options.len()
            || distinct.contains("")
        {
            return Some(trf!(
                "「{}」の options は、違う言葉で2〜{OPTIONS_MAX}個書いてください",
                "Give “{}” 2 to {OPTIONS_MAX} distinct options",
                self.text
            ));
        }
        if !self.recommended.is_empty() && !self.options.contains(&self.recommended) {
            return Some(trf!(
                "「{}」の recommended は、options の1つと同じ文字にしてください",
                "recommended for “{}” must match one of its options",
                self.text
            ));
        }
        too_long("ask.questions.text", &self.text, TEXT_MAX)
            .or_else(|| too_long("ask.questions.note", &self.note, TEXT_MAX))
            .or_else(|| {
                self.options
                    .iter()
                    .find_map(|o| too_long("ask.questions.options", o, OPTION_MAX))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask() -> Ask {
        serde_json::from_value(serde_json::json!({
            "title": "案Aで進めてよいですか",
            "recommend": "案A",
            "questions": [
                { "text": "2クリックでもよいですか", "options": ["よい", "1クリックのまま"], "recommended": "よい" },
                { "text": "説明文はいつも見せますか", "options": ["見せる", "見せない"] }
            ],
            "open": [{ "label": "デモ", "path": "demo/index.html" }]
        }))
        .unwrap()
    }

    #[test]
    fn asks_need_a_title_and_answerable_questions() {
        assert_eq!(ask().problem(), None);
        assert!(Ask::default().problem().unwrap().contains("ask.title"));
        let mut a = ask();
        a.questions[0].recommended = "だめ".into();
        assert!(a.problem().unwrap().contains("recommended"));
        let mut a = ask();
        a.questions[1].options = vec!["同じ".into(), "同じ".into()];
        assert!(a.problem().unwrap().contains("options"));
        let mut a = ask();
        a.title = "あ".repeat(TITLE_MAX + 1);
        assert!(a.problem().is_some());
        let mut a = ask();
        a.questions = vec![a.questions[0].clone(); QUESTIONS_MAX + 1];
        assert!(a.problem().is_some());
    }

    #[test]
    fn unknown_fields_are_reported_instead_of_dropped() {
        let e = serde_json::from_value::<Ask>(serde_json::json!({ "title": "?", "reason": "x" }));
        assert!(e.unwrap_err().to_string().contains("reason"));
    }

    #[test]
    fn replies_carry_the_words_the_person_chose() {
        let a = ask();
        assert_eq!(
            a.reply(&[Some(0), Some(1)], " 余白を広く ", true).unwrap(),
            [
                "2クリックでもよいですか → よい",
                "説明文はいつも見せますか → 見せない",
                "余白を広く"
            ]
        );
        assert_eq!(
            a.reply(&[Some(0)], "", true).unwrap_err(),
            "説明文はいつも見せますか"
        );
        assert_eq!(a.reply(&[None, Some(9)], "直す", false).unwrap(), ["直す"]);
    }
}
