//! nvim の msgpack-rpc（`--listen` のUnixソケット）への最小クライアント（DEC-20261127-editor-pane）。
//!
//! yokeが開いたエディタペインのnvimにだけ接続し、固定のLuaコードを `nvim_exec_lua` で呼ぶ。
//! ファイルのパス等のユーザー由来の値はLuaの引数として渡し、コードやExコマンドの文字列へ埋め込まない。
//! 使う型（nil・bool・整数・文字列・配列・マップ）だけを扱う。

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

/// 返り値の上限（ファイルを開く・未保存の数・終了だけなので小さい）
const MAX_REPLY: usize = 1024 * 1024;

// ---- 符号化 ----

fn put_str(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let n = b.len();
    if n < 32 {
        out.push(0xa0 | n as u8);
    } else if n <= u8::MAX as usize {
        out.push(0xd9);
        out.push(n as u8);
    } else if n <= u16::MAX as usize {
        out.push(0xda);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        out.push(0xdb);
        out.extend_from_slice(&(n as u32).to_be_bytes());
    }
    out.extend_from_slice(b);
}

fn put_array_len(out: &mut Vec<u8>, n: usize) {
    if n < 16 {
        out.push(0x90 | n as u8);
    } else if n <= u16::MAX as usize {
        out.push(0xdc);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        out.push(0xdd);
        out.extend_from_slice(&(n as u32).to_be_bytes());
    }
}

fn put_int(out: &mut Vec<u8>, v: i64) {
    if (0..128).contains(&v) {
        out.push(v as u8);
    } else if (-32..0).contains(&v) {
        out.push(v as i8 as u8);
    } else {
        out.push(0xd3);
        out.extend_from_slice(&v.to_be_bytes());
    }
}

/// JSONの値をmsgpackへ（引数用。null・bool・整数・文字列・配列だけ）。
pub fn encode(out: &mut Vec<u8>, v: &Value) -> Result<(), String> {
    match v {
        Value::Null => out.push(0xc0),
        Value::Bool(b) => out.push(if *b { 0xc3 } else { 0xc2 }),
        Value::Number(n) => put_int(
            out,
            n.as_i64().ok_or(tr!(
                "整数以外の数値は送れません",
                "Only integers can be sent"
            ))?,
        ),
        Value::String(s) => put_str(out, s),
        Value::Array(a) => {
            put_array_len(out, a.len());
            for x in a {
                encode(out, x)?;
            }
        }
        Value::Object(_) => return Err(tr!("マップは送れません", "Maps can't be sent").into()),
    }
    Ok(())
}

/// リクエスト `[0, msgid, method, params]`。
pub fn request(msgid: u32, method: &str, params: &[Value]) -> Result<Vec<u8>, String> {
    let mut out = vec![0x94, 0x00];
    put_int(&mut out, msgid as i64);
    put_str(&mut out, method);
    put_array_len(&mut out, params.len());
    for p in params {
        encode(&mut out, p)?;
    }
    Ok(out)
}

// ---- 復号 ----

/// 1つの値を読む。足りなければ Ok(None)（続きを待つ）。
pub fn decode(buf: &[u8]) -> Result<Option<(Value, usize)>, String> {
    let mut d = Dec { b: buf, i: 0 };
    match d.value(0) {
        Ok(v) => Ok(Some((v, d.i))),
        Err(DecErr::Short) => Ok(None),
        Err(DecErr::Bad(e)) => Err(e),
    }
}

enum DecErr {
    Short,
    Bad(String),
}

struct Dec<'a> {
    b: &'a [u8],
    i: usize,
}

