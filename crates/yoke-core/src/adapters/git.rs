//! Git CLIの呼出（引数配列で実行、シェルを使わない）。変更一覧・差分・worktree。
//! worktree削除は--forceを使わず、dirty/未追跡があれば止める。

use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

pub const MAX_DIFF_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone)]
pub struct Git {
    pub exe: PathBuf,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StatusEntry {
    pub path: String,
    pub orig_path: Option<String>,
    /// index側の状態（M/A/D/R/C/U/.）
    pub staged: char,
    /// 作業ツリー側の状態
    pub unstaged: char,
    pub untracked: bool,
    pub conflicted: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NumStat {
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub binary: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffText {
    pub text: String,
    pub truncated: bool,
    pub binary: bool,
    pub too_large: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeInfo {
    pub path: String,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub bare: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitSummary {
    pub branch: Option<String>,
    pub head: Option<String>,
    pub staged: usize,
    pub unstaged: usize,
    pub untracked: usize,
    pub conflicted: usize,
}

impl Git {
    pub fn detect() -> Option<Self> {
        for p in [
            "/usr/bin/git",
            "/opt/homebrew/bin/git",
            "/usr/local/bin/git",
        ] {
            if Path::new(p).exists() {
                return Some(Git { exe: p.into() });
            }
        }
        None
    }

    fn cmd(&self, cwd: &Path) -> Command {
        let mut c = Command::new(&self.exe);
        c.current_dir(cwd)
            .args([
                "-c",
                "core.quotepath=false",
                "-c",
                "color.ui=false",
                "--no-optional-locks",
            ])
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .stdin(Stdio::null());
        c
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> std::io::Result<Output> {
        self.cmd(cwd).args(args).output()
    }

    fn ok_text(&self, cwd: &Path, args: &[&str]) -> Option<String> {
        let o = self.run(cwd, args).ok()?;
        if o.status.success() {
            Some(
                String::from_utf8_lossy(&o.stdout)
                    .trim_end_matches('\n')
                    .to_string(),
            )
        } else {
            None
        }
    }

    pub fn toplevel(&self, dir: &Path) -> Option<PathBuf> {
        self.ok_text(dir, &["rev-parse", "--show-toplevel"])
            .map(PathBuf::from)
    }

    pub fn head(&self, dir: &Path) -> Option<String> {
        self.ok_text(dir, &["rev-parse", "--verify", "-q", "HEAD"])
    }

    pub fn branch(&self, dir: &Path) -> Option<String> {
        self.ok_text(dir, &["symbolic-ref", "--short", "-q", "HEAD"])
    }

    pub fn resolve(&self, dir: &Path, rev: &str) -> Option<String> {
        if rev.starts_with('-') {
            return None;
        }
        self.ok_text(
            dir,
            &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")],
        )
    }

    pub fn status(&self, dir: &Path) -> std::io::Result<Vec<StatusEntry>> {
        let o = self.run(
            dir,
            &[
                "status",
                "--porcelain=v2",
                "-z",
                "--untracked-files=all",
                "--ignore-submodules=dirty",
            ],
        )?;
        if !o.status.success() {
            return Err(std::io::Error::other(
                String::from_utf8_lossy(&o.stderr).trim().to_string(),
            ));
        }
        Ok(parse_status_v2(&o.stdout))
    }

    pub fn summary(&self, dir: &Path) -> Option<GitSummary> {
        let st = self.status(dir).ok()?;
        Some(GitSummary {
            branch: self.branch(dir),
            head: self.head(dir),
            staged: st
                .iter()
                .filter(|e| e.staged != '.' && !e.untracked)
                .count(),
            unstaged: st
                .iter()
                .filter(|e| e.unstaged != '.' && !e.untracked)
                .count(),
            untracked: st.iter().filter(|e| e.untracked).count(),
            conflicted: st.iter().filter(|e| e.conflicted).count(),
        })
    }

    pub fn numstat(
        &self,
        dir: &Path,
        cached: bool,
        base: Option<&str>,
    ) -> std::collections::HashMap<String, NumStat> {
        let mut args = vec!["diff", "--numstat", "-z", "--no-ext-diff", "--no-renames"];
        if cached {
            args.push("--cached");
        }
        if let Some(b) = base {
            args.push(b);
        }
        let mut map = std::collections::HashMap::new();
        if let Ok(o) = self.run(dir, &args) {
            for rec in o.stdout.split(|b| *b == 0) {
                let s = String::from_utf8_lossy(rec);
                let mut parts = s.splitn(3, '\t');
                let (Some(a), Some(d), Some(p)) = (parts.next(), parts.next(), parts.next()) else {
                    continue;
                };
                let p = p.trim_start_matches('\n');
                map.insert(
                    p.to_string(),
                    NumStat {
                        additions: a.parse().ok(),
                        deletions: d.parse().ok(),
                        binary: a == "-" && d == "-",
                    },
                );
            }
        }
        map
    }

    /// kind: staged / unstaged / base（baseコミットから作業ツリーまで）
    pub fn diff_file(
        &self,
        dir: &Path,
        kind: &str,
        path: &str,
        base: Option<&str>,
    ) -> std::io::Result<DiffText> {
        let mut args: Vec<String> = vec![
            "diff".into(),
            "--no-ext-diff".into(),
            "--no-color".into(),
            "--find-renames".into(),
        ];
        match kind {
            "staged" => args.push("--cached".into()),
            "unstaged" => {}
            "base" => args.push(
                base.ok_or_else(|| std::io::Error::other("base required"))?
                    .to_string(),
            ),
            _ => return Err(std::io::Error::other("unknown diff kind")),
        }
        args.push("--".into());
        args.push(path.into());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let o = self.run(dir, &refs)?;
        let binary = o.stdout.windows(13).any(|w| w == b"Binary files ")
            || o.stdout.windows(11).any(|w| w == b"GIT binary ");
        let truncated = o.stdout.len() > MAX_DIFF_BYTES;
        let bytes = if truncated {
            &o.stdout[..MAX_DIFF_BYTES]
        } else {
            &o.stdout[..]
        };
        Ok(DiffText {
            text: String::from_utf8_lossy(bytes).to_string(),
            truncated,
            binary,
            too_large: false,
        })
    }

    pub fn check_branch_name(&self, dir: &Path, name: &str) -> bool {
        !name.starts_with('-')
            && self
                .run(dir, &["check-ref-format", "--branch", name])
                .map(|o| o.status.success())
                .unwrap_or(false)
    }

    pub fn branch_exists(&self, dir: &Path, name: &str) -> bool {
        self.run(
            dir,
            &[
                "show-ref",
                "--verify",
                "--quiet",
                &format!("refs/heads/{name}"),
            ],
        )
        .map(|o| o.status.success())
        .unwrap_or(false)
    }

    pub fn worktree_list(&self, root: &Path) -> Vec<WorktreeInfo> {
        let Ok(o) = self.run(root, &["worktree", "list", "--porcelain", "-z"]) else {
            return vec![];
        };
        let mut out = vec![];
        let mut cur: Option<WorktreeInfo> = None;
        for rec in o.stdout.split(|b| *b == 0) {
            let s = String::from_utf8_lossy(rec).to_string();
            if s.is_empty() {
                if let Some(w) = cur.take() {
                    out.push(w);
                }
                continue;
            }
            if let Some(p) = s.strip_prefix("worktree ") {
                if let Some(w) = cur.take() {
                    out.push(w);
                }
                cur = Some(WorktreeInfo {
                    path: p.into(),
                    head: None,
                    branch: None,
                    bare: false,
                    locked: false,
                });
            } else if let Some(w) = cur.as_mut() {
                if let Some(h) = s.strip_prefix("HEAD ") {
                    w.head = Some(h.into());
                } else if let Some(b) = s.strip_prefix("branch ") {
                    w.branch = Some(b.trim_start_matches("refs/heads/").into());
                } else if s == "bare" {
                    w.bare = true;
                } else if s.starts_with("locked") {
                    w.locked = true;
                }
            }
        }
        if let Some(w) = cur {
            out.push(w);
        }
        out
    }

    /// 新しいbranchでworktreeを作る（既存branchならそれをcheckout）。
    pub fn worktree_add(
        &self,
        root: &Path,
        path: &Path,
        branch: &str,
        base: &str,
        new_branch: bool,
    ) -> Result<(), String> {
        let p = path.to_string_lossy().to_string();
        let args: Vec<&str> = if new_branch {
            vec!["worktree", "add", "-b", branch, "--", &p, base]
        } else {
            vec!["worktree", "add", "--", &p, branch]
        };
        let o = self.run(root, &args).map_err(|e| e.to_string())?;
        if o.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
        }
    }

    /// --forceなしで削除する。dirtyならgit自体も拒否する。
    pub fn worktree_remove(&self, root: &Path, path: &Path) -> Result<(), String> {
        let p = path.to_string_lossy().to_string();
        let o = self
            .run(root, &["worktree", "remove", "--", &p])
            .map_err(|e| e.to_string())?;
        if o.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
        }
    }

    pub fn worktree_prune(&self, root: &Path) {
        let _ = self.run(root, &["worktree", "prune"]);
    }

    // ---- テーマ（複数リポジトリのworktree）用 ----

    /// 時間のかかる操作（fetch・大きいリポジトリのcheckout）を上限時間つきで実行する。
    /// 出力はスレッドで読み続け、パイプ詰まりで止まらないようにする。超過したら子プロセスを止める。
    fn run_with_timeout(
        &self,
        cwd: &Path,
        args: &[&str],
        timeout: Duration,
    ) -> Result<Output, String> {
        let mut child = self
            .cmd(cwd)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut out = child.stdout.take().expect("piped");
        let mut err = child.stderr.take().expect("piped");
        let t_out = std::thread::spawn(move || {
            let mut b = vec![];
            let _ = out.read_to_end(&mut b);
            b
        });
        let t_err = std::thread::spawn(move || {
            let mut b = vec![];
            let _ = err.read_to_end(&mut b);
            b
        });
        let end = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(trf!(
                        "{}秒以内に終わらなかったため中止しました",
                        "Canceled because it didn't finish within {} seconds",
                        timeout.as_secs()
                    ));
                }
                Err(e) => return Err(e.to_string()),
            }
        };
        Ok(Output {
            status,
            stdout: t_out.join().unwrap_or_default(),
            stderr: t_err.join().unwrap_or_default(),
        })
    }

    /// Git操作（DEC-20261127-git-in-app）の実行。引数配列・標準入力・追加の環境（ユーザーのログインシェルの環境）・上限時間。
    /// 認証の対話はしない（GIT_TERMINAL_PROMPT=0）。エディタを開かない（GIT_EDITOR=true）。
    /// 失敗したら標準エラー（なければ標準出力）を返す。
    pub fn exec(
        &self,
        cwd: &Path,
        args: &[&str],
        stdin: Option<&[u8]>,
        env: &[(String, String)],
        timeout: Duration,
    ) -> Result<Output, String> {
        const FIXED: &[&str] = &[
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_TERMINAL_PROMPT",
            "GIT_OPTIONAL_LOCKS",
            "GIT_EDITOR",
            "GIT_SEQUENCE_EDITOR",
            "LC_ALL",
        ];
        let mut c = Command::new(&self.exe);
        c.current_dir(cwd)
            .envs(
                env.iter()
                    .filter(|(k, _)| !FIXED.contains(&k.as_str()))
                    .map(|(k, v)| (k, v)),
            )
            .args(["-c", "core.quotepath=false", "-c", "color.ui=false"])
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_EDITOR", "true")
            .env("GIT_SEQUENCE_EDITOR", "true")
            .env("LC_ALL", "C")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        if let Some(input) = stdin {
            let mut w = child.stdin.take().expect("piped");
            let data = input.to_vec();
            std::thread::spawn(move || {
                use std::io::Write;
                let _ = w.write_all(&data);
            });
        }
        let mut out = child.stdout.take().expect("piped");
        let mut err = child.stderr.take().expect("piped");
        let t_out = std::thread::spawn(move || {
            let mut b = vec![];
            let _ = out.by_ref().take(4 * 1024 * 1024).read_to_end(&mut b);
            b
        });
        let t_err = std::thread::spawn(move || {
            let mut b = vec![];
            let _ = err.by_ref().take(1024 * 1024).read_to_end(&mut b);
            b
        });
        let end = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(30)),
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(trf!(
                        "{}秒以内に終わらなかったため中止しました",
                        "Canceled because it didn't finish within {} seconds",
                        timeout.as_secs()
                    ));
                }
                Err(e) => return Err(e.to_string()),
            }
        };
        let o = Output {
            status,
            stdout: t_out.join().unwrap_or_default(),
            stderr: t_err.join().unwrap_or_default(),
        };
        if o.status.success() {
            Ok(o)
        } else {
            let e = String::from_utf8_lossy(&o.stderr).trim().to_string();
            Err(if e.is_empty() {
                String::from_utf8_lossy(&o.stdout).trim().to_string()
            } else {
                e
            })
        }
    }

    /// 作業コピーの今の状態（未コミットの変更・無視されていない未追跡のファイルを含む）を、HEADを親にしたコミットにする（DEC-20261203-try-on-main-clone）。
    /// 一時的な index を使うので、作業コピーの index・ファイル・ブランチは変えない。変更がなければ HEAD を返す。
    /// 返り値は（コミット、変更があったか）。コミットはどのブランチにも付けない（本線のHEADが指すことで残る）。
    pub fn snapshot_commit(&self, dir: &Path, message: &str) -> Result<(String, bool), String> {
        let head = self
            .head(dir)
            .ok_or_else(|| tr!("コミットがありません", "There are no commits").to_string())?;
        let index = std::env::temp_dir().join(format!(
            "yoke-snapshot-{}-{}.index",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let run = |args: &[&str]| -> Result<String, String> {
            let o = self
                .cmd(dir)
                .env("GIT_INDEX_FILE", &index)
                .env("GIT_AUTHOR_NAME", "yoke")
                .env("GIT_AUTHOR_EMAIL", "yoke@localhost")
                .env("GIT_COMMITTER_NAME", "yoke")
                .env("GIT_COMMITTER_EMAIL", "yoke@localhost")
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .map_err(|e| e.to_string())?;
            if o.status.success() {
                Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
            } else {
                Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
            }
        };
        let result = (|| {
            run(&["read-tree", "HEAD"])?;
            run(&["add", "-A", "--", "."])?;
            let tree = run(&["write-tree"])?;
            let head_tree = run(&["rev-parse", "HEAD^{tree}"])?;
            if tree == head_tree {
                return Ok((head.clone(), false));
            }
            Ok((
                run(&["commit-tree", &tree, "-p", &head, "-m", message])?,
                true,
            ))
        })();
        let _ = std::fs::remove_file(&index);
        result
    }

    /// 本線のクローン（worktree の一覧の先頭。bare なら None）の場所。
    pub fn main_worktree(&self, dir: &Path) -> Option<PathBuf> {
        self.worktree_list(dir)
            .into_iter()
            .next()
            .filter(|w| !w.bare)
            .map(|w| PathBuf::from(w.path))
    }

    /// `.git` の実体のフォルダ（worktreeでは worktree 用のフォルダ）。
    pub fn git_dir(&self, dir: &Path) -> Option<PathBuf> {
        self.ok_text(dir, &["rev-parse", "--absolute-git-dir"])
            .map(PathBuf::from)
    }

    pub fn upstream(&self, dir: &Path) -> Option<String> {
        self.ok_text(
            dir,
            &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
        )
        .filter(|s| !s.is_empty())
    }

    /// 任意のgitコマンドの出力（失敗ならNone）。読み取り専用の問い合わせに使う。
    /// リポジトリ内のファイル（追跡中＋無視されていない未追跡）。リポジトリ直下からの相対パス。失敗したら空。
    pub fn ls_files(&self, dir: &Path) -> Vec<String> {
        let args = [
            "-c",
            "core.quotePath=false",
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ];
        match self.run(dir, &args) {
            Ok(o) if o.status.success() => o
                .stdout
                .split(|b| *b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect(),
            _ => vec![],
        }
    }

    pub fn read(&self, dir: &Path, args: &[&str]) -> Option<String> {
        self.ok_text(dir, args)
    }

    fn checked(o: Result<Output, String>) -> Result<(), String> {
        let o = o?;
        if o.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
        }
    }

    pub fn origin_url(&self, dir: &Path) -> Option<String> {
        self.ok_text(dir, &["remote", "get-url", "origin"])
    }

    /// originから取得する（--prune）。認証の対話はしない（GIT_TERMINAL_PROMPT=0）。
    pub fn fetch_origin(&self, dir: &Path, timeout: Duration) -> Result<(), String> {
        Self::checked(self.run_with_timeout(
            dir,
            &["fetch", "--quiet", "--prune", "origin"],
            timeout,
        ))
    }

    pub fn remote_branch_exists(&self, dir: &Path, name: &str) -> bool {
        !name.starts_with('-')
            && self
                .run(
                    dir,
                    &[
                        "show-ref",
                        "--verify",
                        "--quiet",
                        &format!("refs/remotes/origin/{name}"),
                    ],
                )
                .map(|o| o.status.success())
                .unwrap_or(false)
    }

    /// 新しいブランチの分岐元の既定値：origin/HEAD → origin/main → origin/master → 手元のmain/master
    /// → 今開いているブランチ（main/master も origin もないリポジトリ。画面に「既定（main）」と
    /// 推測で出して作成時に止まらないよう、実際に使える値を返す）。
    pub fn default_base(&self, dir: &Path) -> Option<String> {
        if let Some(r) = self
            .ok_text(
                dir,
                &["symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"],
            )
            .filter(|s| !s.is_empty())
        {
            return Some(r);
        }
        ["origin/main", "origin/master", "main", "master"]
            .into_iter()
            .find(|c| self.resolve(dir, c).is_some())
            .map(str::to_string)
            .or_else(|| {
                self.branch(dir)
                    .filter(|b| !b.is_empty() && self.resolve(dir, b).is_some())
            })
    }

    /// ブランチ名 → それを開いているフォルダ。同じブランチは2か所で開けない。
    pub fn checked_out(&self, dir: &Path) -> std::collections::HashMap<String, String> {
        self.worktree_list(dir)
            .into_iter()
            .filter_map(|w| w.branch.map(|b| (b, w.path)))
            .collect()
    }

    /// テーマ用のworktreeを足す。
    /// - existing: 手元のブランチを開く
    /// - remote: origin/<branch> を追跡する手元のブランチを作って開く
    /// - new: 分岐元から作る。分岐元（origin/master等）をupstreamにしない（push先がmasterになるのを防ぐ）
    /// - detached: ブランチを持たずにコミットを開く
    pub fn worktree_add_mode(
        &self,
        clone: &Path,
        dest: &Path,
        mode: &str,
        branch: &str,
        start: &str,
        timeout: Duration,
    ) -> Result<(), String> {
        if branch.starts_with('-') || start.starts_with('-') {
            return Err(tr!(
                "ブランチ名・分岐元が不正です",
                "Invalid branch name or starting point"
            )
            .into());
        }
        let p = dest.to_string_lossy().to_string();
        let remote = format!("origin/{branch}");
        let args: Vec<&str> = match mode {
            "existing" => vec!["worktree", "add", "--", &p, branch],
            "remote" => vec![
                "worktree", "add", "--track", "-b", branch, "--", &p, &remote,
            ],
            "new" => vec![
                "worktree",
                "add",
                "--no-track",
                "-b",
                branch,
                "--",
                &p,
                start,
            ],
            "detached" => vec!["worktree", "add", "--detach", "--", &p, start],
            _ => return Err(tr!("checkoutの方法が不正です", "Invalid checkout method").into()),
        };
        Self::checked(self.run_with_timeout(clone, &args, timeout))
    }

    /// 作成に失敗したときの後始末で、作ったばかりのブランチを消す。
    pub fn delete_branch(&self, dir: &Path, name: &str) -> Result<(), String> {
        if name.starts_with('-') {
            return Err(tr!("ブランチ名が不正です", "Invalid branch name").into());
        }
        Self::checked(
            self.run(dir, &["branch", "-D", "--", name])
                .map_err(|e| e.to_string()),
        )
    }

    /// 手元とoriginのブランチ（更新が新しい順、それぞれ最大limit件）。
    pub fn list_branches(&self, dir: &Path, limit: usize) -> (Vec<String>, Vec<String>) {
        let read = |pattern: &str| -> Vec<String> {
            self.ok_text(
                dir,
                &[
                    "for-each-ref",
                    "--sort=-committerdate",
                    "--format=%(refname:short)",
                    pattern,
                ],
            )
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.is_empty() && *l != "origin" && *l != "origin/HEAD")
            .take(limit)
            .map(str::to_string)
            .collect()
        };
        (read("refs/heads"), read("refs/remotes/origin"))
    }

    /// pushしていないコミット数。upstreamがあればそこから、無ければどのリモートにも無いコミットを数える。
    pub fn unpushed(&self, dir: &Path) -> Option<usize> {
        let n = if self
            .ok_text(dir, &["rev-parse", "--abbrev-ref", "@{u}"])
            .is_some()
        {
            self.ok_text(dir, &["rev-list", "--count", "@{u}..HEAD"])
        } else {
            self.ok_text(dir, &["rev-list", "--count", "HEAD", "--not", "--remotes"])
        };
        n.and_then(|s| s.trim().parse().ok())
    }
}

