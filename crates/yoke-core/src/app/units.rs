//! テーマ（複数リポジトリの作業単位）。DEC-20261126-themes。
//!
//! プロジェクトのルート（例: `~/dev/main`。それ自体はGitリポジトリではない）の配下にある本線のクローンから、
//! `<作成先>/<slug>/` に各リポジトリのgit worktreeと config（TASK.md・theme.json・毎回渡るルール）をまとめて作る。
//! 構成は ai-secretary の `secretary theme` と同じ（`domain::workspace_unit`）。
//!
//! - 作成は plan→create の2段階。plan で各リポジトリのcheckout方法（手元/origin/新規/detached）と問題を示す。
//! - 本線のクローンのブランチは切り替えない。同じブランチが別の場所で開かれていれば作らない。
//! - 片付けは未コミット・未push・稼働中のセッション/シェルがあれば止め、`git worktree remove` に --force を使わない。
//!   config などの残りは `<作成先>/.archive/` へ移して残し、ブランチは消さない。

use super::{Core, save_plan, take_plan};
use crate::adapters::git::Git;
use crate::domain::workspace_unit::{self as wu, CheckoutMode, ThemeMeta, ThemeRepo};
use crate::error::{AppError, ErrorCode, Result};
use crate::util::{display_path, new_id, now_str, truncate};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use yoke_i18n::{tr, trf};

const FETCH_TIMEOUT: Duration = Duration::from_secs(180);
/// 大きいリポジトリ（productionmaster等）はファイルの取り出しに数分かかる
const CHECKOUT_TIMEOUT: Duration = Duration::from_secs(1800);
const MAX_REPOS: usize = 12;
const MAX_DISCOVERED: usize = 100;
const ARCHIVE_DIR: &str = ".archive";
/// テーマにコピーするプロジェクトのルートの設定（secretaryと同じ。振り分けhookは自分の場所からルートを決めるのでリンクにしない）
const CLAUDE_FILES: &[&str] = &["settings.json", "hooks/dispatch_repo_hooks.py"];

/// プロジェクトのルート配下のリポジトリ（本線のクローン）。
#[derive(Debug, Clone)]
pub struct RepoInfo {
    /// ルートからの相対パス（例: careercloud/careercloud-unittest）。rendererとの受け渡しに使う
    pub rel: String,
    /// フォルダ名（テーマ内のフォルダ名になる）
    pub folder: String,
    pub path: PathBuf,
}

fn is_main_clone(p: &Path) -> bool {
    // worktree（.gitがファイル）は本線ではないので数えない
    std::fs::symlink_metadata(p.join(".git"))
        .map(|m| m.is_dir())
        .unwrap_or(false)
}

