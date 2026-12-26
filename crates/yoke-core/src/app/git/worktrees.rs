use super::*;

impl Core {
    pub fn worktree_list(&self, project_id: &str) -> Result<Vec<Value>> {
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                "SELECT w.id, w.project_id, w.canonical_path, w.branch, w.base_ref, w.base_commit, w.managed, w.created_at,
                        (SELECT count(*) FROM runs r WHERE r.worktree_id=w.id AND r.process_state IN ('starting','running','stopping')) AS live_runs
                 FROM worktrees w WHERE w.project_id=?1 AND w.removed_at IS NULL AND w.unit_id IS NULL ORDER BY w.created_at DESC",
                [project_id],
            )
        })?;
        for w in rows.iter_mut() {
            let p = PathBuf::from(w["canonicalPath"].as_str().unwrap_or(""));
            w["exists"] = json!(p.is_dir());
            w["displayPath"] = json!(crate::util::display_path(&p));
            w["git"] = self
                .git
                .as_ref()
                .and_then(|g| g.summary(&p))
                .map(|s| serde_json::to_value(s).unwrap())
                .unwrap_or(Value::Null);
        }
        Ok(rows)
    }

    /// worktreeの作成計画。作成先はアプリ管理フォルダ配下に限定する。
    pub fn worktree_plan(
        &self,
        project_id: &str,
        name: &str,
        branch: &str,
        base: Option<&str>,
    ) -> Result<Value> {
        let g = self.git_req()?;
        let (git_root, display): (Option<String>, String) = self.db.with(|c| {
            c.query_row("SELECT git_root, display_name FROM projects WHERE id=?1 AND unregistered_at IS NULL", [project_id], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|_| AppError::not_found(tr!("プロジェクトが見つかりません", "Project not found")))
        })?;
        let root = PathBuf::from(git_root.ok_or_else(|| {
            AppError::unsupported(tr!(
                "Gitリポジトリではないためworktreeを作れません",
                "Can't create a worktree because it isn't a Git repository"
            ))
        })?);
        let name = name.trim();
        if name.is_empty()
            || name.len() > 64
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            || name.starts_with('.')
        {
            return Err(AppError::validation(tr!(
                "worktree名は英数字・-・_・.の64文字以内で入力してください",
                "Use letters, digits, -, _, and . for the worktree name, up to 64 characters"
            )));
        }
        let branch = branch.trim();
        if !g.check_branch_name(&root, branch) {
            return Err(AppError::validation(tr!(
                "ブランチ名がGitの規則に合いません",
                "The branch name isn't valid in Git"
            )));
        }
        let base = base
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("HEAD");
        let base_commit = g.resolve(&root, base).ok_or_else(|| {
            AppError::validation(trf!(
                "基準「{base}」をコミットに解決できません",
                "Can't resolve base “{base}” to a commit"
            ))
        })?;
        let slug: String = display
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let path = self
            .paths
            .worktrees
            .join(format!(
                "{slug}-{}",
                &project_id[project_id.len().saturating_sub(6)..]
            ))
            .join(name);
        if path.exists() {
            return Err(AppError::conflict(tr!(
                "同じ名前のworktreeが既に存在します",
                "A worktree with the same name already exists"
            )));
        }
        let exists = g.branch_exists(&root, branch);
        if exists
            && g.worktree_list(&root)
                .iter()
                .any(|w| w.branch.as_deref() == Some(branch))
        {
            return Err(AppError::conflict(tr!(
                "このブランチは別のworktreeで使用中です",
                "This branch is in use by another worktree"
            )));
        }
        let plan = json!({
            "projectId": project_id, "root": root.to_string_lossy(), "path": path.to_string_lossy(), "name": name,
            "branch": branch, "newBranch": !exists, "base": base, "baseCommit": base_commit,
        });
        let id = save_plan(self, "worktree", &plan, 15)?;
        Ok(json!({
            "planId": id, "path": path.to_string_lossy(), "displayPath": crate::util::display_path(&path),
            "branch": branch, "newBranch": !exists, "base": base, "baseCommit": base_commit,
            "notes": if exists { vec![tr!("既存のブランチをcheckoutします（新規作成しません）", "Checks out the existing branch (doesn't create one)").to_string()] } else { vec![trf!("{base}から新しいブランチを作成します", "Creates a new branch from {base}")] },
        }))
    }

    pub fn worktree_create(&self, plan_id: &str) -> Result<Value> {
        let g = self.git_req()?;
        let plan = take_plan(self, plan_id, "worktree")?;
        let root = PathBuf::from(plan["root"].as_str().unwrap_or(""));
        let path = PathBuf::from(plan["path"].as_str().unwrap_or(""));
        if !path.starts_with(&self.paths.worktrees) {
            return Err(AppError::validation(tr!(
                "作成先がアプリ管理フォルダ外です",
                "The location is outside the app's managed folder"
            )));
        }
        if path.exists() {
            return Err(AppError::conflict(tr!(
                "作成先が既に存在します",
                "The location already exists"
            )));
        }
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let branch = plan["branch"].as_str().unwrap_or("");
        let new_branch = plan["newBranch"].as_bool().unwrap_or(true);
        if new_branch && g.branch_exists(&root, branch) {
            return Err(AppError::conflict(tr!(
                "計画後に同名のブランチが作られました。もう一度プレビューしてください",
                "A branch with the same name was created after planning. Preview again"
            )));
        }
        let base_commit = plan["baseCommit"].as_str().unwrap_or("HEAD");
        g.worktree_add(&root, &path, branch, base_commit, new_branch)
            .map_err(|e| {
                AppError::new(
                    ErrorCode::Io,
                    trf!(
                        "worktreeを作成できませんでした: {}",
                        "Couldn't create the worktree: {}",
                        crate::util::truncate(&e, 300)
                    ),
                )
            })?;
        let canonical = std::fs::canonicalize(&path)?;
        let id = new_id("wt");
        self.db.with(|c| {
            crate::app::units::free_worktree_path(c, &canonical.to_string_lossy())?;
            c.execute(
                "INSERT INTO worktrees(id, project_id, canonical_path, branch, base_ref, base_commit, managed, created_at) VALUES(?1,?2,?3,?4,?5,?6,1,?7)",
                params![id, plan["projectId"].as_str(), canonical.to_string_lossy(), branch, plan["base"].as_str(), base_commit, now_str()],
            )?;
            Ok(())
        })?;
        self.emit("worktrees", Some(&id));
        Ok(json!({ "id": id, "path": canonical.to_string_lossy(), "branch": branch }))
    }

    /// 削除前に稼働中run・変更・未追跡を検査する。問題があれば削除しない（--forceは使わない）。
    pub fn worktree_check_remove(&self, worktree_id: &str) -> Result<Value> {
        let (path, root): (String, Option<String>) = self.db.with(|c| {
            c.query_row(
                "SELECT w.canonical_path, COALESCE(w.clone_path, p.git_root) FROM worktrees w JOIN projects p ON p.id=w.project_id WHERE w.id=?1 AND w.removed_at IS NULL AND w.unit_id IS NULL",
                [worktree_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| AppError::not_found(tr!("worktreeが見つかりません", "Worktree not found")))
        })?;
        let live: i64 = self.db.with(|c| Ok(c.query_row("SELECT count(*) FROM runs WHERE worktree_id=?1 AND process_state IN ('starting','running','stopping')", [worktree_id], |r| r.get(0))?))?;
        let g = self.git_req()?;
        let p = Path::new(&path);
        let mut blockers = vec![];
        if live > 0 {
            blockers.push(trf!(
                "稼働中のセッションが{live}件あります",
                "Running sessions: {live}"
            ));
        }
        let mut dirty = vec![];
        if p.is_dir() {
            match g.status(p) {
                Ok(st) => {
                    for e in st.iter().take(50) {
                        dirty.push(json!({ "path": e.path, "untracked": e.untracked, "staged": e.staged.to_string(), "unstaged": e.unstaged.to_string() }));
                    }
                    if !st.is_empty() {
                        blockers.push(trf!(
                            "未コミットの変更・未追跡ファイルが{}件あります",
                            "Uncommitted or untracked files: {}",
                            st.len()
                        ));
                    }
                }
                Err(_) => blockers
                    .push(tr!("Gitの状態を確認できません", "Can't check the Git status").into()),
            }
        }
        Ok(
            json!({ "worktreeId": worktree_id, "path": path, "root": root, "exists": p.is_dir(), "blockers": blockers, "dirty": dirty, "canRemove": blockers.is_empty() }),
        )
    }

    pub fn worktree_remove(&self, worktree_id: &str) -> Result<Value> {
        let check = self.worktree_check_remove(worktree_id)?;
        if check["canRemove"] != true {
            return Err(AppError::conflict(trf!(
                "worktreeを削除しません: {}",
                "The worktree won't be deleted: {}",
                check["blockers"]
                    .as_array()
                    .map(|a| a
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(tr!("、", ", ")))
                    .unwrap_or_default()
            )));
        }
        let g = self.git_req()?;
        let path = PathBuf::from(check["path"].as_str().unwrap_or(""));
        if check["exists"] == true {
            let root = PathBuf::from(check["root"].as_str().unwrap_or(""));
            g.worktree_remove(&root, &path).map_err(|e| {
                AppError::conflict(trf!(
                    "git worktree removeが拒否しました: {}",
                    "git worktree remove refused: {}",
                    crate::util::truncate(&e, 300)
                ))
            })?;
        }
        self.db.with(|c| {
            c.execute(
                "UPDATE worktrees SET removed_at=?2 WHERE id=?1",
                params![worktree_id, now_str()],
            )?;
            Ok(())
        })?;
        self.emit("worktrees", Some(worktree_id));
        Ok(json!({ "removed": true, "branchKept": true }))
    }
}
