//! エディタペイン（DEC-20261127-editor-pane）：ユーザーの nvim / vim をワークスペースのペインとしてPTYで開く。
//!
//! - 起動・入出力・閉じる操作はシェルペイン（`shells.rs`）と同じ仕組み（ShellInfo に `editor` を持たせる）。
//! - 実行ファイルは設定 `paneEditor`（空なら nvim）とログインシェルの環境のPATHから決める。
//!   環境はユーザーの設定（LSP・プラグインが使うPATH等）をそのまま使うため、ログインシェルから読む。
//! - nvim は yoke専用のソケットで待ち受け、変更レビュー等からファイルを開く操作・未保存の確認・終了を
//!   固定のLuaコードで行う（パスはLuaの引数として渡す）。vim はファイルごとに新しいペインで開く。

use super::Core;
use super::sessions::PARENT_SESSION_ENV;
use crate::adapters::editor::{self, Flavor};
use crate::adapters::nvim_rpc;
use crate::error::{AppError, Result};
use crate::util::display_path;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use yoke_i18n::{tr, trf};

/// 開くファイルを、通常の（浮動・サイドバーでない）ウィンドウに表示する。既に表示中ならそこへ移る
const OPEN_LUA: &str = r#"
local path, line = ...
local function normal(w)
  local b = vim.api.nvim_win_get_buf(w)
  return vim.api.nvim_win_get_config(w).relative == '' and vim.bo[b].buftype == ''
end
if not normal(vim.api.nvim_get_current_win()) then
  for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    if normal(w) then vim.api.nvim_set_current_win(w) break end
  end
end
vim.cmd('stopinsert')
vim.cmd('drop ' .. vim.fn.fnameescape(path))
if line and line > 0 then pcall(vim.api.nvim_win_set_cursor, 0, { line, 0 }) end
return vim.api.nvim_buf_get_name(0)
"#;

/// 未保存のファイル数（保存を自前で扱うacwriteを含む）と、`:terminal` で動いているコマンドの数。
/// 待機中のシェルだけの端末は数えない。確かめられない端末は数える。
const UNSAVED_LUA: &str = r#"
local shells = { zsh = true, bash = true, sh = true, fish = true }
local n, t = 0, 0
for _, b in ipairs(vim.api.nvim_list_bufs()) do
  if vim.api.nvim_buf_is_loaded(b) then
    local bt = vim.bo[b].buftype
    if vim.bo[b].modified and (bt == '' or bt == 'acwrite') then n = n + 1 end
    if bt == 'terminal' then
      local job = vim.b[b].terminal_job_id
      if job and vim.fn.jobwait({ job }, 0)[1] == -1 then
        local pid = vim.b[b].terminal_job_pid
        local ok, idle = pcall(function()
          local name = vim.api.nvim_get_proc(pid).name:gsub('^%-', ''):match('[^/]+$')
          return shells[name] and #vim.api.nvim_get_proc_children(pid) == 0
        end)
        if not (ok and idle) then t = t + 1 end
      end
    end
  end
end
return { n, t }
"#;

/// 応答を返してから終了する（閉じる前に未保存を確認済み）
const QUIT_LUA: &str = "vim.schedule(function() vim.cmd('qall!') end) return true";

const RPC_QUICK: Duration = Duration::from_millis(400);
const RPC_OPEN: Duration = Duration::from_secs(3);

/// ペインで動いているエディタ。
#[derive(Debug, Clone)]
pub struct EditorRun {
    pub flavor: Flavor,
    /// nvimが待ち受けるソケット（yokeが作った専用フォルダの中）
    pub socket: Option<PathBuf>,
}

