//! プロジェクトの「ファイル」タブ（DEC-20261129-project-files-tab）：設定されている場所（基準フォルダ・リポジトリ・CLIの指示や設定）と、
//! その中のフォルダの一覧。名前だけを返し、中身は file_view（対象の種類だけ）とユーザーのエディタで見る。

use super::Core;
use crate::adapters::{claude, codex};
use crate::error::{AppError, Result};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use yoke_i18n::tr;

/// 1つのフォルダで返す項目の上限
const ENTRY_LIMIT: usize = 2000;
const HIDDEN: [&str; 2] = [".git", ".DS_Store"];

/// "repo:<プロジェクトID>/<リポジトリ名>" を分ける（リポジトリ名は / を含むことがある）
pub(crate) fn split_repo_target(id: &str) -> Option<(&str, &str)> {
    id.split_once('/')
        .filter(|(p, l)| !p.is_empty() && !l.is_empty())
}

/// a から見た b の相対パス（同じなら空文字）。外なら None。
fn relative(a: &Path, b: &Path) -> Option<String> {
    b.strip_prefix(a).ok()?.to_str().map(str::to_string)
}

impl Core {
    /// 登録済みのリポジトリのフォルダ。
    pub(crate) fn project_repo_path(&self, id: &str) -> Result<PathBuf> {
        let (pid, label) = split_repo_target(id).ok_or_else(|| {
            AppError::validation(tr!("リポジトリの指定が不正です", "Invalid repository"))
        })?;
        self.project_folder_exists(pid)?;
        self.project_repo_rows(pid)?
            .into_iter()
            .find(|r| r.label == label)
            .map(|r| r.path)
            .ok_or_else(|| {
                AppError::not_found(tr!("リポジトリが見つかりません", "Repository not found"))
            })
    }

    fn project_folder_exists(&self, pid: &str) -> Result<()> {
        self.db.with(|c| {
            c.query_row(
                "SELECT 1 FROM projects WHERE id=?1 AND unregistered_at IS NULL",
                [pid],
                |_| Ok(()),
            )
            .map_err(|_| {
                AppError::not_found(tr!("プロジェクトが見つかりません", "Project not found"))
            })
        })
    }

    /// ファイルのパスの起点（Gitならリポジトリ直下、そうでなければそのフォルダ）。実体のパス。
    pub(crate) fn file_root(&self, base: &Path) -> PathBuf {
        let root = self
            .git
            .as_ref()
            .and_then(|g| g.toplevel(base))
            .unwrap_or_else(|| base.to_path_buf());
        std::fs::canonicalize(&root).unwrap_or(root)
    }

