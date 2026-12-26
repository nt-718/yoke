//! 制御ソケット（yoke-cli の受け口）。Unix ドメインソケット（0600、親フォルダは0700）で、1行1件の JSON を受け取る。
//! 要求 `{"id","method","params","token"?}` → 応答 `{"id","result"}` または `{"id","error"}`（AppError の形）。
//! 同じユーザーのプロセスだけを受け付ける（ピアの実効uidを確認）。任意のファイル・シェル実行の口は持たない（DEC-20261125-webview-boundary）。

use crate::error::AppError;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use yoke_i18n::{tr, trf};

/// 1件の要求の上限（エージェント・知識の本文を含む）
pub const MAX_LINE: usize = 8 * 1024 * 1024;
const MAX_CONNECTIONS: usize = 16;
/// 要求を待つ上限（つないだまま何も送らない接続を片付ける）
const IDLE_TIMEOUT: Duration = Duration::from_secs(600);
/// macOS の sockaddr_un.sun_path の長さ（終端のNULを含む）
const SUN_PATH_MAX: usize = 104;

pub trait ControlHandler: Send + Sync + 'static {
    fn call(&self, token: Option<&str>, method: &str, params: &Value) -> Result<Value, AppError>;
}

pub struct ControlServer {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    accept: Option<std::thread::JoinHandle<()>>,
}

fn peer_is_same_user(s: &UnixStream) -> bool {
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    // SAFETY: 有効なソケットのfdと、書き込み先の変数を渡す
    let ok = unsafe { libc::getpeereid(s.as_raw_fd(), &mut uid, &mut gid) } == 0;
    ok && uid == unsafe { libc::geteuid() }
}

/// このソケットで待ち受けているyokeがいるか（ファイルが残っているだけならfalse）。
pub fn in_use(path: &Path) -> bool {
    UnixStream::connect(path).is_ok()
}

/// 前回のソケットが残っていれば片付ける。応答する（別のyokeが使っている）なら使わない。
fn clear_stale(path: &Path) -> std::io::Result<()> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok(());
    };
    if !meta.file_type().is_socket() {
        return Err(std::io::Error::other(trf!(
            "{} がソケット以外のファイルとして存在します",
            "{} exists but is not a socket",
            path.display()
        )));
    }
    if in_use(path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            tr!(
                "別のyokeが同じデータフォルダで起動しています",
                "Another yoke is running with the same data folder"
            ),
        ));
    }
    std::fs::remove_file(path)
}

