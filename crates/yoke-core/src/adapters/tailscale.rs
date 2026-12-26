//! ユーザーが導入した Tailscale の状態を読む（DEC-20261224-phone-over-tailscale）。読むだけで、設定は変えない。

use super::probe::{is_executable, run_with_timeout};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// アプリに入っているコマンド（App Store 版は PATH に置かれない）
pub const APP_EXE: &str = "/Applications/Tailscale.app/Contents/MacOS/Tailscale";
const TIMEOUT: Duration = Duration::from_secs(5);

pub fn find(path_env: &str, app: &Path) -> Option<PathBuf> {
    std::env::split_paths(path_env)
        .map(|d| d.join("tailscale"))
        .chain(std::iter::once(app.to_path_buf()))
        .find(|p| is_executable(p))
}

/// `status` と `serve status` の JSON。読めなければ理由
pub fn read(exe: &Path, path_env: &str) -> Result<(Value, Value), String> {
    let run = |args: &[&str]| -> Result<Value, String> {
        let exe = exe.to_string_lossy();
        // アプリの実行ファイルは、この変数がないと画面を開くことがある（公式の資料）
        let mut all = vec!["TAILSCALE_BE_CLI=1", &*exe];
        all.extend_from_slice(args);
        let out = run_with_timeout(Path::new("/usr/bin/env"), &all, TIMEOUT, path_env)
            .map_err(|e| e.to_string())?;
        if out.timed_out {
            return Err("timeout".into());
        }
        serde_json::from_str(&out.stdout).map_err(|e| {
            let first = out.stderr.lines().find(|l| !l.trim().is_empty());
            first.map_or_else(|| e.to_string(), |l| l.trim().chars().take(200).collect())
        })
    };
    // ほかの端末の一覧は読まない
    let status = run(&["status", "--json", "--peers=false"])?;
    // 止まっているときは、公開の設定を読めなくてよい
    let serve = match run(&["serve", "status", "--json"]) {
        Err(e) if status["BackendState"] == "Running" => return Err(e),
        r => r.unwrap_or(Value::Null),
    };
    Ok((status, serve))
}