    /// 設定されている場所：基準フォルダと各リポジトリ、その直下のCLIの指示・設定。
    pub fn project_places(&self, id: &str) -> Result<Value> {
        self.project_folder_exists(id)?;
        let base: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT canonical_path FROM projects WHERE id=?1",
                [id],
                |r| r.get(0),
            )?)
        })?;
        let repos = self.project_repo_rows(id)?;
        let base = base.map(PathBuf::from);
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let base_c = base.as_deref().map(canon);
        let mut roots = vec![];
        if let Some(b) = &base {
            // 基準フォルダがそのままリポジトリなら1つにまとめる
            let same = repos.iter().find(|r| Some(canon(&r.path)) == base_c);
            roots.push(self.place_root(
                &format!("project:{id}"),
                b,
                true,
                same.map(|r| r.label.as_str()),
            ));
        }
        for r in &repos {
            if Some(canon(&r.path)) != base_c {
                roots.push(self.place_root(
                    &format!("repo:{id}/{}", r.label),
                    &r.path,
                    false,
                    Some(&r.label),
                ));
            }
        }
        Ok(json!({ "roots": roots }))
    }

    fn place_root(&self, target: &str, dir: &Path, is_base: bool, repo: Option<&str>) -> Value {
        let exists = dir.is_dir();
        let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let root = if exists {
            self.file_root(dir)
        } else {
            real.clone()
        };
        let start = relative(&root, &real).unwrap_or_default();
        let mut files = vec![];
        let mut missing = vec![];
        if exists {
            let known = claude::project_files(&real)
                .into_iter()
                .chain(codex::project_files(&real));
            for f in known {
                let Ok(meta) = std::fs::metadata(&f.path) else {
                    if f.main {
                        missing.push(f.name());
                    }
                    continue;
                };
                // 実体が外にあるもの（symlink）は、場所だけ示して開かない
                let inside = std::fs::canonicalize(&f.path).is_ok_and(|c| c.starts_with(&root));
                let Some(path) = relative(&root, &f.path) else {
                    continue;
                };
                files.push(json!({
                    "adapter": f.adapter, "label": f.label, "path": path,
                    "name": f.name(), "dir": meta.is_dir(), "inside": inside,
                }));
            }
        }
        json!({
            "target": target, "base": is_base, "repo": repo, "exists": exists,
            "displayPath": crate::util::display_path(dir), "start": start,
            "files": files, "missing": missing,
        })
    }

    /// フォルダの直下の項目（フォルダが先、名前順）。dir は file_view と同じ起点からの相対パス。省略は作業フォルダ自身。
    /// symlinkのフォルダで実体が起点の外にあるものは開かない。
    pub fn file_tree(&self, target: &str, dir: Option<&str>) -> Result<Value> {
        let base = self.open_base(target)?;
        let root = self.file_root(&base);
        let path = match dir.filter(|d| !d.is_empty()) {
            Some(d) => std::fs::canonicalize(self.file_in_base(&base, d)?)?,
            None => std::fs::canonicalize(&base)?,
        };
        if !path.is_dir() {
            return Err(AppError::validation(tr!(
                "フォルダではありません",
                "Not a folder"
            )));
        }
        if path.strip_prefix(&root).is_ok_and(|r| {
            r.components()
                .any(|c| c.as_os_str().to_str() == Some(".git"))
        }) {
            return Err(AppError::validation(tr!(
                "このフォルダは表示しません",
                "This folder isn't shown"
            )));
        }
        // symlinkのフォルダをたどっても、項目のパスは指定どおりの道筋で返す
        let prefix = match dir.filter(|d| !d.is_empty()) {
            Some(d) => crate::adapters::filesystem::safe_relative(d)
                .and_then(|p| p.to_str().map(str::to_string))
                .unwrap_or_default(),
            None => relative(&root, &path).unwrap_or_default(),
        };
        let mut rows: Vec<(bool, String, bool, bool)> = vec![];
        let mut truncated = false;
        for e in std::fs::read_dir(&path)?.flatten() {
            let Ok(name) = e.file_name().into_string() else {
                continue;
            };
            if HIDDEN.contains(&name.as_str()) {
                continue;
            }
            if rows.len() >= ENTRY_LIMIT {
                truncated = true;
                break;
            }
            let link = e.file_type().is_ok_and(|t| t.is_symlink());
            // symlinkは行き先の種類（壊れているものはファイルとして出す）
            let is_dir = std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir());
            let inside =
                !link || std::fs::canonicalize(e.path()).is_ok_and(|c| c.starts_with(&root));
            rows.push((is_dir, name, link, inside));
        }
        rows.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
                .then_with(|| a.1.cmp(&b.1))
        });
        let ignored = self.ignored_names(&path, rows.iter().map(|r| r.1.as_str()));
        let entries: Vec<Value> = rows
            .iter()
            .map(|(is_dir, name, link, inside)| {
                let p = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                json!({
                    "name": name, "path": p, "dir": is_dir, "link": link, "inside": inside,
                    "ignored": ignored.contains(name),
                })
            })
            .collect();
        Ok(json!({ "dir": prefix, "entries": entries, "truncated": truncated }))
    }

    /// .gitignore の対象の名前（薄く表示する）。Gitでないフォルダ・失敗は空。
    fn ignored_names<'a>(
        &self,
        dir: &Path,
        names: impl Iterator<Item = &'a str>,
    ) -> std::collections::HashSet<String> {
        let Some(g) = self.git.as_ref() else {
            return Default::default();
        };
        // `./` を付けて、`-` や `:` で始まる名前が特別な意味に取られないようにする
        let mut input = vec![];
        for n in names {
            input.extend_from_slice(b"./");
            input.extend_from_slice(n.as_bytes());
            input.push(0);
        }
        if input.is_empty() {
            return Default::default();
        }
        match g.exec(
            dir,
            &["check-ignore", "-z", "--stdin"],
            Some(&input),
            &[],
            Duration::from_secs(5),
        ) {
            Ok(o) if o.status.success() => o
                .stdout
                .split(|b| *b == 0)
                .filter_map(|b| std::str::from_utf8(b).ok())
                .filter_map(|s| s.strip_prefix("./").map(str::to_string))
                .collect(),
            _ => Default::default(),
        }
    }
}
