//! yoke-bridge: Claude Codeのhooks/status lineから呼ばれ、stdinのJSONをローカル受信口へ転送する。
//!
//! - `yoke-bridge hook`       : 観測専用。stdoutへ何も書かず常に終了コード0（承認/拒否を返さない）。
//! - `yoke-bridge permission` : 承認要求（PermissionRequest）を届け、yokeの画面で人が答えるのを待って返す（DEC-20261130-chat-approvals-questions）。
//!   答えがなければ何も出力しない（端末の承認画面がそのまま残る）。
//! - `yoke-bridge statusline` : 転送しつつ、既存のstatus line（YOKE_STATUSLINE_COMMAND）へ同じstdinを渡し、
//!   その出力と終了コードをそのまま返す。
//! - `yoke-bridge recall <path>` : 圧縮の後の SessionStart から呼ばれ、yoke が起動時に書いた最初の依頼
//!   （`after-compact.md`）を stdout へ出す。CLI はそれを会話に入れる（DEC-20261205-reinject-first-request）。
//!
//! 送信失敗で本来の作業を止めない。stdinは1MiBまで、通信は短いtimeout。依存クレートなし。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_STDIN: usize = 1024 * 1024;
const MAX_RESPONSE: usize = 4 * 1024 * 1024;
const POLL: Duration = Duration::from_millis(300);
/// yokeに届かない状態がこの間続いたらあきらめる
const GIVE_UP: Duration = Duration::from_secs(60);

fn read_stdin() -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    let n = std::io::stdin()
        .take(MAX_STDIN as u64 + 1)
        .read_to_end(&mut buf)
        .ok()?;
    if n > MAX_STDIN { None } else { Some(buf) }
}

fn target() -> Option<(SocketAddr, String, String)> {
    let url = std::env::var("YOKE_INGEST_URL").ok()?;
    let token = std::env::var("YOKE_RUN_TOKEN").ok()?;
    let rest = url.strip_prefix("http://")?;
    let (host, port) = rest.trim_end_matches('/').rsplit_once(':')?;
    // ループバック以外へは送らない
    if host != "127.0.0.1" && host != "localhost" {
        return None;
    }
    let port: u16 = port.parse().ok()?;
    Some((
        SocketAddr::from(([127, 0, 0, 1], port)),
        format!("127.0.0.1:{port}"),
        token,
    ))
}

fn send(path: &str, body: &[u8], seq: u128) -> Option<TcpStream> {
    let (addr, host, token) = target()?;
    if token.is_empty() || token.contains(['\r', '\n']) {
        return None;
    }
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    let _ = s.set_write_timeout(Some(Duration::from_millis(1500)));
    let _ = s.set_read_timeout(Some(Duration::from_millis(1500)));
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nx-yoke-token: {token}\r\nx-yoke-seq: {seq}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).ok()?;
    s.write_all(body).ok()?;
    Some(s)
}

fn post(path: &str, body: &[u8], seq: u128) -> bool {
    let mut resp = [0u8; 64];
    send(path, body, seq).is_some_and(|mut s| matches!(s.read(&mut resp), Ok(n) if n > 0))
}

/// 応答の状態コードと本文（Content-Lengthの分が揃っていなければNone）。
fn exchange(path: &str, body: &[u8], seq: u128) -> Option<(u16, String)> {
    let s = send(path, body, seq)?;
    let mut raw = vec![];
    s.take(MAX_RESPONSE as u64 + 1).read_to_end(&mut raw).ok()?;
    if raw.len() > MAX_RESPONSE {
        return None;
    }
    parse_response(&raw)
}

fn parse_response(raw: &[u8]) -> Option<(u16, String)> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..split]).ok()?;
    let status: u16 = head.split_whitespace().nth(1)?.parse().ok()?;
    let len = head.lines().skip(1).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case("content-length")
            .then(|| v.trim().parse::<usize>().ok())?
    });
    let body = &raw[split + 4..];
    match len {
        Some(n) if body.len() == n => {}
        None if status == 204 => {}
        _ => return None,
    }
    Some((status, String::from_utf8(body.to_vec()).ok()?))
}

