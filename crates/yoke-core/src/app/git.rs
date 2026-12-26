//! 変更レビュー（差分）とworktree。rendererのraw pathをそのまま使わず、登録済みworkspace内の
//! 現在の変更一覧に含まれるパスだけ差分を返す。worktree削除は自動forceしない。

use super::{Core, query_json, save_plan, take_plan};
use crate::adapters::git::{self, Git};
use crate::error::{AppError, ErrorCode, Result};
use crate::util::{new_id, now_str};
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

struct Workspace {
    root: PathBuf,
    base_commit: Option<String>,
    base_label: String,
    existing_cwd: bool,
}

/// 複数リポジトリの差分の1件。
struct RepoScope {
    /// 表示とgit_diffの指定に使う名前（テーマのフォルダ名、またはルートからの相対パス）
    key: String,
    root: PathBuf,
    base_commit: Option<String>,
    base_label: String,
    existing_cwd: bool,
}

/// 差分を出す範囲。1つのリポジトリ、または複数リポジトリ（テーマ・リポジトリ置き場のルート）。
enum Scope {
    Single(Workspace),
    Multi {
        root: PathBuf,
        repos: Vec<RepoScope>,
    },
}

fn head_label() -> &'static str {
    tr!(
        "HEAD（既存の未コミット変更を含む）",
        "HEAD (includes existing uncommitted changes)"
    )
}

/// リポジトリ置き場（Gitではないフォルダ）の配下のリポジトリを、それぞれのHEADとの差分として扱う。
fn container_scope(root: &Path) -> Option<Scope> {
    let repos: Vec<RepoScope> = super::units::discover_repos(root)
        .into_iter()
        .map(|r| RepoScope {
            key: r.rel,
            root: r.path,
            base_commit: None,
            base_label: head_label().into(),
            existing_cwd: true,
        })
        .collect();
    (!repos.is_empty()).then(|| Scope::Multi {
        root: root.to_path_buf(),
        repos,
    })
}

impl Core {
    /// プロジェクトのリポジトリ（DEC-20261126-project-repository-list）を、それぞれのHEADとの差分として扱う。リポジトリが無ければNone。
    fn project_scope(&self, project_id: &str, root: Option<PathBuf>) -> Result<Option<Scope>> {
        let repos: Vec<RepoScope> = self
            .project_repo_rows(project_id)?
            .into_iter()
            .map(|r| RepoScope {
                key: r.label,
                root: r.path,
                base_commit: None,
                base_label: head_label().into(),
                existing_cwd: true,
            })
            .collect();
        Ok((!repos.is_empty()).then(|| Scope::Multi {
            root: root.unwrap_or_default(),
            repos,
        }))
    }

    fn unit_scope(&self, unit_id: &str) -> Result<Scope> {
        let (root, repos) = self.unit_repos_for_diff(unit_id)?;
        Ok(Scope::Multi {
            root,
            repos: repos
                .into_iter()
                .map(|(key, root, base_commit, base_label)| RepoScope {
                    key,
                    root,
                    base_commit,
                    base_label,
                    existing_cwd: false,
                })
                .collect(),
        })
    }

    /// 変更レビューを開ける場所か（Gitのリポジトリがある）
    pub(crate) fn has_changes_scope(&self, target: &str) -> bool {
        self.scope(target).is_ok()
    }

    /// 作業場所のリポジトリの名前（複数リポジトリのときだけ。1つなら None）。本線で試すの一覧に使う（DEC-20261212-shell-beside-chat）
    pub(crate) fn repo_keys(&self, workspace_id: &str) -> Result<Option<Vec<String>>> {
        Ok(match self.scope(workspace_id)? {
            Scope::Single(_) => None,
            Scope::Multi { repos, .. } => Some(repos.into_iter().map(|r| r.key).collect()),
        })
    }

