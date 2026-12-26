//! 最初から入れておくスキル（DEC-20261226-default-doc-skill）。中身は `assets/` のファイルで、日英で同じ構成にする。
//!
//! - 一度も直していないものは、ここの中身に合わせて入れ替わる（`Core::sync_default_skills`）。
//! - `id` は保存先の行を見分ける固定の値。変えると、同じものがもう1つ入る。

use yoke_i18n::Lang;

/// スキルのフォルダからの相対パスと中身
pub type File = (&'static str, &'static str);

pub struct Preset {
    pub id: &'static str,
    pub files: &'static [File],
}

macro_rules! doc_writing {
    ($dir:literal) => {
        doc_writing!(@files $dir,
            "SKILL.md",
            "references/commit-message.md",
            "references/decision-record.md",
            "references/design-doc.md",
            "references/incident.md",
            "references/issue.md",
            "references/progress.md",
            "references/pull-request.md",
            "references/readme.md",
            "references/review-comment.md",
            "references/runbook.md",
            "templates/commit-message.txt",
            "templates/decision-record.md",
            "templates/design-doc.md",
            "templates/incident-update.md",
            "templates/issue-bug.md",
            "templates/issue-task.md",
            "templates/postmortem.md",
            "templates/progress.md",
            "templates/pull-request.md",
            "templates/readme.md",
            "templates/review-comment.md",
            "templates/review-question.md",
            "templates/review-reply.md",
            "templates/review-summary.md",
            "templates/runbook.md",
        )
    };
    (@files $dir:literal, $($file:literal,)+) => {
        &[
            $(($file, include_str!(concat!("../../assets/", $dir, "/", $file))),)+
            // 下書きの検査は日英で共通（出力の言語は下書きに合わせる）
            (
                "scripts/check_draft.py",
                include_str!("../../assets/doc-writing-skill/scripts/check_draft.py"),
            ),
        ]
    };
}

const DOC_WRITING_JA: &[File] = doc_writing!("doc-writing-skill");
const DOC_WRITING_EN: &[File] = doc_writing!("doc-writing-skill.en");

/// アプリの言語のスキル
pub fn presets() -> Vec<Preset> {
    vec![Preset {
        id: "skl_default_doc_writing",
        files: match yoke_i18n::lang() {
            Lang::Ja => DOC_WRITING_JA,
            Lang::En => DOC_WRITING_EN,
        },
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::skill_check::{self, BundleFile};
    use std::collections::BTreeSet;
    use std::path::Path;

    fn assets(dir: &str) -> BTreeSet<String> {
        fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    if p.file_name().is_some_and(|n| n != "__pycache__") {
                        walk(root, &p, out);
                    }
                } else if p.file_name().is_some_and(|n| n != ".DS_Store") {
                    out.insert(p.strip_prefix(root).unwrap().to_string_lossy().into());
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(dir);
        let mut out = BTreeSet::new();
        walk(&root, &root, &mut out);
        out
    }

    #[test]
    fn bundles_include_every_asset_and_pass_the_check() {
        let names = |files: &[File]| -> BTreeSet<String> {
            files.iter().map(|(n, _)| (*n).to_string()).collect()
        };
        // assets に足したファイルの入れ忘れと、日英の構成のずれを見つける
        assert_eq!(names(DOC_WRITING_JA), assets("doc-writing-skill"));
        let mut en = assets("doc-writing-skill.en");
        en.insert("scripts/check_draft.py".into());
        assert_eq!(names(DOC_WRITING_EN), en);

        for files in [DOC_WRITING_JA, DOC_WRITING_EN] {
            let bundle: Vec<BundleFile> = files
                .iter()
                .map(|(n, text)| BundleFile {
                    rel_path: (*n).into(),
                    size: text.len() as u64,
                    is_symlink: false,
                    escapes_root: false,
                    executable: false,
                })
                .collect();
            let c = skill_check::check_skill("doc-writing", files[0].1, &bundle);
            assert_eq!(c.name.as_deref(), Some("doc-writing"));
            let v = serde_json::to_value(&c).unwrap();
            for d in v["diagnostics"].as_array().unwrap() {
                assert_eq!(d["severity"], "info", "{d}");
            }
        }
    }

    /// 見出しは日英とも英語でそろえる。片方だけ直したら落ちる
    #[test]
    fn templates_have_the_same_headings_in_both_languages() {
        let headings = |text: &str| -> Vec<String> {
            text.lines()
                .filter(|l| l.starts_with('#') && !l.contains("# <"))
                .map(|l| l.split(" <!--").next().unwrap().to_string())
                .collect()
        };
        for ((name, ja), (_, en)) in DOC_WRITING_JA.iter().zip(DOC_WRITING_EN) {
            if name.starts_with("templates/") {
                assert_eq!(headings(ja), headings(en), "{name}");
                assert_eq!(
                    ja.matches("<!--").count(),
                    en.matches("<!--").count(),
                    "{name}"
                );
            }
        }
    }
}