/// 承認要求を届けて答えを待つ。yokeが終了した・閉じたときは何も出力せずに終わる。
fn permission() -> i32 {
    let seq = seq_now();
    let Some(body) = read_stdin().filter(|b| !b.is_empty()) else {
        return 0;
    };
    let Some((200, id)) = exchange("/v1/permission", &body, seq) else {
        return 0;
    };
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return 0;
    }
    let query = format!("{{\"id\":\"{id}\"}}");
    let mut last_ok = Instant::now();
    loop {
        std::thread::sleep(POLL);
        // 呼び出し元が先に終わった
        if std::os::unix::process::parent_id() == 1 {
            return 0;
        }
        match exchange("/v1/decision", query.as_bytes(), seq) {
            Some((204, _)) => last_ok = Instant::now(),
            Some((200, out)) => {
                let mut o = std::io::stdout();
                let _ = o.write_all(out.as_bytes());
                let _ = o.flush();
                return 0;
            }
            Some((429, _)) | None if last_ok.elapsed() < GIVE_UP => {}
            _ => return 0,
        }
    }
}

fn seq_now() -> u128 {
    // 起動時刻（ns）を同一チャネル内の順序として使う。i64に収まる範囲。
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        % (i64::MAX as u128)
}

fn hook() -> i32 {
    let seq = seq_now();
    if let Some(body) = read_stdin()
        && !body.is_empty()
    {
        let _ = post("/v1/hook", &body, seq);
    }
    0
}

fn statusline() -> i32 {
    let seq = seq_now();
    let body = read_stdin().unwrap_or_default();
    let sender = {
        let b = body.clone();
        std::thread::spawn(move || {
            if !b.is_empty() {
                post("/v1/statusline", &b, seq)
            } else {
                false
            }
        })
    };
    let mut code = 0;
    if let Ok(cmd) = std::env::var("YOKE_STATUSLINE_COMMAND")
        && !cmd.trim().is_empty()
    {
        // 既存のstatus lineはユーザーが設定したシェルコマンド。Claude Codeと同じくシェルで実行し、内容を書き換えない。
        match Command::new("/bin/sh")
            .arg("-c")
            .arg(&cmd)
            .stdin(Stdio::piped())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(mut child) => {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(&body);
                }
                code = child.wait().ok().and_then(|s| s.code()).unwrap_or(1);
            }
            Err(_) => code = 1,
        }
    }
    let _ = sender.join();
    code
}

/// 戻す文のファイルの上限
const MAX_RECALL: u64 = 64 * 1024;

/// 圧縮の後に最初の依頼を会話へ戻す（DEC-20261205-reinject-first-request）。yoke が書いた `after-compact.md` だけを出す
fn recall(path: Option<String>) -> i32 {
    // フックの入力は使わない（読み切って書き手を待たせない）
    let _ = read_stdin();
    let Some(p) = path else { return 0 };
    let path = std::path::Path::new(&p);
    if path.file_name().and_then(|n| n.to_str()) != Some("after-compact.md") {
        return 0;
    }
    match std::fs::metadata(path) {
        Ok(m) if m.is_file() && m.len() <= MAX_RECALL => {}
        _ => return 0,
    }
    if let Ok(t) = std::fs::read_to_string(path) {
        let mut o = std::io::stdout();
        let _ = o.write_all(t.as_bytes());
        let _ = o.flush();
    }
    0
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let code = match mode.as_str() {
        "hook" => hook(),
        "permission" => permission(),
        "statusline" => statusline(),
        "recall" => recall(std::env::args().nth(2)),
        "--version" => {
            println!("yoke-bridge {}", env!("CARGO_PKG_VERSION"));
            0
        }
        _ => {
            eprintln!("usage: yoke-bridge <hook|permission|statusline|recall <file>>");
            0
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_parsing() {
        let ok = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(parse_response(ok), Some((200, "{}".into())));
        // 途中で切れた答えは使わない
        let cut = b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n{}";
        assert_eq!(parse_response(cut), None);
        let none = b"HTTP/1.1 204 No Content\r\nDate: x\r\n\r\n";
        assert_eq!(parse_response(none), Some((204, String::new())));
        assert_eq!(parse_response(b"garbage"), None);
    }
}
