//! アプリケーション層の結合テスト。実CLIの代わりにfixture CLI（tests/fixtures/fake-claude.sh）と
//! 実際のyoke-bridgeを使い、PTY起動→hooks/status line受信→承認待ち→応答終了→終了までを通す。
//! 実行前に `cargo build -p yoke-bridge` が必要（npm run test:rust が行う）。

use super::*;
use crate::adapters::otlp;
use crate::domain::types::Adapter;
use crate::error::ErrorCode;
use parking_lot::Mutex as PMutex;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static ENV: OnceLock<PathBuf> = OnceLock::new();

/// CLIのネイティブ設定をテスト用の一時フォルダへ隔離する（実ユーザーの設定を読まない・書かない）。
fn isolated_env() -> &'static PathBuf {
    ENV.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("yoke-e2e-home-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("claude")).unwrap();
        std::fs::create_dir_all(dir.join("codex")).unwrap();
        // SAFETY: テスト開始時に一度だけ設定する。並行テストはこの値を読むだけ。
        unsafe {
            std::env::set_var("CLAUDE_CONFIG_DIR", dir.join("claude"));
            std::env::set_var("CODEX_HOME", dir.join("codex"));
            // 親のClaude Codeの設定で計測が競合したり、fixtureのメモリ設定が変わったりしないようにする。
            std::env::remove_var("CLAUDE_CODE_ENABLE_TELEMETRY");
            std::env::remove_var(crate::domain::profile::CLAUDE_DISABLE_AUTO_MEMORY_ENV);
            for (k, _) in std::env::vars_os() {
                if k.as_encoded_bytes().starts_with(b"OTEL_") {
                    std::env::remove_var(k);
                }
            }
        }
        dir
    })
}

#[derive(Default)]
struct RecSink {
    notes: PMutex<Vec<(String, String, Option<String>)>>,
}
impl UiSink for RecSink {
    fn changed(&self, _: u64, _: &str, _: Option<&str>) {}
    fn os_notify(&self, title: &str, body: &str, run_id: Option<&str>) {
        self.notes
            .lock()
            .push((title.into(), body.into(), run_id.map(str::to_string)));
    }
    fn terminal_detached(&self, _: &str, _: &str) {}
}

fn bridge() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/yoke-bridge");
    assert!(
        p.exists(),
        "yoke-bridge が未ビルドです。`cargo build -p yoke-bridge` を先に実行してください"
    );
    p
}

fn core(root: &Path) -> (Arc<Core>, Arc<RecSink>) {
    isolated_env();
    let sink = Arc::new(RecSink::default());
    let c = Core::init(
        InitOptions {
            mode: Mode::Real,
            root: root.into(),
            bridge_path: Some(bridge()),
            app_version: "test".into(),
            start_ingest: true,
            start_control: true,
        },
        sink.clone(),
    )
    .unwrap();
    (c, sink)
}

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("/usr/bin/git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

fn repo(base: &Path) -> PathBuf {
    let p = base.join("my proj").join("リポ (x)");
    std::fs::create_dir_all(&p).unwrap();
    git(&p, &["init", "-q", "-b", "main"]);
    std::fs::write(p.join("README.md"), "hello\n").unwrap();
    git(&p, &["add", "."]);
    git(
        &p,
        &[
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "user.name=t",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    );
    p
}

fn wait_until(secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    f()
}

fn run_row(c: &Core, run: &str) -> Value {
    c.session_list(&json!({ "runId": run }))
        .unwrap()
        .into_iter()
        .next()
        .unwrap()
}

fn fixture_cli(dir: &Path) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let dest = bin.join("claude");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude.sh"),
        &dest,
    )
    .unwrap();
    dest
}

fn post_otlp(base: &str, token: &str, body: &[u8]) -> u16 {
    post_otlp_to(base, "/v1/metrics", token, body)
}

fn post_otlp_to(base: &str, path: &str, token: &str, body: &[u8]) -> u16 {
    let port: u16 = base.rsplit(':').next().unwrap().parse().unwrap();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/x-protobuf\r\nContent-Length: {}\r\nx-yoke-token: {token}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).unwrap();
    s.write_all(body).unwrap();
    let mut resp = String::new();
    s.read_to_string(&mut resp).unwrap();
    resp.split_whitespace().nth(1).unwrap().parse().unwrap()
}