pub fn parse_status_v2(out: &[u8]) -> Vec<StatusEntry> {
    let mut entries = vec![];
    let recs: Vec<&[u8]> = out.split(|b| *b == 0).collect();
    let mut i = 0;
    while i < recs.len() {
        let s = String::from_utf8_lossy(recs[i]).to_string();
        i += 1;
        if s.is_empty() {
            continue;
        }
        let kind = s.chars().next().unwrap();
        match kind {
            '1' | '2' | 'u' => {
                let fields_n = match kind {
                    '1' => 8,
                    '2' => 9,
                    _ => 10,
                };
                let mut it = s.splitn(fields_n + 1, ' ');
                let fields: Vec<&str> = (&mut it).take(fields_n).collect();
                let path = it.next().unwrap_or("").to_string();
                let xy: Vec<char> = fields.get(1).unwrap_or(&"..").chars().collect();
                let orig = if kind == '2' && i < recs.len() {
                    let o = String::from_utf8_lossy(recs[i]).to_string();
                    i += 1;
                    Some(o)
                } else {
                    None
                };
                entries.push(StatusEntry {
                    path,
                    orig_path: orig,
                    staged: *xy.first().unwrap_or(&'.'),
                    unstaged: *xy.get(1).unwrap_or(&'.'),
                    untracked: false,
                    conflicted: kind == 'u',
                });
            }
            '?' => entries.push(StatusEntry {
                path: s[2..].to_string(),
                orig_path: None,
                staged: '.',
                unstaged: '?',
                untracked: true,
                conflicted: false,
            }),
            _ => {}
        }
    }
    entries
}

