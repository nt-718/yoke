//! 制御ソケットへの1要求。本体（yoke）が開いた `<データフォルダ>/<mode>/control.sock` へ1行のJSONを送り、1行の応答を読む。

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;
use yoke_i18n::{tr, trf};

/// Tauri の identifier（app_data_dir の名前）
const APP_ID: &str = "app.yoke.desktop";

pub enum CallError {
    /// 本体に接続できない（未起動・別のデータフォルダ）
    Connect { socket: PathBuf, reason: String },
    /// 本体が返したエラー（AppError の形）
    App(Value),
}

/// 送り先のソケット。yoke が起動したセッションには YOKE_CONTROL_SOCKET が渡る。
pub fn socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("YOKE_CONTROL_SOCKET").map(PathBuf::from)
        && p.is_absolute()
    {
        return p;
    }
    let base = match std::env::var_os("YOKE_DATA_DIR").map(PathBuf::from) {
        Some(d) if d.is_absolute() => d,
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
            .join("Library/Application Support")
            .join(APP_ID),
    };
    let mode = std::fs::read(base.join("mode.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["mode"].as_str().map(str::to_string))
        .filter(|m| m == "demo")
        .unwrap_or_else(|| "real".into());
    base.join(mode).join("control.sock")
}

/// 表示言語：本体がソケットの隣に書いた言語（DEC-20261130-english-support）。なければ端末のロケール
pub fn language() -> yoke_i18n::Lang {
    let file = socket_path().with_file_name(yoke_i18n::LANG_FILE);
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    pick_language(
        std::fs::read_to_string(file).ok().as_deref(),
        locale.as_deref(),
    )
}

fn pick_language(file: Option<&str>, locale: Option<&str>) -> yoke_i18n::Lang {
    file.and_then(yoke_i18n::Lang::parse)
        .unwrap_or_else(|| yoke_i18n::Lang::from_locale(locale.unwrap_or("")))
}

pub fn call(method: &str, params: Value, timeout: Duration) -> Result<Value, CallError> {
    let socket = socket_path();
    let connect_err = |reason: String| CallError::Connect {
        socket: socket.clone(),
        reason,
    };
    let mut stream = UnixStream::connect(&socket).map_err(|e| connect_err(e.to_string()))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| connect_err(e.to_string()))?;
    let token = std::env::var("YOKE_CONTROL_TOKEN")
        .ok()
        .filter(|t| !t.is_empty());
    let mut line =
        serde_json::to_vec(&json!({ "id": 1, "method": method, "params": params, "token": token }))
            .unwrap_or_default();
    line.push(b'\n');
    stream
        .write_all(&line)
        .and_then(|_| stream.flush())
        .map_err(|e| connect_err(e.to_string()))?;
    let mut out = String::new();
    BufReader::new(&stream).read_line(&mut out).map_err(|e| {
        connect_err(trf!(
            "応答を読めませんでした: {e}",
            "Couldn't read the response: {e}"
        ))
    })?;
    let resp: Value = serde_json::from_str(&out).map_err(|_| {
        connect_err(
            tr!(
                "応答の形式が不正です（本体の版を確認してください）",
                "Invalid response format (check yoke's version)"
            )
            .into(),
        )
    })?;
    match (resp.get("result"), resp.get("error")) {
        (_, Some(e)) if !e.is_null() => Err(CallError::App(e.clone())),
        (Some(r), _) => Ok(r.clone()),
        _ => Err(connect_err(
            tr!("応答の形式が不正です", "Invalid response format").into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yoke_i18n::Lang;

    #[test]
    fn language_comes_from_yoke_then_the_locale() {
        assert_eq!(pick_language(Some("en\n"), Some("ja_JP.UTF-8")), Lang::En);
        assert_eq!(pick_language(Some("ja"), Some("en_US.UTF-8")), Lang::Ja);
        assert_eq!(pick_language(None, Some("ja_JP.UTF-8")), Lang::Ja);
        assert_eq!(pick_language(Some("壊れた"), Some("ja_JP.UTF-8")), Lang::Ja);
        assert_eq!(pick_language(None, Some("C")), Lang::En);
        assert_eq!(pick_language(None, None), Lang::En);
    }
}
