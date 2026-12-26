//! ワークスペースのシェルペイン。ユーザーのログインシェルを、登録済みの作業フォルダ（project/worktree/run）で
//! PTY起動する。rendererからはコマンド文字列・実行ファイル・パスを受け取らない（対象IDと端末サイズだけ）。
//! 端末への入力はエージェントのPTYと同じ経路（session_input）で、ユーザーのキー入力をそのまま渡す。
//! DBには保存しない（usage・注意事項・ダッシュボードの対象外）。アプリ終了時はCLIと同様に停止する。

use super::Core;
use super::sessions::PARENT_SESSION_ENV;
use crate::adapters::procinfo::{self, ProcessIdentity};
use crate::adapters::pty::{ExitInfo, LaunchSpec, StopMode, Supervisor};
use crate::error::{AppError, ErrorCode, Result};
use crate::util::{new_id, now_str};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

pub const MAX_SHELLS: usize = 16;
const FALLBACK_SHELL: &str = "/bin/zsh";

#[derive(Debug, Clone)]
pub struct ShellInfo {
    pub id: String,
    pub target: String,
    pub cwd: PathBuf,
    pub label: String,
    pub project_id: Option<String>,
    pub shell: PathBuf,
    pub started_at: String,
    pub exit: Option<ExitInfo>,
    pub close_requested: bool,
    /// エディタペイン（DEC-20261127-editor-pane）。Noneならシェル
    pub editor: Option<super::editors::EditorRun>,
}

/// ペインで動かすもの
pub(crate) enum PaneTool<'a> {
    Shell,
    Editor(Option<&'a str>, Option<u32>),
}

/// 使うシェルを決める（純粋関数）。候補のうち `/etc/shells` に載っていて実在する絶対パスの最初のもの。
/// どれも使えなければ `/bin/zsh`。
pub fn choose_shell(
    candidates: &[Option<PathBuf>],
    etc_shells: &str,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let allowed: Vec<&str> = etc_shells
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    candidates
        .iter()
        .flatten()
        .find(|p| {
            p.is_absolute() && allowed.iter().any(|a| Path::new(a) == p.as_path()) && exists(p)
        })
        .cloned()
        .unwrap_or_else(|| PathBuf::from(FALLBACK_SHELL))
}

/// ユーザーのログインシェル（ユーザーデータベース → $SHELL の順。/etc/shells で検証）。
pub fn login_shell() -> PathBuf {
    let from_pw = unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_shell.is_null() {
            None
        } else {
            std::ffi::CStr::from_ptr((*pw).pw_shell)
                .to_str()
                .ok()
                .map(PathBuf::from)
        }
    };
    let from_env = std::env::var_os("SHELL").map(PathBuf::from);
    let etc = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    choose_shell(&[from_pw, from_env], &etc, |p| p.is_file())
}

/// 起動するシェルと引数。ユーザーが開く対話シェルなので、ログインシェルとしてユーザーの設定ファイルを読む。
#[cfg(not(test))]
fn shell_command() -> (PathBuf, Vec<String>) {
    (login_shell(), vec!["-l".into()])
}

/// テストではユーザーの設定ファイルを読まない（zsh -f）。
#[cfg(test)]
fn shell_command() -> (PathBuf, Vec<String>) {
    (PathBuf::from("/bin/zsh"), vec!["-f".into(), "-i".into()])
}

impl Core {
    pub(crate) fn is_shell(&self, id: &str) -> bool {
        self.shells.lock().contains_key(id)
    }

