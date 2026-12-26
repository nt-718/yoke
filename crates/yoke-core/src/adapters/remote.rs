//! スマホの画面の受信口（DEC-20261224-phone-remote）。127.0.0.1 の固定ポートだけで待ち、画面のファイルと、許可した操作だけを返す。
//! hook の受信口（ingest.rs）とは別にする：あちらはブラウザからの要求（Origin 付き）をすべて断る。
//!
//! - どの要求も `Host` を確かめる（別の名前を 127.0.0.1 に向けたページから使わせない）
//! - 操作はすべて POST。`Origin` が同じページであること・専用ヘッダー・JSON を必須にする（別のサイトのフォームでは作れない）
//! - 登録した端末だけ（Cookie の鍵。HttpOnly・SameSite=Strict）
//! - CORS ヘッダは返さない
//! - Tailscale Funnel（インターネットへの公開）を通った要求は、すべて断る（DEC-20261224-phone-over-tailscale）

use crate::domain::remote as rules;
use crate::error::{AppError, ErrorCode};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use tiny_http::{Method, Request, Server};
use yoke_i18n::tr;

pub const CLIENT_HEADER: &str = "x-yoke-remote";
pub const COOKIE: &str = "yoke_device";
/// Tailscale が、Funnel を通った要求にだけ付けるヘッダー（送り手が付けたものは Tailscale が消す）
const FUNNEL_HEADER: &str = "tailscale-funnel-request";
const MAX_BODY: usize = 512 * 1024;
/// これより大きいと名乗る要求には答えない
const MAX_DECLARED: usize = 4 * 1024 * 1024;
/// 変更の通知を待つ要求は最長25秒つながったままになる
const MAX_ACTIVE: usize = 32;
const RATE_PER_SEC: u32 = 60;
/// 端末の Cookie の期間（ブラウザの上限に合わせて400日）
const COOKIE_MAX_AGE: u64 = 400 * 24 * 60 * 60;
/// 配る画面の CSP（Tauri の画面と同じ考え方：外部から何も読み込まない）
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// 登録した端末
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// 端末の鍵は2つ1組。Cookie はポートを区別しないため、同じ Mac の別のポートで動くサーバー（エージェントが起動した
/// 開発サーバーなど）を開くと、そこにも届く。ポートごとに分かれる場所（localStorage）に置くもう片方がなければ使えない。
/// Cookie は画面のコードから読めないので、画面の側だけが漏れても使えない。
pub struct DeviceKey {
    pub cookie: String,
    pub page: String,
}

/// 登録の確認の問い合わせの結果
pub enum Claim {
    Waiting,
    /// 端末の鍵（この1回だけ渡す）
    Ready(DeviceKey),
}

pub trait RemoteHandler: Send + Sync + 'static {
    /// 公開先の名前（設定。空なら Mac の中からだけ）
    fn public_host(&self) -> Option<String>;
    fn asset(&self, path: &str) -> Option<(Vec<u8>, String)>;
    fn pair(&self, code: &str, name: &str) -> Result<Value, AppError>;
    fn claim(&self, claim: &str) -> Result<Claim, AppError>;
    fn authorize(&self, key: &DeviceKey) -> Option<Device>;
    fn call(&self, device: &Device, method: &str, params: &Value) -> Result<Value, AppError>;
    /// 変更があるまで待つ（最長25秒）
    fn changes(&self, epoch: &str, since: u64) -> Value;
}

pub struct RemoteServer {
    pub port: u16,
    server: Arc<Server>,
    accept: Option<std::thread::JoinHandle<()>>,
}

