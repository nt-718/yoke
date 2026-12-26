//! ファイル表示（DEC-20261129-file-viewers・DEC-20261129-view-text-files）：登録済みの作業フォルダの中のファイルを、読み取り専用で画面へ渡す。
//! 画面から受け取るのは対象のIDと相対パスだけ。作業フォルダの外・symlinkでの脱出・`.git` の中・文字でないもの・大きすぎるものは断る。
//! 中身はDBにもログにも残さない。

use super::Core;
use crate::domain::file_view::{check_content, listable, view_kind};
use crate::error::{AppError, Result};
use base64::Engine;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

/// 一覧の上限（新しいものから）。⌘P で探すので、コードを含めても普通のリポジトリは収まる大きさ（DEC-20261221-quick-open-files）
const LIST_LIMIT: usize = 20_000;
/// Gitの外（リポジトリ置き場の直下など）を探す深さと、見る項目数の上限
const WALK_DEPTH: usize = 6;
const WALK_LIMIT: usize = 20_000;

fn revision(m: &std::fs::Metadata) -> String {
    let ms = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{ms}-{}", m.len())
}

impl Core {
    /// 1つのファイルを読む。`known_rev` が今のものと同じなら中身を返さない（`unchanged: true`）。
    pub fn file_view(&self, target: &str, rel: &str, known_rev: Option<&str>) -> Result<Value> {
        let kind = view_kind(rel);
        let base = self.open_base(target)?;
        let file = self.file_to_open(&base, rel)?;
        let real = std::fs::canonicalize(&file).map_err(|_| {
            AppError::not_found(tr!(
                "ファイルが存在しません（削除済みの可能性があります）",
                "The file doesn't exist (it may have been deleted)"
            ))
        })?;
        // symlinkの先も同じ種類に限る（a.md → 秘密のファイル を読ませない）
        if real.to_str().map(view_kind) != Some(kind) {
            return Err(AppError::validation(tr!(
                "リンク先のファイルの種類が違うため表示しません",
                "Not shown because the linked file is a different type"
            )));
        }
        // Gitの内部（認証情報を含むことがある設定など）は見せない
        if real
            .components()
            .any(|c| c.as_os_str().eq_ignore_ascii_case(".git"))
        {
            return Err(AppError::validation(tr!(
                ".git の中のファイルは表示しません",
                "Files inside .git aren't shown"
            )));
        }
        let meta = std::fs::metadata(&real)?;
        if !meta.is_file() {
            return Err(AppError::validation(tr!(
                "ファイルではないため表示できません",
                "Can't be shown because it isn't a file"
            )));
        }
        let rev = revision(&meta);
        if known_rev == Some(rev.as_str()) {
            return Ok(json!({ "unchanged": true, "rev": rev }));
        }
        let max = kind.max_bytes();
        let too_large = || {
            AppError::unsupported(trf!(
                "ファイルが大きいため表示しません（{}MB、上限{}MB）",
                "Not shown because the file is large ({} MB, limit {} MB)",
                meta.len().div_ceil(1024 * 1024),
                max / 1024 / 1024
            ))
        };
        if meta.len() > max {
            return Err(too_large());
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        std::fs::File::open(&real)?
            .take(max + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > max {
            return Err(too_large());
        }
        let mime = check_content(rel, kind, &bytes).map_err(AppError::validation)?;
        let modified = meta
            .modified()
            .ok()
            .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
        Ok(json!({
            "unchanged": false,
            "rev": rev,
            "kind": kind.as_str(),
            "mime": mime,
            "size": bytes.len(),
            "modifiedAt": modified,
            "display": crate::util::display_path(&real),
            "base64": base64::engine::general_purpose::STANDARD.encode(&bytes),
        }))
    }

    /// 表示できるファイルの一覧（新しい順。コード・設定も含め、拡張子で文字でないと分かるものは除く。DEC-20261221-quick-open-files）。
    /// Gitのリポジトリは追跡中＋無視されていない未追跡、
    /// リポジトリの外（作業フォルダの直下の資料など）は隠しフォルダ等を除いてたどる。
    /// 作業フォルダの外にある、そのプロジェクトのリポジトリは `repo:` の対象として含める（DEC-20261129-project-files-tab）。
    pub fn file_view_list(&self, target: &str) -> Result<Value> {
        // 場所ごとの（対象・起点・リポジトリ）
        let mut places: Vec<(String, PathBuf, Vec<PathBuf>)> = vec![];
        let roots: Vec<PathBuf> = self
            .repo_roots(target)
            .iter()
            .filter_map(|p| std::fs::canonicalize(p).ok())
            .collect();
        let pid = self.target_project(target);
        match self.open_base(target) {
            Ok(base) => {
                let root = self.file_root(&base);
                let inside = roots
                    .iter()
                    .filter(|p| p.starts_with(&root))
                    .cloned()
                    .collect();
                places.push((target.to_string(), root, inside));
            }
            // 基準フォルダのないプロジェクトは、リポジトリだけを出す
            Err(e) if pid.is_none() || roots.is_empty() => return Err(e),
            Err(_) => {}
        }
        let base_root = places.first().map(|p| p.1.clone());
        if let Some(pid) = &pid {
            for r in self.project_repo_rows(pid)? {
                let Ok(c) = std::fs::canonicalize(&r.path) else {
                    continue;
                };
                let covered = base_root.as_ref().is_some_and(|b| c.starts_with(b));
                // 対象の作業に含まれるリポジトリだけ（worktreeで動くセッションに、元のクローンを混ぜない）
                if !covered && roots.contains(&c) {
                    places.push((format!("repo:{pid}/{}", r.label), c.clone(), vec![c]));
                }
            }
        }
        let mut files: Vec<(std::time::SystemTime, Value)> = vec![];
        for (t, root, repos) in &places {
            let mut paths: Vec<PathBuf> = vec![];
            if let Some(g) = self.git.as_ref() {
                for r in repos {
                    paths.extend(
                        g.ls_files(r)
                            .iter()
                            .filter(|f| listable(f))
                            .map(|f| r.join(f)),
                    );
                }
            }
            if !repos.contains(root) {
                walk(root, repos, 0, &mut 0, &mut paths);
            }
            // 外のリポジトリは、どこのものか分かるように名前を付ける
            let place = t
                .strip_prefix("repo:")
                .filter(|_| t != target)
                .and_then(super::project_files::split_repo_target)
                .map(|(_, l)| l.to_string());
            let mut seen = HashSet::new();
            for p in paths {
                let Some(rel) = p.strip_prefix(root).ok().and_then(|r| r.to_str()) else {
                    continue;
                };
                let Ok(meta) = std::fs::metadata(&p) else {
                    continue;
                };
                let kind = view_kind(rel);
                // symlinkは開けるものだけ（外・.git の中・別の種類を指すものは file_view が断る）
                if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink())
                    && !link_openable(root, &p, kind)
                {
                    continue;
                }
                if meta.is_file() && seen.insert(rel.to_string()) {
                    files.push((
                        meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                        json!({ "target": t, "place": place, "path": rel, "kind": kind.as_str() }),
                    ));
                }
            }
        }
        files.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1["path"].as_str().cmp(&b.1["path"].as_str()))
        });
        let truncated = files.len() > LIST_LIMIT;
        files.truncate(LIST_LIMIT);
        let rows: Vec<Value> = files.into_iter().map(|(_, v)| v).collect();
        Ok(json!({ "files": rows, "truncated": truncated }))
    }

    /// 対象が属するプロジェクト（project と run だけ。基準フォルダの外のリポジトリを探すため）
    fn target_project(&self, target: &str) -> Option<String> {
        let (kind, id) = target.split_once(':')?;
        match kind {
            "project" => Some(id.to_string()),
            "run" => self
                .db
                .with(|c| {
                    Ok(c.query_row(
                        "SELECT t.project_id FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=?1",
                        [id],
                        |r| r.get(0),
                    )
                    .ok())
                })
                .ok()
                .flatten(),
            _ => None,
        }
    }
}