fn orphan_warned(c: &Core, run_id: &str) -> bool {
    c.attention_list(false)
        .unwrap()
        .iter()
        .any(|a| a["runId"] == run_id && a["nativeRequestId"] == "process:orphan")
}

/// 再起動前のrunを1件、指定した識別情報で作る。
fn insert_running(c: &Core, run_id: &str, ident: &crate::adapters::procinfo::ProcessIdentity) {
    let dir = c.paths.root.join(format!("src-{run_id}"));
    std::fs::create_dir_all(&dir).unwrap();
    let pid = c.project_register(&dir).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.db.with(|x| {
        x.execute("INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, created_at) VALUES(?1,?2,'claude_code','{}','t')", [&format!("s-{run_id}"), &tid])?;
        x.execute(
            "INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json, process_identity_json, pid)
             VALUES(?1,?2,'claude_code','/x','/x','running','t','{}',?3,?4)",
            rusqlite::params![run_id, format!("s-{run_id}"), serde_json::to_string(ident).unwrap(), ident.pid],
        )?;
        Ok(())
    })
    .unwrap();
}

// ---- テーマ（複数リポジトリの作業単位、DEC-20261126-themes） ----

/// `~/dev/main` を模したリポジトリ置き場：<root>/careercloud/{careercloudproductionmaster,careercloud-unittest}。
/// それぞれbareのoriginを持つ。ルートには振り分けhookの設定を置く。
fn repo_container(base: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let root = base.join("dev main");
    let commit = |dir: &Path, m: &str| {
        git(
            dir,
            &[
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "user.name=t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                m,
            ],
        )
    };
    let mk = |name: &str| -> PathBuf {
        let origin = base.join("origins").join(format!("{name}.git"));
        std::fs::create_dir_all(&origin).unwrap();
        git(&origin, &["init", "-q", "--bare", "-b", "main"]);
        let p = root.join("careercloud").join(name);
        std::fs::create_dir_all(&p).unwrap();
        git(&p, &["init", "-q", "-b", "main"]);
        // originはローカルのbare（GitHubのURLからowner/nameを取る処理はdomainの単体テストで確認）
        git(&p, &["remote", "add", "origin", origin.to_str().unwrap()]);
        std::fs::write(p.join("README.md"), format!("{name}\n")).unwrap();
        git(&p, &["add", "."]);
        commit(&p, "init");
        git(&p, &["push", "-q", "origin", "main"]);
        p
    };
    let ccpm = mk("careercloudproductionmaster");
    let ccut = mk("careercloud-unittest");
    // 別の場所のクローンをグループの下へsymlinkしたもの（ユーザーの ~/dev/main の careercloud-batch と同じ形）も数える
    let batch = mk("careercloud-batch");
    let outside = base.join("elsewhere").join("careercloud-batch");
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    std::fs::rename(&batch, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &batch).unwrap();
    // ccut：本線のクローンで作業中のブランチ（テーマでは開けない）と、originにだけあるブランチ
    git(&ccut, &["checkout", "-q", "-b", "feature/x"]);
    git(&ccut, &["branch", "feature/remote-only"]);
    git(&ccut, &["push", "-q", "origin", "feature/remote-only"]);
    git(&ccut, &["branch", "-D", "feature/remote-only"]);
    // Gitではないフォルダ・隠しフォルダ・worktree（.gitがファイル）はリポジトリとして数えない
    std::fs::create_dir_all(root.join("scripts")).unwrap();
    std::fs::create_dir_all(root.join(".claude/hooks")).unwrap();
    std::fs::write(root.join(".claude/settings.json"), "{\"hooks\":{}}\n").unwrap();
    std::fs::write(
        root.join(".claude/hooks/dispatch_repo_hooks.py"),
        "# dispatch\n",
    )
    .unwrap();
    (root, ccpm, ccut)
}

