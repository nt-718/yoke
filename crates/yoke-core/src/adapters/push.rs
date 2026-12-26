//! 通知のサーバー（Apple・Google・Mozilla・Microsoft）へ1件送る（DEC-20261226-phone-alerts）。送るのは暗号化した中身だけ。

use super::probe::{InputRun, run_with_input};
use crate::util::{random_token, truncate};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CURL: &str = "/usr/bin/curl";
const TIMEOUT: Duration = Duration::from_secs(15);

pub struct PushRequest {
    /// domain::push::endpoint_origin で確かめた送り先
    pub url: String,
    pub authorization: String,
    /// 同じ会話の古い通知を、届く前に置き換えるための名前
    pub topic: String,
    pub ttl_sec: u32,
    pub body: Vec<u8>,
}

/// サーバーの答え（状態コードと、短い理由）。つながらなければ Err
pub type PushReply = Result<(u16, String), String>;

/// curl の設定（stdin で渡す）。送り先と署名を、プロセスの一覧に出さない
fn config(r: &PushRequest, body: &Path) -> String {
    let mut s = format!("url = \"{}\"\n", r.url);
    for h in [
        format!("Authorization: {}", r.authorization),
        "Content-Type: application/octet-stream".into(),
        "Content-Encoding: aes128gcm".into(),
        format!("TTL: {}", r.ttl_sec),
        "Urgency: high".into(),
        format!("Topic: {}", r.topic),
    ] {
        s.push_str(&format!("header = \"{h}\"\n"));
    }
    s.push_str(&format!("data-binary = \"@{}\"\n", body.display()));
    s
}

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn post(r: &PushRequest) -> PushReply {
    let file = Temp(std::env::temp_dir().join(format!("yoke-push-{}", random_token())));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file.0)
        .and_then(|mut f| f.write_all(&r.body))
        .map_err(|e| e.to_string())?;
    // -q は最初に置く（~/.curlrc を読まない）。別の場所への移動（リダイレクト）には従わない
    let args = [
        "-q",
        "-sS",
        "--proto",
        "=https",
        "--max-time",
        &TIMEOUT.as_secs().to_string(),
        "-w",
        "\n%{http_code}",
        "--config",
        "-",
    ]
    .map(str::to_string);
    let out = run_with_input(&InputRun {
        exe: Path::new(CURL),
        args: &args,
        stdin: config(r, &file.0).as_bytes(),
        cwd: None,
        env: &[],
        env_remove: &[],
        timeout: TIMEOUT + Duration::from_secs(5),
        cancel: None,
        max_stdout: 64 * 1024,
    })
    .map_err(|e| e.to_string())?;
    if out.status != Some(0) {
        return Err(truncate(out.stderr.trim(), 200).to_string());
    }
    let (reason, code) = out.stdout.rsplit_once('\n').unwrap_or(("", &out.stdout));
    let code = code.trim().parse().map_err(|_| "no status".to_string())?;
    Ok((code, truncate(reason.trim(), 200).to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_keeps_each_value_on_its_own_line() {
        let r = PushRequest {
            url: "https://web.push.apple.com/a".into(),
            authorization: "vapid t=a.b.c, k=d".into(),
            topic: "abc".into(),
            ttl_sec: 60,
            body: vec![],
        };
        let c = config(&r, Path::new("/tmp/x"));
        assert_eq!(c.lines().count(), 8);
        assert!(c.starts_with("url = \"https://web.push.apple.com/a\"\n"));
        assert!(c.contains("header = \"Authorization: vapid t=a.b.c, k=d\"\n"));
        assert!(c.ends_with("data-binary = \"@/tmp/x\"\n"));
    }
}