/// ログインシェルの環境を読む。読めなければyokeの環境（PATHは設定の追加フォルダを含まない）。
#[cfg(not(test))]
fn read_login_env() -> Vec<(String, String)> {
    use crate::adapters::probe;
    let shell = super::shells::login_shell();
    let home = crate::adapters::probe::home();
    // 対話シェルの設定（.zshrc等）でPATHを足す人が多いので -i も付ける。端末ではないので自動でtmux等は始まらない想定
    for flags in [&["-l", "-i", "-c"][..], &["-l", "-c"][..]] {
        let mut args: Vec<String> = flags.iter().map(|s| s.to_string()).collect();
        args.push(editor::env_script());
        let out = probe::run_with_input(&probe::InputRun {
            exe: &shell,
            args: &args,
            stdin: b"",
            cwd: Some(&home),
            env: &[],
            env_remove: &[],
            timeout: Duration::from_secs(10),
            cancel: None,
            max_stdout: 2 * 1024 * 1024,
        });
        if let Ok(o) = out
            && let Some(v) =
                editor::parse_env0(o.stdout.as_bytes(), editor::ENV_MARKER, PARENT_SESSION_ENV)
        {
            return v;
        }
    }
    log::warn!("editor: could not read login shell env; using yoke env");
    editor::filter_env(std::env::vars(), PARENT_SESSION_ENV)
}

/// テストではユーザーのシェル・nvimの設定を読まない（XDGを一時フォルダへ向ける）。
#[cfg(test)]
fn read_login_env() -> Vec<(String, String)> {
    let xdg = std::env::temp_dir().join(format!("yoke-test-xdg-{}", std::process::id()));
    let mut v = editor::filter_env(std::env::vars(), PARENT_SESSION_ENV);
    v.retain(|(k, _)| !k.starts_with("XDG_"));
    for k in [
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
    ] {
        v.push((k.to_string(), xdg.join(k).to_string_lossy().to_string()));
    }
    v
}

impl Core {
    /// エディタに渡す環境（アプリの実行中は初回に読んだものを使う）。
    pub(crate) fn login_env(&self) -> Vec<(String, String)> {
        if let Some(v) = self.login_env.lock().clone() {
            return v;
        }
        let v = read_login_env();
        *self.login_env.lock() = Some(v.clone());
        v
    }

    fn editor_setting(&self) -> String {
        self.setting("paneEditor")
            .and_then(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| editor::DEFAULT_EDITOR.to_string())
    }

    /// 使うエディタの実行ファイル・種類・環境。
    pub(crate) fn editor_resolve(&self) -> Result<(PathBuf, Flavor, Vec<(String, String)>)> {
        let name = self.editor_setting();
        let env = self.login_env();
        let prog = if name.starts_with('/') {
            editor::validate_setting(&name).map_err(AppError::unsupported)?;
            PathBuf::from(&name)
        } else {
            let path_env = env
                .iter()
                .find(|(k, _)| k == "PATH")
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            let extra: Vec<String> = self
                .extra_path_dirs()
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            let fallback = format!(
                "{}:/opt/homebrew/bin:/usr/local/bin:/usr/bin",
                extra.join(":")
            );
            editor::find_in_path(&name, &path_env)
                .or_else(|| editor::find_in_path(&name, &fallback))
                .ok_or_else(|| {
                    AppError::unsupported(trf!(
                        "{name} が見つかりません。インストールするか、設定 → 表示・通知・連携 の「ペインのエディタ」で実行ファイルを指定してください", "{name} was not found. Install it, or set the executable in Settings → General → Pane editor"
                    ))
                })?
        };
        let flavor = Flavor::of(&prog);
        Ok((prog, flavor, env))
    }

    /// 設定画面用：使うエディタの解決結果。
    pub fn editor_status(&self) -> Result<Value> {
        let setting = self.editor_setting();
        Ok(match self.editor_resolve() {
            Ok((p, f, _)) => json!({
                "setting": setting, "available": true, "path": display_path(&p), "flavor": f.as_str(),
                "canOpenInRunning": f == Flavor::Nvim,
            }),
            Err(e) => json!({ "setting": setting, "available": false, "reason": e.message }),
        })
    }

