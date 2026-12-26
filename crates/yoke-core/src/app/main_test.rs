//! 本線で試す（DEC-20261203-try-on-main-clone）：作業フォルダ（git worktree）の今の状態を本線のクローンへ持ち込み、終わったら元のブランチへ戻す。
//!
//! - 持ち込む状態は、作業コピーの未コミット・未追跡の変更まで含めたコミット（一時的な index で作る。作業コピーは変えない）。
//! - 本線は `git checkout --detach <そのコミット>` にする（作業コピーで開いているブランチを本線で開けないため）。
//!   本線に未コミットの変更・未追跡のファイル・途中の merge などがあれば持ち込まない。`--force` は使わない。
//! - 戻すときは、持ち込んだ後に本線で変更されたものがなければ、記録したブランチへ checkout する。
//!   本線が別の所へ移っていたら本線には触れない（記録だけ消せる）。
//! - 記録はDB（main_tests。本線のクローン1つにつき1件）。画面・yoke-cli（run からは確認）から使う。

use super::Core;
use crate::domain::git_ops as go;
use crate::domain::main_test::{self as mt, End, MainState, Record, Start};
use crate::error::{AppError, Result};
use crate::util::{display_path, now_str};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use yoke_i18n::{tr, trf};

/// checkout（post-checkout などのフックが動く）
const CHECKOUT: Duration = Duration::from_secs(600);

/// 本線の記録の行
struct Row {
    rec: Record,
    source_path: String,
    source_target: String,
    source_repo: Option<String>,
    source_branch: Option<String>,
    started_at: String,
    updated_at: String,
}

/// 本線のクローンでシェルを開く対象。作業場所のIDには `|` を使わないので区切りにする
pub(crate) fn main_shell_target(workspace_id: &str, repo: Option<&str>) -> String {
    match repo {
        Some(r) => format!("main:{workspace_id}|{r}"),
        None => format!("main:{workspace_id}"),
    }
}

/// `main:` の後ろを作業場所とリポジトリに分ける
pub(crate) fn split_main_target(id: &str) -> (&str, Option<&str>) {
    match id.split_once('|') {
        Some((w, r)) if !r.is_empty() => (w, Some(r)),
        Some((w, _)) => (w, None),
        None => (id, None),
    }
}

fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

impl Core {
    /// 対象の作業コピー（本線のクローンなら None）と本線のクローン。
    fn main_test_places(
        &self,
        workspace_id: &str,
        repo: Option<&str>,
    ) -> Result<(Option<PathBuf>, PathBuf)> {
        let g = self.git_req()?;
        let top = canon(&self.repo_top(workspace_id, repo)?);
        let main = g.main_worktree(&top).map(|p| canon(&p)).ok_or_else(|| {
            AppError::unsupported(tr!(
                "本線のクローンが見つかりません（bare リポジトリの worktree には使えません）",
                "The main clone wasn't found (can't be used with worktrees of a bare repository)"
            ))
        })?;
        Ok(((top != main).then_some(top), main))
    }

    fn main_state(&self, main: &Path) -> Result<MainState> {
        let g = self.git_req()?;
        let st = g
            .status(main)
            .map_err(|e| AppError::process(e.to_string()))?;
        let operation = g
            .git_dir(main)
            .and_then(|d| go::in_progress(|p| d.join(p).exists()));
        Ok(MainState {
            head: g.head(main),
            branch: g.branch(main),
            dirty: st.len(),
            operation,
        })
    }

    fn main_test_row(&self, main: &Path) -> Result<Option<Row>> {
        let key = main.to_string_lossy().to_string();
        self.db.with(|c| {
            Ok(c.query_row(
                "SELECT snapshot_commit, return_branch, return_commit, source_path, source_target, source_repo, source_branch, started_at, updated_at FROM main_tests WHERE main_path=?1",
                [key],
                |r| {
                    Ok(Row {
                        rec: Record { snapshot: r.get(0)?, return_branch: r.get(1)?, return_commit: r.get(2)? },
                        source_path: r.get(3)?,
                        source_target: r.get(4)?,
                        source_repo: r.get(5)?,
                        source_branch: r.get(6)?,
                        started_at: r.get(7)?,
                        updated_at: r.get(8)?,
                    })
                },
            )
            .optional()?)
        })
    }

    fn main_test_forget(&self, main: &Path) -> Result<()> {
        self.db.with(|c| {
            c.execute(
                "DELETE FROM main_tests WHERE main_path=?1",
                [main.to_string_lossy()],
            )?;
            Ok(())
        })
    }