fn visible_dirs(d: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(d) else {
        return vec![];
    };
    let mut v: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .filter(|e| {
            // フォルダへのsymlinkは辿る（secretaryと同じ。例: 別の場所のクローンをグループの下へリンク）。
            // 深さは2段に固定しているのでリンクの循環で止まらない
            !e.file_name().to_string_lossy().starts_with('.') && e.path().is_dir()
        })
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

/// ルートの直下と1つ下（<グループ>/<リポジトリ>）にある本線のクローン。ルート自体がリポジトリなら空。
pub fn discover_repos(root: &Path) -> Vec<RepoInfo> {
    let mut out = vec![];
    if root.join(".git").exists() {
        return out;
    }
    let mut push = |p: &Path| {
        let rel = p
            .strip_prefix(root)
            .map(|r| r.to_string_lossy().to_string())
            .unwrap_or_default();
        let folder = p
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        if !rel.is_empty() && out.len() < MAX_DISCOVERED {
            out.push(RepoInfo {
                rel,
                folder,
                path: p.to_path_buf(),
            });
        }
    };
    for child in visible_dirs(root) {
        if is_main_clone(&child) {
            push(&child);
            continue;
        }
        for gc in visible_dirs(&child) {
            if is_main_clone(&gc) {
                push(&gc);
            }
        }
    }
    out
}

/// テーマとしてDBに登録された1件（worktree込み）。
struct UnitRow {
    id: String,
    project_id: String,
    slug: String,
    path: PathBuf,
    origin: String,
    created_at: String,
}

pub(crate) struct UnitRepoRow {
    worktree_id: String,
    pub(crate) folder: String,
    path: PathBuf,
    clone: PathBuf,
    branch: String,
    base_ref: Option<String>,
    base_commit: Option<String>,
    mode: Option<String>,
}

/// 削除済みの行が同じパスを持っていると一意制約に当たるので、削除済みの行のパスをずらす。
pub(crate) fn free_worktree_path(c: &Connection, path: &str) -> Result<()> {
    c.execute(
        "UPDATE worktrees SET canonical_path = canonical_path || '#removed:' || id WHERE canonical_path=?1 AND removed_at IS NOT NULL",
        [path],
    )?;
    Ok(())
}

fn local_iso_now() -> String {
    chrono::Local::now()
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

impl Core {
    fn git_or_err(&self) -> Result<&Git> {
        self.git.as_ref().ok_or_else(|| {
            AppError::unsupported(tr!(
                "gitが見つかりません（Xcode Command Line Toolsを導入してください）",
                "git was not found (install Xcode Command Line Tools)"
            ))
        })
    }

    /// テーマの作成先。設定 `workspaceUnitsRoot`（空なら `~/dev/worktrees`。secretaryの既定と同じ）。
    pub fn units_root(&self) -> PathBuf {
        let home = crate::adapters::probe::home();
        match self
            .setting("workspaceUnitsRoot")
            .and_then(|v| v.as_str().map(str::trim).map(str::to_string))
            .filter(|s| !s.is_empty())
        {
            Some(s) => match s.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None => PathBuf::from(s),
            },
            // デモでは実データの置き場（~/dev/worktrees）に書かない
            None if self.mode == super::Mode::Demo => self.paths.root.join("worktrees"),
            None => home.join("dev").join("worktrees"),
        }
    }

    /// テーマに使えるプロジェクトのリポジトリ（DEC-20261126-project-repository-list）と基準フォルダ（任意）。
    pub(crate) fn unit_project(
        &self,
        project_id: &str,
    ) -> Result<(Option<PathBuf>, Vec<RepoInfo>)> {
        let base: Option<String> = self.db.with(|c| {
            c.query_row(
                "SELECT canonical_path FROM projects WHERE id=?1 AND unregistered_at IS NULL",
                [project_id],
                |r| r.get(0),
            )
            .map_err(|_| {
                AppError::not_found(tr!("プロジェクトが見つかりません", "Project not found"))
            })
        })?;
        let repos: Vec<RepoInfo> = self
            .project_repo_rows(project_id)?
            .iter()
            .map(|r| r.info())
            .collect();
        if repos.is_empty() {
            return Err(AppError::unsupported(tr!(
                "このプロジェクトにはリポジトリがありません。プロジェクト設定でリポジトリを追加してください",
                "This project has no repositories. Add one in the project's settings"
            )));
        }
        Ok((base.map(PathBuf::from), repos))
    }

    /// rendererから受け取った名前を、プロジェクトのリポジトリに限って解決する。
    fn find_repo(&self, project_id: &str, rel: &str) -> Result<RepoInfo> {
        self.unit_project(project_id)?
            .1
            .into_iter()
            .find(|r| r.rel == rel)
            .ok_or_else(|| {
                AppError::not_found(trf!(
                    "リポジトリ「{rel}」はこのプロジェクトにありません",
                    "Repository “{rel}” is not in this project"
                ))
            })
    }

    /// プロジェクトの実体のパス（symlinkを解決したもの）。theme.jsonのクローンがこのプロジェクトのものかの判定に使う。
    fn project_canonical(&self, project_id: &str) -> Result<HashSet<PathBuf>> {
        Ok(self
            .project_repo_rows(project_id)?
            .into_iter()
            .map(|r| r.canonical)
            .collect())
    }

    /// プロジェクトのリポジトリと、本線のクローンの現在のブランチ。
    pub fn project_repos(&self, project_id: &str) -> Result<Vec<Value>> {
        let (_, repos) = self.unit_project(project_id)?;
        let g = self.git.as_ref();
        Ok(repos
            .into_iter()
            .map(|r| {
                json!({
                    "repo": r.rel, "folder": r.folder, "displayPath": display_path(&r.path),
                    "branch": g.and_then(|g| g.branch(&r.path)),
                    "originSlug": g.and_then(|g| g.origin_url(&r.path)).and_then(|u| wu::github_slug(&u)),
                })
            })
            .collect())
    }

    /// ブランチの候補（手元・origin）、既定の分岐元、別の場所で開かれているブランチ。
    pub fn project_repo_branches(&self, project_id: &str, rel: &str) -> Result<Value> {
        let g = self.git_or_err()?;
        let repo = self.find_repo(project_id, rel)?;
        let (local, remote) = g.list_branches(&repo.path, 300);
        let checked: Vec<Value> = g
            .checked_out(&repo.path)
            .into_iter()
            .map(|(b, p)| json!({ "branch": b, "displayPath": display_path(Path::new(&p)) }))
            .collect();
        Ok(json!({
            "repo": rel, "current": g.branch(&repo.path), "defaultBase": g.default_base(&repo.path),
            "local": local, "remote": remote, "checkedOut": checked, "hasOrigin": g.origin_url(&repo.path).is_some(),
        }))
    }

    /// テーマの作成計画（作成はしない。fetchを選んだ場合だけoriginから取得する）。
    pub fn unit_plan(&self, project_id: &str, req: &Value) -> Result<Value> {
        let (base, found) = self.unit_project(project_id)?;
        self.plan_unit(Some(project_id), None, base, found, req)
    }

    /// 新しいプロジェクトと、その作業フォルダをまとめて計画する（DEC-20261203-read-only-main-clone）。プロジェクトは unit_create で
    /// 作業フォルダができたときだけ作る（途中で失敗したらプロジェクトも残さない）。
    pub fn project_plan(
        &self,
        name: &str,
        picks: &Value,
        base_pick: Option<&str>,
        req: &Value,
    ) -> Result<Value> {
        let (name, repos, base) = self.project_spec(name, picks, base_pick)?;
        if repos.is_empty() {
            return Err(AppError::validation(tr!(
                "リポジトリを1つ以上選んでください",
                "Choose at least one repository"
            )));
        }
        let new_project = json!({
            "name": name,
            "repos": repos.iter().map(|r| json!({ "rel": r.rel, "folder": r.folder, "path": r.path.to_string_lossy() })).collect::<Vec<_>>(),
        });
        // 作業フォルダには、選んだリポジトリをすべて入れる（リポジトリごとのブランチの指定は残す）
        let mut req = req.clone();
        if req
            .get("repos")
            .and_then(Value::as_array)
            .is_none_or(|a| a.is_empty())
        {
            req["repos"] = json!(
                repos
                    .iter()
                    .map(|r| json!({ "repo": r.rel }))
                    .collect::<Vec<_>>()
            );
        }
        self.plan_unit(None, Some(new_project), base, repos, &req)
    }

    /// 作業フォルダの計画。project_id が None なら new_project（まだないプロジェクト）の作業フォルダ。
    fn plan_unit(
        &self,
        project_id: Option<&str>,
        new_project: Option<Value>,
        base: Option<PathBuf>,
        found: Vec<RepoInfo>,
        req: &Value,
    ) -> Result<Value> {
        let g = self.git_or_err()?;
        let slug = req
            .get("slug")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        wu::validate_slug(&slug).map_err(AppError::validation)?;
        let units_root = self.units_root();
        if !units_root.is_absolute() {
            return Err(AppError::validation(tr!(
                "作業フォルダの作成先は絶対パスで設定してください",
                "Set the location for working folders as an absolute path"
            )));
        }
        let mut slug = slug;
        let mut dest = units_root.join(&slug);
        let mut problems: Vec<String> = vec![];
        let mut warnings: Vec<String> = vec![];
        let items = req
            .get("repos")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if items.is_empty() {
            return Err(AppError::validation(tr!(
                "リポジトリを1つ以上選んでください",
                "Choose at least one repository"
            )));
        }
        if items.len() > MAX_REPOS {
            return Err(AppError::validation(trf!(
                "リポジトリは{MAX_REPOS}個までです",
                "Up to {MAX_REPOS} repositories"
            )));
        }
        let common_branch = req
            .get("branch")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| wu::default_branch(&slug));
        let common_base = req
            .get("base")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let goal = req
            .get("goal")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let focus = req
            .get("focus")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if goal.chars().count() > wu::MAX_GOAL_CHARS {
            return Err(AppError::validation(tr!(
                "Goalが長すぎます",
                "The goal is too long"
            )));
        }
        if focus.chars().count() > wu::MAX_FOCUS_CHARS || focus.contains('\n') {
            return Err(AppError::validation(tr!(
                "今やる1件は1行（2000文字以内）で入力してください",
                "The current focus must be one line (up to 2000 characters)"
            )));
        }
        let mut issues: Vec<String> = vec![];
        for k in req
            .get("issues")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let k = k.as_str().unwrap_or("").trim().to_string();
            if k.is_empty() {
                continue;
            }
            wu::validate_issue_key(&k).map_err(AppError::validation)?;
            if !issues.contains(&k) {
                issues.push(k);
            }
        }
        if issues.len() > wu::MAX_ISSUES {
            return Err(AppError::validation(trf!(
                "課題キーは{}個までです",
                "Up to {} issue keys",
                wu::MAX_ISSUES
            )));
        }

        // 対象リポジトリを解決（見つかったものだけ。フォルダ名の重複はテーマ内でぶつかるので拒否）
        let mut targets: Vec<(RepoInfo, String, bool)> = vec![];
        let mut folders = HashSet::new();
        for it in &items {
            let rel = it.get("repo").and_then(Value::as_str).unwrap_or("");
            let repo = found
                .iter()
                .find(|r| r.rel == rel)
                .cloned()
                .ok_or_else(|| {
                    AppError::not_found(trf!(
                        "リポジトリ「{rel}」はこのプロジェクトにありません",
                        "Repository “{rel}” is not in this project"
                    ))
                })?;
            if !folders.insert(repo.folder.clone()) {
                return Err(AppError::validation(trf!(
                    "フォルダ名「{}」のリポジトリを2回選んでいます（作業フォルダ内で同じフォルダ名になります）",
                    "Two repositories would use the folder name “{}” in the working folder",
                    repo.folder
                )));
            }
            let branch = it
                .get("branch")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| common_branch.clone());
            let detached = it.get("detached").and_then(Value::as_bool).unwrap_or(false);
            targets.push((repo, branch, detached));
        }

        // 同じブランチをこのプロジェクトの作業フォルダですでに開いていれば、その作業フォルダを共有する（DEC-20261127-second-task-same-branch）。
        // 作業フォルダは作らず、タスクだけ作ってそこで起動する。共有は要求したとき（新しい作業）だけ
        let allow_share = req
            .get("allowShare")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let shared = match project_id {
            Some(pid) if allow_share => self.shared_unit_for(pid, &targets)?,
            _ => None,
        };
        if let Some(uid) = shared {
            let u = self.unit_get(&uid)?;
            let live = u["liveRuns"].as_i64().unwrap_or(0);
            if live > 0 {
                warnings.push(trf!(
                    "作業フォルダ「{}」では別のセッションが{live}件動いています。同じファイルを同時に編集することがあります", "Other sessions running in working folder “{}”: {live}. They may edit the same files",
                    u["slug"].as_str().unwrap_or("")
                ));
            }
            let repos: Vec<Value> = targets
                .iter()
                .map(|(repo, branch, _)| {
                    json!({
                        "repo": repo.rel, "folder": repo.folder, "branch": branch, "mode": "shared",
                        "modeLabel": trf!("既存の作業フォルダで {branch} を開いています", "{branch} is open in an existing working folder"), "problem": null,
                    })
                })
                .collect();
            return Ok(json!({
                "planId": null, "ok": true, "slug": u["slug"], "path": u["path"], "displayPath": u["displayPath"],
                "repos": repos, "problems": [], "warnings": warnings, "files": [],
                "sharedUnit": {
                    "id": u["id"], "slug": u["slug"], "displayPath": u["displayPath"],
                    "branchSummary": u["branchSummary"], "liveRuns": live,
                },
            }));
        }

        // 作業フォルダ名の重複。名前を自動で付けている場合は連番を付ける（ブランチが別なら別の作業フォルダ）
        let auto_slug = req
            .get("autoSlug")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut slug_changed = false;
        if self.unit_path_taken(&dest)? {
            let free = if auto_slug {
                (2..100)
                    .map(|n| format!("{slug}-{n}"))
                    .filter(|s| wu::validate_slug(s).is_ok())
                    .find(|s| !self.unit_path_taken(&units_root.join(s)).unwrap_or(true))
            } else {
                None
            };
            match free {
                Some(s) => {
                    slug = s;
                    dest = units_root.join(&slug);
                    slug_changed = true;
                }
                None => problems.push(trf!(
                    "{} は既にあります。別の名前にするか、先に片付けてください",
                    "{} already exists. Use another name or clean it up first",
                    display_path(&dest)
                )),
            }
        }

        // originから取得（並列。失敗しても手元の情報で計画する）
        let fetch = req.get("fetch").and_then(Value::as_bool).unwrap_or(true);
        if fetch {
            let results: Vec<(String, std::result::Result<(), String>)> = std::thread::scope(|s| {
                let hs: Vec<_> = targets
                    .iter()
                    .filter(|(r, _, _)| g.origin_url(&r.path).is_some())
                    .map(|(r, _, _)| {
                        let folder = r.folder.clone();
                        let path = r.path.clone();
                        s.spawn(move || (folder, g.fetch_origin(&path, FETCH_TIMEOUT)))
                    })
                    .collect();
                hs.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            for (folder, r) in results {
                if let Err(e) = r {
                    warnings.push(trf!(
                        "{folder} の fetch に失敗しました（手元の情報で計画しています）: {}",
                        "fetch failed for {folder} (planned with local information): {}",
                        truncate(&e, 160)
                    ));
                }
            }
        }

        let mut repos: Vec<Value> = vec![];
        let mut any_problem = !problems.is_empty();
        for (repo, branch, detached) in &targets {
            let p = &repo.path;
            let origin_slug = g.origin_url(p).and_then(|u| wu::github_slug(&u));
            let mut problem: Option<String> = None;
            let (mode, base, commit): (CheckoutMode, String, Option<String>);
            if *detached {
                // ブランチ・originのブランチ・コミットの順に解決して、そのコミットを開く
                let c = g
                    .resolve(p, &format!("refs/heads/{branch}"))
                    .or_else(|| g.resolve(p, &format!("refs/remotes/origin/{branch}")))
                    .or_else(|| g.resolve(p, branch));
                if c.is_none() {
                    problem = Some(trf!(
                        "「{branch}」がブランチにもコミットにも見つかりません",
                        "“{branch}” was not found as a branch or commit"
                    ));
                }
                (mode, base, commit) = (CheckoutMode::Detached, branch.clone(), c);
            } else if !g.check_branch_name(p, branch) {
                problem = Some(trf!(
                    "ブランチ名「{branch}」がGitの規則に合いません",
                    "Branch name “{branch}” isn't valid in Git"
                ));
                (mode, base, commit) = (CheckoutMode::New, String::new(), None);
            } else if g.branch_exists(p, branch) {
                if let Some(opened) = g.checked_out(p).get(branch.as_str()) {
                    problem = Some(match self.unit_slug_at(Path::new(opened)) {
                        // yokeの作業フォルダで開いているが、選んだリポジトリがその作業フォルダと合わず共有できない
                        Some(s) => trf!(
                            "{branch} は作業フォルダ「{s}」（{}）で開いています。同じブランチは2か所で開けません。その作業フォルダを使うには、リポジトリをその作業フォルダにあるものだけにしてください。別のブランチ名にもできます",
                            "{branch} is open in working folder “{s}” ({}). A branch can't be open in two places. To use that working folder, choose only repositories in it, or use another branch name",
                            display_path(Path::new(opened))
                        ),
                        None => trf!(
                            "{branch} は {} で開いています。同じブランチは2か所で開けません。そちらを別のブランチに切り替えるか、別のブランチ名にするか、「コミットを開く（detached）」を選んでください",
                            "{branch} is open at {}. A branch can't be open in two places. Switch that one, use another branch name, or open the commit (detached)",
                            display_path(Path::new(opened))
                        ),
                    });
                }
                (mode, base, commit) = (
                    CheckoutMode::Existing,
                    branch.clone(),
                    g.resolve(p, &format!("refs/heads/{branch}")),
                );
            } else if g.remote_branch_exists(p, branch) {
                (mode, base, commit) = (
                    CheckoutMode::Remote,
                    format!("origin/{branch}"),
                    g.resolve(p, &format!("refs/remotes/origin/{branch}")),
                );
            } else {
                let b = common_base.clone().or_else(|| g.default_base(p));
                match b {
                    None => {
                        problem = Some(
                            tr!(
                                "既定ブランチが分かりません。分岐元を指定してください",
                                "The default branch is unknown. Specify where to branch from"
                            )
                            .into(),
                        );
                        (mode, base, commit) = (CheckoutMode::New, String::new(), None);
                    }
                    Some(b) => {
                        let c = g.resolve(p, &b);
                        if c.is_none() {
                            problem = Some(trf!(
                                "分岐元 {b} が見つかりません",
                                "Starting point {b} was not found"
                            ));
                        }
                        (mode, base, commit) = (CheckoutMode::New, b, c);
                    }
                }
            }
            if problem.is_none() && commit.is_none() {
                problem = Some(tr!("コミットを解決できません", "Can't resolve the commit").into());
            }
            any_problem |= problem.is_some();
            repos.push(json!({
                "repo": repo.rel, "folder": repo.folder, "clone": repo.path.to_string_lossy(), "cloneDisplay": display_path(&repo.path),
                "originSlug": origin_slug, "branch": branch, "mode": mode.as_str(), "modeLabel": mode.describe(&base),
                "base": base, "baseCommit": commit, "problem": problem,
                "currentBranch": g.branch(p),
            }));
        }

        let ok = !any_problem;
        let files = vec![
            trf!("{slug}.code-workspace（Cursor で開く）", "{slug}.code-workspace (opens in Cursor)"),
            tr!("CLAUDE.md（config/.cursor/rules/workspace の .mdc へのリンク）", "CLAUDE.md (link to the .mdc in config/.cursor/rules/workspace)").to_string(),
            tr!("config/TASK.md・config/theme.json・config/docs/", "config/TASK.md, config/theme.json, config/docs/").to_string(),
            tr!(".claude/（プロジェクトのルートの settings.json と hooks の振り分けのコピー。あれば）", ".claude/ (copy of the project root's settings.json and hooks dispatcher, if any)")
                .to_string(),
        ];
        let mut plan_id: Option<String> = None;
        if ok {
            // 既定の作業フォルダにする（新しいプロジェクトでは常に）
            let make_home = new_project.is_some()
                || req
                    .get("makeHome")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            let plan = json!({
                "projectId": project_id, "newProject": new_project, "makeHome": make_home,
                "base": base.as_ref().map(|b| b.to_string_lossy().to_string()), "unitsRoot": units_root.to_string_lossy(),
                "slug": slug, "dest": dest.to_string_lossy(), "repos": repos, "goal": goal, "focus": focus, "issues": issues,
            });
            plan_id = Some(save_plan(self, "unit", &plan, 30)?);
        }
        Ok(json!({
            "planId": plan_id, "ok": ok, "slug": slug, "path": dest.to_string_lossy(), "displayPath": display_path(&dest),
            "repos": repos, "problems": problems, "warnings": warnings, "files": files,
            "slugChanged": slug_changed,
        }))
    }

    /// 選んだリポジトリのすべてで、同じブランチを開いている（このプロジェクトの）作業フォルダ。新しいものを優先する。
    /// 作業フォルダ側にほかのリポジトリがあってもよい。detachedを含む要求は共有しない。
    fn shared_unit_for(
        &self,
        project_id: &str,
        targets: &[(RepoInfo, String, bool)],
    ) -> Result<Option<String>> {
        if targets.is_empty() || targets.iter().any(|(_, _, d)| *d) {
            return Ok(None);
        }
        let Some(g) = self.git.as_ref() else {
            return Ok(None);
        };
        let ids: Vec<String> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id FROM workspace_units WHERE project_id=?1 AND removed_at IS NULL ORDER BY created_at DESC, rowid DESC")?;
            let v = st
                .query_map([project_id], |r| r.get(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        for id in ids {
            let rows = self.unit_repo_rows(&id)?;
            let all = targets.iter().all(|(repo, branch, _)| {
                let clone = canon(&repo.path);
                rows.iter().any(|r| {
                    &r.branch == branch
                        && r.path.is_dir()
                        && canon(&r.clone) == clone
                        && g.branch(&r.path).as_deref() == Some(branch.as_str())
                })
            });
            if all {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// そのパスに作業フォルダ（ファイル・リンクを含む）があるか、登録中の作業フォルダが使っているか。
    fn unit_path_taken(&self, dest: &Path) -> Result<bool> {
        if dest.exists() || std::fs::symlink_metadata(dest).is_ok() {
            return Ok(true);
        }
        let n: i64 = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM workspace_units WHERE canonical_path=?1 AND removed_at IS NULL",
                [dest.to_string_lossy()],
                |r| r.get(0),
            )?)
        })?;
        Ok(n > 0)
    }

    /// そのworktreeを含む、登録中の作業フォルダの名前。
    fn unit_slug_at(&self, wt: &Path) -> Option<String> {
        let p = std::fs::canonicalize(wt).unwrap_or_else(|_| wt.to_path_buf());
        self.db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT u.slug FROM worktrees w JOIN workspace_units u ON u.id=w.unit_id
                     WHERE w.canonical_path=?1 AND w.removed_at IS NULL AND u.removed_at IS NULL",
                    [p.to_string_lossy()],
                    |r| r.get(0),
                )
                .ok())
            })
            .ok()
            .flatten()
    }

    /// 計画どおりにテーマを作る。worktreeの作成に失敗したら、作ったものを戻す（--forceは使わない）。
    pub fn unit_create(&self, plan_id: &str) -> Result<Value> {
        let g = self.git_or_err()?;
        let plan = take_plan(self, plan_id, "unit")?;
        let project_id = plan["projectId"].as_str().unwrap_or("").to_string();
        // 新しいプロジェクトの作業フォルダ（DEC-20261203-read-only-main-clone）：プロジェクトは最後に作業フォルダと同じトランザクションで作る
        let new_project = plan.get("newProject").filter(|v| v.is_object()).cloned();
        let make_home = plan["makeHome"].as_bool().unwrap_or(false);
        let base = if new_project.is_some() {
            plan["base"].as_str().map(PathBuf::from)
        } else {
            let (base, _) = self.unit_project(&project_id)?;
            if base
                .as_ref()
                .map(|b| b.to_string_lossy().to_string())
                .as_deref()
                != plan["base"].as_str()
            {
                return Err(AppError::conflict(tr!(
                    "プロジェクトの基準フォルダが変わりました。もう一度確認してください",
                    "The project's base folder changed. Review again"
                )));
            }
            base
        };
        let units_root = PathBuf::from(plan["unitsRoot"].as_str().unwrap_or(""));
        if units_root != self.units_root() {
            return Err(AppError::conflict(tr!(
                "作業フォルダの作成先の設定が変わりました。もう一度確認してください",
                "The location setting for working folders changed. Review again"
            )));
        }
        let slug = plan["slug"].as_str().unwrap_or("").to_string();
        wu::validate_slug(&slug).map_err(AppError::validation)?;
        std::fs::create_dir_all(&units_root)?;
        let units_root = std::fs::canonicalize(&units_root)?;
        let dest = units_root.join(&slug);
        if std::fs::symlink_metadata(&dest).is_ok() {
            return Err(AppError::conflict(trf!(
                "{} は既にあります",
                "{} already exists",
                display_path(&dest)
            )));
        }
        let repos = plan["repos"].as_array().cloned().unwrap_or_default();
        // 計画後の変化を確認（同名ブランチが作られた・同じブランチが別の場所で開かれた）
        for r in &repos {
            let clone = PathBuf::from(r["clone"].as_str().unwrap_or(""));
            let branch = r["branch"].as_str().unwrap_or("");
            match r["mode"].as_str() {
                Some("new") | Some("remote") if g.branch_exists(&clone, branch) => {
                    return Err(AppError::conflict(trf!(
                        "計画後に {} にブランチ {branch} が作られました。もう一度確認してください",
                        "Branch {branch} was created in {} after planning. Review again",
                        r["folder"].as_str().unwrap_or("")
                    )));
                }
                Some("existing") if g.checked_out(&clone).contains_key(branch) => {
                    return Err(AppError::conflict(trf!(
                        "計画後に {branch} が別の場所で開かれました。もう一度確認してください",
                        "{branch} was opened elsewhere after planning. Review again"
                    )));
                }
                _ => {}
            }
        }

        std::fs::create_dir(&dest)?;
        let mut created: Vec<(PathBuf, PathBuf, String, bool)> = vec![];
        for r in &repos {
            let clone = PathBuf::from(r["clone"].as_str().unwrap_or(""));
            let folder = r["folder"].as_str().unwrap_or("");
            let wt = dest.join(folder);
            let mode = r["mode"].as_str().unwrap_or("");
            let branch = r["branch"].as_str().unwrap_or("");
            // 新規・detachedは計画で確認したコミットから作る
            let start = r["baseCommit"].as_str().unwrap_or("");
            if let Err(e) = g.worktree_add_mode(&clone, &wt, mode, branch, start, CHECKOUT_TIMEOUT)
            {
                let left = self.rollback_unit(g, &dest, &created);
                return Err(AppError::new(
                    ErrorCode::Io,
                    trf!(
                        "{folder} の作業フォルダを作れませんでした: {}{}",
                        "Couldn't create the working folder for {folder}: {}{}",
                        truncate(&e, 300),
                        if left.is_empty() {
                            tr!(
                                "。作ったものは戻しました",
                                ". What was created was rolled back"
                            )
                            .to_string()
                        } else {
                            trf!(
                                "。戻せなかったもの: {}",
                                ". Couldn't roll back: {}",
                                left.join(tr!("、", ", "))
                            )
                        }
                    ),
                ));
            }
            created.push((
                clone,
                wt,
                branch.to_string(),
                matches!(mode, "new" | "remote"),
            ));
        }

        // config・ルール・.code-workspace（失敗してもworktreeは残し、注意として返す）
        let mut warnings: Vec<String> = vec![];
        let mut claude_copied: Vec<String> = vec![];
        let rows: Vec<(String, String, String)> = repos
            .iter()
            .map(|r| {
                let mode = CheckoutMode::parse(r["mode"].as_str().unwrap_or(""))
                    .unwrap_or(CheckoutMode::New);
                (
                    r["folder"].as_str().unwrap_or("").to_string(),
                    r["originSlug"]
                        .as_str()
                        .or(r["folder"].as_str())
                        .unwrap_or("")
                        .to_string(),
                    wu::branch_label(
                        mode,
                        r["branch"].as_str().unwrap_or(""),
                        r["baseCommit"].as_str(),
                    ),
                )
            })
            .collect();
        let issues: Vec<String> = plan["issues"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let write = |warnings: &mut Vec<String>, rel: &str, text: &str| {
            let p = dest.join(rel);
            let r = p
                .parent()
                .map(std::fs::create_dir_all)
                .unwrap_or(Ok(()))
                .and_then(|_| std::fs::write(&p, text));
            if let Err(e) = r {
                warnings.push(trf!(
                    "{rel} を書けませんでした: {e}",
                    "Couldn't write {rel}: {e}"
                ));
            }
        };
        let rule_rel = format!("config/.cursor/rules/workspace/{slug}.mdc");
        // ルールに書く「触らない本線のクローン」：基準フォルダがあればその配下、無ければ各クローン
        let clones_desc = match &base {
            Some(b) => format!("`{}/...`", b.to_string_lossy()),
            None => repos
                .iter()
                .filter_map(|r| r["clone"].as_str())
                .map(|c| format!("`{c}`"))
                .collect::<Vec<_>>()
                .join(tr!("、", ", ")),
        };
        write(
            &mut warnings,
            &rule_rel,
            &wu::rule_text(&slug, &rows, &clones_desc),
        );
        write(
            &mut warnings,
            "config/TASK.md",
            &wu::task_text(
                &slug,
                plan["goal"].as_str().unwrap_or(""),
                &issues,
                plan["focus"].as_str().unwrap_or(""),
            ),
        );
        let folders: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
        write(
            &mut warnings,
            &format!("{slug}.code-workspace"),
            &wu::code_workspace(&folders),
        );
        if let Err(e) = std::fs::create_dir_all(dest.join("config/docs")) {
            warnings.push(trf!(
                "config/docs を作れませんでした: {e}",
                "Couldn't create config/docs: {e}"
            ));
        }
        #[cfg(unix)]
        if let Err(e) = std::os::unix::fs::symlink(&rule_rel, dest.join("CLAUDE.md")) {
            warnings.push(trf!(
                "CLAUDE.md のリンクを作れませんでした: {e}",
                "Couldn't create the CLAUDE.md link: {e}"
            ));
        }
        for rel in CLAUDE_FILES.iter().filter(|_| base.is_some()) {
            let src = base
                .as_ref()
                .map(|b| b.join(".claude").join(rel))
                .unwrap_or_default();
            if !src.is_file() {
                continue;
            }
            let to = dest.join(".claude").join(rel);
            let r = to
                .parent()
                .map(std::fs::create_dir_all)
                .unwrap_or(Ok(()))
                .and_then(|_| std::fs::copy(&src, &to).map(|_| ()));
            match r {
                Ok(()) => claude_copied.push(format!(".claude/{rel}")),
                Err(e) => warnings.push(trf!(
                    ".claude/{rel} をコピーできませんでした: {e}",
                    "Couldn't copy .claude/{rel}: {e}"
                )),
            }
        }
        let meta = ThemeMeta {
            slug: slug.clone(),
            name: slug.clone(),
            created_at: local_iso_now(),
            issues: issues.clone(),
            claude_settings: claude_copied,
            repos: repos
                .iter()
                .map(|r| ThemeRepo {
                    token: r["repo"].as_str().unwrap_or("").into(),
                    slug: r["originSlug"]
                        .as_str()
                        .or(r["folder"].as_str())
                        .unwrap_or("")
                        .into(),
                    clone: r["clone"].as_str().unwrap_or("").into(),
                    folder: r["folder"].as_str().unwrap_or("").into(),
                    branch: r["branch"].as_str().unwrap_or("").into(),
                    base: r["base"].as_str().unwrap_or("").into(),
                    mode: r["mode"].as_str().unwrap_or("").into(),
                })
                .collect(),
            created_by: Some("yoke".into()),
        };
        write(&mut warnings, "config/theme.json", &wu::theme_json(&meta));

        let id = new_id("unit");
        let now = now_str();
        let created_project = self.db.tx(|tx| {
            let project_id = match &new_project {
                Some(np) => {
                    let repos: Vec<RepoInfo> = np["repos"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .map(|r| RepoInfo {
                            rel: r["rel"].as_str().unwrap_or("").into(),
                            folder: r["folder"].as_str().unwrap_or("").into(),
                            path: PathBuf::from(r["path"].as_str().unwrap_or("")),
                        })
                        .collect();
                    super::project_repos::insert_project_tx(
                        tx,
                        np["name"].as_str().unwrap_or(""),
                        &repos,
                        base.as_deref(),
                        &now,
                    )?
                }
                None => project_id.clone(),
            };
            tx.execute(
                "INSERT INTO workspace_units(id, project_id, slug, canonical_path, origin, created_at) VALUES(?1,?2,?3,?4,'created',?5)",
                params![id, project_id, slug, dest.to_string_lossy(), now],
            )?;
            for r in &repos {
                let wt = dest.join(r["folder"].as_str().unwrap_or(""));
                let wt_s = std::fs::canonicalize(&wt).unwrap_or(wt).to_string_lossy().to_string();
                free_worktree_path(tx, &wt_s)?;
                tx.execute(
                    "INSERT INTO worktrees(id, project_id, canonical_path, branch, base_ref, base_commit, managed, created_at, unit_id, clone_path, folder, checkout_mode)
                     VALUES(?1,?2,?3,?4,?5,?6,1,?7,?8,?9,?10,?11)",
                    params![
                        new_id("wt"), project_id, wt_s, r["branch"].as_str(), r["base"].as_str().filter(|s| !s.is_empty()),
                        r["baseCommit"].as_str(), now, id, r["clone"].as_str(), r["folder"].as_str(), r["mode"].as_str()
                    ],
                )?;
            }
            if make_home {
                tx.execute(
                    "UPDATE projects SET home_unit_id=?2, updated_at=?3 WHERE id=?1",
                    params![project_id, id, now],
                )?;
            }
            Ok(new_project.is_some().then_some(project_id))
        });
        let created_project = match created_project {
            Ok(p) => p,
            Err(e) => {
                // 新しいプロジェクトを記録できなければ（名前が不正など）、作ったworktreeを戻す
                if new_project.is_some() {
                    let created: Vec<(PathBuf, PathBuf, String, bool)> = repos
                        .iter()
                        .map(|r| {
                            (
                                PathBuf::from(r["clone"].as_str().unwrap_or("")),
                                dest.join(r["folder"].as_str().unwrap_or("")),
                                r["branch"].as_str().unwrap_or("").to_string(),
                                matches!(r["mode"].as_str(), Some("new" | "remote")),
                            )
                        })
                        .collect();
                    self.rollback_unit(g, &dest, &created);
                }
                return Err(e);
            }
        };
        self.emit("units", Some(&id));
        self.emit("worktrees", None);
        self.emit("projects", created_project.as_deref());
        let mut u = self.unit_get(&id)?;
        u["warnings"] = json!(warnings);
        Ok(u)
    }

    /// 作成失敗時の後始末。作ったworktreeを（--forceなしで）外し、作ったブランチを消す。戻せなかったものを返す。
    fn rollback_unit(
        &self,
        g: &Git,
        dest: &Path,
        created: &[(PathBuf, PathBuf, String, bool)],
    ) -> Vec<String> {
        let mut left = vec![];
        for (clone, wt, branch, new_branch) in created.iter().rev() {
            match g.worktree_remove(clone, wt) {
                Ok(()) => {
                    if *new_branch {
                        // 作ったばかりで何もコミットしていないブランチだけ消す
                        if g.delete_branch(clone, branch).is_err() {
                            left.push(trf!("ブランチ {branch}", "branch {branch}"));
                        }
                    }
                }
                Err(_) => left.push(display_path(wt)),
            }
            g.worktree_prune(clone);
        }
        // 空になったテーマのフォルダだけ消す（中身があれば残す）
        let _ = std::fs::remove_dir(dest);
        if dest.exists() {
            left.push(display_path(dest));
        }
        left
    }

    fn unit_row(&self, id: &str) -> Result<UnitRow> {
        self.db.with(|c| {
            c.query_row(
                "SELECT id, project_id, slug, canonical_path, origin, created_at FROM workspace_units WHERE id=?1 AND removed_at IS NULL",
                [id],
                |r| {
                    Ok(UnitRow {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        slug: r.get(2)?,
                        path: PathBuf::from(r.get::<_, String>(3)?),
                        origin: r.get(4)?,
                        created_at: r.get(5)?,
                    })
                },
            )
            .map_err(|_| AppError::not_found(tr!("作業フォルダが見つかりません（片付け済みの可能性があります）", "Working folder not found (it may have been cleaned up)")))
        })
    }

    pub(crate) fn unit_repo_rows(&self, unit_id: &str) -> Result<Vec<UnitRepoRow>> {
        self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT w.id, w.folder, w.canonical_path, COALESCE(w.clone_path, p.git_root, ''), w.branch, w.base_ref, w.base_commit, w.checkout_mode
                 FROM worktrees w JOIN projects p ON p.id=w.project_id WHERE w.unit_id=?1 AND w.removed_at IS NULL ORDER BY w.rowid",
            )?;
            let rows = st
                .query_map([unit_id], |r| {
                    let path = PathBuf::from(r.get::<_, String>(2)?);
                    let folder: Option<String> = r.get(1)?;
                    Ok(UnitRepoRow {
                        worktree_id: r.get(0)?,
                        folder: folder.unwrap_or_else(|| {
                            path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()
                        }),
                        path,
                        clone: PathBuf::from(r.get::<_, String>(3)?),
                        branch: r.get(4)?,
                        base_ref: r.get(5)?,
                        base_commit: r.get(6)?,
                        mode: r.get(7)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    /// 起動・差分で使う、テーマの各リポジトリ（フォルダ名・worktreeのパス・基準コミット）。
    pub(crate) fn unit_repos_for_diff(
        &self,
        unit_id: &str,
    ) -> Result<(PathBuf, Vec<(String, PathBuf, Option<String>, String)>)> {
        let (u, archived, removed): (String, Option<String>, Option<String>) =
            self.db.with(|c| {
                c.query_row(
                "SELECT canonical_path, archived_path, removed_at FROM workspace_units WHERE id=?1",
                [unit_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| AppError::not_found(tr!("作業フォルダが見つかりません", "Working folder not found")))
            })?;
        if removed.is_some() {
            return Err(AppError::not_found(trf!(
                "この作業フォルダは片付け済みです（config などは {} に残っています）",
                "This working folder was cleaned up (config etc. remain in {})",
                archived
                    .map(|a| display_path(Path::new(&a)))
                    .unwrap_or_else(|| ".archive".into())
            )));
        }
        let repos = self
            .unit_repo_rows(unit_id)?
            .into_iter()
            .map(|r| {
                let label = trf!(
                    "作業フォルダ作成時の基準 {}（{}）",
                    "Base at working folder creation {} ({})",
                    r.base_commit
                        .as_deref()
                        .map(|s| &s[..s.len().min(10)])
                        .unwrap_or(tr!("不明", "unknown")),
                    r.base_ref.as_deref().unwrap_or(&r.branch)
                );
                (r.folder, r.path, r.base_commit, label)
            })
            .collect();
        Ok((PathBuf::from(u), repos))
    }

    /// プロジェクトの画面に出す、作業フォルダの名前・場所・ブランチの要約（DEC-20261203-read-only-main-clone）。
    pub(crate) fn unit_brief(&self, unit_id: &str) -> Option<Value> {
        let u = self.unit_row(unit_id).ok()?;
        let (_, summary) = self.unit_summary(unit_id)?;
        Some(json!({
            "id": u.id, "slug": u.slug, "displayPath": display_path(&u.path),
            "exists": u.path.is_dir(), "branchSummary": summary,
        }))
    }

    /// 作業一覧に出す、テーマの名前とブランチの要約。
    pub(crate) fn unit_summary(&self, unit_id: &str) -> Option<(String, Option<String>)> {
        let slug: String = self
            .db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT slug FROM workspace_units WHERE id=?1",
                    [unit_id],
                    |r| r.get(0),
                )?)
            })
            .ok()?;
        let items: Vec<(String, String)> = self
            .db
            .with(|c| {
                let mut st = c.prepare("SELECT COALESCE(folder, ''), branch FROM worktrees WHERE unit_id=?1 ORDER BY rowid")?;
                let v = st
                    .query_map([unit_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(v)
            })
            .ok()?;
        Some((slug, wu::branch_summary(&items)))
    }

    /// テーマの各リポジトリの、今のブランチの要約（DEC-20261205-show-branch-and-folder）。読めないリポジトリは記録したブランチで数える。
    /// Git がないときは None（呼び出し側は記録した要約を出す）。
    pub(crate) fn unit_branch_now(&self, unit_id: &str) -> Option<String> {
        let g = self.git.as_ref()?;
        let items: Vec<(String, String, String)> = self
            .db
            .with(|c| {
                let mut st = c.prepare("SELECT COALESCE(folder, ''), branch, canonical_path FROM worktrees WHERE unit_id=?1 ORDER BY rowid")?;
                let v = st
                    .query_map([unit_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(v)
            })
            .ok()?;
        let now: Vec<(String, String)> = items
            .into_iter()
            .map(|(folder, recorded, path)| {
                let b = g.branch(Path::new(&path)).unwrap_or(recorded);
                (folder, b)
            })
            .collect();
        wu::branch_summary(&now)
    }

    pub fn unit_get(&self, id: &str) -> Result<Value> {
        let u = self.unit_row(id)?;
        let g = self.git.as_ref();
        let repos: Vec<Value> = self
            .unit_repo_rows(id)?
            .into_iter()
            .map(|r| {
                let exists = r.path.is_dir();
                json!({
                    "worktreeId": r.worktree_id, "folder": r.folder, "displayPath": display_path(&r.path),
                    "cloneDisplay": display_path(&r.clone), "branch": r.branch, "mode": r.mode,
                    "baseRef": r.base_ref, "baseCommit": r.base_commit, "exists": exists,
                    "currentBranch": if exists { g.and_then(|g| g.branch(&r.path)) } else { None },
                })
            })
            .collect();
        let items: Vec<(String, String)> = repos
            .iter()
            .map(|r| {
                (
                    r["folder"].as_str().unwrap_or("").to_string(),
                    r["branch"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect();
        let focus = std::fs::read_to_string(u.path.join("config/TASK.md"))
            .map(|t| wu::read_focus(&t))
            .ok();
        let live: i64 = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM runs WHERE unit_id=?1 AND process_state IN ('starting','running','stopping')",
                [id],
                |r| r.get(0),
            )?)
        })?;
        Ok(json!({
            "id": u.id, "projectId": u.project_id, "slug": u.slug, "path": u.path.to_string_lossy(),
            "displayPath": display_path(&u.path), "origin": u.origin, "createdAt": u.created_at,
            "exists": u.path.is_dir(), "repos": repos, "branchSummary": wu::branch_summary(&items),
            "focus": focus, "hasTaskFile": u.path.join("config/TASK.md").is_file(),
            "codeWorkspace": u.path.join(format!("{}.code-workspace", u.slug)).is_file(), "liveRuns": live,
        }))
    }

    /// プロジェクトのテーマ一覧と、作成先にある未登録のテーマ（secretary等で作ったもの）。
    pub fn unit_list(&self, project_id: &str) -> Result<Value> {
        let mine = self.project_canonical(project_id)?;
        let ids: Vec<String> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id FROM workspace_units WHERE project_id=?1 AND removed_at IS NULL ORDER BY created_at DESC")?;
            let v = st.query_map([project_id], |r| r.get(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let units: Vec<Value> = ids.iter().filter_map(|id| self.unit_get(id).ok()).collect();
        let registered: HashSet<String> = self.db.with(|c| {
            let mut st =
                c.prepare("SELECT canonical_path FROM workspace_units WHERE removed_at IS NULL")?;
            let v = st
                .query_map([], |r| r.get(0))?
                .collect::<std::result::Result<HashSet<_>, _>>()?;
            Ok(v)
        })?;
        let units_root = self.units_root();
        let mut importable = vec![];
        for d in visible_dirs(&units_root) {
            let canon = std::fs::canonicalize(&d).unwrap_or(d.clone());
            if registered.contains(&canon.to_string_lossy().to_string()) {
                continue;
            }
            let Some(meta) = std::fs::read_to_string(d.join("config/theme.json"))
                .ok()
                .and_then(|t| wu::parse_theme_json(&t))
            else {
                continue;
            };
            // このプロジェクトのリポジトリだけで作られたテーマに限る
            let belongs = !meta.repos.is_empty()
                && meta.repos.iter().all(|r| {
                    std::fs::canonicalize(&r.clone)
                        .map(|c| mine.contains(&c))
                        .unwrap_or(false)
                });
            if !belongs {
                continue;
            }
            let focus = std::fs::read_to_string(d.join("config/TASK.md"))
                .map(|t| wu::read_focus(&t))
                .ok();
            importable.push(json!({
                "slug": d.file_name().map(|f| f.to_string_lossy().to_string()), "displayPath": display_path(&d),
                "createdBy": meta.created_by, "createdAt": meta.created_at, "focus": focus,
                "repos": meta.repos.iter().map(|r| json!({ "folder": r.folder, "branch": r.branch })).collect::<Vec<_>>(),
            }));
        }
        Ok(json!({
            "units": units, "importable": importable, "unitsRoot": display_path(&units_root),
            "homeUnitId": self.project_home_unit(project_id),
        }))
    }

    /// 作業フォルダを移せるプロジェクト：作業フォルダのリポジトリ（本線のクローン）をすべて含む、ほかのプロジェクト。
    pub fn unit_move_targets(&self, id: &str) -> Result<Value> {
        let u = self.unit_row(id)?;
        let clones = self.unit_clone_set(id)?;
        let ids: Vec<(String, String)> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id, display_name FROM projects WHERE kind='normal' AND unregistered_at IS NULL AND id<>?1 ORDER BY display_name COLLATE NOCASE",
            )?;
            let v = st
                .query_map([&u.project_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let mut out = vec![];
        for (pid, name) in ids {
            let mine = self.project_canonical(&pid)?;
            if clones.iter().all(|c| mine.contains(c)) {
                out.push(json!({ "id": pid, "displayName": name }));
            }
        }
        Ok(json!({ "projects": out }))
    }

    /// 作業フォルダの本線のクローン（symlinkを解決したもの）。
    fn unit_clone_set(&self, id: &str) -> Result<Vec<PathBuf>> {
        Ok(self
            .unit_repo_rows(id)?
            .into_iter()
            .map(|r| std::fs::canonicalize(&r.clone).unwrap_or(r.clone))
            .collect())
    }

    /// 作業フォルダを別のプロジェクトへ移す（登録先を変えるだけ。ファイル・worktree・ブランチは変えない。DEC-20261203-read-only-main-clone）。
    /// 動いているセッションがあれば止める。移した先に既定の作業フォルダがなければ、それを既定にする。
    pub fn unit_move(&self, id: &str, project_id: &str) -> Result<Value> {
        let u = self.unit_row(id)?;
        if u.project_id == project_id {
            return Err(AppError::validation(tr!(
                "すでにこのプロジェクトの作業フォルダです",
                "It's already a working folder of this project"
            )));
        }
        let live: i64 = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM runs WHERE unit_id=?1 AND process_state IN ('starting','running','stopping')",
                [id],
                |r| r.get(0),
            )?)
        })?;
        if live > 0 {
            return Err(AppError::conflict(trf!(
                "この作業フォルダでセッションが{live}件動いています。終わってから移してください",
                "{live} sessions are running in this working folder. Move it after they end"
            )));
        }
        let kind: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT kind FROM projects WHERE id=?1 AND unregistered_at IS NULL",
                [project_id],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        if kind.as_deref() != Some("normal") {
            return Err(AppError::not_found(tr!(
                "移す先のプロジェクトが見つかりません",
                "The destination project was not found"
            )));
        }
        let mine = self.project_canonical(project_id)?;
        if let Some(missing) = self.unit_clone_set(id)?.iter().find(|c| !mine.contains(*c)) {
            return Err(AppError::validation(trf!(
                "移す先のプロジェクトにリポジトリ {} がありません。先にプロジェクトの設定で追加してください",
                "The destination project doesn't have repository {}. Add it in the project's settings first",
                display_path(missing)
            )));
        }
        let now = now_str();
        self.db.tx(|tx| {
            tx.execute(
                "UPDATE workspace_units SET project_id=?2 WHERE id=?1",
                params![id, project_id],
            )?;
            tx.execute(
                "UPDATE worktrees SET project_id=?2 WHERE unit_id=?1",
                params![id, project_id],
            )?;
            tx.execute(
                "UPDATE projects SET home_unit_id=NULL, updated_at=?2 WHERE home_unit_id=?1",
                params![id, now],
            )?;
            tx.execute(
                "UPDATE projects SET home_unit_id=?2, updated_at=?3 WHERE id=?1 AND (home_unit_id IS NULL OR home_unit_id NOT IN (SELECT id FROM workspace_units WHERE removed_at IS NULL AND project_id=?1))",
                params![project_id, id, now],
            )?;
            Ok(())
        })?;
        self.emit("units", Some(id));
        self.emit("worktrees", None);
        self.emit("projects", None);
        self.unit_get(id)
    }

    /// 作成先にある既存のテーマ（secretary等で作ったもの）を登録する。ファイルは変更しない。
    pub fn unit_import(&self, project_id: &str, slug: &str) -> Result<Value> {
        let g = self.git_or_err()?;
        self.unit_project(project_id)?;
        let mine = self.project_canonical(project_id)?;
        wu::validate_slug(slug).map_err(AppError::validation)?;
        let dir = std::fs::canonicalize(self.units_root().join(slug)).map_err(|_| {
            AppError::not_found(tr!(
                "作業フォルダが見つかりません",
                "Working folder not found"
            ))
        })?;
        let meta = std::fs::read_to_string(dir.join("config/theme.json"))
            .ok()
            .and_then(|t| wu::parse_theme_json(&t))
            .ok_or_else(|| {
                AppError::validation(tr!(
                    "config/theme.json を読めません（作業フォルダではありません）",
                    "Can't read config/theme.json (not a working folder)"
                ))
            })?;
        if meta.repos.is_empty() {
            return Err(AppError::validation(tr!(
                "theme.json にリポジトリがありません",
                "theme.json has no repositories"
            )));
        }
        let mut rows = vec![];
        for r in &meta.repos {
            let clone = std::fs::canonicalize(&r.clone).map_err(|_| {
                AppError::not_found(trf!(
                    "本線のクローン {} が見つかりません",
                    "Main clone {} was not found",
                    r.clone
                ))
            })?;
            if !mine.contains(&clone) {
                return Err(AppError::validation(trf!(
                    "{} はこのプロジェクトのリポジトリではありません",
                    "{} is not a repository of this project",
                    r.folder
                )));
            }
            if r.folder.is_empty() || r.folder.contains('/') || r.folder.starts_with('.') {
                return Err(AppError::validation(trf!(
                    "フォルダ名「{}」が不正です",
                    "Invalid folder name “{}”",
                    r.folder
                )));
            }
            let wt = dir.join(&r.folder);
            let wt = std::fs::canonicalize(&wt).map_err(|_| {
                AppError::not_found(trf!(
                    "作業フォルダ {} がありません",
                    "Working folder {} doesn't exist",
                    r.folder
                ))
            })?;
            let registered = g.worktree_list(&clone).iter().any(|w| {
                std::fs::canonicalize(&w.path)
                    .map(|p| p == wt)
                    .unwrap_or(false)
            });
            if !registered {
                return Err(AppError::validation(trf!(
                    "{} は {} のworktreeではありません",
                    "{} is not a worktree of {}",
                    r.folder,
                    display_path(&clone)
                )));
            }
            // 読み込み時点のHEADを基準にする（作成時の基準は記録されていないため）
            rows.push((
                r.clone(),
                clone,
                wt.clone(),
                g.branch(&wt).unwrap_or_else(|| r.branch.clone()),
                g.head(&wt),
            ));
        }
        let id = new_id("unit");
        let now = now_str();
        let dir_s = dir.to_string_lossy().to_string();
        self.db.tx(|tx| {
            let dup: i64 = tx.query_row("SELECT count(*) FROM workspace_units WHERE canonical_path=?1 AND removed_at IS NULL", [&dir_s], |r| r.get(0))?;
            if dup > 0 {
                return Err(AppError::conflict(tr!("この作業フォルダは既に登録されています", "This working folder is already registered")));
            }
            tx.execute(
                "INSERT INTO workspace_units(id, project_id, slug, canonical_path, origin, created_at) VALUES(?1,?2,?3,?4,'imported',?5)",
                params![id, project_id, slug, dir_s, now],
            )?;
            for (r, clone, wt, branch, head) in &rows {
                let wt_s = wt.to_string_lossy().to_string();
                free_worktree_path(tx, &wt_s)?;
                tx.execute(
                    "INSERT INTO worktrees(id, project_id, canonical_path, branch, base_ref, base_commit, managed, created_at, unit_id, clone_path, folder, checkout_mode)
                     VALUES(?1,?2,?3,?4,?5,?6,0,?7,?8,?9,?10,?11)",
                    params![
                        new_id("wt"), project_id, wt_s, branch, tr!("読み込み時のHEAD", "HEAD when imported"), head, now, id,
                        clone.to_string_lossy(), r.folder, CheckoutMode::parse(&r.mode).map(|m| m.as_str())
                    ],
                )?;
            }
            Ok(())
        })?;
        self.emit("units", Some(&id));
        self.unit_get(&id)
    }

    /// 片付けの事前確認。稼働中のセッション・シェル、未コミット、未pushがあれば片付けない。
    pub fn unit_check_remove(&self, id: &str) -> Result<Value> {
        let u = self.unit_row(id)?;
        let g = self.git_or_err()?;
        let mut blockers: Vec<String> = vec![];
        let live: i64 = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM runs WHERE unit_id=?1 AND process_state IN ('starting','running','stopping')",
                [id],
                |r| r.get(0),
            )?)
        })?;
        if live > 0 {
            blockers.push(trf!(
                "稼働中のセッションが{live}件あります",
                "Running sessions: {live}"
            ));
        }
        let shells = self
            .shells
            .lock()
            .values()
            .filter(|s| s.exit.is_none() && s.cwd.starts_with(&u.path))
            .count();
        if shells > 0 {
            blockers.push(trf!(
                "この作業フォルダで開いているシェルが{shells}件あります",
                "Shells open in this working folder: {shells}"
            ));
        }
        let mut repos = vec![];
        for r in self.unit_repo_rows(id)? {
            let exists = r.path.is_dir();
            let mut info = json!({ "folder": r.folder, "displayPath": display_path(&r.path), "exists": exists, "branch": r.branch });
            if exists {
                info["currentBranch"] = json!(g.branch(&r.path));
                match g.status(&r.path) {
                    Ok(st) => {
                        info["dirty"] = json!(st.len());
                        if !st.is_empty() {
                            blockers.push(trf!(
                                "{} に未コミットの変更・未追跡ファイルが{}件あります",
                                "Uncommitted or untracked files in {}: {}",
                                r.folder,
                                st.len()
                            ));
                        }
                    }
                    Err(e) => blockers.push(trf!(
                        "{} の状態を読めません: {}",
                        "Can't read the status of {}: {}",
                        r.folder,
                        truncate(&e.to_string(), 120)
                    )),
                }
                let unpushed = if g.branch(&r.path).is_some() {
                    g.unpushed(&r.path)
                } else {
                    Some(0)
                };
                info["unpushed"] = json!(unpushed);
                match unpushed {
                    Some(0) => {}
                    Some(n) => blockers.push(trf!(
                        "{} に push していないコミットが{n}件あります",
                        "Unpushed commits in {}: {n}",
                        r.folder
                    )),
                    None => blockers.push(trf!(
                        "{} の push 状況を確認できません",
                        "Can't check the push status of {}",
                        r.folder
                    )),
                }
            }
            repos.push(info);
        }
        let archive = self.units_root().join(ARCHIVE_DIR);
        Ok(json!({
            "unitId": id, "slug": u.slug, "displayPath": display_path(&u.path), "exists": u.path.is_dir(),
            "repos": repos, "blockers": blockers, "canRemove": blockers.is_empty(), "archiveTo": display_path(&archive),
        }))
    }

    /// テーマを片付ける。各worktreeを `git worktree remove`（--forceなし）で外し、残り（config・TASK.md等）を
    /// `<作成先>/.archive/<slug>-<日時>` へ移して残す。ブランチは消さない。
    pub fn unit_remove(&self, id: &str) -> Result<Value> {
        let check = self.unit_check_remove(id)?;
        if check["canRemove"] != true {
            return Err(AppError::conflict(trf!(
                "作業フォルダを片付けません: {}",
                "The working folder won't be cleaned up: {}",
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
        let g = self.git_or_err()?;
        let u = self.unit_row(id)?;
        let now = now_str();
        for r in self.unit_repo_rows(id)? {
            if r.path.is_dir() {
                g.worktree_remove(&r.clone, &r.path).map_err(|e| {
                    AppError::conflict(trf!(
                        "{} を git worktree remove が拒否しました: {}",
                        "git worktree remove refused {}: {}",
                        r.folder,
                        truncate(&e, 300)
                    ))
                })?;
            }
            g.worktree_prune(&r.clone);
            self.db.with(|c| {
                c.execute(
                    "UPDATE worktrees SET removed_at=?2 WHERE id=?1",
                    params![r.worktree_id, now],
                )?;
                Ok(())
            })?;
        }
        let mut archived: Option<PathBuf> = None;
        if u.path.exists() {
            let dir = self.units_root().join(ARCHIVE_DIR);
            std::fs::create_dir_all(&dir)?;
            let to = dir.join(format!(
                "{}-{}",
                u.slug,
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ));
            std::fs::rename(&u.path, &to).map_err(|e| {
                AppError::io(trf!(
                    "作業フォルダは外しましたが、{} を {} へ移せませんでした: {e}",
                    "The working folder was removed, but {} couldn't be moved to {}: {e}",
                    display_path(&u.path),
                    display_path(&to)
                ))
            })?;
            archived = Some(to);
        }
        self.db.with(|c| {
            c.execute(
                "UPDATE workspace_units SET removed_at=?2, archived_path=?3 WHERE id=?1",
                params![
                    id,
                    now,
                    archived.as_ref().map(|p| p.to_string_lossy().to_string())
                ],
            )?;
            // 既定の作業フォルダだったら外す（プロジェクトは本線のクローンを直接使う状態に戻る）
            c.execute(
                "UPDATE projects SET home_unit_id=NULL WHERE home_unit_id=?1",
                [id],
            )?;
            Ok(())
        })?;
        self.emit("units", Some(id));
        self.emit("worktrees", None);
        self.emit("projects", None);
        Ok(
            json!({ "removed": true, "branchesKept": true, "archivedTo": archived.map(|p| display_path(&p)) }),
        )
    }

    /// 起動計画で使う：テーマのフォルダ（プロジェクト・存在を確認）。
    pub(crate) fn unit_for_launch(
        &self,
        unit_id: &str,
        project_id: &str,
    ) -> Result<(PathBuf, Vec<Value>)> {
        let u = self.unit_row(unit_id)?;
        if u.project_id != project_id {
            return Err(AppError::validation(tr!(
                "別プロジェクトの作業フォルダです",
                "The working folder belongs to another project"
            )));
        }
        if !u.path.is_dir() {
            return Err(AppError::not_found(trf!(
                "作業フォルダがありません: {}",
                "The working folder doesn't exist: {}",
                display_path(&u.path)
            )));
        }
        let repos = self
            .unit_repo_rows(unit_id)?
            .into_iter()
            .map(|r| json!({ "folder": r.folder, "branch": r.branch, "exists": r.path.is_dir() }))
            .collect();
        Ok((u.path, repos))
    }
}
