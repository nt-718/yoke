use super::*;

impl Core {
    pub fn git_changes(&self, workspace_id: &str) -> Result<Value> {
        let g = self.git_req()?;
        match self.scope(workspace_id)? {
            Scope::Single(ws) => {
                let mut v = repo_changes(
                    g,
                    &ws.root,
                    ws.base_commit.as_deref(),
                    &ws.base_label,
                    ws.existing_cwd,
                )?;
                v["workspaceId"] = json!(workspace_id);
                Ok(v)
            }
            Scope::Multi { root, repos } => {
                // 大きいリポジトリはstatusに数秒かかるので並列に取る
                let results: Vec<Value> = std::thread::scope(|s| {
                    let hs: Vec<_> = repos
                        .iter()
                        .map(|r| {
                            s.spawn(move || {
                                let mut v = match repo_changes(g, &r.root, r.base_commit.as_deref(), &r.base_label, r.existing_cwd) {
                                    Ok(v) => v,
                                    Err(e) => json!({ "error": e.message, "rootDisplay": crate::util::display_path(&r.root), "files": [], "committedSinceBase": [] }),
                                };
                                v["repo"] = json!(r.key);
                                v
                            })
                        })
                        .collect();
                    hs.into_iter().filter_map(|h| h.join().ok()).collect()
                });
                Ok(json!({
                    "workspaceId": workspace_id, "multi": true,
                    "root": root.to_string_lossy(), "rootDisplay": crate::util::display_path(&root),
                    "repos": results, "checkedAt": now_str(),
                }))
            }
        }
    }

    /// workspaceとリポジトリ名から、リポジトリのトップのフォルダ（Git操作の対象）。
    pub(crate) fn repo_top(&self, workspace_id: &str, repo: Option<&str>) -> Result<PathBuf> {
        let g = self.git_req()?;
        let root = match self.scope(workspace_id)? {
            Scope::Single(ws) => ws.root,
            Scope::Multi { repos, .. } => {
                let key = repo.ok_or_else(|| {
                    AppError::validation(tr!(
                        "リポジトリを指定してください",
                        "Specify a repository"
                    ))
                })?;
                repos
                    .into_iter()
                    .find(|r| r.key == key)
                    .ok_or_else(|| {
                        AppError::not_found(tr!(
                            "このリポジトリは一覧にありません。再読み込みしてください",
                            "This repository isn't in the list. Reload"
                        ))
                    })?
                    .root
            }
        };
        if !root.is_dir() {
            return Err(AppError::not_found(tr!(
                "作業フォルダが存在しません",
                "The working folder doesn't exist"
            )));
        }
        g.toplevel(&root).ok_or_else(|| {
            AppError::unsupported(tr!("Gitリポジトリではありません", "Not a Git repository"))
        })
    }

    /// 差分の種類を、今の状態から選ぶ（未追跡→作業ツリー→ステージ済み→基準から）。
    pub(crate) fn git_diff_kind(
        &self,
        workspace_id: &str,
        path: &str,
        repo: Option<&str>,
    ) -> Result<&'static str> {
        let top = self.repo_top(workspace_id, repo)?;
        let status = self
            .git_req()?
            .status(&top)
            .map_err(|_| AppError::io(tr!("git statusに失敗しました", "git status failed")))?;
        Ok(match status.iter().find(|e| e.path == path) {
            Some(e) if e.untracked => "untracked",
            Some(e) if e.unstaged != '.' => "unstaged",
            Some(_) => "staged",
            None => "base",
        })
    }

    pub fn git_diff(
        &self,
        workspace_id: &str,
        path: &str,
        kind: &str,
        repo: Option<&str>,
    ) -> Result<Value> {
        let g = self.git_req()?;
        let (root, base_commit) = match self.scope(workspace_id)? {
            Scope::Single(ws) => (ws.root, ws.base_commit),
            Scope::Multi { repos, .. } => {
                let key = repo.ok_or_else(|| {
                    AppError::validation(tr!(
                        "リポジトリを指定してください",
                        "Specify a repository"
                    ))
                })?;
                let r = repos.into_iter().find(|r| r.key == key).ok_or_else(|| {
                    AppError::not_found(tr!(
                        "このリポジトリは一覧にありません。再読み込みしてください",
                        "This repository isn't in the list. Reload"
                    ))
                })?;
                (r.root, r.base_commit)
            }
        };
        let top = g.toplevel(&root).ok_or_else(|| {
            AppError::unsupported(tr!("Gitリポジトリではありません", "Not a Git repository"))
        })?;
        // 現在の変更一覧に含まれるパスだけを対象にする
        let status = g
            .status(&top)
            .map_err(|_| AppError::io(tr!("git statusに失敗しました", "git status failed")))?;
        let in_status = status.iter().any(|e| e.path == path);
        let in_base = kind == "base"
            && base_commit.is_some()
            && g.numstat(&top, false, base_commit.as_deref())
                .contains_key(path);
        if !in_status && !in_base {
            return Err(AppError::not_found(tr!(
                "この変更は一覧にありません。再読み込みしてください",
                "This change isn't in the list. Reload"
            )));
        }
        let d = match kind {
            "untracked" => git::untracked_as_diff(&top, path),
            "staged" | "unstaged" => g.diff_file(&top, kind, path, None),
            "base" => g.diff_file(&top, "base", path, base_commit.as_deref()),
            _ => {
                return Err(AppError::validation(tr!(
                    "差分の種類が不正です",
                    "Invalid diff kind"
                )));
            }
        }
        .map_err(|e| {
            AppError::io(trf!(
                "差分を取得できませんでした: {}",
                "Couldn't get the diff: {}",
                crate::util::truncate(&e.to_string(), 200)
            ))
        })?;
        // 一部だけのステージ・解除・破棄（DEC-20261127-git-in-app）に使うハンクのID
        let (hunks, hunk_note): (Vec<Value>, Option<&str>) =
            if matches!(kind, "staged" | "unstaged") && !d.binary && !d.truncated {
                let fd = crate::domain::git_ops::parse_file_diff(&d.text);
                let note = crate::domain::git_ops::hunk_unsupported(&fd);
                let hs = if note.is_none() {
                    fd.hunks
                        .iter()
                        .map(|h| json!({ "id": h.id, "newStart": h.new_start }))
                        .collect()
                } else {
                    vec![]
                };
                (hs, note)
            } else {
                (vec![], None)
            };
        Ok(
            json!({ "path": path, "kind": kind, "repo": repo, "diff": d, "hunks": hunks, "hunkNote": hunk_note }),
        )
    }
}
