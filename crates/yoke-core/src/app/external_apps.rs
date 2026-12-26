//! 外部アプリで作業フォルダ/変更ファイルを開く。rendererからはworkspace ID（project/worktree/run）と
//! 相対パスだけを受け取り、実際のパスはDBの登録情報から解決する。任意のパス・任意のアプリは開かない。

use super::Core;
use crate::adapters::external_apps::{self, AppKind, KnownApp, OpenCommand};
use crate::adapters::filesystem;
use crate::adapters::probe;
use crate::error::{AppError, Result};
use serde_json::{Value, json};
use std::path::PathBuf;
use yoke_i18n::{tr, trf};

impl Core {
    fn app_dirs(&self) -> Vec<PathBuf> {
        external_apps::search_dirs(Some(&probe::home()))
    }

    /// 許可リストのアプリと導入状況、既定の選択。
    pub fn external_apps(&self) -> Result<Value> {
        let dirs = self.app_dirs();
        let apps: Vec<Value> = external_apps::KNOWN_APPS
            .iter()
            .map(|a| {
                json!({ "id": a.id, "label": a.label(), "kind": a.kind.as_str(), "available": external_apps::available(a, &dirs) })
            })
            .collect();
        Ok(json!({
            "apps": apps,
            "defaultEditor": self.default_app(AppKind::Editor, &dirs).map(|a| a.id),
            "defaultTerminal": self.default_app(AppKind::Terminal, &dirs).map(|a| a.id),
        }))
    }