fn git_out(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("/usr/bin/git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

// ---- プロジェクト＝名前＋リポジトリのリスト（DEC-20261126-project-repository-list） ----

fn labels(p: &Value) -> Vec<String> {
    p["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["repo"].as_str().unwrap().to_string())
        .collect()
}

fn fixture_loop_cli(dir: &Path) -> PathBuf {
    let bin = dir.join("bin-loop");
    std::fs::create_dir_all(&bin).unwrap();
    let dest = bin.join("claude");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude-loop.sh"),
        &dest,
    )
    .unwrap();
    dest
}

fn capture(c: &Arc<Core>, run: &str) -> Arc<PMutex<Vec<u8>>> {
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let o2 = out.clone();
    let c2 = c.clone();
    let r2 = run.to_string();
    c.supervisor.attach(
        run,
        Box::new(move |_, b| {
            o2.lock().extend_from_slice(b);
            c2.supervisor.ack(&r2, b.len());
            true
        }),
    );
    out
}

fn text(out: &Arc<PMutex<Vec<u8>>>) -> String {
    String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n")
}

fn firings(c: &Core, auto: &str) -> Vec<Value> {
    let mut v = c
        .automation_firings(&json!({ "automationId": auto }))
        .unwrap();
    v.reverse();
    v
}

// ---- yoke-cli（制御ソケット。docs/15-cli-control-plan.md） ----

fn yoke_cli_bin() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/yoke-cli");
    assert!(
        p.exists(),
        "yoke-cli が未ビルドです。`cargo build -p yoke-cli` を先に実行してください"
    );
    p
}

/// yoke-cli を実際に呼ぶ（--json）。token は run から呼んだ場合の YOKE_CONTROL_TOKEN。
fn cli(c: &Core, token: Option<&str>, args: &[&str]) -> (i32, Value) {
    cli_at(&c.control_socket_path().unwrap(), token, args)
}

fn cli_at(sock: &Path, token: Option<&str>, args: &[&str]) -> (i32, Value) {
    let mut cmd = Command::new(yoke_cli_bin());
    cmd.env("YOKE_CONTROL_SOCKET", sock)
        .env_remove("YOKE_DATA_DIR")
        .arg("--json")
        .args(args);
    match token {
        Some(t) => cmd.env("YOKE_CONTROL_TOKEN", t),
        None => cmd.env_remove("YOKE_CONTROL_TOKEN"),
    };
    let o = cmd.output().unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|_| {
        panic!(
            "JSONではない出力: {} / {}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
    });
    (o.status.code().unwrap_or(-1), v)
}

/// 引数とPATHを出力してから fake-claude-loop.sh と同じように動く fixture（アシスタントの起動の確認用）。
fn fixture_echo_cli(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin-echo");
    std::fs::create_dir_all(&bin).unwrap();
    let dest = bin.join("claude");
    let src = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude-loop.sh"),
    )
    .unwrap();
    let script = src.replacen(
        "SETTINGS=\"\"\n",
        "printf 'ARGS[%s]\\n' \"$*\"\nprintf 'PATH[%s]\\n' \"$PATH\"\nSETTINGS=\"\"\n",
        1,
    );
    std::fs::write(&dest, script).unwrap();
    std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755)).unwrap();
    dest
}

/// 画面の代わりに、指示を記録してその場で返事をする（refuse を入れると断る）。
#[derive(Default)]
struct ScreenSink {
    core: PMutex<std::sync::Weak<Core>>,
    sent: PMutex<Vec<Value>>,
    refuse: PMutex<Option<String>>,
}
impl UiSink for ScreenSink {
    fn changed(&self, _: u64, _: &str, _: Option<&str>) {}
    fn os_notify(&self, _: &str, _: &str, _: Option<&str>) {}
    fn terminal_detached(&self, _: &str, _: &str) {}
    fn ui_command(&self, event: &str, payload: &Value) {
        assert_eq!(event, "control:screen");
        self.sent.lock().push(payload.clone());
        let core = self.core.lock().upgrade().unwrap();
        let id = payload["id"].as_str().unwrap();
        let why = self.refuse.lock().clone();
        core.screen_reply(
            id,
            why.is_none(),
            json!({ "done": "開きました", "tabs": [] }),
            why.as_deref(),
        )
        .unwrap();
        // 返事は1回だけ
        assert_eq!(
            core.screen_reply(id, true, json!({}), None)
                .unwrap_err()
                .code,
            ErrorCode::NotFound
        );
    }
}

// ---- チャットからの承認（DEC-20261130-chat-approvals-questions） ----

/// 承認の答えを待つfixtureを起動する。
fn approval_session(tmp: &Path) -> (Arc<Core>, String, Arc<PMutex<Vec<u8>>>) {
    let (c, _) = core(&tmp.join("data"));
    let repo = repo(tmp);
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "承認", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let exe = tmp.join("claude");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude-approval.sh"),
        &exe,
    )
    .unwrap();
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let plan = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let run = c
        .session_launch("req-ap", plan["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(wait_until(15, || text(&out).contains("MODE[permission]")
        && run_row(&c, &run)["activityState"] == "working"));
    (c, run, out)
}

