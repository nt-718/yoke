//! ローカル受信口（127.0.0.1の動的ポート）。hook/status line（bridge経由のJSON）と OTLP/HTTP protobuf（metrics・logs）。
//! run別トークン必須、payload上限、Origin/Host検査（外部Webページからの送信を拒否）、rate limit。
//! CORSヘッダは返さない（CORSを認証の代わりにしない）。

use parking_lot::Mutex;
use std::collections::HashMap;
use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, Server};

pub const MAX_JSON_BODY: usize = 1024 * 1024;
pub const MAX_OTLP_BODY: usize = 8 * 1024 * 1024;
pub const TOKEN_HEADER: &str = "x-yoke-token";
pub const SEQ_HEADER: &str = "x-yoke-seq";
const RATE_PER_SEC: u32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngestKind {
    Hook,
    Statusline,
    /// 承認要求（答えを待つIDを返す。DEC-20261130-chat-approvals-questions）
    Permission,
    /// 承認要求の答えの問い合わせ
    Decision,
    OtlpMetrics,
    /// OTLP logs（権限モードの変化だけを読む。DEC-20261202-confirm-mode-switch）
    OtlpLogs,
}

/// 承認要求の答えの問い合わせの結果
pub enum Poll {
    Wait,
    Decided(serde_json::Value),
    Gone,
}

pub trait IngestHandler: Send + Sync + 'static {
    /// トークンからrun IDを得る（未登録・失効ならNone）。
    fn authorize(&self, token: &str) -> Option<String>;
    fn handle_json(
        &self,
        run_id: &str,
        kind: IngestKind,
        seq: Option<i64>,
        body: serde_json::Value,
    ) -> Result<(), String>;
    /// 承認要求。答えを待つID（待たないならNone）。
    fn handle_permission(
        &self,
        run_id: &str,
        seq: Option<i64>,
        body: serde_json::Value,
    ) -> Result<Option<String>, String>;
    fn poll_decision(&self, run_id: &str, id: &str) -> Poll;
    fn handle_otlp(&self, run_id: &str, body: &[u8]) -> Result<(), String>;
    /// OTLP logs（権限モードの変化だけを読む。DEC-20261202-confirm-mode-switch）
    fn handle_otlp_logs(&self, run_id: &str, body: &[u8]) -> Result<(), String>;
    fn rejected(&self, _reason: &str) {}
}

pub struct IngestServer {
    pub port: u16,
    server: Arc<Server>,
    workers: Vec<std::thread::JoinHandle<()>>,
}

