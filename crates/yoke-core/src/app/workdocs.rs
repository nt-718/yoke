//! 作業の資料（DEC-20261126-new-work）：ネイティブのダイアログで選んだファイルを、テーマの `config/docs/` へコピーし、
//! 毎回渡るルール（CLAUDE.md が指すファイル）の「仕様（config/docs/）」に1行ずつ載せる。
//! rendererにはパスを渡さず、選択IDと名前だけを返す（project_pick_folder と同じ方式）。原本は変更しない。

use super::Core;
use crate::adapters::filesystem::{self, Expected};
use crate::error::{AppError, Result};
use crate::util::{display_path, new_id, sha256_hex};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use yoke_i18n::{Lang, tr, trf, with_lang};

const PICK_TTL: Duration = Duration::from_secs(3600);
const MAX_PICKS: usize = 64;
/// 1回に付けられる資料の数・1ファイルの大きさ
pub const MAX_DOCS: usize = 20;
pub const MAX_DOC_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Clone)]
pub(crate) struct PickedDoc {
    path: PathBuf,
    name: String,
    size: u64,
    at: Instant,
}

impl Core {
    /// 選んだファイルを登録する（読めない・大きすぎる・ファイルでないものは理由付きで返す）
    pub fn docs_pick(&self, paths: &[PathBuf]) -> Result<Value> {
        let mut out = vec![];
        let mut rejected = vec![];
        let mut picks = self.doc_picks.lock();
        picks.retain(|_, p| p.at.elapsed() < PICK_TTL);
        for p in paths.iter().take(MAX_DOCS) {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let meta = match std::fs::metadata(p) {
                Ok(m) if m.is_file() => m,
                _ => {
                    rejected.push(json!({ "name": name, "reason": tr!("ファイルではありません", "Not a file") }));
                    continue;
                }
            };
            if meta.len() > MAX_DOC_BYTES {
                rejected.push(
                    json!({ "name": name, "reason": tr!("20MBを超えています", "exceeds 20 MB") }),
                );
                continue;
            }
            if picks.len() >= MAX_PICKS {
                let oldest = picks
                    .iter()
                    .min_by_key(|(_, d)| d.at)
                    .map(|(k, _)| k.clone());
                if let Some(k) = oldest {
                    picks.remove(&k);
                }
            }
            let id = new_id("doc");
            picks.insert(
                id.clone(),
                PickedDoc {
                    path: p.clone(),
                    name: name.clone(),
                    size: meta.len(),
                    at: Instant::now(),
                },
            );
            out.push(json!({ "pickId": id, "name": name, "size": meta.len(), "displayPath": display_path(p) }));
        }
        if paths.len() > MAX_DOCS {
            rejected.push(json!({ "name": trf!("ほか{}件", "{} more", paths.len() - MAX_DOCS), "reason": trf!("{MAX_DOCS}件までです", "up to {MAX_DOCS}") }));
        }
        Ok(json!({ "docs": out, "rejected": rejected }))
    }