impl ControlServer {
    pub fn start(path: &Path, handler: Arc<dyn ControlHandler>) -> std::io::Result<Self> {
        if path.as_os_str().len() >= SUN_PATH_MAX {
            return Err(std::io::Error::other(trf!(
                "ソケットのパスが長すぎます（{}バイトまで）: {}",
                "The socket path is too long (up to {} bytes): {}",
                SUN_PATH_MAX - 1,
                path.display()
            )));
        }
        clear_stale(path)?;
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        let stop = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicUsize::new(0));
        let stop2 = stop.clone();
        let accept = std::thread::Builder::new()
            .name("yoke-control".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if stop2.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = conn else { continue };
                    if !peer_is_same_user(&stream) {
                        continue;
                    }
                    if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                        active.fetch_sub(1, Ordering::SeqCst);
                        let _ = respond(
                            &stream,
                            &Value::Null,
                            Err(AppError::conflict(tr!(
                                "同時の接続が多すぎます",
                                "Too many simultaneous connections"
                            ))
                            .retryable()),
                        );
                        continue;
                    }
                    let h = handler.clone();
                    let active2 = active.clone();
                    let spawned = std::thread::Builder::new()
                        .name("yoke-control-conn".into())
                        .spawn(move || {
                            serve(stream, &*h);
                            active2.fetch_sub(1, Ordering::SeqCst);
                        });
                    if spawned.is_err() {
                        active.fetch_sub(1, Ordering::SeqCst);
                    }
                }
            })?;
        Ok(Self {
            path: path.to_path_buf(),
            stop,
            accept: Some(accept),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // acceptの待ちを解く
        let _ = UnixStream::connect(&self.path);
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

fn respond(mut stream: &UnixStream, id: &Value, r: Result<Value, AppError>) -> std::io::Result<()> {
    let body = match r {
        Ok(v) => json!({ "id": id, "result": v }),
        Err(e) => json!({ "id": id, "error": e }),
    };
    let mut line = serde_json::to_vec(&body).unwrap_or_default();
    line.push(b'\n');
    stream.write_all(&line)?;
    stream.flush()
}

fn serve(stream: UnixStream, h: &dyn ControlHandler) {
    let _ = stream.set_read_timeout(Some(IDLE_TIMEOUT));
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    loop {
        let mut buf = Vec::new();
        match reader
            .by_ref()
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut buf)
        {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if buf.last() != Some(&b'\n') {
            let _ = respond(
                &stream,
                &Value::Null,
                Err(AppError::validation(trf!(
                    "要求が大きすぎます（{}MiBまで）",
                    "The request is too large (up to {} MiB)",
                    MAX_LINE / 1024 / 1024
                ))),
            );
            return;
        }
        let req: Value = match serde_json::from_slice(&buf) {
            Ok(v) => v,
            Err(_) => {
                let _ = respond(
                    &stream,
                    &Value::Null,
                    Err(AppError::validation(tr!(
                        "要求がJSONではありません",
                        "The request is not JSON"
                    ))),
                );
                continue;
            }
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let r = match req.get("method").and_then(Value::as_str) {
            Some(m) => h.call(
                req.get("token").and_then(Value::as_str),
                m,
                req.get("params").unwrap_or(&Value::Null),
            ),
            None => Err(AppError::validation(tr!(
                "method がありません",
                "method is missing"
            ))),
        };
        if respond(&stream, &id, r).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    impl ControlHandler for Echo {
        fn call(
            &self,
            token: Option<&str>,
            method: &str,
            params: &Value,
        ) -> Result<Value, AppError> {
            match method {
                "echo" => Ok(json!({ "token": token, "params": params })),
                _ => Err(AppError::not_found("no method")),
            }
        }
    }

    fn roundtrip(path: &Path, line: &str) -> Value {
        let mut s = UnixStream::connect(path).unwrap();
        s.write_all(line.as_bytes()).unwrap();
        let mut out = String::new();
        BufReader::new(s).read_line(&mut out).unwrap();
        serde_json::from_str(&out).unwrap()
    }

    #[test]
    fn serves_json_lines_with_private_permissions_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let srv = ControlServer::start(&path, Arc::new(Echo)).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let r = roundtrip(
            &path,
            "{\"id\":7,\"method\":\"echo\",\"params\":{\"a\":1},\"token\":\"t\"}\n",
        );
        assert_eq!(r["id"], 7);
        assert_eq!(r["result"]["token"], "t");
        assert_eq!(r["result"]["params"]["a"], 1);
        let r = roundtrip(&path, "{\"id\":\"x\",\"method\":\"nope\"}\n");
        assert_eq!(r["error"]["code"], "NOT_FOUND");
        let r = roundtrip(&path, "not json\n");
        assert_eq!(r["error"]["code"], "VALIDATION");

        // 同じ場所でもう1つは起動しない（応答するソケットは消さない）
        assert!(ControlServer::start(&path, Arc::new(Echo)).is_err());
        srv.shutdown();
        assert!(!path.exists());
    }

    #[test]
    fn replaces_stale_socket_but_not_regular_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        drop(UnixListener::bind(&path).unwrap());
        assert!(path.exists(), "応答しない古いソケットが残っている状態");
        let srv = ControlServer::start(&path, Arc::new(Echo)).unwrap();
        srv.shutdown();

        let file = dir.path().join("plain");
        std::fs::write(&file, "x").unwrap();
        assert!(ControlServer::start(&file, Arc::new(Echo)).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "x");
    }
}