impl Dec<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], DecErr> {
        if self.b.len() < self.i + n {
            return Err(DecErr::Short);
        }
        let s = &self.b[self.i..self.i + n];
        self.i += n;
        Ok(s)
    }
    fn uint(&mut self, n: usize) -> Result<u64, DecErr> {
        Ok(self.take(n)?.iter().fold(0u64, |a, x| (a << 8) | *x as u64))
    }
    fn int(&mut self, n: usize) -> Result<i64, DecErr> {
        let u = self.uint(n)?;
        let shift = 64 - 8 * n as u32;
        Ok(((u << shift) as i64) >> shift)
    }
    fn str(&mut self, n: usize) -> Result<Value, DecErr> {
        let s = self.take(n)?;
        Ok(Value::String(String::from_utf8_lossy(s).into_owned()))
    }
    fn array(&mut self, n: usize, depth: usize) -> Result<Value, DecErr> {
        let mut v = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            v.push(self.value(depth + 1)?);
        }
        Ok(Value::Array(v))
    }
    fn map(&mut self, n: usize, depth: usize) -> Result<Value, DecErr> {
        let mut m = serde_json::Map::new();
        for _ in 0..n {
            let k = self.value(depth + 1)?;
            let v = self.value(depth + 1)?;
            let k = match k {
                Value::String(s) => s,
                other => other.to_string(),
            };
            m.insert(k, v);
        }
        Ok(Value::Object(m))
    }
    fn value(&mut self, depth: usize) -> Result<Value, DecErr> {
        if depth > 32 {
            return Err(DecErr::Bad(
                tr!("入れ子が深すぎます", "Nested too deeply").into(),
            ));
        }
        let t = self.take(1)?[0];
        Ok(match t {
            0x00..=0x7f => json!(t),
            0x80..=0x8f => self.map((t & 0x0f) as usize, depth)?,
            0x90..=0x9f => self.array((t & 0x0f) as usize, depth)?,
            0xa0..=0xbf => self.str((t & 0x1f) as usize)?,
            0xc0 => Value::Null,
            0xc2 => json!(false),
            0xc3 => json!(true),
            0xc4..=0xc6 => {
                let n = self.uint(1 << (t - 0xc4))? as usize;
                self.take(n)?;
                Value::Null // bin は使わない
            }
            0xc7..=0xc9 => {
                let n = self.uint(1 << (t - 0xc7))? as usize;
                self.take(1 + n)?;
                Value::Null // ext（バッファ等のハンドル）は使わない
            }
            0xca => {
                let b = self.take(4)?;
                json!(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            }
            0xcb => {
                let b = self.take(8)?;
                let mut a = [0u8; 8];
                a.copy_from_slice(b);
                json!(f64::from_be_bytes(a))
            }
            0xcc..=0xcf => json!(self.uint(1 << (t - 0xcc))?),
            0xd0..=0xd3 => json!(self.int(1 << (t - 0xd0))?),
            0xd4..=0xd8 => {
                self.take(1 + (1 << (t - 0xd4)))?;
                Value::Null
            }
            0xd9..=0xdb => {
                let n = self.uint(1 << (t - 0xd9))? as usize;
                self.str(n)?
            }
            0xdc | 0xdd => {
                let n = self.uint(if t == 0xdc { 2 } else { 4 })? as usize;
                self.array(n, depth)?
            }
            0xde | 0xdf => {
                let n = self.uint(if t == 0xde { 2 } else { 4 })? as usize;
                self.map(n, depth)?
            }
            0xe0..=0xff => json!(t as i8),
            0xc1 => {
                return Err(DecErr::Bad(
                    tr!("不正なmsgpackです", "Invalid msgpack").into(),
                ));
            }
        })
    }
}