/// symlinkの先が作業フォルダの中で、.git の外の同じ種類のファイルか（file_view と同じ条件）
fn link_openable(root: &Path, p: &Path, kind: crate::domain::file_view::FileKind) -> bool {
    let Ok(real) = std::fs::canonicalize(p) else {
        return false;
    };
    real.starts_with(root)
        && !real
            .components()
            .any(|c| c.as_os_str().eq_ignore_ascii_case(".git"))
        && real.to_str().map(view_kind) == Some(kind)
}

fn walk(dir: &Path, skip: &[PathBuf], depth: usize, seen: &mut usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        *seen += 1;
        if *seen > WALK_LIMIT {
            return;
        }
        let name = e.file_name();
        let name = name.to_string_lossy();
        // file_type はsymlinkをたどらない（輪・外への脱出を避ける）
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            let ignored =
                name.starts_with('.') || matches!(&*name, "node_modules" | "target" | "vendor");
            // 別のリポジトリ（対象の作業フォルダに含めないもの）にも入らない
            if !ignored && depth < WALK_DEPTH && !skip.contains(&p) && !p.join(".git").exists() {
                walk(&p, skip, depth + 1, seen, out);
            }
        } else if ft.is_file() && !name.starts_with('.') && listable(&name) {
            out.push(p);
        }
    }
}