    /// テーマの `config/docs/` へ資料をコピーし、ルールの「仕様」に載せる
    pub fn unit_attach_docs(&self, unit_id: &str, pick_ids: &[String]) -> Result<Value> {
        if pick_ids.len() > MAX_DOCS {
            return Err(AppError::validation(trf!(
                "資料は{MAX_DOCS}件までです",
                "Up to {MAX_DOCS} documents"
            )));
        }
        let (slug, root): (String, String) = self.db.with(|c| {
            c.query_row(
                "SELECT slug, canonical_path FROM workspace_units WHERE id=?1 AND removed_at IS NULL",
                [unit_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| AppError::not_found(tr!("作業フォルダが見つかりません", "Working folder not found")))
        })?;
        let root = PathBuf::from(root);
        let docs_dir = root.join("config").join("docs");
        std::fs::create_dir_all(&docs_dir)?;
        let picked: Vec<PickedDoc> = {
            let picks = self.doc_picks.lock();
            pick_ids
                .iter()
                .map(|id| {
                    picks.get(id).cloned().ok_or_else(|| {
                        AppError::not_found(tr!(
                            "選んだ資料の有効期限が切れました。もう一度選んでください",
                            "The chosen documents expired. Choose them again"
                        ))
                    })
                })
                .collect::<Result<_>>()?
        };
        let mut copied: Vec<String> = vec![];
        let mut warnings: Vec<String> = vec![];
        for d in &picked {
            let dest = unique_name(&docs_dir, &d.name);
            match std::fs::copy(&d.path, &dest) {
                Ok(_) => copied.push(format!(
                    "config/docs/{}",
                    dest.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                )),
                Err(e) => warnings.push(trf!(
                    "{} をコピーできませんでした: {e}",
                    "Couldn't copy {}: {e}",
                    d.name
                )),
            }
        }
        if !copied.is_empty() {
            let rule = root.join(format!("config/.cursor/rules/workspace/{slug}.mdc"));
            if let Err(e) = add_docs_to_rule(&rule, &copied) {
                warnings.push(trf!(
                    "ルールに資料を載せられませんでした（config/docs/ にはコピー済み）: {e}",
                    "Couldn't list the documents in the rule (already copied to config/docs/): {e}"
                ));
            }
        }
        {
            let mut picks = self.doc_picks.lock();
            for id in pick_ids {
                picks.remove(id);
            }
        }
        let total: u64 = picked.iter().map(|d| d.size).sum();
        Ok(json!({ "copied": copied, "warnings": warnings, "bytes": total }))
    }
}

/// 同名のファイルがあれば「名前-2.拡張子」のように番号を付ける
pub(crate) fn unique_name(dir: &Path, name: &str) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let safe = if safe.trim().is_empty() || safe == "." || safe == ".." {
        "doc".to_string()
    } else {
        safe
    };
    let first = dir.join(&safe);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match safe.rfind('.') {
        Some(i) if i > 0 => (&safe[..i], &safe[i..]),
        _ => (safe.as_str(), ""),
    };
    (2..1000)
        .map(|n| dir.join(format!("{stem}-{n}{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// ルールの「仕様（config/docs/）」の節へ1行ずつ追記する（hashを確かめて原子的に保存）
pub(crate) fn add_docs_to_rule(rule: &Path, rels: &[String]) -> std::result::Result<(), String> {
    let text = std::fs::read_to_string(rule).map_err(|e| e.to_string())?;
    let next = docs_section_with(&text, rels);
    filesystem::atomic_write(
        rule,
        next.as_bytes(),
        &Expected::Hash(sha256_hex(text.as_bytes())),
    )
    .map(|_| ())
    .map_err(|e| format!("{e:?}"))
}

fn none_yet() -> &'static str {
    tr!("- （まだありません）", "- (none yet)")
}

fn docs_heading() -> &'static str {
    tr!("## 仕様（config/docs/）", "## Specs (config/docs/)")
}

/// ルールが書かれている言語（見出しか記入例で判断する）。どちらもなければアプリの言語
fn rule_lang(text: &str) -> Lang {
    [Lang::Ja, Lang::En]
        .into_iter()
        .find(|l| {
            with_lang(*l, || {
                text.contains(docs_heading()) || text.contains(none_yet())
            })
        })
        .unwrap_or_else(yoke_i18n::lang)
}

/// 純粋な文字列の更新：「（まだありません）」を置き換え、なければ節の末尾（＝ファイル末尾）へ足す。
/// 作成済みのルールは、アプリの言語を変えた後も、書かれている言語で追記する（見出しを二重に作らない。DEC-20261130-english-support）
pub fn docs_section_with(text: &str, rels: &[String]) -> String {
    with_lang(rule_lang(text), || docs_section_in_lang(text, rels))
}

fn docs_section_in_lang(text: &str, rels: &[String]) -> String {
    let lines: Vec<String> = rels
        .iter()
        .filter(|r| !text.contains(&format!("`{r}`")))
        .map(|r| {
            trf!(
                "- `{r}`（作業の資料。必要なときに読む）",
                "- `{r}` (document for this work; read when needed)"
            )
        })
        .collect();
    if lines.is_empty() {
        return text.to_string();
    }
    let block = lines.join("\n");
    if text.contains(none_yet()) {
        return text.replacen(none_yet(), &block, 1);
    }
    let mut out = text.trim_end().to_string();
    if !out.contains(docs_heading()) {
        out.push_str(&format!("\n\n{}\n", docs_heading()));
    }
    out.push('\n');
    out.push_str(&block);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docs_replace_placeholder_and_append_without_duplicates() {
        let base = "# テーマ\n\n## 仕様（config/docs/）\n\n説明\n\n- （まだありません）\n";
        let one = docs_section_with(base, &["config/docs/spec.md".into()]);
        assert!(!one.contains("まだありません"));
        assert!(one.contains("- `config/docs/spec.md`"));
        let two = docs_section_with(
            &one,
            &["config/docs/spec.md".into(), "config/docs/api.pdf".into()],
        );
        assert_eq!(two.matches("config/docs/spec.md").count(), 1);
        assert!(two.trim_end().ends_with("（作業の資料。必要なときに読む）"));
        assert!(two.contains("`config/docs/api.pdf`"));
    }

    #[test]
    fn docs_section_is_added_when_missing() {
        let t = docs_section_with("# 独自のルール\n", &["config/docs/a.md".into()]);
        assert!(t.contains("## 仕様（config/docs/）\n\n- `config/docs/a.md`"));
    }

    #[test]
    fn docs_are_appended_in_the_language_of_the_rule() {
        use crate::domain::workspace_unit::rule_text;
        let rows = [("web".to_string(), "acme/web".to_string(), "`x`".to_string())];
        for written in [Lang::Ja, Lang::En] {
            let rule = with_lang(written, || rule_text("x", &rows, "`/dev/main/...`"));
            for app in [Lang::Ja, Lang::En] {
                let t = with_lang(app, || {
                    let one = docs_section_with(&rule, &["config/docs/a.md".into()]);
                    docs_section_with(&one, &["config/docs/b.md".into()])
                });
                assert_eq!(
                    t.matches("config/docs/)").count() + t.matches("config/docs/）").count(),
                    1,
                    "{t}"
                );
                assert_eq!(t.contains("作業の資料"), written == Lang::Ja, "{t}");
                assert_eq!(
                    t.contains("document for this work"),
                    written == Lang::En,
                    "{t}"
                );
                assert!(!t.contains("まだありません") && !t.contains("none yet"));
            }
        }
        // 見出しのない自分のルールには、アプリの言語で足す
        let t = with_lang(Lang::En, || {
            docs_section_with("# Mine\n", &["config/docs/a.md".into()])
        });
        assert!(
            t.contains("## Specs (config/docs/)\n\n- `config/docs/a.md`"),
            "{t}"
        );
    }

    #[test]
    fn unique_names_do_not_overwrite() {
        let dir = std::env::temp_dir().join(format!("yoke-docs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("spec.md"), "x").unwrap();
        assert_eq!(unique_name(&dir, "spec.md"), dir.join("spec-2.md"));
        assert_eq!(unique_name(&dir, "../evil"), dir.join(".._evil"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