impl RemoteServer {
    /// port が 0 なら空いているポートを使う（テスト用）。
    pub fn start(port: u16, handler: Arc<dyn RemoteHandler>) -> std::io::Result<Self> {
        let server = Arc::new(
            Server::http(("127.0.0.1", port)).map_err(|e| std::io::Error::other(e.to_string()))?,
        );
        let port = server
            .server_addr()
            .to_ip()
            .map(|a| a.port())
            .ok_or_else(|| std::io::Error::other("no port"))?;
        let active = Arc::new(AtomicUsize::new(0));
        let rate = Arc::new(Mutex::new(rules::RateWindow::new(RATE_PER_SEC)));
        let s = server.clone();
        let accept = std::thread::Builder::new()
            .name("yoke-remote".into())
            .spawn(move || {
                while let Ok(req) = s.recv() {
                    // 大きさを偽った要求：tiny_http は捨てるときに、名乗った大きさの領域を確保する（足りなければ yoke ごと落ちる）。
                    // 捨てずに手放して、確保させない
                    if req.body_length().is_some_and(|n| n > MAX_DECLARED) {
                        std::mem::forget(req);
                        continue;
                    }
                    if active.fetch_add(1, Ordering::SeqCst) >= MAX_ACTIVE {
                        active.fetch_sub(1, Ordering::SeqCst);
                        fail(req, 503, &busy());
                        continue;
                    }
                    let (h, a, r) = (handler.clone(), active.clone(), rate.clone());
                    let spawned = std::thread::Builder::new()
                        .name("yoke-remote-req".into())
                        .spawn(move || {
                            serve(req, port, &*h, &r);
                            a.fetch_sub(1, Ordering::SeqCst);
                        });
                    if spawned.is_err() {
                        active.fetch_sub(1, Ordering::SeqCst);
                    }
                }
            })?;
        Ok(Self {
            port,
            server,
            accept: Some(accept),
        })
    }

    pub fn shutdown(mut self) {
        self.server.unblock();
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
    }
}

fn busy() -> AppError {
    AppError::conflict(tr!(
        "要求が多すぎます。少し待ってください",
        "Too many requests. Wait a moment"
    ))
    .retryable()
}

fn header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    let mut it = req
        .headers()
        .iter()
        .filter(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name));
    let first = it.next()?;
    // 同じヘッダーが2つあるときは、どちらを信じるか決められないので使わない
    it.next().is_none().then(|| first.value.as_str())
}

fn cookie(req: &Request) -> Option<String> {
    header(req, "cookie")?.split(';').find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == COOKIE && !v.is_empty()).then(|| v.to_string())
    })
}