    /// 表示名（プロジェクト名 · branch）とプロジェクトID。
    pub(crate) fn shell_label(&self, target: &str, cwd: &Path) -> (String, Option<String>) {
        let (kind, id) = target.split_once(':').unwrap_or(("", ""));
        // 本線のクローン（DEC-20261212-shell-beside-chat）：「本線 · <プロジェクト>」。プロジェクトは元の作業場所から引く
        if kind == "main" {
            let (ws, _) = super::main_test::split_main_target(id);
            let (_, pid) = self.shell_label(ws, cwd);
            let name = cwd
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let branch = self.git.as_ref().and_then(|g| g.branch(cwd));
            let head = trf!("本線 {name}", "Main {name}");
            return (
                match branch {
                    Some(b) => format!("{head} · {b}"),
                    None => head,
                },
                pid,
            );
        }

        // リポジトリの指定（DEC-20261129-project-files-tab）は、プロジェクト名・リポジトリのブランチで表示する
        let (kind, id) = match (kind, super::project_files::split_repo_target(id)) {
            ("repo", Some((pid, _))) => ("project", pid),
            _ => (kind, id),
        };
        let row: Option<(String, String, Option<String>)> = self
            .db
            .with(|c| {
                // 作業フォルダ（複数リポジトリ）の表示名の頭
                let unit = tr!("作業フォルダ ", "Working folder ");
                let q = match kind {
                    "project" => {
                        "SELECT p.display_name, p.id, NULL FROM projects p WHERE p.id=?1".to_string()
                    }
                    "worktree" => {
                        "SELECT p.display_name, p.id, w.branch FROM worktrees w JOIN projects p ON p.id=w.project_id WHERE w.id=?1".to_string()
                    }
                    "unit" => {
                        format!(
"SELECT p.display_name, p.id, '{unit}' || u.slug FROM workspace_units u JOIN projects p ON p.id=u.project_id WHERE u.id=?1"
)
                    }
                    "run" => {
                        format!(
"SELECT p.display_name, p.id, COALESCE(w.branch, '{unit}' || u.slug) FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                         JOIN projects p ON p.id=t.project_id LEFT JOIN worktrees w ON w.id=r.worktree_id LEFT JOIN workspace_units u ON u.id=r.unit_id WHERE r.id=?1"
)
                    }
                    _ => return Ok(None),
                };
                Ok(c.query_row(&q, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .ok())
            })
            .ok()
            .flatten();
        let branch = row
            .as_ref()
            .and_then(|r| r.2.clone())
            .or_else(|| self.git.as_ref().and_then(|g| g.branch(cwd)));
        match row {
            Some((name, pid, _)) => (
                match branch {
                    Some(b) => format!("{name} · {b}"),
                    None => name,
                },
                Some(pid),
            ),
            None => (crate::util::display_path(cwd), None),
        }
    }

    /// 登録済みの作業フォルダでログインシェルを開く。
    pub fn shell_open(&self, target: &str, rows: u16, cols: u16) -> Result<Value> {
        self.pane_open(target, rows, cols, PaneTool::Shell)
    }

    /// 登録済みの作業フォルダでユーザーのエディタ（nvim/vim）を開く（DEC-20261127-editor-pane）。fileは作業フォルダからの相対パス。
    pub fn editor_open(
        &self,
        target: &str,
        rows: u16,
        cols: u16,
        file: Option<&str>,
        line: Option<u32>,
    ) -> Result<Value> {
        self.pane_open(target, rows, cols, PaneTool::Editor(file, line))
    }

    /// ペインを開けるか（設定と上限）。
    pub(crate) fn pane_open_check(&self) -> Result<()> {
        if !self.setting_bool("shellPanesEnabled", true) {
            return Err(AppError::unsupported(tr!(
                "シェルペインは設定で無効になっています（設定 → 表示・通知・連携）",
                "Shell panes are off in Settings (Settings → General)"
            )));
        }
        let live = self
            .shells
            .lock()
            .values()
            .filter(|s| s.exit.is_none())
            .count();
        if live >= MAX_SHELLS {
            return Err(AppError::conflict(trf!(
                "同時に開けるシェルは{MAX_SHELLS}個までです",
                "Up to {MAX_SHELLS} shells can be open at once"
            )));
        }
        Ok(())
    }

    fn pane_open(&self, target: &str, rows: u16, cols: u16, tool: PaneTool) -> Result<Value> {
        self.pane_open_check()?;
        let cwd = self.open_base(target)?;
        let (label, project_id) = self.shell_label(target, &cwd);
        let id = new_id("sh");
        let (shell, args, login_env, editor) = match tool {
            PaneTool::Shell => {
                let (shell, args) = shell_command();
                (shell, args, vec![], None)
            }
            PaneTool::Editor(file, line) => {
                let (p, a, env, ed) = self.editor_launch(&id, &cwd, file, line)?;
                (p, a, env, Some(ed))
            }
        };
        // 親セッション（Claude Code等）とyoke自身の変数は渡さない。端末の種類と文字コードだけ設定する
        let mut env_remove: Vec<String> =
            PARENT_SESSION_ENV.iter().map(|s| s.to_string()).collect();
        env_remove.extend(
            std::env::vars()
                .map(|(k, _)| k)
                .filter(|k| k.starts_with("YOKE_")),
        );
        // エディタにはユーザーのログインシェルの環境（PATH等）を渡す。端末の種類はその後で上書きする
        let mut env_set = login_env;
        env_set.extend([
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("COLORTERM".to_string(), "truecolor".to_string()),
            ("TERM_PROGRAM".to_string(), "yoke".to_string()),
        ]);
        let lang_ok = env_set
            .iter()
            .rev()
            .find(|(k, _)| k == "LANG")
            .map(|(_, v)| v.clone())
            .or_else(|| std::env::var("LANG").ok())
            .map(|l| l.to_uppercase().contains("UTF-8") || l.to_uppercase().contains("UTF8"))
            .unwrap_or(false);
        if !lang_ok {
            env_set.push(("LANG".into(), "en_US.UTF-8".into()));
        }
        let spawned = self
            .supervisor
            .spawn(LaunchSpec {
                run_id: id.clone(),
                program: shell.clone(),
                args,
                cwd: cwd.clone(),
                env_set,
                env_remove,
                rows,
                cols,
            })
            .map_err(|e| {
                let what = if editor.is_some() {
                    tr!("エディタ", "Editor")
                } else {
                    tr!("シェル", "Shell")
                };
                AppError::process(trf!(
                    "{what}を起動できませんでした: {e}",
                    "Couldn't start {what}: {e}"
                ))
            })?;
        let info = ShellInfo {
            id: id.clone(),
            target: target.to_string(),
            cwd,
            label,
            project_id,
            shell,
            started_at: now_str(),
            exit: None,
            close_requested: false,
            editor,
        };
        let v = self.shell_json(&info);
        self.shells.lock().insert(id.clone(), info);
        log::info!("shell opened {id} pid={}", spawned.pid);
        self.emit("shells", Some(&id));
        Ok(v)
    }

    fn shell_json(&self, s: &ShellInfo) -> Value {
        let live = s.exit.is_none() && self.supervisor.is_live(&s.id);
        let mut unsaved: Option<i64> = None;
        // エディタ：未保存のファイルがあれば「実行中」と同じく閉じる前に確認する。確かめられなければ確認する
        // シェル：前面プロセスがシェル自身でなければ「実行中」
        let (busy, foreground) = if live && let Some(ed) = &s.editor {
            let state = self.editor_unsaved(ed);
            unsaved = state.map(|s| s.0);
            match state {
                Some((0, 0)) => (false, None),
                Some((n, 0)) => (
                    true,
                    Some(trf!("未保存のファイル {n}件", "Unsaved files: {n}")),
                ),
                Some((0, t)) => (
                    true,
                    Some(trf!(
                        "端末で実行中のコマンド {t}件",
                        "Commands running in the terminal: {t}"
                    )),
                ),
                Some((n, t)) => (
                    true,
                    Some(trf!(
                        "未保存のファイル {n}件・端末で実行中のコマンド {t}件",
                        "Unsaved files: {n}, commands running in the terminal: {t}"
                    )),
                ),
                None => (
                    true,
                    Some(trf!(
                        "{}（未保存か確認できません）",
                        "{} (can't tell whether files are unsaved)",
                        ed.flavor.as_str()
                    )),
                ),
            }
        } else if live {
            let shell_pid = self.supervisor.identity(&s.id).map(|x| x.0);
            match (self.supervisor.foreground_pgid(&s.id), shell_pid) {
                (Some(fg), Some(sp)) if fg > 0 && fg != sp => (true, procinfo::name(fg)),
                (Some(_), Some(_)) => (false, None),
                _ => (true, None),
            }
        } else {
            (false, None)
        };
        json!({
            "id": s.id, "target": s.target, "cwd": crate::util::display_path(&s.cwd), "label": s.label,
            "projectId": s.project_id,
            "shell": s.shell.file_name().map(|n| n.to_string_lossy().to_string()),
            "startedAt": s.started_at, "live": live, "busy": busy, "foreground": foreground,
            "tool": s.editor.as_ref().map(|_| "editor"),
            "editor": s.editor.as_ref().map(|e| e.flavor.as_str()),
            "unsaved": unsaved,
            "exit": s.exit.as_ref().map(|e| json!({ "exitCode": e.exit_code, "signal": e.signal, "leftover": e.leftover.len() })),
        })
    }

    /// 同じフォルダで動いているシェル（エディタは除く）。ids の順に探し、最初のものを返す（DEC-20261212-shell-beside-chat）。
    /// ⌥⌘T・ペインのターミナルのボタンで、開いているシェルへ移るために使う。
    pub fn shell_find(&self, target: &str, ids: &[String]) -> Result<Option<String>> {
        let base = self.open_base(target)?;
        let base = std::fs::canonicalize(&base).unwrap_or(base);
        let shells = self.shells.lock();
        Ok(ids
            .iter()
            .filter_map(|id| shells.get(id))
            .find(|s| {
                s.exit.is_none()
                    && s.editor.is_none()
                    && self.supervisor.is_live(&s.id)
                    && std::fs::canonicalize(&s.cwd).is_ok_and(|c| c == base)
            })
            .map(|s| s.id.clone()))
    }

    /// 指定したシェル（省略時はすべて）の状態。不明なIDは含めない（アプリ再起動前のシェルなど）。
    pub fn shell_list(&self, ids: Option<&[String]>) -> Vec<Value> {
        let shells: Vec<ShellInfo> = self.shells.lock().values().cloned().collect();
        let mut out: Vec<Value> = shells
            .iter()
            .filter(|s| ids.is_none_or(|ids| ids.iter().any(|i| i == &s.id)))
            .map(|s| self.shell_json(s))
            .collect();
        out.sort_by(|a, b| a["startedAt"].as_str().cmp(&b["startedAt"].as_str()));
        out
    }

    /// シェルを閉じる。前面で別のプロセスが動いているときは、force=trueでなければCONFLICTを返す。
    /// 稼働中なら端末を閉じる操作（SIGHUP→SIGTERM→SIGKILL、プロセスグループと子孫）で止め、終了後に記録を消す。
    pub fn shell_close(&self, id: &str, force: bool) -> Result<Value> {
        let info =
            self.shells.lock().get(id).cloned().ok_or_else(|| {
                AppError::not_found(tr!("シェルが見つかりません", "Shell not found"))
            })?;
        let live = info.exit.is_none() && self.supervisor.is_live(id);
        if !live {
            self.supervisor.forget(id);
            self.shells.lock().remove(id);
            self.emit("shells", Some(id));
            return Ok(json!({ "id": id, "closed": true }));
        }
        let v = self.shell_json(&info);
        if v["busy"] == true && !force {
            let name = v["foreground"]
                .as_str()
                .unwrap_or(tr!("不明なプロセス", "unknown process"));
            let msg = if info.editor.is_some() {
                trf!(
                    "エディタ：{name}。閉じると失われます",
                    "Editor: {name}. They are lost if you close it"
                )
            } else {
                trf!(
                    "シェルで「{name}」が実行中です。終了すると止まります",
                    "“{name}” is running in the shell. It stops if you quit"
                )
            };
            return Err(AppError::new(ErrorCode::Conflict, msg));
        }
        if let Some(s) = self.shells.lock().get_mut(id) {
            s.close_requested = true;
        }
        // nvimは自分で終了させる（スワップファイルを残さない）。終わらなければ端末を閉じる操作で止める
        if let Some(ed) = &info.editor
            && self.editor_quit(ed)
        {
            let start = std::time::Instant::now();
            while self.supervisor.is_live(id) && start.elapsed() < std::time::Duration::from_secs(2)
            {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            if !self.supervisor.is_live(id) {
                return Ok(json!({ "id": id, "closed": false, "stopping": true }));
            }
        }
        self.supervisor.stop(id, StopMode::Hangup).map_err(|e| {
            AppError::process(trf!(
                "シェルを終了できませんでした: {e}",
                "Couldn't quit the shell: {e}"
            ))
        })?;
        Ok(json!({ "id": id, "closed": false, "stopping": true }))
    }

    /// supervisorからの終了通知（シェル）。閉じる操作による終了なら記録を消す。
    /// ユーザーが閉じたシェルの子プロセスが残っていれば、識別情報が一致するものだけ止める
    /// （閉じる前に実行中のプロセスを確認済み。端末のタブを閉じたときと同じ扱い）。
    /// シェルが自分で終了して子プロセスが残った場合は、記録を残してペインに表示する（自動では止めない）。
    pub(crate) fn handle_shell_exit(&self, id: &str, info: ExitInfo) {
        let socket = self
            .shells
            .lock()
            .get(id)
            .and_then(|s| s.editor.as_ref().and_then(|e| e.socket.clone()));
        if let Some(sock) = socket {
            let _ = std::fs::remove_file(sock);
        }
        let closing = {
            let mut map = self.shells.lock();
            match map.get_mut(id) {
                Some(s) if s.close_requested => {
                    let leftover = info.leftover.clone();
                    map.remove(id);
                    Some(leftover)
                }
                Some(s) => {
                    s.exit = Some(info);
                    None
                }
                None => None,
            }
        };
        if let Some(leftover) = closing {
            if !leftover.is_empty() {
                let n = Supervisor::terminate_identities(&leftover);
                log::warn!("shell {id}: terminated {n} leftover process(es) after close");
            }
            self.supervisor.forget(id);
        }
        self.emit("shells", Some(id));
    }

    /// 終了後に残った子プロセスを、識別情報が一致する場合だけ止める（明示操作）。
    pub fn shell_terminate_leftovers(&self, id: &str) -> Result<Value> {
        let ids: Vec<ProcessIdentity> = self
            .shells
            .lock()
            .get(id)
            .and_then(|s| s.exit.as_ref().map(|e| e.leftover.clone()))
            .unwrap_or_default();
        let n = Supervisor::terminate_identities(&ids);
        if let Some(s) = self.shells.lock().get_mut(id)
            && let Some(e) = s.exit.as_mut()
        {
            e.leftover.clear();
        }
        self.emit("shells", Some(id));
        Ok(json!({ "terminated": n }))
    }

    /// 終了確認に出すシェル・エディタ（ペインを閉じるときの確認と同じ判定）。
    pub(crate) fn busy_shell_summaries(&self) -> Vec<Value> {
        self.shell_list(None)
            .into_iter()
            .filter(|v| v["live"] == true && v["busy"] == true)
            .map(|v| {
                json!({
                    "kind": if v["tool"] == "editor" { "editor" } else { "shell" },
                    "id": v["id"], "label": v["label"],
                    "foreground": v["foreground"], "unsaved": v["unsaved"],
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_must_be_listed_in_etc_shells_and_exist() {
        let etc = "# comment\n/bin/zsh\n/bin/bash\n/opt/homebrew/bin/fish\n";
        let exists = |p: &Path| p != Path::new("/opt/homebrew/bin/fish");
        // ユーザーデータベースの値を優先
        assert_eq!(
            choose_shell(
                &[Some("/bin/bash".into()), Some("/bin/zsh".into())],
                etc,
                exists
            ),
            PathBuf::from("/bin/bash")
        );
        // /etc/shells にないもの・相対パス・実在しないものは使わない
        for bad in ["/tmp/evil", "zsh", "/opt/homebrew/bin/fish"] {
            assert_eq!(
                choose_shell(&[Some(bad.into()), None], etc, exists),
                PathBuf::from("/bin/zsh"),
                "{bad}"
            );
        }
        assert_eq!(
            choose_shell(&[None, Some("/bin/bash".into())], etc, exists),
            PathBuf::from("/bin/bash")
        );
        assert_eq!(choose_shell(&[], "", exists), PathBuf::from("/bin/zsh"));
    }
}