    /// workspace ID: "project:<id>" / "repo:<project>/<名前>" / "worktree:<id>" / "unit:<id>" / "run:<id>" / "main:<workspace>[|<repo>]"
    fn scope(&self, id: &str) -> Result<Scope> {
        let (kind, rid) = id.split_once(':').ok_or_else(|| {
            AppError::validation(tr!("workspaceの指定が不正です", "Invalid workspace"))
        })?;
        match kind {
            "project" => {
                let (git_root, base): (Option<String>, Option<String>) = self.db.with(|c| {
                    c.query_row("SELECT git_root, canonical_path FROM projects WHERE id=?1 AND unregistered_at IS NULL", [rid], |r| Ok((r.get(0)?, r.get(1)?)))
                        .map_err(|_| AppError::not_found(tr!("プロジェクトが見つかりません", "Project not found")))
                })?;
                match git_root {
                    Some(root) => Ok(Scope::Single(Workspace {
                        root: PathBuf::from(root),
                        base_commit: None,
                        base_label: head_label().into(),
                        existing_cwd: true,
                    })),
                    None => self
                        .project_scope(rid, base.map(PathBuf::from))?
                        .ok_or_else(|| {
                            AppError::unsupported(tr!(
                                "このプロジェクトにはGitリポジトリがありません",
                                "This project has no Git repository"
                            ))
                        }),
                }
            }
            "worktree" => {
                let (path, base_commit, branch): (String, Option<String>, String) = self.db.with(|c| {
                    c.query_row("SELECT canonical_path, base_commit, branch FROM worktrees WHERE id=?1 AND removed_at IS NULL", [rid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                        .map_err(|_| AppError::not_found(tr!("worktreeが見つかりません", "Worktree not found")))
                })?;
                let label = trf!(
                    "worktree作成時の基準 {}（{branch}）",
                    "Base at worktree creation {} ({branch})",
                    base_commit
                        .as_deref()
                        .map(|s| &s[..s.len().min(10)])
                        .unwrap_or(tr!("不明", "unknown"))
                );
                Ok(Scope::Single(Workspace {
                    root: PathBuf::from(path),
                    base_commit,
                    base_label: label,
                    existing_cwd: false,
                }))
            }
            "unit" => self.unit_scope(rid),
            // 本線のクローン（本線で試すのシェルの対象。DEC-20261212-shell-beside-chat）
            "main" => Ok(Scope::Single(Workspace {
                root: self.main_clone_dir(rid)?,
                base_commit: None,
                base_label: head_label().into(),
                existing_cwd: true,
            })),
            "repo" => Ok(Scope::Single(Workspace {
                root: self.project_repo_path(rid)?,
                base_commit: None,
                base_label: head_label().into(),
                existing_cwd: true,
            })),
            "run" => {
                let (cwd, base_commit, wt, unit, project_id): (String, Option<String>, Option<String>, Option<String>, String) = self.db.with(|c| {
                    c.query_row(
                        "SELECT r.cwd, r.base_commit, r.worktree_id, r.unit_id, t.project_id FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=?1",
                        [rid],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .map_err(|_| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))
                })?;
                if let Some(u) = unit {
                    return self.unit_scope(&u);
                }
                let cwd = PathBuf::from(cwd);
                // Gitではないフォルダ（基準フォルダ等）で起動したrunは、プロジェクトのリポジトリの差分を出す
                // （プロジェクトにリポジトリが無ければ、フォルダの配下のリポジトリ）
                if wt.is_none()
                    && self
                        .git
                        .as_ref()
                        .is_some_and(|g| g.toplevel(&cwd).is_none())
                {
                    if let Some(s) = self.project_scope(&project_id, Some(cwd.clone()))? {
                        return Ok(s);
                    }
                    if let Some(s) = container_scope(&cwd) {
                        return Ok(s);
                    }
                }
                let existing = wt.is_none();
                let label = match (&base_commit, existing) {
                    (Some(b), true) => trf!(
                        "起動時のHEAD {}（既存の未コミット変更を含む）",
                        "HEAD at launch {} (includes existing uncommitted changes)",
                        &b[..b.len().min(10)]
                    ),
                    (Some(b), false) => trf!(
                        "worktree作成時の基準 {}",
                        "Base at worktree creation {}",
                        &b[..b.len().min(10)]
                    ),
                    (None, _) => "HEAD".into(),
                };
                Ok(Scope::Single(Workspace {
                    root: cwd,
                    base_commit,
                    base_label: label,
                    existing_cwd: existing,
                }))
            }
            _ => Err(AppError::validation(tr!(
                "workspaceの種類が不正です",
                "Invalid workspace kind"
            ))),
        }
    }

    /// チャットに出たファイル参照（`src/a.ts`・`a.ts`・絶対パス）を、作業フォルダ内の実在するファイルに解決する（DEC-20261127-open-chat-file-refs）。
    /// 返すパスは editor_open_file・open_in_app と同じ基準（Gitならリポジトリ直下、そうでなければ作業フォルダ）からの相対。
    /// `..` を含む参照は候補にしない。作業フォルダの外は、絶対パス・`~/` で書かれた開いてよい場所のファイルだけを
    /// 実体の絶対パスで返す（`outside: true`。DEC-20261203-open-outside-files）。見つからなければ空（別ブランチにしかないファイル等）。
    pub fn file_ref_resolve(&self, target: &str, reference: &str) -> Result<Value> {
        let mut listed = HashMap::new();
        let out = self.file_ref_candidates(target, reference, &mut listed)?;
        Ok(json!({ "candidates": out }))
    }

    /// チャットの複数のファイル参照が、作業フォルダ内に見つかるか（DEC-20261128-link-only-existing-files）。見つかるものだけをリンクにする。
    /// 判定は file_ref_resolve と同じ（git の一覧は1回の呼び出しで使い回す）。上限200件。
    pub fn file_ref_exists(&self, target: &str, references: &[String]) -> Result<Vec<bool>> {
        if references.len() > 200 {
            return Err(AppError::validation(tr!(
                "一度に確かめられるのは200件までです",
                "Up to 200 can be checked at once"
            )));
        }
        let mut listed = HashMap::new();
        references
            .iter()
            .map(|r| {
                self.file_ref_candidates(target, r, &mut listed)
                    .map(|c| !c.is_empty())
            })
            .collect()
    }

    /// 作業フォルダに含まれるリポジトリの場所（Gitがなければ空）。
    pub(crate) fn repo_roots(&self, target: &str) -> Vec<PathBuf> {
        match self.scope(target) {
            Ok(Scope::Single(ws)) => vec![ws.root],
            Ok(Scope::Multi { repos, .. }) => repos.into_iter().map(|r| r.root).collect(),
            Err(_) => vec![],
        }
    }

    /// 参照の候補（作業フォルダ内に実在するファイル）。listed は git ls-files の結果（リポジトリごと）の使い回し。
    fn file_ref_candidates(
        &self,
        target: &str,
        reference: &str,
        listed: &mut HashMap<PathBuf, Vec<String>>,
    ) -> Result<Vec<Value>> {
        const LIMIT: usize = 20;
        let base = self.open_base(target)?;
        let root = self
            .git
            .as_ref()
            .and_then(|g| g.toplevel(&base))
            .unwrap_or_else(|| base.clone());
        let root_c = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        let r = reference.trim().trim_start_matches("./");
        let absolute = crate::domain::outside_file::is_absolute_ref(r);
        let mut cands: Vec<PathBuf> = vec![];
        if r.is_empty() {
            return Ok(vec![]);
        }
        if let Some(rest) = r.strip_prefix("~/") {
            cands.push(crate::adapters::probe::home().join(rest));
        } else if r.starts_with('/') {
            cands.push(PathBuf::from(r));
        } else if let Some(rel) = crate::adapters::filesystem::safe_relative(r) {
            // 候補のリポジトリ：差分の範囲（テーマなら配下の各リポジトリ）
            let repos = self.repo_roots(target);
            cands.push(root.join(&rel));
            cands.push(base.join(&rel));
            for repo in &repos {
                cands.push(repo.join(&rel));
            }
            // そのままのパスで見つからなければ、パスの末尾が一致するファイルを探す（`a.ts`・リポジトリ名を省いたパス）
            if !cands.iter().any(|p| p.is_file())
                && let Some(g) = self.git.as_ref()
            {
                let suffix = format!("/{r}");
                'outer: for repo in &repos {
                    let files = listed
                        .entry(repo.clone())
                        .or_insert_with(|| g.ls_files(repo));
                    for f in files.iter() {
                        if f == r || f.ends_with(&suffix) {
                            cands.push(repo.join(f));
                            if cands.len() > LIMIT * 3 {
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }
        let mut out: Vec<Value> = vec![];
        let mut seen = std::collections::HashSet::new();
        for p in cands {
            let Ok(c) = std::fs::canonicalize(&p) else {
                continue;
            };
            if !c.is_file() || !seen.insert(c.clone()) {
                continue;
            }
            match c.strip_prefix(&root_c) {
                Ok(rel) => out.push(
                    json!({ "path": rel.to_string_lossy(), "display": crate::util::display_path(&c) }),
                ),
                // 作業フォルダの外は、絶対パス・`~/` で書かれ、開いてよい場所のものだけ（実体の絶対パスで返す。DEC-20261203-open-outside-files）
                Err(_) if absolute && self.outside_problem(&c).is_none() => out.push(json!({
                    "path": c.to_string_lossy(), "display": crate::util::display_path(&c), "outside": true,
                })),
                Err(_) => continue,
            }
            if out.len() >= LIMIT {
                break;
            }
        }
        Ok(out)
    }
}

mod changes;
mod operations;
mod worktrees;

/// 1つのリポジトリの変更一覧（staged/unstaged/untracked、基準コミット以降にコミット済みの変更）。
fn repo_changes(
    g: &Git,
    root: &Path,
    base_commit: Option<&str>,
    base_label: &str,
    existing_cwd: bool,
) -> Result<Value> {
    if !root.is_dir() {
        return Err(AppError::not_found(tr!(
            "作業フォルダが存在しません",
            "The working folder doesn't exist"
        )));
    }
    let top = g.toplevel(root).ok_or_else(|| {
        AppError::unsupported(tr!("Gitリポジトリではありません", "Not a Git repository"))
    })?;
    let status = g.status(&top).map_err(|e| {
        AppError::new(
            ErrorCode::Io,
            trf!(
                "git statusに失敗しました: {}",
                "git status failed: {}",
                crate::util::truncate(&e.to_string(), 200)
            ),
        )
    })?;
    let staged_ns = g.numstat(&top, true, None);
    let unstaged_ns = g.numstat(&top, false, None);
    let head = g.head(&top);
    let base_differs = base_commit.is_some() && base_commit.map(str::to_string) != head;
    let base_ns = if base_differs {
        g.numstat(&top, false, base_commit)
    } else {
        Default::default()
    };
    let mut files: Vec<Value> = status
        .iter()
        .map(|e| {
            let s = staged_ns.get(&e.path).cloned().unwrap_or_default();
            let u = unstaged_ns.get(&e.path).cloned().unwrap_or_default();
            let size = std::fs::metadata(top.join(&e.path)).ok().map(|m| m.len());
            json!({
                "path": e.path, "origPath": e.orig_path, "staged": e.staged.to_string(), "unstaged": e.unstaged.to_string(),
                "untracked": e.untracked, "conflicted": e.conflicted,
                "binary": s.binary || u.binary, "size": size, "large": size.is_some_and(|x| x as usize > git::MAX_DIFF_BYTES),
                "stagedStat": s, "unstagedStat": u,
            })
        })
        .collect();
    // 基準コミットから既にコミットされた変更
    let mut committed: Vec<Value> = vec![];
    if base_differs {
        for (p, ns) in &base_ns {
            if !status.iter().any(|e| &e.path == p) {
                committed.push(json!({ "path": p, "stat": ns, "binary": ns.binary }));
            }
        }
        committed.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    }
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(json!({
        "root": top.to_string_lossy(),
        "rootDisplay": crate::util::display_path(&top),
        "branch": g.branch(&top),
        "head": head,
        "base": { "commit": base_commit, "label": base_label, "existingCwd": existing_cwd, "differsFromHead": base_differs },
        "files": files,
        "committedSinceBase": committed,
        "checkedAt": now_str(),
    }))
}