/// 未追跡ファイルの内容を差分形式で返す（ルート内のみ、サイズ上限、binary判定）。
pub fn untracked_as_diff(root: &Path, rel: &str) -> std::io::Result<DiffText> {
    let rel_path = crate::adapters::filesystem::safe_relative(rel)
        .ok_or_else(|| std::io::Error::other("invalid path"))?;
    let full = root.join(&rel_path);
    if !crate::adapters::filesystem::is_within(root, &full) {
        return Err(std::io::Error::other("outside root"));
    }
    let meta = std::fs::metadata(&full)?;
    if meta.len() as usize > MAX_DIFF_BYTES {
        return Ok(DiffText {
            text: String::new(),
            truncated: true,
            binary: false,
            too_large: true,
        });
    }
    let bytes = std::fs::read(&full)?;
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Ok(DiffText {
            text: String::new(),
            truncated: false,
            binary: true,
            too_large: false,
        });
    }
    let text = String::from_utf8_lossy(&bytes);
    let n = text.lines().count();
    let mut out = format!("--- /dev/null\n+++ b/{rel}\n@@ -0,0 +1,{n} @@\n");
    for l in text.lines() {
        out.push('+');
        out.push_str(l);
        out.push('\n');
    }
    Ok(DiffText {
        text: out,
        truncated: false,
        binary: false,
        too_large: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> (tempfile::TempDir, Git) {
        let dir = tempfile::tempdir().unwrap();
        let g = Git::detect().unwrap();
        let r = |args: &[&str]| {
            let o = Command::new(&g.exe)
                .current_dir(dir.path())
                .args(args)
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "{:?} {}",
                args,
                String::from_utf8_lossy(&o.stderr)
            );
        };
        r(&["init", "-q", "-b", "main"]);
        r(&[
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "user.name=t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ]);
        (dir, g)
    }

    #[test]
    fn status_covers_staged_unstaged_untracked_binary_and_spaces() {
        let (dir, g) = repo();
        let p = dir.path();
        std::fs::write(p.join("a b.txt"), "one\n").unwrap();
        std::fs::write(p.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
        Command::new(&g.exe)
            .current_dir(p)
            .args(["add", "a b.txt", "bin.dat"])
            .output()
            .unwrap();
        std::fs::write(p.join("a b.txt"), "one\ntwo\n").unwrap();
        std::fs::write(p.join("新規.md"), "x\n").unwrap();
        let st = g.status(p).unwrap();
        let a = st.iter().find(|e| e.path == "a b.txt").unwrap();
        assert_eq!((a.staged, a.unstaged), ('A', 'M'));
        assert!(st.iter().any(|e| e.path == "新規.md" && e.untracked));
        let ns = g.numstat(p, true, None);
        assert!(ns.get("bin.dat").unwrap().binary);
        let d = g.diff_file(p, "unstaged", "a b.txt", None).unwrap();
        assert!(d.text.contains("+two"));
        let u = untracked_as_diff(p, "新規.md").unwrap();
        assert!(u.text.contains("+x"));
        assert!(untracked_as_diff(p, "../x").is_err());
    }

    #[test]
    fn default_base_falls_back_to_current_branch_without_main_or_origin() {
        let (dir, g) = repo();
        let p = dir.path();
        assert_eq!(g.default_base(p).as_deref(), Some("main"));
        let o = Command::new(&g.exe)
            .current_dir(p)
            .args(["branch", "-m", "main", "feat/login"])
            .output()
            .unwrap();
        assert!(o.status.success());
        assert_eq!(g.default_base(p).as_deref(), Some("feat/login"));
    }

    #[test]
    fn worktree_add_modes_with_origin() {
        let tmp = tempfile::tempdir().unwrap();
        let g = Git::detect().unwrap();
        let r = |dir: &Path, args: &[&str]| {
            let o = Command::new(&g.exe)
                .current_dir(dir)
                .args(args)
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "{args:?} {}",
                String::from_utf8_lossy(&o.stderr)
            );
        };
        let origin = tmp.path().join("origin.git");
        std::fs::create_dir_all(&origin).unwrap();
        r(&origin, &["init", "-q", "--bare", "-b", "main"]);
        let clone = tmp.path().join("clone");
        std::fs::create_dir_all(&clone).unwrap();
        r(&clone, &["init", "-q", "-b", "main"]);
        r(
            &clone,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        let commit = |dir: &Path, m: &str| {
            r(
                dir,
                &[
                    "-c",
                    "user.email=t@example.invalid",
                    "-c",
                    "user.name=t",
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    m,
                ],
            )
        };
        commit(&clone, "init");
        r(&clone, &["push", "-q", "origin", "main"]);
        r(&clone, &["branch", "feature/remote-only"]);
        r(&clone, &["push", "-q", "origin", "feature/remote-only"]);
        r(&clone, &["branch", "-D", "feature/remote-only"]);
        g.fetch_origin(&clone, Duration::from_secs(60)).unwrap();
        assert!(g.remote_branch_exists(&clone, "feature/remote-only"));
        assert!(!g.branch_exists(&clone, "feature/remote-only"));
        assert_eq!(g.default_base(&clone).as_deref(), Some("origin/main"));
        let (local, remote) = g.list_branches(&clone, 50);
        assert!(local.contains(&"main".to_string()));
        assert!(
            remote.contains(&"origin/feature/remote-only".to_string())
                && !remote.contains(&"origin".to_string())
        );

        let t = Duration::from_secs(60);
        let wt_new = tmp.path().join("theme").join("new");
        g.worktree_add_mode(&clone, &wt_new, "new", "work/x", "origin/main", t)
            .unwrap();
        assert_eq!(g.branch(&wt_new).as_deref(), Some("work/x"));
        assert!(
            g.ok_text(&wt_new, &["rev-parse", "--abbrev-ref", "@{u}"])
                .is_none(),
            "分岐元をupstreamにしない（--no-track）"
        );
        let wt_remote = tmp.path().join("theme").join("remote");
        g.worktree_add_mode(&clone, &wt_remote, "remote", "feature/remote-only", "", t)
            .unwrap();
        assert_eq!(
            g.ok_text(&wt_remote, &["rev-parse", "--abbrev-ref", "@{u}"])
                .as_deref(),
            Some("origin/feature/remote-only")
        );
        assert_eq!(g.unpushed(&wt_remote), Some(0));
        commit(&wt_new, "local only");
        assert_eq!(
            g.unpushed(&wt_new),
            Some(1),
            "upstreamが無ければどのリモートにも無いコミットを数える"
        );
        // mainは本線で開いているので existing では開けない（gitも拒否する）
        assert_eq!(
            g.checked_out(&clone)
                .get("main")
                .map(|p| Path::new(p).file_name().unwrap().to_owned()),
            Some("clone".into())
        );
        let wt_dup = tmp.path().join("theme").join("dup");
        assert!(
            g.worktree_add_mode(&clone, &wt_dup, "existing", "main", "", t)
                .is_err()
        );
        let wt_det = tmp.path().join("theme").join("det");
        g.worktree_add_mode(&clone, &wt_det, "detached", "main", "main", t)
            .unwrap();
        assert_eq!(g.branch(&wt_det), None);
        assert!(
            g.worktree_add_mode(&clone, &wt_dup, "existing", "--evil", "", t)
                .is_err()
        );
        g.delete_branch(&clone, "work/x").unwrap_err(); // worktreeで使用中のブランチは消せない
    }

    #[test]
    fn worktree_remove_refuses_dirty_tree() {
        let (dir, g) = repo();
        let wt = dir
            .path()
            .join("..")
            .join(format!("wt-{}", uuid::Uuid::new_v4().simple()));
        assert!(g.check_branch_name(dir.path(), "feat/x"));
        assert!(!g.check_branch_name(dir.path(), "bad..name"));
        g.worktree_add(dir.path(), &wt, "feat/x", "HEAD", true)
            .unwrap();
        assert!(
            g.worktree_list(dir.path())
                .iter()
                .any(|w| w.branch.as_deref() == Some("feat/x"))
        );
        std::fs::write(wt.join("dirty.txt"), "x").unwrap();
        assert!(
            g.worktree_remove(dir.path(), &wt).is_err(),
            "must refuse untracked without --force"
        );
        assert!(wt.join("dirty.txt").exists());
        std::fs::remove_file(wt.join("dirty.txt")).unwrap();
        g.worktree_remove(dir.path(), &wt).unwrap();
    }
}
