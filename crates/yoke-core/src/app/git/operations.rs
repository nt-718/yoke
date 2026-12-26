//! Git操作をyoke内で完結させる（DEC-20261127-git-in-app）。変更レビューのペインから使う限定的なドメインコマンド。
//!
//! - 対象のリポジトリは登録済みの作業フォルダ（workspace ID）とリポジトリ名から解決し、rendererのパスを使わない。
//! - ファイル・ハンクの操作は、現在の変更一覧に含まれるパスだけ。ハンクは表示した差分と同じ内容か（ID）を確かめる。
//! - コミット・pull・push等はユーザーのログインシェルの環境で実行する（フック・認証ヘルパーが使うPATH等）。
//!   認証の対話・エディタは開かない。フックは飛ばさない。force push は `--force-with-lease` のみ。
//! - 未追跡ファイルの破棄は削除せずゴミ箱へ移す。
//! - 同じリポジトリで同時に1つだけ実行する。

use super::Core;
use crate::adapters::git::Git;
use crate::domain::git_ops as go;
use crate::error::{AppError, Result};
use crate::util::{display_path, truncate};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use yoke_i18n::{tr, trf};

const LOCAL: Duration = Duration::from_secs(60);
const NETWORK: Duration = Duration::from_secs(300);
/// コミット・merge・rebase（pre-commit等のフックが動く）
const HOOKS: Duration = Duration::from_secs(900);
const MAX_PATHS: usize = 2000;

/// 実行中のリポジトリの印（終わったら外す）
pub(crate) struct BusyGuard<'a> {
    core: &'a Core,
    top: PathBuf,
}
impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.core.git_busy.lock().remove(&self.top);
    }
}

fn s<'a>(args: &'a Value, k: &str) -> &'a str {
    args.get(k).and_then(Value::as_str).unwrap_or("").trim()
}

fn safe_ref(r: &str) -> Result<&str> {
    if r.is_empty()
        || r.starts_with('-')
        || r.len() > 255
        || r.chars().any(|c| c.is_whitespace() || c == '\0')
    {
        return Err(AppError::validation(tr!(
            "ブランチ・コミットの指定が不正です",
            "Invalid branch or commit"
        )));
    }
    Ok(r)
}

/// ゴミ箱（テストでは一時フォルダ）
fn trash_dir() -> PathBuf {
    #[cfg(test)]
    {
        std::env::temp_dir().join(format!("yoke-test-trash-{}", std::process::id()))
    }
    #[cfg(not(test))]
    {
        crate::adapters::probe::home().join(".Trash")
    }
}

/// ファイルをゴミ箱へ移す（同じ名前があれば時刻を付ける）。別のボリュームなら移さずにエラー。
fn move_to_trash(p: &Path) -> std::io::Result<PathBuf> {
    let dir = trash_dir();
    std::fs::create_dir_all(&dir)?;
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let mut dest = dir.join(&name);
    if dest.exists() || std::fs::symlink_metadata(&dest).is_ok() {
        let stamp = chrono::Local::now().format("%H.%M.%S%.3f");
        dest = dir.join(format!("{name} {stamp}"));
    }
    std::fs::rename(p, &dest)?;
    Ok(dest)
}

impl Core {
    pub(crate) fn git_req(&self) -> Result<&Git> {
        self.git.as_ref().ok_or_else(|| {
            AppError::unsupported(tr!(
                "gitが見つかりません（Xcode Command Line Toolsを導入してください）",
                "git was not found (install Xcode Command Line Tools)"
            ))
        })
    }