    /// 本線で試す状態。作業コピーから見ても、本線のクローンから見ても同じ記録を返す。
    pub fn main_test_status(&self, workspace_id: &str, repo: Option<&str>) -> Result<Value> {
        let g = self.git_req()?;
        let (source, main) = self.main_test_places(workspace_id, repo)?;
        let state = self.main_state(&main)?;
        let row = self.main_test_row(&main)?;
        let (can_start, start_blockers) = match &source {
            None => (
                false,
                vec![
                    tr!(
                        "本線のクローンからは持ち込めません",
                        "Can't bring work in from the main clone itself"
                    )
                    .to_string(),
                ],
            ),
            Some(_) => match mt::start(&state, row.as_ref().map(|r| &r.rec)) {
                Start::Blocked(w) => (false, w),
                _ => (true, vec![]),
            },
        };
        let (can_end, end_blockers, moved) = match &row {
            None => (false, vec![], false),
            Some(r) => match mt::end(&state, &r.rec) {
                End::Restore => (true, vec![], false),
                End::Moved => (true, vec![], true),
                End::Blocked(w) => (false, w, false),
            },
        };
        let active = row.as_ref().map(|r| {
            json!({
                "sourceDisplay": display_path(Path::new(&r.source_path)),
                "sourceTarget": r.source_target, "sourceRepo": r.source_repo, "sourceBranch": r.source_branch,
                "fromThis": source.as_ref().is_some_and(|s| s.to_string_lossy() == r.source_path),
                "returnBranch": r.rec.return_branch, "returnCommit": r.rec.return_commit, "snapshot": r.rec.snapshot,
                "startedAt": r.started_at, "updatedAt": r.updated_at,
            })
        });
        Ok(json!({
            "isMain": source.is_none(),
            "main": {
                "display": display_path(&main), "branch": state.branch, "head": state.head,
                "dirty": state.dirty, "agents": self.agents_in(&main),
            },
            "source": source.as_ref().map(|s| json!({ "display": display_path(s), "branch": g.branch(s) })),
            "active": active,
            "canStart": can_start, "startBlockers": start_blockers,
            "canEnd": can_end, "endBlockers": end_blockers, "moved": moved,
        }))
    }

    /// 作業場所のリポジトリごとの「本線で試す」状態（DEC-20261212-shell-beside-chat。ターミナルのメニュー・チャットの帯に使う）。
    /// 本線が見つからないリポジトリ（bare・Gitでない）は除く。
    pub fn main_test_repos(&self, workspace_id: &str) -> Result<Value> {
        let keys: Vec<Option<String>> = match self.repo_keys(workspace_id)? {
            None => vec![None],
            Some(k) => k.into_iter().map(Some).collect(),
        };
        let mut out = Vec::new();
        for k in keys {
            if let Ok(mut v) = self.main_test_status(workspace_id, k.as_deref()) {
                v["repo"] = json!(k);
                v["shellTarget"] = json!(main_shell_target(workspace_id, k.as_deref()));
                out.push(v);
            }
        }
        Ok(json!(out))
    }

    /// 本線のクローンのフォルダ（シェルの対象 `main:<作業場所>|<リポジトリ>`。DEC-20261212-shell-beside-chat）。
    pub(crate) fn main_clone_dir(&self, id: &str) -> Result<PathBuf> {
        let (ws, repo) = split_main_target(id);
        Ok(self.main_test_places(ws, repo)?.1)
    }

    /// 作業コピーの今の状態を本線のクローンへ持ち込む。既に持ち込んでいれば、新しい状態に置き換える。
    pub fn main_test_start(&self, workspace_id: &str, repo: Option<&str>) -> Result<Value> {
        let g = self.git_req()?;
        let (source, main) = self.main_test_places(workspace_id, repo)?;
        let source = source.ok_or_else(|| {
            AppError::validation(tr!(
                "本線のクローンからは持ち込めません。作業フォルダ（worktree）から使ってください",
                "Can't bring work in from the main clone itself. Use it from a working folder (worktree)"
            ))
        })?;
        let _guard = self.git_lock(&main)?;
        let state = self.main_state(&main)?;
        let row = self.main_test_row(&main)?;
        let decision = mt::start(&state, row.as_ref().map(|r| &r.rec));
        if let Start::Blocked(why) = &decision {
            return Err(AppError::conflict(why.join("\n")));
        }
        let branch = g.branch(&source);
        let label = source
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let (commit, changed) = g
            .snapshot_commit(&source, &mt::snapshot_message(branch.as_deref(), &label))
            .map_err(|e| {
                AppError::process(trf!(
                    "作業フォルダの状態を記録できません: {}",
                    "Couldn't record the working folder's state: {}",
                    e
                ))
            })?;
        if state.head.as_deref() != Some(commit.as_str()) {
            let env = self.login_env();
            g.exec(
                &main,
                &["checkout", "--detach", &commit, "--"],
                None,
                &env,
                CHECKOUT,
            )
            .map_err(|e| {
                AppError::process(trf!(
                    "本線のクローンへ持ち込めません: {}",
                    "Couldn't bring the work into the main clone: {}",
                    e
                ))
            })?;
        }
        let now = now_str();
        let (return_branch, return_commit, started) = match (&decision, &row) {
            (Start::Refresh, Some(r)) => (
                r.rec.return_branch.clone(),
                r.rec.return_commit.clone(),
                r.started_at.clone(),
            ),
            _ => (
                state.branch.clone(),
                state.head.clone().unwrap_or_default(),
                now.clone(),
            ),
        };
        self.db.with(|c| {
            c.execute(
                "INSERT INTO main_tests(main_path, source_path, source_target, source_repo, source_branch, return_branch, return_commit, snapshot_commit, started_at, updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
                 ON CONFLICT(main_path) DO UPDATE SET source_path=?2, source_target=?3, source_repo=?4, source_branch=?5, snapshot_commit=?8, updated_at=?10",
                params![main.to_string_lossy(), source.to_string_lossy(), workspace_id, repo, branch, return_branch, return_commit, commit, started, now],
            )?;
            Ok(())
        })?;
        self.emit("git", None);
        self.emit("mainTests", None);
        let mut v = self.main_test_status(workspace_id, repo)?;
        v["uncommittedIncluded"] = json!(changed);
        v["refreshed"] = json!(matches!(decision, Start::Refresh));
        Ok(v)
    }

