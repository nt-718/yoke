//! 最初から入れておくルール（DEC-20261226-default-doc-rules）。開発文書の書き方を、書くものごとに1件ずつ持つ。純粋関数。
//!
//! - 中身は `assets/doc-rules/*.md`。日本語だけで、表示言語では変えない。先頭の `title`・`use_when` が題名と「使う場面」になる。
//! - 本文の末尾に共通の決まり（`common.md`）を足し、1件だけ読んでも足りるようにする。
//! - 一度も直していないものは、ここの中身に合わせて入れ替わる（`Core::sync_default_rules`）。

/// 最初から入れておくルールの ID の先頭
pub const ID_PREFIX: &str = "kn_default_doc_";
pub const TAG: &str = "文書の書き方"; // i18n-ignore ルールと同じく日本語だけ

const COMMON: &str = include_str!("../../assets/doc-rules/common.md");

macro_rules! file {
    ($id:literal, $file:literal) => {
        (
            concat!("kn_default_doc_", $id),
            include_str!(concat!("../../assets/doc-rules/", $file, ".md")),
        )
    };
}

/// ID は保存先の行を見分ける固定の値。変えると、同じものがもう1つ入る。
/// 末尾の6文字がセッションでのスキル名（`knowledge-review` など）になる（`knowledge_layers::skill_name`）。
const FILES: [(&str, &str); 10] = [
    file!("openpr", "pull-request"),
    file!("review", "review-comment"),
    file!("issues", "issue"),
    file!("commit", "commit-message"),
    file!("adr", "decision-record"),
    file!("readme", "readme"),
    file!("manual", "runbook"),
    file!("design", "design-doc"),
    file!("outage", "incident"),
    file!("status", "progress"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub id: &'static str,
    pub title: &'static str,
    /// AI が本文を読むか決める「使う場面」
    pub use_when: &'static str,
    pub body: String,
}

pub fn presets() -> Vec<Preset> {
    FILES
        .iter()
        .filter_map(|(id, text)| {
            let (head, body) = text.strip_prefix("---\n")?.split_once("\n---\n")?;
            let field = |key: &str| {
                head.lines()
                    .find_map(|l| l.strip_prefix(key)?.strip_prefix(": "))
            };
            Some(Preset {
                id,
                title: field("title")?,
                use_when: field("use_when")?,
                body: format!("{}\n{COMMON}", body.trim_start()),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::knowledge_layers as layers;
    use std::collections::BTreeSet;

    #[test]
    fn rules_are_complete_and_stand_alone() {
        let ps = presets();
        assert_eq!(ps.len(), FILES.len(), "先頭の title・use_when が読めない");
        let mut names = BTreeSet::new();
        let mut templates = 0;
        for p in &ps {
            assert!(p.id.starts_with(ID_PREFIX), "{}", p.id);
            assert_eq!(
                layers::normalize_use_when(p.use_when).as_deref(),
                Some(p.use_when),
                "{}",
                p.id
            );
            // 本文だけで読めること。別のファイルや検査スクリプトを指さない
            for gone in ["](../", "](references/", "](templates/", "check_draft"] {
                assert!(!p.body.contains(gone), "{}: {gone}", p.id);
            }
            assert!(p.body.ends_with(COMMON));
            // テンプレートは4つのバッククォートで囲む（中にコードブロックがあるため）
            let fences = p.body.lines().filter(|l| l.starts_with("````")).count();
            assert!(fences > 0 && fences % 2 == 0, "{}", p.id);
            templates += fences / 2;
            names.insert(layers::skill_name(p.id, p.title));
        }
        assert_eq!(templates, 15);
        assert_eq!(names.len(), ps.len(), "セッションのスキル名が重ならない");
        assert!(names.contains("knowledge-review"), "{names:?}");
        // assets に足したファイルの入れ忘れ
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/doc-rules");
        let files = std::fs::read_dir(dir)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().extension() == Some("md".as_ref()))
            .count();
        assert_eq!(files, FILES.len() + 1);
    }
}