    /// 設定の既定アプリ（未設定・未導入なら導入済みの先頭）。
    fn default_app(&self, kind: AppKind, dirs: &[PathBuf]) -> Option<&'static KnownApp> {
        let key = match kind {
            AppKind::Editor => "defaultEditor",
            AppKind::Terminal => "defaultTerminalApp",
            AppKind::Finder => return external_apps::find("finder"),
            AppKind::Default => return external_apps::find("default"),
        };
        let chosen = self
            .setting(key)
            .and_then(|v| v.as_str().map(str::to_string))
            .and_then(|id| external_apps::find(&id))
            .filter(|a| a.kind == kind && external_apps::available(a, dirs));
        chosen.or_else(|| {
            external_apps::KNOWN_APPS
                .iter()
                .find(|a| a.kind == kind && external_apps::available(a, dirs))
        })
    }

    pub(crate) fn open_base(&self, target: &str) -> Result<PathBuf> {
        let (kind, id) = target.split_once(':').ok_or_else(|| {
            AppError::validation(tr!("開く対象の指定が不正です", "Invalid target to open"))
        })?;
        // 本線のクローン（本線で試すのシェル。DEC-20261212-shell-beside-chat）
        if kind == "main" {
            return self.main_clone_dir(id);
        }
        if kind == "repo" {
            let p = self.project_repo_path(id)?;
            if !p.is_dir() {
                return Err(AppError::not_found(trf!(
                    "フォルダが存在しません: {}",
                    "The folder doesn't exist: {}",
                    p.display()
                )));
            }
            return Ok(p);
        }
        let path: String = self.db.with(|c| {
            let q = match kind {
                "project" => {
                    "SELECT COALESCE(canonical_path, git_root) FROM projects WHERE id=?1 AND unregistered_at IS NULL"
                }
                "worktree" => {
                    "SELECT canonical_path FROM worktrees WHERE id=?1 AND removed_at IS NULL"
                }
                "unit" => {
                    "SELECT canonical_path FROM workspace_units WHERE id=?1 AND removed_at IS NULL"
                }
                "run" => "SELECT cwd FROM runs WHERE id=?1",
                _ => return Err(AppError::validation(tr!("開く対象の種類が不正です", "Invalid kind of target to open"))),
            };
            c.query_row(q, [id], |r| r.get(0))
                .map_err(|_| AppError::not_found(tr!("開く対象が見つかりません", "The target to open was not found")))
        })?;
        let p = PathBuf::from(path);
        if !p.is_dir() {
            return Err(AppError::not_found(trf!(
                "フォルダが存在しません: {}",
                "The folder doesn't exist: {}",
                p.display()
            )));
        }
        Ok(p)
    }

    /// 作業フォルダ内のファイル。relはgitの変更一覧と同じくリポジトリ直下（Gitでなければ作業フォルダ）からの相対パス。
    /// 存在しないもの・作業フォルダの外（`..`・symlinkでの脱出）は拒否する。
    pub(crate) fn file_in_base(&self, base: &std::path::Path, rel: &str) -> Result<PathBuf> {
        let rel = filesystem::safe_relative(rel).ok_or_else(|| {
            AppError::validation(tr!("相対パスが不正です", "Invalid relative path"))
        })?;
        let root = self
            .git
            .as_ref()
            .and_then(|g| g.toplevel(base))
            .unwrap_or_else(|| base.to_path_buf());
        let p = root.join(rel);
        if !p.exists() {
            return Err(AppError::not_found(tr!(
                "ファイルが存在しません（削除済みの可能性があります）",
                "The file doesn't exist (it may have been deleted)"
            )));
        }
        if !filesystem::is_within(&root, &p) {
            return Err(AppError::validation(tr!(
                "作業フォルダの外は開けません",
                "Can't open anything outside the working folder"
            )));
        }
        Ok(p)
    }

    /// 開くファイル。相対パスは作業フォルダ内（file_in_base）、絶対パス・`~/` は作業フォルダの外のファイル（outside_file）。
    /// ファイルを開く口（表示・エディタ・外部エディタ）だけで使い、フォルダの一覧などには使わない（DEC-20261203-open-outside-files）。
    pub(crate) fn file_to_open(&self, base: &std::path::Path, rel: &str) -> Result<PathBuf> {
        if crate::domain::outside_file::is_absolute_ref(rel) {
            self.outside_file(rel)
        } else {
            self.file_in_base(base, rel)
        }
    }

    /// 作業フォルダの外のファイル（チャットに出た絶対パス・`~/`）。実在するファイルで、
    /// ホームフォルダか一時フォルダの、隠しフォルダ・ライブラリ・鍵の名前でない所に限る（DEC-20261203-open-outside-files）。
    pub(crate) fn outside_file(&self, reference: &str) -> Result<PathBuf> {
        let p = match reference.strip_prefix("~/") {
            Some(rest) => crate::adapters::probe::home().join(rest),
            None => PathBuf::from(reference),
        };
        let real = std::fs::canonicalize(&p).map_err(|_| {
            AppError::not_found(tr!(
                "ファイルが存在しません（削除済みの可能性があります）",
                "The file doesn't exist (it may have been deleted)"
            ))
        })?;
        if let Some(why) = self.outside_problem(&real) {
            return Err(AppError::validation(trf!(
                "作業フォルダの外のこのファイルは開けません（{}）",
                "This file outside the working folder can't be opened ({})",
                why
            )));
        }
        if !real.is_file() {
            return Err(AppError::validation(tr!(
                "ファイルではないため開けません",
                "Can't be opened because it isn't a file"
            )));
        }
        Ok(real)
    }

    /// 作業フォルダの外のファイルを開けない理由（realは実体のパス）。
    pub(crate) fn outside_problem(&self, real: &std::path::Path) -> Option<&'static str> {
        let canon = |p: PathBuf| std::fs::canonicalize(&p).unwrap_or(p);
        let home = canon(crate::adapters::probe::home());
        let data = canon(self.paths.root.clone());
        let mut temps = vec![canon(PathBuf::from("/tmp"))];
        if let Some(t) = std::env::var_os("TMPDIR") {
            temps.push(canon(PathBuf::from(t)));
        }
        crate::domain::outside_file::problem(real, Some(&home), &data, &temps)
    }

    /// 起動コマンドを決める（検証のみ・副作用なし）。relPathはgitの変更一覧と同じくリポジトリ直下からの相対パス。
    pub fn plan_open_in_app(
        &self,
        target: &str,
        app_id: Option<&str>,
        kind_hint: Option<&str>,
        rel_path: Option<&str>,
    ) -> Result<(OpenCommand, &'static KnownApp, PathBuf)> {
        let dirs = self.app_dirs();
        let app = match app_id.filter(|s| !s.is_empty()) {
            Some(id) => external_apps::find(id).ok_or_else(|| {
                AppError::validation(trf!("未対応のアプリです: {id}", "Unsupported app: {id}"))
            })?,
            None => {
                let kind = match kind_hint.unwrap_or("editor") {
                    "terminal" => AppKind::Terminal,
                    "finder" => AppKind::Finder,
                    _ => AppKind::Editor,
                };
                self.default_app(kind, &dirs).ok_or_else(|| {
                    AppError::unsupported(
                        tr!("対応するアプリが見つかりません（/Applications に Cursor・VS Code などを導入してください）", "No supported app was found (install Cursor, VS Code, etc. in /Applications)"),
                    )
                })?
            }
        };
        let base = self.open_base(target)?;
        let path = match rel_path.filter(|s| !s.is_empty()) {
            // テーマ（<slug>/<slug>.code-workspace がある）をエディタで開くときは、全リポジトリを1つのウィンドウで開く
            None if app.kind == AppKind::Editor => {
                code_workspace_file(&base).unwrap_or_else(|| base.clone())
            }
            None => base.clone(),
            Some(rel) => self.file_to_open(&base, rel)?,
        };
        // 既定のアプリで開くのはHTMLだけ（.command・.app などを実行させない）。symlinkの先も確かめる
        if app.kind == AppKind::Default {
            let html = |p: &std::path::Path| {
                p.to_str().and_then(crate::domain::file_view::kind_of)
                    == Some(crate::domain::file_view::FileKind::Html)
            };
            let real = std::fs::canonicalize(&path).ok();
            if !(path.is_file() && html(&path) && real.as_deref().is_some_and(html)) {
                return Err(AppError::validation(tr!(
                    "既定のアプリで開けるのはHTMLファイルだけです",
                    "Only HTML files can be opened in the default app"
                )));
            }
        }
        let app_path = external_apps::resolve(app, &dirs);
        if !matches!(app.kind, AppKind::Finder | AppKind::Default) && app_path.is_none() {
            return Err(AppError::unsupported(trf!(
                "{} が見つかりません（/Applications または ~/Applications に導入してください）",
                "{} was not found (install it in /Applications or ~/Applications)",
                app.label()
            )));
        }
        // Finderで `.app` などのパッケージを開くと実行されるため、開かずに選択表示にする
        let package = path.extension().is_some() || path.join("Contents").exists();
        let as_dir = path.is_dir() && !(app.kind == AppKind::Finder && package);
        let cmd =
            external_apps::build(app, app_path.as_deref(), &path, as_dir).ok_or_else(|| {
                AppError::validation(tr!(
                    "開く対象を決められません",
                    "Can't determine what to open"
                ))
            })?;
        Ok((cmd, app, path))
    }

    pub fn open_in_app(
        &self,
        target: &str,
        app_id: Option<&str>,
        kind_hint: Option<&str>,
        rel_path: Option<&str>,
    ) -> Result<Value> {
        let (cmd, app, path) = self.plan_open_in_app(target, app_id, kind_hint, rel_path)?;
        external_apps::launch(&cmd).map_err(|e| {
            AppError::process(trf!(
                "{} を起動できませんでした: {}",
                "Couldn't start {}: {}",
                app.label(),
                crate::util::truncate(&e.to_string(), 200)
            ))
        })?;
        Ok(json!({ "app": app.id, "label": app.label(), "path": path.to_string_lossy() }))
    }
}

/// テーマのフォルダ（`<slug>/<slug>.code-workspace` がある）なら、その.code-workspaceのパス。
fn code_workspace_file(dir: &std::path::Path) -> Option<PathBuf> {
    let name = dir.file_name()?.to_string_lossy().to_string();
    let f = dir.join(format!("{name}.code-workspace"));
    (f.is_file() && !std::fs::symlink_metadata(&f).ok()?.file_type().is_symlink()).then_some(f)
}

#[cfg(test)]
mod tests {
    use super::code_workspace_file;

    #[test]
    fn code_workspace_is_used_only_when_named_after_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let theme = tmp.path().join("my-theme");
        std::fs::create_dir_all(&theme).unwrap();
        assert_eq!(code_workspace_file(&theme), None);
        std::fs::write(theme.join("other.code-workspace"), "{}").unwrap();
        assert_eq!(code_workspace_file(&theme), None);
        std::fs::write(theme.join("my-theme.code-workspace"), "{}").unwrap();
        assert_eq!(
            code_workspace_file(&theme),
            Some(theme.join("my-theme.code-workspace"))
        );
    }
}