    pub(crate) fn git_lock(&self, top: &Path) -> Result<BusyGuard<'_>> {
        if !self.git_busy.lock().insert(top.to_path_buf()) {
            return Err(AppError::conflict(tr!(
                "このリポジトリで別のGit操作が実行中です。終わってからもう一度実行してください",
                "Another Git operation is running in this repository. Try again when it finishes"
            )));
        }
        Ok(BusyGuard {
            core: self,
            top: top.to_path_buf(),
        })
    }

    /// そのリポジトリで動いているエージェントのセッション（作業フォルダが重なるもの）のタスク名。
    pub(crate) fn agents_in(&self, top: &Path) -> Vec<String> {
        let rows: Vec<(String, String)> = self
            .db
            .with(|c| {
                let mut st = c.prepare(
                    "SELECT r.cwd, t.title FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                     WHERE r.process_state IN ('starting','running','stopping')",
                )?;
                let v = st
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(v)
            })
            .unwrap_or_default();
        let top_c = std::fs::canonicalize(top).unwrap_or(top.to_path_buf());
        rows.into_iter()
            .filter(|(cwd, _)| {
                let c = std::fs::canonicalize(cwd).unwrap_or(PathBuf::from(cwd));
                c.starts_with(&top_c) || top_c.starts_with(&c)
            })
            .map(|(_, t)| t)
            .collect()
    }

    /// ブランチ・upstreamとの差・進行中の操作・stash・動いているエージェント。
    pub fn git_repo_state(&self, workspace_id: &str, repo: Option<&str>) -> Result<Value> {
        let g = self.git_req()?;
        let top = self.repo_top(workspace_id, repo)?;
        let branch = g.branch(&top);
        let upstream = g.upstream(&top);
        let (ahead, behind) = match &upstream {
            Some(_) => g
                .read(
                    &top,
                    &["rev-list", "--left-right", "--count", "HEAD...@{u}"],
                )
                .and_then(|o| go::parse_ahead_behind(&o))
                .map(|(a, b)| (Some(a), Some(b)))
                .unwrap_or((None, None)),
            None => (g.unpushed(&top).map(|n| n as u32), None),
        };
        let git_dir = g.git_dir(&top);
        let op = git_dir
            .as_ref()
            .and_then(|d| go::in_progress(|p| d.join(p).exists()));
        let last_fetch = git_dir
            .as_ref()
            .and_then(|d| {
                // worktreeのFETCH_HEADは共通のフォルダにある
                let common = g
                    .read(
                        &top,
                        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
                    )
                    .map(PathBuf::from)
                    .unwrap_or(d.clone());
                std::fs::metadata(common.join("FETCH_HEAD")).ok()
            })
            .and_then(|m| m.modified().ok())
            .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
        let stashes = go::parse_stash_list(
            &g.read(&top, &["stash", "list", "--format=%gd%x1f%s"])
                .unwrap_or_default(),
        );
        let status = g.status(&top).unwrap_or_default();
        Ok(json!({
            "repo": repo, "root": display_path(&top), "branch": branch, "head": g.head(&top),
            "upstream": upstream, "ahead": ahead, "behind": behind, "hasOrigin": g.origin_url(&top).is_some(),
            "operation": op, "lastFetch": last_fetch,
            "staged": status.iter().filter(|e| !e.untracked && e.staged != '.').count(),
            "conflicted": status.iter().filter(|e| e.conflicted).count(),
            "stashes": stashes, "agents": self.agents_in(&top),
            "busy": self.git_busy.lock().contains(&top),
        }))
    }

    /// コミット履歴（新しい順）。upstream（なければどのリモートにもない）より先のコミットに印を付ける。
    pub fn git_log(&self, workspace_id: &str, repo: Option<&str>, limit: usize) -> Result<Value> {
        let g = self.git_req()?;
        let top = self.repo_top(workspace_id, repo)?;
        let n = limit.clamp(1, 300).to_string();
        if g.head(&top).is_none() {
            return Ok(json!({ "commits": [] }));
        }
        let out = g
            .read(&top, &["log", "-n", &n, go::LOG_FORMAT, "HEAD", "--"])
            .unwrap_or_default();
        let mut commits = go::parse_log(&out);
        let unpushed: HashSet<String> = if g.upstream(&top).is_some() {
            g.read(&top, &["rev-list", "-n", &n, "HEAD", "--not", "@{u}"])
        } else {
            g.read(&top, &["rev-list", "-n", &n, "HEAD", "--not", "--remotes"])
        }
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
        for c in &mut commits {
            c.unpushed = unpushed.contains(&c.hash);
        }
        Ok(json!({ "commits": commits }))
    }

    /// ブランチの候補（手元・origin）と現在のブランチ、ほかの場所で開いているブランチ。
    pub fn git_branches(&self, workspace_id: &str, repo: Option<&str>) -> Result<Value> {
        let g = self.git_req()?;
        let top = self.repo_top(workspace_id, repo)?;
        let (local, remote) = g.list_branches(&top, 300);
        let top_c = std::fs::canonicalize(&top).unwrap_or(top.clone());
        let elsewhere: Vec<String> = g
            .checked_out(&top)
            .into_iter()
            .filter(|(_, p)| std::fs::canonicalize(p).unwrap_or(PathBuf::from(p)) != top_c)
            .map(|(b, _)| b)
            .collect();
        Ok(json!({
            "current": g.branch(&top), "local": local, "remote": remote, "openElsewhere": elsewhere,
            "defaultBase": g.default_base(&top),
        }))
    }

    /// Git操作。op と args は下の一覧のとおり。成功したら出力（短く）を返す。
    pub fn git_op(
        &self,
        workspace_id: &str,
        repo: Option<&str>,
        op: &str,
        args: &Value,
    ) -> Result<Value> {
        let g = self.git_req()?;
        let top = self.repo_top(workspace_id, repo)?;
        let _guard = self.git_lock(&top)?;
        let env = self.login_env();
        let run = |a: &[&str], stdin: Option<&[u8]>, t: Duration| -> Result<String> {
            g.exec(&top, a, stdin, &env, t)
                .map(|o| {
                    let mut s = String::from_utf8_lossy(&o.stdout).to_string();
                    s.push_str(&String::from_utf8_lossy(&o.stderr));
                    truncate(s.trim(), 4000)
                })
                .map_err(|e| AppError::process(truncate(&e, 2000)))
        };
        let status = g.status(&top).map_err(|e| {
            AppError::io(trf!(
                "git statusに失敗しました: {e}",
                "git status failed: {e}"
            ))
        })?;
        let in_status = |p: &str| {
            status
                .iter()
                .any(|e| e.path == p || e.orig_path.as_deref() == Some(p))
        };
        let paths = || -> Result<Vec<String>> {
            let ps: Vec<String> = args
                .get("paths")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            if ps.is_empty() || ps.len() > MAX_PATHS {
                return Err(AppError::validation(tr!(
                    "ファイルを選んでください",
                    "Choose files"
                )));
            }
            if let Some(p) = ps.iter().find(|p| !in_status(p)) {
                return Err(AppError::not_found(trf!(
                    "{p} は変更の一覧にありません。再読み込みしてください",
                    "{p} isn't in the list of changes. Reload"
                )));
            }
            Ok(ps)
        };
        let branch = || g.branch(&top);
        let mut extra = serde_json::Map::new();
        let output = match op {
            "stage" => {
                let ps = paths()?;
                let mut a = vec!["add", "-A", "--"];
                a.extend(ps.iter().map(String::as_str));
                run(&a, None, LOCAL)?
            }
            "stage_all" => run(&["add", "-A"], None, LOCAL)?,
            "unstage" => {
                let ps = paths()?;
                let mut a: Vec<&str> = if g.head(&top).is_some() {
                    vec!["restore", "--staged", "--"]
                } else {
                    vec!["rm", "--cached", "-q", "-r", "--"]
                };
                a.extend(ps.iter().map(String::as_str));
                run(&a, None, LOCAL)?
            }
            "unstage_all" => {
                if g.head(&top).is_some() {
                    run(&["reset", "-q"], None, LOCAL)?
                } else {
                    run(&["rm", "--cached", "-q", "-r", "--", "."], None, LOCAL)?
                }
            }
            "discard" => {
                // 作業ツリーの変更を戻す（ステージした内容は残す）。未追跡はゴミ箱へ
                let ps = paths()?;
                let (untracked, tracked): (Vec<&String>, Vec<&String>) = ps
                    .iter()
                    .partition(|p| status.iter().any(|e| &e.path == *p && e.untracked));
                if let Some(p) = tracked
                    .iter()
                    .find(|p| status.iter().any(|e| &e.path == **p && e.conflicted))
                {
                    return Err(AppError::conflict(trf!(
                        "{p} は競合中です。競合を解消するか、mergeやrebaseを中止してください",
                        "{p} has conflicts. Resolve them, or abort the merge or rebase"
                    )));
                }
                let mut out = String::new();
                if !tracked.is_empty() {
                    let mut a = vec!["restore", "--worktree", "--"];
                    a.extend(tracked.iter().map(|s| s.as_str()));
                    out = run(&a, None, LOCAL)?;
                }
                let mut trashed = vec![];
                for p in untracked {
                    let full = top.join(p);
                    if !crate::adapters::filesystem::is_within(&top, &full) {
                        return Err(AppError::validation(tr!(
                            "作業フォルダの外は扱えません",
                            "Can't work outside the working folder"
                        )));
                    }
                    let to = move_to_trash(&full).map_err(|e| {
                        AppError::io(trf!(
                            "{p} をゴミ箱へ移せませんでした: {e}",
                            "Couldn't move {p} to the Trash: {e}"
                        ))
                    })?;
                    trashed.push(json!({ "path": p, "trash": display_path(&to) }));
                }
                extra.insert("trashed".into(), json!(trashed));
                out
            }
            "stage_hunk" | "unstage_hunk" | "discard_hunk" => {
                let path = s(args, "path").to_string();
                let id = s(args, "hunkId");
                if !in_status(&path) {
                    return Err(AppError::not_found(tr!(
                        "この変更は一覧にありません。再読み込みしてください",
                        "This change isn't in the list. Reload"
                    )));
                }
                let kind = if op == "unstage_hunk" {
                    "staged"
                } else {
                    "unstaged"
                };
                let d = g
                    .diff_file(&top, kind, &path, None)
                    .map_err(|e| AppError::io(e.to_string()))?;
                if d.truncated || d.binary {
                    return Err(AppError::unsupported(tr!(
                        "差分が大きいか、バイナリのため一部だけの操作はできません。ファイル単位で操作してください",
                        "The diff is large or binary, so hunks can't be handled separately. Use whole files"
                    )));
                }
                let fd = go::parse_file_diff(&d.text);
                if let Some(why) = go::hunk_unsupported(&fd) {
                    return Err(AppError::unsupported(why));
                }
                let h = fd.hunks.iter().find(|h| h.id == id).ok_or_else(|| {
                    AppError::conflict(tr!(
                        "差分が変わりました。表示を更新してからもう一度操作してください",
                        "The diff has changed. Refresh and try again"
                    ))
                })?;
                let patch = go::hunk_patch(&fd, h);
                let a: &[&str] = match op {
                    "stage_hunk" => &["apply", "--cached", "--whitespace=nowarn", "-"],
                    "unstage_hunk" => {
                        &["apply", "--cached", "--reverse", "--whitespace=nowarn", "-"]
                    }
                    _ => &["apply", "--reverse", "--whitespace=nowarn", "-"],
                };
                run(a, Some(patch.as_bytes()), LOCAL)?
            }
            "commit" => {
                let amend = args.get("amend").and_then(Value::as_bool).unwrap_or(false);
                let raw = args.get("message").and_then(Value::as_str).unwrap_or("");
                if status.iter().any(|e| e.conflicted) {
                    return Err(AppError::conflict(tr!(
                        "競合しているファイルがあります。解消してステージしてからコミットしてください",
                        "There are conflicted files. Resolve and stage them before committing"
                    )));
                }
                let staged = status.iter().any(|e| !e.untracked && e.staged != '.');
                if !amend && !staged {
                    return Err(AppError::validation(tr!(
                        "ステージした変更がありません",
                        "No staged changes"
                    )));
                }
                if amend && raw.trim().is_empty() {
                    run(&["commit", "--amend", "--no-edit"], None, HOOKS)?
                } else {
                    let msg = go::commit_message(raw).map_err(AppError::validation)?;
                    let mut a = vec!["commit", "-F", "-", "--cleanup=strip"];
                    if amend {
                        a.push("--amend");
                    }
                    run(&a, Some(msg.as_bytes()), HOOKS)?
                }
            }
            "fetch" => run(&["fetch", "--prune"], None, NETWORK)?,
            "pull" => {
                if g.upstream(&top).is_none() {
                    return Err(AppError::validation(tr!(
                        "上流のブランチ（upstream）がありません。先にpushしてください",
                        "There's no upstream branch. Push first"
                    )));
                }
                match s(args, "mode") {
                    "rebase" => run(&["pull", "--rebase"], None, HOOKS)?,
                    _ => run(&["pull", "--ff-only"], None, NETWORK)?,
                }
            }
            "push" => {
                let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
                let Some(_) = branch() else {
                    return Err(AppError::validation(tr!(
                        "ブランチがありません（detached）。ブランチを作ってからpushしてください",
                        "No branch (detached). Create a branch before pushing"
                    )));
                };
                let mut a: Vec<&str> = vec!["push"];
                if force {
                    a.push("--force-with-lease");
                }
                if g.upstream(&top).is_none() {
                    if g.origin_url(&top).is_none() {
                        return Err(AppError::validation(tr!(
                            "origin がありません",
                            "There's no origin"
                        )));
                    }
                    a.extend(["--set-upstream", "origin", "HEAD"]);
                }
                run(&a, None, NETWORK)?
            }
            "switch" => {
                let b = s(args, "branch");
                let b = b.strip_prefix("origin/").unwrap_or(b);
                if !g.check_branch_name(&top, b) {
                    return Err(AppError::validation(tr!(
                        "ブランチ名が不正です",
                        "Invalid branch name"
                    )));
                }
                run(&["switch", b], None, LOCAL)?
            }
            "create_branch" => {
                let name = s(args, "name");
                if !g.check_branch_name(&top, name) {
                    return Err(AppError::validation(tr!(
                        "ブランチ名がGitの規則に合いません",
                        "The branch name isn't valid in Git"
                    )));
                }
                if g.branch_exists(&top, name) {
                    return Err(AppError::conflict(trf!(
                        "ブランチ {name} は既にあります",
                        "Branch {name} already exists"
                    )));
                }
                let start = s(args, "start");
                let switch = args.get("switch").and_then(Value::as_bool).unwrap_or(true);
                let mut a: Vec<&str> = if switch {
                    vec!["switch", "--no-track", "-c", name]
                } else {
                    vec!["branch", "--no-track", name]
                };
                if !start.is_empty() {
                    let st = safe_ref(start)?;
                    if g.resolve(&top, st).is_none() {
                        return Err(AppError::not_found(trf!(
                            "分岐元 {st} が見つかりません",
                            "Starting point {st} was not found"
                        )));
                    }
                    a.push(st);
                }
                run(&a, None, LOCAL)?
            }
            "stash_push" => {
                let msg = s(args, "message");
                if msg.contains('\n') || msg.chars().count() > 200 {
                    return Err(AppError::validation(tr!(
                        "stashのメモは1行（200文字以内）にしてください",
                        "The stash note must be one line (up to 200 characters)"
                    )));
                }
                let mut a = vec!["stash", "push"];
                if args
                    .get("untracked")
                    .and_then(Value::as_bool)
                    .unwrap_or(true)
                {
                    a.push("--include-untracked");
                }
                if !msg.is_empty() {
                    a.extend(["-m", msg]);
                }
                run(&a, None, LOCAL)?
            }
            "stash_pop" | "stash_apply" | "stash_drop" => {
                let n = args.get("index").and_then(Value::as_u64).ok_or_else(|| {
                    AppError::validation(tr!("stashを選んでください", "Choose a stash"))
                })?;
                let list = go::parse_stash_list(
                    &g.read(&top, &["stash", "list", "--format=%gd%x1f%s"])
                        .unwrap_or_default(),
                );
                if !list.iter().any(|x| x.index as u64 == n) {
                    return Err(AppError::not_found(tr!(
                        "このstashは見つかりません。再読み込みしてください",
                        "This stash was not found. Reload"
                    )));
                }
                let r = format!("stash@{{{n}}}");
                let verb = &op["stash_".len()..];
                run(&["stash", verb, &r], None, LOCAL)?
            }
            "merge" | "rebase" => {
                let r = safe_ref(s(args, "ref"))?;
                if g.resolve(&top, r).is_none() {
                    return Err(AppError::not_found(trf!(
                        "{r} が見つかりません",
                        "{r} was not found"
                    )));
                }
                if op == "merge" {
                    run(&["merge", "--no-edit", r], None, HOOKS)?
                } else {
                    run(&["rebase", r], None, HOOKS)?
                }
            }
            "abort" | "continue" => {
                let dir = g.git_dir(&top).ok_or_else(|| {
                    AppError::io(tr!(
                        "Gitのフォルダが見つかりません",
                        "The Git folder was not found"
                    ))
                })?;
                let cur = go::in_progress(|p| dir.join(p).exists()).ok_or_else(|| {
                    AppError::validation(tr!(
                        "進行中のmerge・rebaseはありません",
                        "No merge or rebase is in progress"
                    ))
                })?;
                if op == "continue" && status.iter().any(|e| e.conflicted) {
                    return Err(AppError::conflict(tr!(
                        "まだ競合しているファイルがあります。解消してステージしてください",
                        "There are still conflicted files. Resolve and stage them"
                    )));
                }
                match (op, cur) {
                    ("continue", "merge") => run(&["commit", "--no-edit"], None, HOOKS)?,
                    (_, verb) => run(&[verb, &format!("--{op}")], None, HOOKS)?,
                }
            }
            _ => {
                return Err(AppError::validation(trf!(
                    "未対応のGit操作です: {op}",
                    "Unsupported Git operation: {op}"
                )));
            }
        };
        self.emit("git", None);
        let mut v = json!({ "ok": true, "op": op, "output": output, "branch": g.branch(&top) });
        if let Some(o) = v.as_object_mut() {
            o.extend(extra);
        }
        Ok(v)
    }
}