/// エラー `[type, message]` などを文字列にする。
fn error_text(e: &Value) -> String {
    match e {
        Value::Array(a) if a.len() >= 2 => a[1].as_str().unwrap_or("").to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// `nvim_exec_lua(code, args)` を呼び、結果を返す。応答のない通知（notification）は読み飛ばす。
pub fn exec_lua(
    socket: &Path,
    code: &str,
    args: &[Value],
    timeout: Duration,
) -> Result<Value, String> {
    let deadline = Instant::now() + timeout;
    let mut s = UnixStream::connect(socket).map_err(|e| {
        trf!(
            "エディタに接続できません: {e}",
            "Can't connect to the editor: {e}"
        )
    })?;
    s.set_write_timeout(Some(timeout)).ok();
    let msgid = 1u32;
    let req = request(
        msgid,
        "nvim_exec_lua",
        &[json!(code), Value::Array(args.to_vec())],
    )?;
    s.write_all(&req)
        .map_err(|e| trf!("エディタへ送れません: {e}", "Can't send to the editor: {e}"))?;
    let mut buf: Vec<u8> = vec![];
    let mut chunk = [0u8; 8192];
    loop {
        // 届いた分から、応答（[1, msgid, error, result]）を探す
        while let Some((v, used)) = decode(&buf)? {
            buf.drain(..used);
            let Some(a) = v.as_array() else { continue };
            if a.len() == 4 && a[0] == json!(1) && a[1] == json!(msgid) {
                if !a[2].is_null() {
                    return Err(error_text(&a[2]));
                }
                return Ok(a[3].clone());
            }
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(tr!(
                "エディタからの応答がありません（時間切れ）",
                "No response from the editor (timed out)"
            )
            .into());
        }
        s.set_read_timeout(Some(left)).ok();
        let n = s.read(&mut chunk).map_err(|e| {
            trf!(
                "エディタからの応答を読めません: {e}",
                "Can't read the editor's response: {e}"
            )
        })?;
        if n == 0 {
            return Err(tr!(
                "エディタとの接続が切れました",
                "The connection to the editor was lost"
            )
            .into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > MAX_REPLY {
            return Err(tr!(
                "エディタからの応答が大きすぎます",
                "The editor's response is too large"
            )
            .into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_request_like_msgpack_spec() {
        let r = request(
            1,
            "nvim_exec_lua",
            &[json!("return 1"), json!(["a", 3, -1, null, true])],
        )
        .unwrap();
        let (v, used) = decode(&r).unwrap().unwrap();
        assert_eq!(used, r.len());
        assert_eq!(
            v,
            json!([
                0,
                1,
                "nvim_exec_lua",
                ["return 1", ["a", 3, -1, null, true]]
            ])
        );
        // 長い文字列・大きい整数・長い配列
        let long = "あ".repeat(100);
        let big: Vec<Value> = (0..20).map(|i| json!(i * 1000)).collect();
        let r = request(
            7,
            "m",
            &[json!(long), Value::Array(big.clone()), json!(70000)],
        )
        .unwrap();
        let (v, _) = decode(&r).unwrap().unwrap();
        assert_eq!(v, json!([0, 7, "m", [long, big, 70000]]));
        assert!(encode(&mut vec![], &json!({ "a": 1 })).is_err());
        assert!(encode(&mut vec![], &json!(1.5)).is_err());
    }

    #[test]
    fn decodes_responses_and_waits_for_more_bytes() {
        // [1, 1, nil, 3]
        let ok = [0x94, 0x01, 0x01, 0xc0, 0x03];
        assert_eq!(decode(&ok).unwrap().unwrap().0, json!([1, 1, null, 3]));
        assert!(
            decode(&ok[..3]).unwrap().is_none(),
            "途中までなら続きを待つ"
        );
        // [1, 1, [0, "E492: Not an editor command"], nil]
        let mut err = vec![0x94, 0x01, 0x01, 0x92, 0x00];
        put_str(&mut err, "E492: Not an editor command");
        err.push(0xc0);
        let (v, _) = decode(&err).unwrap().unwrap();
        assert_eq!(error_text(&v[2]), "E492: Not an editor command");
        // map・ext・負の整数・uint16
        let m = [0x82, 0xa1, b'a', 0xff, 0xa1, b'b', 0xd4, 0x01, 0x05];
        assert_eq!(
            decode(&m).unwrap().unwrap().0,
            json!({ "a": -1, "b": null })
        );
        assert_eq!(decode(&[0xcd, 0x01, 0x00]).unwrap().unwrap().0, json!(256));
        assert_eq!(decode(&[0xd1, 0xff, 0x00]).unwrap().unwrap().0, json!(-256));
        assert!(decode(&[0xc1]).is_err());
    }

    /// 実際のnvim（あれば）を `--listen` で起動し、Luaを呼べることを確かめる。
    #[test]
    fn talks_to_real_nvim_if_installed() {
        let Some(nvim) = [
            "/opt/homebrew/bin/nvim",
            "/usr/local/bin/nvim",
            "/usr/bin/nvim",
        ]
        .iter()
        .map(Path::new)
        .find(|p| p.is_file()) else {
            eprintln!("nvim がないため省略");
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        let sock = tmp.path().join("n.sock");
        let file = tmp.path().join("a b.txt");
        std::fs::write(&file, "one\ntwo\n").unwrap();
        let mut child = std::process::Command::new(nvim)
            .args(["--headless", "--clean", "--listen"])
            .arg(&sock)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while !sock.exists() && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let t = Duration::from_secs(5);
        let r = exec_lua(
            &sock,
            "local a, b = ...; return a + b",
            &[json!(2), json!(40)],
            t,
        );
        assert_eq!(r.unwrap(), json!(42));
        // 空白を含むパスを引数で渡して開く
        let r = exec_lua(
            &sock,
            "local p = ...; vim.cmd.edit(vim.fn.fnameescape(p)); return vim.api.nvim_buf_get_name(0)",
            &[json!(file.to_string_lossy())],
            t,
        )
        .unwrap();
        assert!(r.as_str().unwrap().ends_with("a b.txt"), "{r}");
        let e = exec_lua(&sock, "error('boom')", &[], t).unwrap_err();
        assert!(e.contains("boom"), "{e}");
        let _ = exec_lua(
            &sock,
            "vim.schedule(function() vim.cmd('qall!') end)",
            &[],
            t,
        );
        let _ = child.wait();
    }
}