    /// 本線のクローンを、持ち込む前のブランチへ戻す。forget なら本線には触れず記録だけ消す（本線が別の所へ移っていたとき）。
    pub fn main_test_end(
        &self,
        workspace_id: &str,
        repo: Option<&str>,
        forget: bool,
    ) -> Result<Value> {
        let g = self.git_req()?;
        let (_, main) = self.main_test_places(workspace_id, repo)?;
        let _guard = self.git_lock(&main)?;
        let row = self.main_test_row(&main)?.ok_or_else(|| {
            AppError::not_found(tr!(
                "本線のクローンへ持ち込んだ記録がありません",
                "There's no record of bringing work into the main clone"
            ))
        })?;
        let state = self.main_state(&main)?;
        let restored = match mt::end(&state, &row.rec) {
            End::Blocked(why) => return Err(AppError::conflict(why.join("\n"))),
            End::Moved if !forget => {
                return Err(AppError::conflict(tr!(
                    "本線のクローンが、持ち込んだ状態から別のコミット・ブランチへ移っています。本線には触れずに記録だけを消すには、もう一度「記録だけ消す」を選んでください",
                    "The main clone has moved away from the state that was brought in. To clear only the record without touching main, choose Clear record"
                )));
            }
            End::Moved => false,
            End::Restore => {
                let env = self.login_env();
                let target = row
                    .rec
                    .return_branch
                    .clone()
                    .unwrap_or_else(|| row.rec.return_commit.clone());
                let args: Vec<&str> = match &row.rec.return_branch {
                    Some(b) => vec!["checkout", b.as_str(), "--"],
                    None => vec!["checkout", "--detach", row.rec.return_commit.as_str(), "--"],
                };
                g.exec(&main, &args, None, &env, CHECKOUT).map_err(|e| {
                    AppError::process(trf!(
                        "本線のクローンを {} へ戻せません: {}",
                        "Couldn't restore the main clone to {}: {}",
                        target,
                        e
                    ))
                })?;
                true
            }
        };
        self.main_test_forget(&main)?;
        self.emit("git", None);
        self.emit("mainTests", None);
        Ok(json!({
            "restored": restored,
            "main": display_path(&main),
            "branch": if restored { g.branch(&main) } else { None },
        }))
    }

    /// 持ち込み中の一覧（画面の表示用）。
    pub fn main_test_list(&self) -> Result<Value> {
        let rows: Vec<(String, String, String, Option<String>, Option<String>, Option<String>, String)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT main_path, source_path, source_target, source_repo, source_branch, return_branch, updated_at FROM main_tests ORDER BY updated_at DESC")?;
            let v = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        Ok(json!(rows
            .into_iter()
            .map(|(m, s, t, repo, b, rb, at)| json!({
                "mainDisplay": display_path(Path::new(&m)), "sourceDisplay": display_path(Path::new(&s)),
                "sourceTarget": t, "sourceRepo": repo, "sourceBranch": b, "returnBranch": rb, "updatedAt": at,
            }))
            .collect::<Vec<_>>()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_shell_target_round_trips() {
        assert_eq!(main_shell_target("run:r1", None), "main:run:r1");
        assert_eq!(
            main_shell_target("unit:u1", Some("api")),
            "main:unit:u1|api"
        );
        assert_eq!(split_main_target("run:r1"), ("run:r1", None));
        assert_eq!(split_main_target("unit:u1|api"), ("unit:u1", Some("api")));
        assert_eq!(
            split_main_target("unit:u1|sub/dir"),
            ("unit:u1", Some("sub/dir"))
        );
        assert_eq!(split_main_target("unit:u1|"), ("unit:u1", None));
    }
}