/// 1件ごとに接続を閉じる（Connection: close）。つないだままだと、待ち受けを止めた後の要求が誰にも読まれず、
/// スマホの画面が「つながらない」と気づくまで時間切れを待つことになる。tiny_http の応答はこのヘッダーを付けられないため自分で書く。
/// 値は決まった文字列と乱数だけで、要求の内容は入れない。
fn send(req: Request, code: u16, body: &[u8], headers: &[(&str, &str)]) {
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Content Too Large",
        429 => "Too Many Requests",
        _ => "Service Unavailable",
    };
    let mut head = format!(
        "HTTP/1.1 {code} {reason}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    let common = [
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("X-Frame-Options", "DENY"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        ("Content-Security-Policy", CSP),
    ];
    for (k, v) in common.iter().chain(headers) {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let mut w = req.into_writer();
    // 相手が先に切っていれば、書けなくてよい
    let _ = w
        .write_all(head.as_bytes())
        .and_then(|()| w.write_all(body))
        .and_then(|()| w.flush());
}

fn send_json(req: Request, code: u16, v: &Value, extra: &[(&str, &str)]) {
    let mut h = vec![
        ("Content-Type", "application/json; charset=utf-8"),
        ("Cache-Control", "no-store"),
    ];
    h.extend_from_slice(extra);
    send(req, code, &serde_json::to_vec(v).unwrap_or_default(), &h);
}

/// 応答は Tauri のコマンドと同じ形（docs/14-ipc-contract.md）
fn fail(req: Request, code: u16, e: &AppError) {
    send_json(req, code, &json!({ "ok": false, "error": e }), &[]);
}

fn reply(req: Request, r: Result<Value, AppError>) {
    match r {
        Ok(v) => send_json(req, 200, &json!({ "ok": true, "data": v }), &[]),
        Err(e) => fail(req, 200, &e),
    }
}

fn refused() -> AppError {
    AppError::denied(tr!(
        "この要求は受け付けません",
        "This request is not accepted"
    ))
}

fn public_refused() -> AppError {
    AppError::denied(tr!(
        "インターネットに公開した場所からは使えません。Tailscale の Funnel をやめてください",
        "yoke can't be used through a public address. Turn off Tailscale Funnel"
    ))
}

fn not_registered() -> AppError {
    AppError::new(
        ErrorCode::AuthRequired,
        tr!(
            "この端末は登録されていません",
            "This device is not registered"
        ),
    )
}

fn serve(mut req: Request, port: u16, h: &dyn RemoteHandler, rate: &Mutex<rules::RateWindow>) {
    let origin = header(&req, "host")
        .and_then(|v| rules::expected_origin(v, port, h.public_host().as_deref()));
    let Some(origin) = origin else {
        return fail(req, 403, &refused());
    };
    if req.headers().iter().any(|h| {
        h.field
            .as_str()
            .as_str()
            .eq_ignore_ascii_case(FUNNEL_HEADER)
    }) {
        return fail(req, 403, &public_refused());
    }
    if !rate.lock().allow(Instant::now()) {
        return fail(req, 429, &busy());
    }
    let path = req.url().split(['?', '#']).next().unwrap_or("").to_string();
    if *req.method() == Method::Get {
        let Some((body, mime)) = rules::asset_path(&path).and_then(|p| h.asset(&p)) else {
            return send(req, 404, b"", &[("Cache-Control", "no-store")]);
        };
        // assets/ の名前には内容のハッシュが入っている。そのほか（入口のページなど）は毎回取り直す
        let cache = if path.starts_with("/assets/") {
            "private, max-age=31536000, immutable"
        } else {
            "no-store"
        };
        let mime = if path.ends_with(".webmanifest") {
            "application/manifest+json".to_string()
        } else {
            mime
        };
        return send(
            req,
            200,
            &body,
            &[("Content-Type", &mime), ("Cache-Control", cache)],
        );
    }
    if *req.method() != Method::Post {
        return fail(req, 405, &refused());
    }
    let same_page = header(&req, "origin") == Some(origin.as_str())
        && header(&req, CLIENT_HEADER).is_some_and(|v| !v.is_empty())
        && header(&req, "content-type").is_some_and(|c| c.starts_with("application/json"));
    if !same_page {
        return fail(req, 403, &refused());
    }
    let mut body = Vec::new();
    let too_big = req.body_length().is_some_and(|n| n > MAX_BODY);
    if too_big
        || req
            .as_reader()
            .take(MAX_BODY as u64 + 1)
            .read_to_end(&mut body)
            .is_err()
        || body.len() > MAX_BODY
    {
        let e = AppError::validation(tr!("要求が大きすぎます", "The request is too large"));
        return fail(req, 413, &e);
    }
    let Ok(body) = serde_json::from_slice::<Value>(&body) else {
        return fail(req, 400, &refused());
    };
    let text = |k: &str| body[k].as_str().unwrap_or("");

    // 登録（まだ端末の鍵を持たない）
    match path.as_str() {
        "/api/pair" => return reply(req, h.pair(text("code"), text("name"))),
        "/api/pair/claim" => {
            return match h.claim(text("claim")) {
                Ok(Claim::Waiting) => reply(req, Ok(json!({ "registered": false }))),
                Ok(Claim::Ready(key)) => {
                    let secure = if origin.starts_with("https://") {
                        "; Secure"
                    } else {
                        ""
                    };
                    let c = format!(
                        "{COOKIE}={}; Path=/; Max-Age={COOKIE_MAX_AGE}; HttpOnly; SameSite=Strict{secure}",
                        key.cookie
                    );
                    send_json(
                        req,
                        200,
                        &json!({ "ok": true, "data": { "registered": true, "key": key.page } }),
                        &[("Set-Cookie", &c)],
                    )
                }
                Err(e) => fail(req, 200, &e),
            };
        }
        _ => {}
    }

    let key = cookie(&req)
        .zip(header(&req, CLIENT_HEADER))
        .map(|(c, p)| DeviceKey {
            cookie: c,
            page: p.to_string(),
        });
    let device = || key.as_ref().and_then(|k| h.authorize(k));
    let Some(d) = device() else {
        return fail(req, 401, &not_registered());
    };
    match path.as_str() {
        "/api/call" => reply(req, h.call(&d, text("method"), &body["params"])),
        "/api/changes" => {
            let v = h.changes(text("epoch"), body["since"].as_u64().unwrap_or(0));
            // 待っている間に解除された端末には返さない
            if device().is_none() {
                return fail(req, 401, &not_registered());
            }
            reply(req, Ok(v))
        }
        _ => fail(req, 404, &refused()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::net::TcpStream;

    struct H;
    impl RemoteHandler for H {
        fn public_host(&self) -> Option<String> {
            Some("mac.example.ts.net".into())
        }
        fn asset(&self, path: &str) -> Option<(Vec<u8>, String)> {
            (path == "mobile.html").then(|| (b"<html>".to_vec(), "text/html".into()))
        }
        fn pair(&self, code: &str, _name: &str) -> Result<Value, AppError> {
            if code == "GOOD" {
                Ok(json!({ "claim": "c1" }))
            } else {
                Err(AppError::denied("no"))
            }
        }
        fn claim(&self, claim: &str) -> Result<Claim, AppError> {
            match claim {
                "c1" => Ok(Claim::Ready(DeviceKey {
                    cookie: "tok".into(),
                    page: "pg".into(),
                })),
                "c0" => Ok(Claim::Waiting),
                _ => Err(AppError::denied("no")),
            }
        }
        fn authorize(&self, k: &DeviceKey) -> Option<Device> {
            (k.cookie == "tok" && k.page == "pg").then(|| Device {
                id: "d1".into(),
                name: "iPhone".into(),
            })
        }
        fn call(&self, d: &Device, method: &str, _p: &Value) -> Result<Value, AppError> {
            match method {
                "ping" => Ok(json!({ "from": d.name })),
                _ => Err(AppError::denied("not listed")),
            }
        }
        fn changes(&self, _epoch: &str, since: u64) -> Value {
            json!({ "cursor": since })
        }
    }

    /// 生のHTTPで送る（ブラウザが付けないヘッダーの組み合わせも試す）。返すのは状態コードと、応答の全体
    pub(crate) fn raw(
        port: u16,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        // 大きすぎる本文は、読み切る前に断られて書き込みが失敗することがある
        let _ = s.write_all(body);
        let mut resp = vec![];
        let _ = s.read_to_end(&mut resp);
        let resp = String::from_utf8_lossy(&resp).to_string();
        let code = resp
            .split_whitespace()
            .nth(1)
            .and_then(|c| c.parse().ok())
            .unwrap_or(0);
        (code, resp)
    }

    /// 画面と同じ形の POST。key は「Cookie の側.画面の側」
    pub(crate) fn post(port: u16, path: &str, key: Option<&str>, body: &Value) -> (u16, String) {
        let (cookie, page) = key.and_then(|k| k.split_once('.')).unzip();
        let host = format!("127.0.0.1:{port}");
        let origin = format!("http://{host}");
        let cookie = cookie.map(|c| format!("{COOKIE}={c}"));
        let mut h = vec![
            ("Host", host.as_str()),
            ("Origin", origin.as_str()),
            ("Content-Type", "application/json"),
            (CLIENT_HEADER, page.unwrap_or("1")),
        ];
        if let Some(c) = &cookie {
            h.push(("Cookie", c));
        }
        raw(port, "POST", path, &h, body.to_string().as_bytes())
    }

    #[test]
    fn only_the_registered_page_can_call() {
        let srv = RemoteServer::start(0, Arc::new(H)).unwrap();
        let p = srv.port;
        let ping = json!({ "method": "ping" });
        let (code, body) = post(p, "/api/call", Some("tok.pg"), &ping);
        assert_eq!(code, 200);
        assert!(body.contains("iPhone"), "{body}");
        assert!(!body.to_lowercase().contains("access-control-allow"));

        // 鍵なし・違う鍵
        assert_eq!(post(p, "/api/call", None, &ping).0, 401);
        assert_eq!(post(p, "/api/call", Some("bad.pg"), &ping).0, 401);
        // Cookie だけ（別のポートのサーバーにも届く）・画面の側だけでは使えない
        assert_eq!(post(p, "/api/call", Some("tok.1"), &ping).0, 401);
        assert_eq!(post(p, "/api/call", Some(".pg"), &ping).0, 401);
        assert_eq!(post(p, "/api/changes", None, &json!({})).0, 401);
        // 一覧にない操作
        let (_, body) = post(
            p,
            "/api/call",
            Some("tok.pg"),
            &json!({ "method": "other" }),
        );
        assert!(body.contains("DENIED"), "{body}");
        assert_eq!(post(p, "/api/other", Some("tok.pg"), &json!({})).0, 404);

        // ヘッダーを1つずつ変えて断られるのを確かめる
        let host = format!("127.0.0.1:{p}");
        let origin = format!("http://{host}");
        let good = [
            ("Host", host.as_str()),
            ("Origin", origin.as_str()),
            ("Content-Type", "application/json"),
            (CLIENT_HEADER, "pg"),
            ("Cookie", "yoke_device=tok"),
        ];
        let with = |i: usize, v: Option<&'static str>| {
            let mut h = good.to_vec();
            match v {
                Some(v) => h[i].1 = v,
                None => {
                    h.remove(i);
                }
            }
            raw(p, "POST", "/api/call", &h, b"{\"method\":\"ping\"}").0
        };
        assert_eq!(
            raw(p, "POST", "/api/call", &good, b"{\"method\":\"ping\"}").0,
            200
        );
        assert_eq!(with(0, Some("evil.example")), 403);
        assert_eq!(with(0, None), 403);
        assert_eq!(with(1, Some("https://evil.example")), 403);
        assert_eq!(with(1, Some("null")), 403);
        assert_eq!(with(1, None), 403);
        assert_eq!(with(2, Some("text/plain")), 403);
        assert_eq!(with(3, None), 403);
        // 公開先の名前では https のページだけ
        let public = |o: &'static str| {
            let mut h = good.to_vec();
            h[0].1 = "mac.example.ts.net";
            h[1].1 = o;
            raw(p, "POST", "/api/call", &h, b"{\"method\":\"ping\"}").0
        };
        assert_eq!(public("https://mac.example.ts.net"), 200);
        assert_eq!(public("http://mac.example.ts.net"), 403);
        // Tailscale Funnel（インターネットへの公開）を通った要求は、登録した端末でも断る
        let mut funnel = good.to_vec();
        funnel.push(("Tailscale-Funnel-Request", "?1"));
        let (code, body) = raw(p, "POST", "/api/call", &funnel, b"{\"method\":\"ping\"}");
        assert_eq!(code, 403);
        assert!(body.contains("Funnel"), "{body}");
        assert_eq!(raw(p, "GET", "/", &funnel, b"").0, 403);
        // GET・PUT では操作できない
        assert_eq!(raw(p, "GET", "/api/call", &good, b"").0, 404);
        assert_eq!(raw(p, "PUT", "/api/call", &good, b"{}").0, 405);
        // 大きすぎる・JSONでない
        assert_eq!(raw(p, "POST", "/api/call", &good, b"nope").0, 400);
        let big = vec![b'x'; MAX_BODY + 10];
        assert_eq!(raw(p, "POST", "/api/call", &good, &big).0, 413);
        srv.shutdown();
    }

    /// 待ち受けを止めたら、つないだままの相手も残さない（次の要求が宙に浮かない）
    #[test]
    fn every_reply_closes_the_connection() {
        let srv = RemoteServer::start(0, Arc::new(H)).unwrap();
        let p = srv.port;
        let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        // ブラウザと同じく、Connection: close を付けずに送る
        write!(s, "GET / HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\n\r\n").unwrap();
        let mut buf = [0u8; 4096];
        let n = s.read(&mut buf).unwrap();
        let head = String::from_utf8_lossy(&buf[..n]).to_string();
        assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
        assert!(head.contains("Connection: close"), "{head}");
        srv.shutdown();
        // tiny_http が待ち受けを閉じきるまで、わずかに間がある
        let closed = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            TcpStream::connect(("127.0.0.1", p)).is_err()
        });
        assert!(closed);
    }

    #[test]
    fn a_false_length_cannot_take_yoke_down() {
        let srv = RemoteServer::start(0, Arc::new(H)).unwrap();
        let p = srv.port;
        for n in [usize::MAX / 2, usize::MAX / 4, MAX_DECLARED + 1] {
            let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
            write!(
                s,
                "POST /api/call HTTP/1.1\r\nHost: x\r\nContent-Length: {n}\r\n\r\nx"
            )
            .unwrap();
        }
        let r = post(p, "/api/call", Some("tok.pg"), &json!({ "method": "ping" }));
        assert_eq!(r.0, 200);
        srv.shutdown();
    }

    #[test]
    fn page_is_served_with_a_strict_policy() {
        let srv = RemoteServer::start(0, Arc::new(H)).unwrap();
        let p = srv.port;
        let host = format!("127.0.0.1:{p}");
        let (code, body) = raw(p, "GET", "/", &[("Host", &host)], b"");
        assert_eq!(code, 200);
        assert!(body.contains("frame-ancestors 'none'") && body.contains("<html>"));
        assert_eq!(raw(p, "GET", "/index.html", &[("Host", &host)], b"").0, 404);
        assert_eq!(raw(p, "GET", "/", &[("Host", "evil.example")], b"").0, 403);
        srv.shutdown();
    }

    #[test]
    fn device_key_is_split_between_a_protected_cookie_and_the_page() {
        let srv = RemoteServer::start(0, Arc::new(H)).unwrap();
        let p = srv.port;
        let (_, body) = post(p, "/api/pair/claim", None, &json!({ "claim": "c0" }));
        assert!(body.contains("\"registered\":false") && !body.contains("Set-Cookie"));
        let (_, body) = post(p, "/api/pair/claim", None, &json!({ "claim": "c1" }));
        let line = body
            .lines()
            .find(|l| l.starts_with("Set-Cookie"))
            .unwrap()
            .to_string();
        assert!(line.contains("yoke_device=tok") && line.contains("HttpOnly"));
        assert!(line.contains("SameSite=Strict") && !line.contains("Secure"));
        assert_eq!(
            body.matches("tok").count(),
            1,
            "Cookie の側は本文に入れない: {body}"
        );
        assert!(body.contains("\"key\":\"pg\"") && !line.contains("pg"));
        // https のページには Secure も付ける
        let h = [
            ("Host", "mac.example.ts.net"),
            ("Origin", "https://mac.example.ts.net"),
            ("Content-Type", "application/json"),
            (CLIENT_HEADER, "1"),
        ];
        let (_, body) = raw(p, "POST", "/api/pair/claim", &h, b"{\"claim\":\"c1\"}");
        assert!(body.contains("SameSite=Strict; Secure"), "{body}");
        srv.shutdown();
    }
}