impl IngestServer {
    pub fn start(handler: Arc<dyn IngestHandler>) -> std::io::Result<Self> {
        let server = Arc::new(
            Server::http("127.0.0.1:0").map_err(|e| std::io::Error::other(e.to_string()))?,
        );
        let port = server
            .server_addr()
            .to_ip()
            .map(|a| a.port())
            .ok_or_else(|| std::io::Error::other("no port"))?;
        let rate: Arc<Mutex<HashMap<String, (Instant, u32)>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let mut workers = vec![];
        for i in 0..4 {
            let s = server.clone();
            let h = handler.clone();
            let r = rate.clone();
            workers.push(
                std::thread::Builder::new()
                    .name(format!("ingest-{i}"))
                    .spawn(move || {
                        while let Ok(req) = s.recv() {
                            handle(req, port, &*h, &r);
                        }
                    })?,
            );
        }
        Ok(Self {
            port,
            server,
            workers,
        })
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn shutdown(self) {
        self.server.unblock();
        for _ in 0..4 {
            self.server.unblock();
        }
        for w in self.workers {
            let _ = w.join();
        }
    }
}

fn header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

fn respond(req: Request, code: u16, body: &'static [u8], content_type: Option<&str>) {
    let mut resp = Response::from_data(body.to_vec()).with_status_code(code);
    if let Some(ct) = content_type
        && let Ok(h) = Header::from_bytes(&b"Content-Type"[..], ct.as_bytes())
    {
        resp = resp.with_header(h);
    }
    let _ = req.respond(resp);
}

fn respond_text(req: Request, body: String) {
    let _ = req.respond(Response::from_string(body).with_chunked_threshold(usize::MAX));
}

fn handle(
    mut req: Request,
    port: u16,
    h: &dyn IngestHandler,
    rate: &Mutex<HashMap<String, (Instant, u32)>>,
) {
    // ブラウザ由来（Origin付き）の要求はすべて拒否
    if header(&req, "origin").is_some() {
        h.rejected("origin header");
        return respond(req, 403, b"", None);
    }
    // DNS rebinding対策：Hostは127.0.0.1/localhostのこのポートのみ
    let host_ok = header(&req, "host")
        .is_some_and(|v| v == format!("127.0.0.1:{port}") || v == format!("localhost:{port}"));
    if !host_ok {
        h.rejected("host header");
        return respond(req, 403, b"", None);
    }
    if req.method() != &Method::Post {
        return respond(req, 405, b"", None);
    }
    let kind = match req.url() {
        "/v1/hook" => IngestKind::Hook,
        "/v1/statusline" => IngestKind::Statusline,
        "/v1/permission" => IngestKind::Permission,
        "/v1/decision" => IngestKind::Decision,
        "/v1/metrics" => IngestKind::OtlpMetrics,
        "/v1/logs" => IngestKind::OtlpLogs,
        _ => return respond(req, 404, b"", None),
    };
    let Some(token) = header(&req, TOKEN_HEADER).map(str::to_string) else {
        h.rejected("missing token");
        return respond(req, 401, b"", None);
    };
    let Some(run_id) = h.authorize(&token) else {
        h.rejected("invalid token");
        return respond(req, 401, b"", None);
    };
    {
        let mut r = rate.lock();
        let e = r.entry(run_id.clone()).or_insert((Instant::now(), 0));
        if e.0.elapsed() > Duration::from_secs(1) {
            *e = (Instant::now(), 0);
        }
        e.1 += 1;
        if e.1 > RATE_PER_SEC {
            drop(r);
            h.rejected("rate limit");
            return respond(req, 429, b"", None);
        }
    }
    let limit = if matches!(kind, IngestKind::OtlpMetrics | IngestKind::OtlpLogs) {
        MAX_OTLP_BODY
    } else {
        MAX_JSON_BODY
    };
    if req.body_length().is_some_and(|l| l > limit) {
        h.rejected("payload too large");
        return respond(req, 413, b"", None);
    }
    let mut body = Vec::new();
    if req
        .as_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut body)
        .is_err()
    {
        return respond(req, 400, b"", None);
    }
    if body.len() > limit {
        h.rejected("payload too large");
        return respond(req, 413, b"", None);
    }
    match kind {
        IngestKind::OtlpMetrics | IngestKind::OtlpLogs => {
            let ct = header(&req, "content-type").unwrap_or("");
            if !ct.starts_with("application/x-protobuf") {
                h.rejected("otlp content-type (only http/protobuf is supported)");
                return respond(req, 415, b"", None);
            }
            if header(&req, "content-encoding").is_some_and(|e| !e.eq_ignore_ascii_case("identity"))
            {
                h.rejected("otlp compression is not supported");
                return respond(req, 415, b"", None);
            }
            let r = if kind == IngestKind::OtlpLogs {
                h.handle_otlp_logs(&run_id, &body)
            } else {
                h.handle_otlp(&run_id, &body)
            };
            match r {
                // 空のExport*ServiceResponse
                Ok(()) => respond(req, 200, b"", Some("application/x-protobuf")),
                Err(e) => {
                    h.rejected(&e);
                    respond(req, 400, b"", None)
                }
            }
        }
        _ => {
            let seq = header(&req, SEQ_HEADER)
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|s| *s >= 0);
            let value: serde_json::Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(_) => {
                    h.rejected("invalid json");
                    return respond(req, 400, b"", None);
                }
            };
            match kind {
                IngestKind::Permission => {
                    return match h.handle_permission(&run_id, seq, value) {
                        Ok(Some(id)) => respond_text(req, id),
                        Ok(None) => respond(req, 204, b"", None),
                        Err(e) => {
                            h.rejected(&e);
                            respond(req, 422, b"", None)
                        }
                    };
                }
                IngestKind::Decision => {
                    let id = value.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    return match h.poll_decision(&run_id, id) {
                        Poll::Wait => respond(req, 204, b"", None),
                        Poll::Decided(v) => respond_text(req, v.to_string()),
                        Poll::Gone => respond(req, 410, b"", None),
                    };
                }
                _ => {}
            }
            match h.handle_json(&run_id, kind, seq, value) {
                Ok(()) => respond(req, 204, b"", None),
                Err(e) => {
                    h.rejected(&e);
                    respond(req, 422, b"", None)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpStream;

    struct H(Mutex<Vec<(String, IngestKind, Option<i64>)>>);
    impl IngestHandler for H {
        fn authorize(&self, token: &str) -> Option<String> {
            (token == "good").then(|| "run_1".to_string())
        }
        fn handle_json(
            &self,
            run_id: &str,
            kind: IngestKind,
            seq: Option<i64>,
            _b: serde_json::Value,
        ) -> Result<(), String> {
            self.0.lock().push((run_id.into(), kind, seq));
            Ok(())
        }
        fn handle_permission(
            &self,
            _run_id: &str,
            _seq: Option<i64>,
            _b: serde_json::Value,
        ) -> Result<Option<String>, String> {
            Ok(Some("perm_1".into()))
        }
        fn poll_decision(&self, _run_id: &str, id: &str) -> Poll {
            if id == "perm_1" {
                Poll::Wait
            } else {
                Poll::Gone
            }
        }
        fn handle_otlp(&self, _run_id: &str, _body: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn handle_otlp_logs(&self, run_id: &str, _body: &[u8]) -> Result<(), String> {
            self.0
                .lock()
                .push((run_id.into(), IngestKind::OtlpLogs, None));
            Ok(())
        }
    }

    fn post(port: u16, path: &str, headers: &[(&str, &str)], body: &[u8]) -> u16 {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut req = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        s.write_all(body).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        resp.split_whitespace().nth(1).unwrap().parse().unwrap()
    }

    #[test]
    fn auth_origin_and_size_checks() {
        let h = Arc::new(H(Mutex::new(vec![])));
        let srv = IngestServer::start(h.clone()).unwrap();
        let p = srv.port;
        assert_eq!(
            post(
                p,
                "/v1/hook",
                &[(TOKEN_HEADER, "good"), (SEQ_HEADER, "7")],
                b"{}"
            ),
            204
        );
        assert_eq!(post(p, "/v1/hook", &[(TOKEN_HEADER, "bad")], b"{}"), 401);
        assert_eq!(post(p, "/v1/hook", &[], b"{}"), 401);
        assert_eq!(
            post(
                p,
                "/v1/hook",
                &[(TOKEN_HEADER, "good"), ("Origin", "https://evil.example")],
                b"{}"
            ),
            403
        );
        assert_eq!(
            post(p, "/v1/hook", &[(TOKEN_HEADER, "good")], b"not json"),
            400
        );
        for path in ["/v1/metrics", "/v1/logs"] {
            assert_eq!(
                post(
                    p,
                    path,
                    &[(TOKEN_HEADER, "good"), ("Content-Type", "application/json")],
                    b"{}"
                ),
                415
            );
            assert_eq!(
                post(
                    p,
                    path,
                    &[
                        (TOKEN_HEADER, "bad"),
                        ("Content-Type", "application/x-protobuf")
                    ],
                    b""
                ),
                401
            );
        }
        // 承認要求・答えの問い合わせもトークンが要る
        for path in ["/v1/permission", "/v1/decision"] {
            assert_eq!(post(p, path, &[], b"{}"), 401);
            assert_eq!(post(p, path, &[(TOKEN_HEADER, "bad")], b"{}"), 401);
        }
        let good = [(TOKEN_HEADER, "good")];
        assert_eq!(post(p, "/v1/permission", &good, b"{}"), 200);
        assert_eq!(post(p, "/v1/decision", &good, b"{\"id\":\"perm_1\"}"), 204);
        assert_eq!(post(p, "/v1/decision", &good, b"{\"id\":\"x\"}"), 410);
        let big = vec![b'x'; MAX_JSON_BODY + 10];
        assert_eq!(post(p, "/v1/hook", &[(TOKEN_HEADER, "good")], &big), 413);
        assert_eq!(
            h.0.lock().as_slice(),
            &[("run_1".to_string(), IngestKind::Hook, Some(7))]
        );
        srv.shutdown();
    }
}