    /// 起動の準備：実行ファイル・引数・環境・エディタの記録。fileは作業フォルダ（cwd）からの相対パス。
    pub(crate) fn editor_launch(
        &self,
        id: &str,
        cwd: &Path,
        file: Option<&str>,
        line: Option<u32>,
    ) -> Result<(PathBuf, Vec<String>, Vec<(String, String)>, EditorRun)> {
        let (prog, flavor, env) = self.editor_resolve()?;
        let file = match file.filter(|s| !s.is_empty()) {
            Some(rel) => {
                let p = self.file_to_open(cwd, rel)?;
                if p.is_dir() {
                    return Err(AppError::validation(tr!(
                        "フォルダはエディタで開けません",
                        "Folders can't be opened in the editor"
                    )));
                }
                Some(p)
            }
            None => None,
        };
        let socket = match flavor {
            Flavor::Nvim => {
                let dir = editor::socket_dir().map_err(|e| AppError::process(e.to_string()))?;
                let short: String = id
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .skip(2)
                    .take(16)
                    .collect();
                let s = dir.join(format!("nv-{short}.sock"));
                let _ = std::fs::remove_file(&s);
                Some(s)
            }
            Flavor::Vim => None,
        };
        let args = editor::launch_args(flavor, socket.as_deref(), file.as_deref(), line);
        Ok((prog, args, env, EditorRun { flavor, socket }))
    }

    /// 未保存のファイル数と、`:terminal` で動いているコマンドの数。nvim以外・応答がないときはNone。
    pub(crate) fn editor_unsaved(&self, ed: &EditorRun) -> Option<(i64, i64)> {
        let s = ed.socket.as_ref()?;
        let v = nvim_rpc::exec_lua(s, UNSAVED_LUA, &[], RPC_QUICK).ok()?;
        Some((v.get(0)?.as_i64()?, v.get(1)?.as_i64()?))
    }

    /// nvimを終了させる（応答があればtrue）。
    pub(crate) fn editor_quit(&self, ed: &EditorRun) -> bool {
        ed.socket
            .as_ref()
            .is_some_and(|s| nvim_rpc::exec_lua(s, QUIT_LUA, &[], RPC_QUICK).is_ok())
    }

    /// 作業フォルダのファイルを、そのフォルダで開いているnvimのペインで開く。
    /// 開けるnvimがなければ `opened: false`（rendererが新しいエディタペインで開く）。
    pub fn editor_open_file(&self, target: &str, rel: &str, line: Option<u32>) -> Result<Value> {
        let base = self.open_base(target)?;
        let file = self.file_to_open(&base, rel)?;
        if file.is_dir() {
            return Err(AppError::validation(tr!(
                "フォルダはエディタで開けません",
                "Folders can't be opened in the editor"
            )));
        }
        let file_c = std::fs::canonicalize(&file).unwrap_or(file.clone());
        // ファイルを含む作業フォルダで開いているnvim。作業フォルダが深い（近い）もの→新しいものの順
        let mut cands: Vec<(usize, String, String, PathBuf)> = self
            .shells
            .lock()
            .values()
            .filter(|s| s.exit.is_none() && self.supervisor.is_live(&s.id))
            .filter_map(|s| {
                let ed = s.editor.as_ref()?;
                let sock = ed.socket.clone()?;
                let cwd = std::fs::canonicalize(&s.cwd).ok()?;
                file_c.starts_with(&cwd).then(|| {
                    (
                        cwd.components().count(),
                        s.started_at.clone(),
                        s.id.clone(),
                        sock,
                    )
                })
            })
            .collect();
        cands.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        for (_, _, id, sock) in cands {
            let args = [json!(file.to_string_lossy()), json!(line.unwrap_or(0))];
            match nvim_rpc::exec_lua(&sock, OPEN_LUA, &args, RPC_OPEN) {
                Ok(_) => return Ok(json!({ "opened": true, "shellId": id })),
                Err(e) => log::warn!("editor {id}: open failed: {e}"),
            }
        }
        Ok(json!({ "opened": false }))
    }
}