/// fixtureに承認要求を出させ、画面に出るのを待つ。
fn ask_approval(c: &Arc<Core>, run: &str, cmd: &str) -> Value {
    c.session_input(run, format!("{cmd}\n").as_bytes()).unwrap();
    assert!(
        wait_until(15, || c.approval_pending(run).len() == 1),
        "承認要求が届かない"
    );
    c.approval_pending(run).remove(0)
}

fn answer(c: &Core, run: &str, p: &Value, a: Value) -> crate::error::Result<Value> {
    c.approval_answer(
        run,
        p["id"].as_str().unwrap(),
        serde_json::from_value(a).unwrap(),
    )
}

// ---- スマホの画面（DEC-20261224-phone-remote） ----

/// スマホの口を開いて、待ち受けているポートを返す。
fn open_remote(c: &Core) -> u16 {
    // 空いているポートを1つ調べて使う（設定は決まった番号だけを受ける）
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    c.remote_start(Arc::new(|p: &str| {
        (p == "mobile.html").then(|| (b"<html>".to_vec(), "text/html".to_string()))
    }));
    assert_eq!(c.remote_status().unwrap()["running"], false, "既定はオフ");
    c.update_settings(&json!({ "remotePort": port, "remoteEnabled": true }))
        .unwrap();
    let st = c.remote_status().unwrap();
    assert_eq!(st["running"], true, "{st}");
    port
}

/// スマホと同じ形の要求を送り、応答のJSONを返す（端末の鍵は、Set-Cookie と本文の片方ずつ）。
fn phone_post(
    port: u16,
    path: &str,
    key: Option<&str>,
    body: Value,
) -> (u16, Value, Option<String>) {
    let (code, resp) = crate::adapters::remote::tests::post(port, path, key, &body);
    let (head, text) = resp.split_once("\r\n\r\n").unwrap();
    let key = head
        .lines()
        .find_map(|l| l.strip_prefix("Set-Cookie: yoke_device="))
        .map(|l| l.split(';').next().unwrap().to_string());
    let v: Value = serde_json::from_str(text).unwrap();
    let key = key.map(|c| format!("{c}.{}", v["data"]["key"].as_str().unwrap()));
    (code, v, key)
}

fn phone_call(port: u16, key: &str, method: &str, params: Value) -> Value {
    phone_post(
        port,
        "/api/call",
        Some(key),
        json!({ "method": method, "params": params }),
    )
    .1
}

/// 合言葉を出す → スマホで入れる → Mac で許可する → 鍵を受け取る
fn pair_phone(c: &Core, port: u16, name: &str) -> String {
    let code = c.remote_pair_begin().unwrap()["offer"]["code"]
        .as_str()
        .unwrap()
        .to_lowercase();
    let (_, r, _) = phone_post(
        port,
        "/api/pair",
        None,
        json!({ "code": code, "name": name }),
    );
    let claim = r["data"]["claim"].as_str().unwrap().to_string();
    let ask = c.remote_status().unwrap()["request"].clone();
    assert_eq!(ask["name"], name);
    assert_eq!(
        ask["check"], r["data"]["check"],
        "両方の画面に同じ番号を出す"
    );
    // Mac で押すまでは鍵が出ない
    let (_, r, key) = phone_post(port, "/api/pair/claim", None, json!({ "claim": claim }));
    assert_eq!(
        (r["data"]["registered"].as_bool(), key),
        (Some(false), None)
    );
    c.remote_pair_answer(ask["id"].as_str().unwrap(), true)
        .unwrap();
    phone_post(port, "/api/pair/claim", None, json!({ "claim": claim }))
        .2
        .unwrap()
}

mod agents;
mod approval;
mod assistant;
mod automations;
mod chat;
mod cli_library;
mod cli_projects;
mod cli_screen;
mod cli_sessions;
mod context;
mod continuation;
mod execution_runs;
mod executions;
mod files;
mod git_operations;
mod knowledge;
mod playbooks;
mod projects;
mod proposals;
mod recovery;
mod remote;
mod sessions;
mod tasks;
mod tools;
mod worktrees;
