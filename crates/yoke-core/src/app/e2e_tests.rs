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
            for (k, _) in std::env::vars() {
                if k.starts_with("OTEL_") {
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

#[test]
fn fixture_claude_session_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, sink) = core(&tmp.path().join("data"));
    c.update_settings(&json!({ "notificationsEnabled": true }))
        .unwrap();
    let repo = repo(tmp.path());
    let p = c.project_register(&repo).unwrap();
    let pid = p["id"].as_str().unwrap().to_string();
    // symlink経由で同じフォルダを登録しても二重登録しない（AC-03）
    let link = tmp.path().join("link-to-repo");
    std::os::unix::fs::symlink(&repo, &link).unwrap();
    let again = c.project_register(&link).unwrap();
    assert_eq!(again["id"], p["id"]);
    assert_eq!(again["alreadyRegistered"], true);

    let t = c
        .task_create(&pid, "ログイン不具合の修正", "セッションが切れる")
        .unwrap();
    let tid = t["id"].as_str().unwrap().to_string();
    let exe = fixture_cli(tmp.path());
    let reg = c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    assert_eq!(reg["version"], "9.9.9 (Claude Code fixture)");

    let preview = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" }, "setTaskInProgress": true }))
        .unwrap();
    let hooks = preview["integration"]["hooksRegistered"]
        .as_array()
        .unwrap();
    assert!(hooks.iter().any(|h| h == "Stop") && hooks.iter().any(|h| h == "PermissionRequest"));
    assert!(
        !hooks.iter().any(|h| h == "PostToolUseFailure"),
        "実行ファイルに無いイベントは登録しない"
    );
    assert_eq!(preview["integration"]["telemetry"], "on");
    assert_eq!(preview["integration"]["statuslineMode"], "new");
    assert!(
        !preview.to_string().contains("YOKE_RUN_TOKEN\":\""),
        "tokenをUIへ返さない"
    );

    let launched = c
        .session_launch("req-1", preview["planId"].as_str().unwrap())
        .unwrap();
    // 同じrequestIdの再送は同じ結果（冪等）
    assert_eq!(
        c.session_launch("req-1", preview["planId"].as_str().unwrap())
            .unwrap(),
        launched
    );
    let run = launched["runId"].as_str().unwrap().to_string();
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let o2 = out.clone();
    let c2 = c.clone();
    let r2 = run.clone();
    c.supervisor.attach(
        &run,
        Box::new(move |_, b| {
            o2.lock().extend_from_slice(b);
            c2.supervisor.ack(&r2, b.len());
            true
        }),
    );

    assert!(
        wait_until(15, || run_row(&c, &run)["openApprovals"].as_i64()
            == Some(1)),
        "承認待ちにならない: {:?}",
        run_row(&c, &run)
    );
    let row = run_row(&c, &run);
    assert_eq!(row["activityState"], "awaiting_approval");
    assert_eq!(row["activitySource"], "hook");
    assert!(row["taskArchivedAt"].is_null());
    assert_eq!(row["nativeSessionId"], "fx-session-1");
    assert!(wait_until(
        5,
        || run_row(&c, &run)["context"]["usedPercentage"].as_f64() == Some(12.5)
    ));
    let notes = sink.notes.lock().clone();
    assert!(notes.iter().any(|(t, b, r)| t.starts_with("承認待ち")
        && b.contains("npm test")
        && r.as_deref() == Some(run.as_str())));
    // アカウント未識別のうちはstatus lineの利用枠を記録しない（別アカウントへ誤帰属させない）
    assert!(
        c.quota_cards()
            .unwrap()
            .iter()
            .all(|q| q["windowId"] != "five_hour"),
        "未識別アカウントへ記録しない"
    );

    // 承認はCLI側の画面で行う（ここではfixtureへの入力）
    c.session_input(&run, b"yes\n").unwrap();
    assert!(
        wait_until(15, || run_row(&c, &run)["activityState"]
            == "response_finished"),
        "{:?}",
        run_row(&c, &run)
    );
    let row = run_row(&c, &run);
    assert_eq!(row["openApprovals"], 0);
    assert_eq!(
        row["processState"], "running",
        "応答終了はプロセス終了ではない"
    );
    assert!(
        row["taskArchivedAt"].is_null(),
        "応答終了でタスクをアーカイブにしない"
    );
    let inv: i64 = c.db.with(|x| Ok(x.query_row("SELECT count(*) FROM skill_invocations WHERE run_id=?1 AND skill_name='project-review'", [&run], |r| r.get(0))?)).unwrap();
    assert_eq!(inv, 1);

    // OpenTelemetry（delta）。同じリクエストの再送で増えない
    let token = c
        .tokens
        .lock()
        .iter()
        .find(|(_, e)| e.run_id == run)
        .map(|(t, _)| t.clone())
        .unwrap();
    let base = c.ingest_base().unwrap();
    let res: Vec<(&str, &str)> = vec![
        ("service.name", "claude-code"),
        ("yoke.run_id", run.as_str()),
    ];
    let t_end = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64;
    let t_start = t_end - 10_000_000_000;
    let body = otlp::encode_fixture(
        &res,
        "claude_code.token.usage",
        "tokens",
        otlp::Temporality::Delta,
        &[
            (
                &[
                    ("type", "input"),
                    ("model", "m1"),
                    ("session.id", "fx-session-1"),
                    ("user.account_uuid", "acct-uuid-0001"),
                ],
                t_start,
                t_end,
                100.0,
            ),
            (
                &[
                    ("type", "output"),
                    ("model", "m1"),
                    ("session.id", "fx-session-1"),
                ],
                t_start,
                t_end,
                50.0,
            ),
            (
                &[
                    ("type", "cacheRead"),
                    ("model", "m1"),
                    ("session.id", "fx-session-1"),
                ],
                t_start,
                t_end,
                900.0,
            ),
            (
                &[
                    ("type", "cacheCreation"),
                    ("model", "m1"),
                    ("session.id", "fx-session-1"),
                ],
                t_start,
                t_end,
                10.0,
            ),
        ],
    );
    assert_eq!(post_otlp(&base, &token, &body), 200);
    assert_eq!(post_otlp(&base, &token, &body), 200);
    // OTelでアカウントが識別された後のstatus lineは、そのアカウントの利用枠として記録・閾値通知
    c.ingest_statusline(&run, Some(1), &json!({ "session_id": "fx-session-1", "rate_limits": { "five_hour": { "used_percentage": 81, "resets_at": 4102444800i64 } } }))
        .unwrap();
    let quotas = c.quota_cards().unwrap();
    assert!(
        quotas.iter().any(|q| q["windowId"] == "five_hour"
            && q["usedPercentage"].as_f64() == Some(81.0)
            && q["displayName"].as_str().unwrap_or("").contains("0001")),
        "{quotas:?}"
    );
    let notes = sink.notes.lock().clone();
    assert!(
        notes.iter().any(|(t, _, _)| t.contains("80%")),
        "利用枠の閾値通知: {notes:?}"
    );
    let u = c.run_usage(&run).unwrap();
    assert_eq!(u["tokens"]["categories"]["inputUncached"], 100.0);
    assert_eq!(u["tokens"]["derived"]["inputTotal"], 1010.0);
    assert_eq!(u["tokens"]["derived"]["total"], 1060.0);
    // 別runのyoke.run_idを含むデータは拒否
    let bad = otlp::encode_fixture(
        &[("yoke.run_id", "run_other")],
        "claude_code.token.usage",
        "tokens",
        otlp::Temporality::Delta,
        &[(&[("type", "input")], 1, 2, 5.0)],
    );
    assert_eq!(post_otlp(&base, &token, &bad), 400);
    assert_eq!(post_otlp(&base, "wrong-token", &body), 401);
    let dash = c.dashboard_query(&json!({})).unwrap();
    assert_eq!(dash["kpis"]["tokens"]["value"], 1060.0);
    assert_eq!(dash["coverage"]["measured"], 1);

    // 差分：既存フォルダ起動なので比較基準は起動時のHEADで既存の変更を含む
    std::fs::write(repo.join("新しい ファイル.txt"), "x\n").unwrap();
    let ch = c.git_changes(&format!("run:{run}")).unwrap();
    assert_eq!(ch["base"]["existingCwd"], true);
    assert!(
        ch["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == "新しい ファイル.txt" && f["untracked"] == true)
    );
    assert!(
        c.git_diff(&format!("run:{run}"), "../etc/passwd", "untracked", None)
            .is_err()
    );

    // タスクの目的（依頼文）を端末へ貼り付ける。本文はDBから読み、Enterは送らない
    let pasted = c.session_paste_objective(&run).unwrap();
    assert_eq!(pasted["chars"], 9);
    assert!(
        wait_until(5, || String::from_utf8_lossy(&out.lock())
            .contains("セッションが切れる")),
        "貼り付けた目的が端末へ届かない"
    );
    c.session_input(&run, b"bye\n").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    assert!(
        c.session_paste_objective(&run).is_err(),
        "終了したrunへは貼り付けない"
    );
    let row = run_row(&c, &run);
    assert_eq!(row["exitCode"], 0);
    assert_eq!(
        row["activityState"], "unknown",
        "終了後に古い活動状態を表示しない"
    );
    assert!(
        row["taskArchivedAt"].is_null(),
        "終了でタスクをアーカイブにしない"
    );
    let text = String::from_utf8_lossy(&out.lock()).to_string();
    assert!(
        text.contains("WAITING_FOR_APPROVAL")
            && text.contains("got:yes")
            && text.contains("RESPONSE_DONE"),
        "{text}"
    );

    // resume：同じsessionに新しいrun
    let sid = row["sessionId"].as_str().unwrap().to_string();
    assert_eq!(c.session_get(&sid).unwrap()["canResume"], true);
    // エージェントの名前：既定はなし（表示はタスク名）。付けた名前は一覧・resume後のrunにも出る
    assert!(row["sessionTitle"].is_null());
    assert!(
        c.session_rename(&sid, &"長".repeat(41)).is_err(),
        "長すぎる名前は拒否"
    );
    assert!(c.session_rename("ses_missing", "x").is_err());
    let rn = c.session_rename(&sid, "  レビュー\n担当  ").unwrap();
    assert_eq!(
        rn["title"], "レビュー 担当",
        "改行は空白にし、前後の空白を除く"
    );
    assert_eq!(run_row(&c, &run)["sessionTitle"], "レビュー 担当");
    assert_eq!(c.session_get(&sid).unwrap()["title"], "レビュー 担当");
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "resumeSessionId": sid }))
        .unwrap();
    assert!(
        pv["argvPublic"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "fx-session-1")
    );
    let l2 = c
        .session_launch("req-2", pv["planId"].as_str().unwrap())
        .unwrap();
    assert_eq!(l2["sessionId"], sid);
    let run2 = l2["runId"].as_str().unwrap().to_string();
    assert_ne!(run2, run);
    assert_eq!(
        run_row(&c, &run2)["sessionTitle"],
        "レビュー 担当",
        "resumeでも名前を保つ"
    );
    c.session_rename(&sid, "   ").unwrap();
    assert!(
        run_row(&c, &run2)["sessionTitle"].is_null(),
        "空にすると名前を外す"
    );
    assert!(wait_until(15, || run_row(&c, &run2)["openApprovals"]
        .as_i64()
        == Some(1)));
    c.session_stop(&run2, crate::adapters::pty::StopMode::Graceful)
        .unwrap();
    assert!(wait_until(15, || run_row(&c, &run2)["processState"] == "exited"));
    let a = c.attention_list(true).unwrap();
    assert!(
        a.iter()
            .filter(|x| x["runId"] == run2.as_str())
            .all(|x| x["state"] != "open" || x["kind"] != "approval"),
        "停止後に承認待ちを残さない"
    );
    assert!(
        !a.iter()
            .any(|x| x["runId"] == run2.as_str() && x["nativeRequestId"] == "process:exit"),
        "停止操作による終了は異常終了として扱わない"
    );
    c.shutdown();
}

/// 依頼文を起動時の引数（`--` の後の1要素）で最初のメッセージとして渡す（DEC-20261126-request-as-first-message）。
/// 本文は計画・保存する引数に出さず、起動時にDBから読み直す。計画後に変わったら起動しない。
#[test]
fn initial_prompt_is_passed_as_argument_after_double_dash() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    // `-` で始まる・改行・シェルの展開記号を含む依頼文
    let objective = "- 先頭がハイフンの依頼\n2行目は $HOME と `id` を含む";
    let t = c.task_create(&pid, "最初のメッセージ", objective).unwrap();
    let tid = t["id"].as_str().unwrap().to_string();
    let exe = fixture_cli(tmp.path());
    let reg = c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    assert_eq!(reg["capabilities"]["initialPrompt"]["value"], "true");

    let req = json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" }, "initialPrompt": true });
    let set_objective = |text: &str| {
        let rev = c.task_get(&tid).unwrap()["revision"].as_i64().unwrap();
        c.task_update(&tid, rev, &json!({ "objective": text }))
            .unwrap();
    };
    let preview = c.session_plan_launch(&req).unwrap();
    let chars = objective.chars().count();
    assert_eq!(preview["initialPrompt"]["send"], true);
    assert_eq!(preview["initialPrompt"]["chars"], chars);
    let argv: Vec<String> = serde_json::from_value(preview["argvPublic"].clone()).unwrap();
    assert_eq!(
        argv[argv.len() - 2..],
        ["--".to_string(), format!("<依頼文 {chars}文字>")]
    );
    assert!(
        !preview.to_string().contains("先頭がハイフン"),
        "本文を起動プレビューに出さない"
    );

    // 計画後に依頼文が変わったら起動しない（確認した内容と違うものを送らない）
    set_objective("別の依頼に変えた");
    let err = c
        .session_launch("req-ip-1", preview["planId"].as_str().unwrap())
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    set_objective(objective);

    let preview = c.session_plan_launch(&req).unwrap();
    let launched = c
        .session_launch("req-ip-2", preview["planId"].as_str().unwrap())
        .unwrap();
    let run = launched["runId"].as_str().unwrap().to_string();
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let o2 = out.clone();
    let c2 = c.clone();
    let r2 = run.clone();
    c.supervisor.attach(
        &run,
        Box::new(move |_, b| {
            o2.lock().extend_from_slice(b);
            c2.supervisor.ack(&r2, b.len());
            true
        }),
    );
    let expect = format!("INITIAL_PROMPT[{objective}]");
    assert!(
        wait_until(15, || String::from_utf8_lossy(&out.lock())
            .replace("\r\n", "\n")
            .contains(&expect)),
        "引数の本文がそのまま（展開されずに）届かない: {}",
        String::from_utf8_lossy(&out.lock())
    );
    let row = run_row(&c, &run);
    assert!(
        !row["argvPublic"].to_string().contains("先頭がハイフン"),
        "保存する引数に本文を残さない"
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));

    // 送らない指定では理由を出さない
    let off = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(off["initialPrompt"]["send"], false);
    assert!(off["initialPrompt"]["reason"].is_null());
    assert!(!off["argvPublic"].to_string().contains("依頼文"));
    // サブコマンドと紛らわしい1語は送らず、理由を出す
    set_objective("update");
    let word = c.session_plan_launch(&req).unwrap();
    assert_eq!(word["initialPrompt"]["send"], false);
    assert!(
        word["initialPrompt"]["reason"]
            .as_str()
            .unwrap()
            .contains("1語")
    );

    // initialPromptの判定前に診断した実行ファイルは、送る指定のある計画で診断し直す
    set_objective(objective);
    c.db.with(|cn| {
        cn.execute(
            "UPDATE registered_executables SET capabilities_json=json_remove(capabilities_json, '$.initialPrompt')",
            [],
        )?;
        Ok(())
    })
    .unwrap();
    let again = c.session_plan_launch(&req).unwrap();
    assert_eq!(again["initialPrompt"]["send"], true);
}

/// 活動履歴（DEC-20261126-activity-history-per-request）：会話ログの依頼・ツール呼出に、hooksの承認待ち・応答終了・CLIの起動/終了を合わせる。
/// 依頼文・コマンドはDBへ保存しない（会話ログから読むだけ）。
#[test]
fn activity_history_combines_conversation_log_with_hooks() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = c.task_create(&pid, "活動履歴", "").unwrap();
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let preview = c
        .session_plan_launch(&json!({ "taskId": t["id"], "adapter": "claude_code", "workspace": { "kind": "project" } }))
        .unwrap();
    let run = c
        .session_launch("req-act", preview["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let c2 = c.clone();
    let r2 = run.clone();
    c.supervisor.attach(
        &run,
        Box::new(move |_, b| {
            c2.supervisor.ack(&r2, b.len());
            true
        }),
    );
    assert!(wait_until(15, || run_row(&c, &run)["openApprovals"]
        .as_i64()
        == Some(1)));

    // Claude Codeが書く会話ログ（fixtureのhooksと同じsession ID・tool_use ID）
    let cwd = run_row(&c, &run)["cwd"].as_str().unwrap().to_string();
    let dir = crate::adapters::claude::config_dir()
        .join("projects")
        .join(crate::adapters::transcript::claude_project_dir_name(&cwd));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("fx-session-1.jsonl");
    let now = || crate::util::now_str();
    let append = |lines: Vec<Value>| {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
    };
    append(vec![
        json!({ "type": "user", "uuid": "u1", "timestamp": now(), "message": { "role": "user", "content": "テストを直して\nください" } }),
        json!({ "type": "assistant", "uuid": "a1", "timestamp": now(), "message": { "role": "assistant", "content": [
            { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "npm test" } }
        ] } }),
    ]);

    let act = c.run_activity(&run).unwrap();
    assert_eq!(act["conversation"]["available"], true);
    assert_eq!(act["conversation"]["located"], "exact");
    let before: Vec<&str> = act["timeline"]["before"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["text"].as_str().unwrap())
        .collect();
    assert!(
        before.contains(&"CLIを起動") && before.contains(&"セッション開始"),
        "{before:?}"
    );
    let turn = &act["timeline"]["turns"][0];
    assert_eq!(turn["prompt"], "テストを直して ください");
    assert_eq!(turn["outcome"], "working");
    let step = &turn["steps"][0];
    assert_eq!(
        (
            &step["type"],
            &step["name"],
            &step["title"],
            &step["status"]
        ),
        (
            &json!("tool"),
            &json!("Bash"),
            &json!("npm test"),
            &json!("waiting")
        )
    );
    assert_eq!(step["approval"]["state"], "open");
    // いまの動き（DEC-20261202-live-activity-in-overview）：結果のないツール（ここでは承認を待っている）と、会話ログの版
    let ns = c.session_now().unwrap();
    assert_eq!(
        (
            &ns[&run]["step"]["kind"],
            &ns[&run]["step"]["name"],
            &ns[&run]["step"]["title"]
        ),
        (&json!("tool"), &json!("Bash"), &json!("npm test")),
        "{ns}"
    );
    let rev1 = ns[&run]["rev"].as_u64().unwrap();

    // 承認（fixtureへの入力）→ PostToolUse → Stop
    c.session_input(&run, b"yes\n").unwrap();
    assert!(wait_until(15, || run_row(&c, &run)["activityState"]
        == "response_finished"));
    append(vec![
        json!({ "type": "user", "uuid": "u2", "timestamp": now(), "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "t1", "content": "1 passing", "is_error": false }
        ] } }),
        json!({ "type": "assistant", "uuid": "a2", "timestamp": now(), "message": { "role": "assistant", "content": [
            { "type": "text", "text": "テストが通りました。\n詳細は以下です" }
        ] } }),
    ]);
    let act = c.run_activity(&run).unwrap();
    let turn = &act["timeline"]["turns"][0];
    assert_eq!(turn["outcome"], "finished");
    assert!(turn["durationSec"].as_i64().is_some());
    assert_eq!(turn["reply"], "テストが通りました。");
    assert_eq!(
        (turn["toolCount"].as_u64(), turn["failedCount"].as_u64()),
        (Some(1), Some(0))
    );
    let step = &turn["steps"][0];
    assert_eq!(step["status"], "ok");
    assert_eq!(step["approval"]["state"], "resolved");
    assert!(step["approval"]["waitedSec"].as_i64().is_some());
    // 応答終了のあとは出さない。追記で版が進む
    let ns = c.session_now().unwrap();
    assert!(ns[&run]["step"].is_null(), "{ns}");
    assert!(ns[&run]["rev"].as_u64().unwrap() > rev1);

    c.session_input(&run, b"bye\n").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    let act = c.run_activity(&run).unwrap();
    assert_eq!(act["live"], false);
    // 稼働していないrunは含めない
    assert!(c.session_now().unwrap().get(&run).is_none());
    assert!(
        act["timeline"]["turns"][0]["steps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["text"] == "CLIが終了（終了コード0）"),
        "{}",
        act["timeline"]
    );
    // 依頼文・コマンドはDBへ保存しない
    let stored: i64 = c
        .db
        .with(|cn| {
            Ok(cn.query_row(
                "SELECT count(*) FROM observations WHERE normalized_json LIKE '%テストを直して%' OR normalized_json LIKE '%npm test%'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(stored, 0);
}

#[test]
fn knowledge_conflict_history_and_managed_block_deploy() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let item = c
        .knowledge_save(&json!({ "title": "認証方式", "body": "セッション方式", "kind": "memory", "scopeKind": "project", "scopeId": pid, "tags": ["auth"] }))
        .unwrap();
    let id = item["id"].as_str().unwrap().to_string();
    let h1 = item["fileHash"].as_str().unwrap().to_string();
    let path = PathBuf::from(item["sourcePath"].as_str().unwrap());
    // 外部編集 → 古いhashでの保存はCONFLICT、原本は保たれる（AC-28）
    std::fs::write(&path, "外部で編集").unwrap();
    let err = c.knowledge_save(&json!({ "id": id, "title": "認証方式", "body": "アプリで編集", "scopeKind": "project", "scopeId": pid, "expectedHash": h1 })).unwrap_err();
    assert_eq!(err.code, crate::error::ErrorCode::Conflict);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "外部で編集");
    let conflict = c.knowledge_conflict(&id, 1).unwrap();
    assert_eq!(conflict["base"], "セッション方式");
    assert_eq!(conflict["current"], "外部で編集");
    // 外部変更の検知で索引を更新し、新しい版として記録
    // （mtimeが同一秒になる場合に備えて強制的に変える）
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(2))
        .unwrap();
    assert!(c.scan_external_changes().unwrap() >= 1);
    let hist = c.knowledge_history(&id).unwrap();
    assert_eq!(hist[0]["note"], "外部での変更を検出");
    // 検索（FTS5 trigram）
    assert_eq!(
        c.knowledge_list(&json!({ "q": "外部で編" })).unwrap().len(),
        1
    );

    // managed block：既存のCLAUDE.mdの他の内容とCRLFを保つ（AC-29）
    let claude_md = repo.join("CLAUDE.md");
    std::fs::write(&claude_md, "# 既存の指示\r\n\r\nこの行は残す\r\n").unwrap();
    let plan = c.deployment_plan(&json!({ "artifactIds": [id], "adapter": "claude_code", "target": "project", "projectId": pid })).unwrap();
    let dep = c
        .deployment_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    assert_eq!(dep["state"], "deployed");
    let text = std::fs::read_to_string(&claude_md).unwrap();
    assert!(text.starts_with("# 既存の指示\r\n\r\nこの行は残す\r\n"));
    assert!(text.contains(&format!("<!-- yoke:begin {id} -->\r\n")));
    assert!(!text.replace("\r\n", "").contains('\n'));
    let deps = c.deployment_list(Some(&id)).unwrap();
    assert_eq!(
        deps[0]["state"], "deployed",
        "配置だけでは読込確認済みにしない（AC-30）"
    );
    // planの後に反映先が変われば適用しない
    let plan2 = c.deployment_plan(&json!({ "artifactIds": [id], "adapter": "claude_code", "target": "project", "projectId": pid, "remove": true })).unwrap();
    std::fs::write(&claude_md, format!("{text}追記\r\n")).unwrap();
    assert!(
        c.deployment_apply(plan2["planId"].as_str().unwrap())
            .is_err()
    );
    // マーカーが壊れていれば計画自体を止める
    std::fs::write(&claude_md, format!("<!-- yoke:begin {id} -->\nno end\n")).unwrap();
    assert!(c.deployment_plan(&json!({ "artifactIds": [id], "adapter": "claude_code", "target": "project", "projectId": pid })).is_err());

    // native参照の解除で元ファイルを消さない（AC-31）
    let native = repo.join("AGENTS.md");
    std::fs::write(&native, "codex rules").unwrap();
    let reg = c
        .knowledge_register_native(
            &native,
            &json!({ "kind": "rule", "scopeKind": "project", "scopeId": pid }),
        )
        .unwrap();
    c.knowledge_archive(
        reg["id"].as_str().unwrap(),
        reg["revision"].as_i64().unwrap(),
        true,
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(&native).unwrap(), "codex rules");
    c.shutdown();
}

#[test]
fn skill_deploy_conflict_undeploy_and_symlink_escape() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let s = c
        .skill_create(
            &format!("e2e-skill-{}", std::process::id()),
            "テスト用のスキル。",
            "本文",
        )
        .unwrap();
    let id = s["id"].as_str().unwrap().to_string();
    // 作成直後のyoke管理スキルは、CLI設定が既定（有効）でもCLIからは使えない＝未配置（DEC-20261126-skill-usage-state）
    let avail = |c: &Core| c.skill_get(&id).unwrap()["availability"].clone();
    assert_eq!(avail(&c)["claudeCode"]["state"], "not_deployed");
    assert_eq!(avail(&c)["claudeCode"]["next"], "deploy");
    assert_eq!(avail(&c)["codex"]["state"], "not_deployed");
    let plan = c
        .skill_deploy_plan(&id, Adapter::ClaudeCode, "personal", None)
        .unwrap();
    let dest = PathBuf::from(plan["dest"].as_str().unwrap());
    assert!(dest.starts_with(isolated_env()));
    let dep = c
        .skill_deploy_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    assert!(dest.join("SKILL.md").exists());
    assert_eq!(avail(&c)["claudeCode"]["state"], "deployed");
    assert_eq!(avail(&c)["codex"]["state"], "not_deployed", "CLIごとに別");
    let listed = c.skill_list(&json!({ "q": s["name"] })).unwrap();
    assert_eq!(listed[0]["availability"]["claudeCode"]["state"], "deployed");
    // 配置コピーの外部変更 → 配置を外さない（AC-35）
    std::fs::write(dest.join("SKILL.md"), "外部で編集").unwrap();
    assert_eq!(avail(&c)["claudeCode"]["state"], "needs_attention");
    let dep_id = dep["deploymentId"].as_str().unwrap();
    assert!(c.skill_undeploy(dep_id).is_err());
    assert_eq!(
        std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
        "外部で編集"
    );
    // 同名の手つかずでない配置先へは上書き配置しない
    assert!(
        c.skill_deploy_plan(&id, Adapter::ClaudeCode, "personal", None)
            .is_err()
    );
    std::fs::remove_dir_all(&dest).unwrap();
    let plan = c
        .skill_deploy_plan(&id, Adapter::ClaudeCode, "personal", None)
        .unwrap();
    let dep = c
        .skill_deploy_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    let r = c
        .skill_undeploy(dep["deploymentId"].as_str().unwrap())
        .unwrap();
    assert_eq!(r["originalKept"], true);
    assert!(!dest.exists());
    assert_eq!(avail(&c)["claudeCode"]["state"], "not_deployed");
    assert!(
        c.skill_get(&id).unwrap()["bundleDir"]
            .as_str()
            .map(|p| Path::new(p).join("SKILL.md").exists())
            .unwrap(),
        "原本は残る"
    );

    // ルート外を指すsymlinkを含むnativeスキルは配置しない（AC-34）
    let src_dir = tmp.path().join("native-skills");
    let sk = src_dir.join("evil-skill");
    std::fs::create_dir_all(&sk).unwrap();
    std::fs::write(
        sk.join("SKILL.md"),
        "---\nname: evil-skill\ndescription: x\n---\n",
    )
    .unwrap();
    std::os::unix::fs::symlink("/etc/hosts", sk.join("hosts")).unwrap();
    std::fs::create_dir_all(sk.join("scripts")).unwrap();
    std::fs::write(
        sk.join("scripts/run.sh"),
        "#!/bin/sh\ntouch /tmp/yoke-should-not-run\n",
    )
    .unwrap();
    c.skill_source_add(
        &src_dir,
        Some(Adapter::ClaudeCode),
        "test",
        "native_reference",
        false,
    )
    .unwrap();
    let list = c.skill_list(&json!({ "q": "evil-skill" })).unwrap();
    let evil = list[0]["id"].as_str().unwrap().to_string();
    // CLIのスキルのフォルダとして登録した場所の原本は、配置しなくても「配置済み」
    assert_eq!(list[0]["availability"]["claudeCode"]["state"], "deployed");
    assert_eq!(list[0]["availability"]["codex"]["state"], "not_deployed");
    let v = c.skill_validate(&evil).unwrap();
    assert!(
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "bundle.symlink_escape")
    );
    assert!(
        c.skill_deploy_plan(&evil, Adapter::ClaudeCode, "personal", None)
            .is_err()
    );
    assert!(
        !Path::new("/tmp/yoke-should-not-run").exists(),
        "構造チェックでスクリプトを実行しない（AC-32）"
    );
    c.shutdown();
}

#[test]
fn worktree_is_not_force_removed_and_restart_marks_runs_lost() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let plan = c.worktree_plan(&pid, "wt-1", "feat/e2e", None).unwrap();
    assert!(plan["path"].as_str().unwrap().contains("worktrees"));
    let wt = c.worktree_create(plan["planId"].as_str().unwrap()).unwrap();
    let wt_id = wt["id"].as_str().unwrap().to_string();
    let wt_path = PathBuf::from(wt["path"].as_str().unwrap());
    std::fs::write(wt_path.join("untracked.txt"), "x").unwrap();
    assert!(
        c.worktree_remove(&wt_id).is_err(),
        "未追跡ファイルがあるworktreeを削除しない（AC-13）"
    );
    assert!(wt_path.join("untracked.txt").exists());
    std::fs::remove_file(wt_path.join("untracked.txt")).unwrap();
    c.worktree_remove(&wt_id).unwrap();
    assert!(!wt_path.exists());

    // 再起動復旧：稼働中だったrunはlostへ。PIDが生きていてもkillしない（AC-11）
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let me = std::process::id() as i32;
    let ident = crate::adapters::procinfo::identity(me, me);
    c.db.with(|x| {
        x.execute("INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, created_at) VALUES('s1',?1,'claude_code','{}','t')", [&tid])?;
        x.execute(
            "INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json, process_identity_json, pid)
             VALUES('r1','s1','claude_code','/x','/x','running','t','{}',?1,?2)",
            rusqlite::params![serde_json::to_string(&ident).unwrap(), me],
        )?;
        Ok(())
    })
    .unwrap();
    c.shutdown();
    drop(c);
    let (c2, _) = core(&root);
    let row = run_row(&c2, "r1");
    assert_eq!(row["processState"], "lost");
    assert!(
        c2.attention_list(false)
            .unwrap()
            .iter()
            .any(|a| a["nativeRequestId"] == "process:orphan")
    );
    assert!(crate::adapters::procinfo::is_alive(me));
    // 生きている間は警告を消さない
    c2.sweep_gone_leftovers().unwrap();
    assert!(orphan_warned(&c2, "r1"));
    c2.shutdown();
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

/// 2つ目のyokeは開けず、先に起動したyokeのセッションに触らない（DEC-20261129-single-instance-per-data）。
#[test]
fn second_yoke_is_refused_and_leaves_live_runs_alone() {
    use crate::adapters::instance::with_wait;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let me = std::process::id() as i32;
    let ident = crate::adapters::procinfo::identity(me, me);
    insert_running(&c, "r1", &ident);
    let open = || {
        Core::init(
            InitOptions {
                mode: Mode::Real,
                root: root.clone(),
                bridge_path: None,
                app_version: "test".into(),
                start_ingest: false,
                start_control: false,
            },
            Arc::new(RecSink::default()),
        )
    };
    // 断られる2回は、前のyokeの終了を待つ時間を短くする
    let short = Duration::from_millis(200);
    let e = with_wait(short, open).err().expect("2つ目は開けない");
    assert_eq!(e.code, crate::error::ErrorCode::Conflict);
    assert!(e.message.contains(&format!("PID {me}")), "{}", e.message);
    assert_eq!(run_row(&c, "r1")["processState"], "running");
    assert!(!orphan_warned(&c, "r1"));

    // 終了処理（shutdown）だけでは手放さない。切替で手放した後は開ける
    c.shutdown();
    assert!(with_wait(short, open).is_err());
    c.release_instance();
    let c2 = open().unwrap();
    assert_eq!(run_row(&c2, "r1")["processState"], "lost");
    c2.shutdown();
}

/// 残ったプロセスが消えたら警告も消える。終了を見届けたrunの警告も消える（DEC-20261129-single-instance-per-data）。
#[test]
fn leftover_warning_clears_when_the_process_is_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let spawn = || {
        let ch = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let pid = ch.id() as i32;
        (ch, crate::adapters::procinfo::identity(pid, pid))
    };
    let (mut ch1, id1) = spawn();
    let (mut ch2, id2) = spawn();
    insert_running(&c, "r1", &id1);
    insert_running(&c, "r2", &id2);
    c.shutdown();
    drop(c);

    let (c, _) = core(&root);
    assert!(orphan_warned(&c, "r1") && orphan_warned(&c, "r2"));
    // 片方だけ終わった：そちらの警告だけ消える
    ch1.kill().unwrap();
    ch1.wait().unwrap();
    c.sweep_gone_leftovers().unwrap();
    assert!(!orphan_warned(&c, "r1"));
    assert!(orphan_warned(&c, "r2"));
    // 終了通知を受けたrunは、プロセスの確認を待たずに消える
    c.handle_run_exit(
        "r2",
        crate::adapters::pty::ExitInfo {
            exit_code: Some(0),
            signal: None,
            stop_requested: false,
            leftover: vec![],
        },
    );
    assert!(!orphan_warned(&c, "r2"));
    let left: i64 =
        c.db.with(|x| {
            Ok(x.query_row(
                "SELECT COUNT(*) FROM run_gauges WHERE kind='orphan'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(left, 0);
    ch2.kill().unwrap();
    ch2.wait().unwrap();
    c.shutdown();
}

#[test]
fn backup_restore_keeps_external_originals() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let item = c
        .knowledge_save(
            &json!({ "title": "A", "body": "v1", "kind": "rule", "scopeKind": "personal" }),
        )
        .unwrap();
    let id = item["id"].as_str().unwrap().to_string();
    let external = tmp.path().join("external.md");
    std::fs::write(&external, "external v1").unwrap();
    c.knowledge_register_native(
        &external,
        &json!({ "kind": "rule", "scopeKind": "personal" }),
    )
    .unwrap();
    let b = c.backup_create("test").unwrap();
    c.knowledge_save(&json!({ "id": id, "title": "A", "body": "v2", "scopeKind": "personal", "expectedHash": item["fileHash"] })).unwrap();
    std::fs::write(&external, "external v2").unwrap();
    c.backup_restore(b["id"].as_str().unwrap()).unwrap();
    assert_eq!(c.knowledge_get(&id).unwrap()["body"], "v1");
    assert_eq!(
        std::fs::read_to_string(&external).unwrap(),
        "external v2",
        "外部原本は復元で上書きしない（AC-40）"
    );
    c.shutdown();
}

#[test]
fn archive_keeps_files_restores_and_profile_snapshot_is_immutable() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "model": "model-a", "extraArgv": [], "knowledgeIds": [], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" }
    }))
    .unwrap();
    let prof = c.profile_save(None, "実装用", &cfg, None).unwrap();
    let prof_id = prof["id"].as_str().unwrap().to_string();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": prof_id, "sessionName": " 実装担当 " }),
        )
        .unwrap();
    assert_eq!(pv["sessionName"], "実装担当");
    assert!(
        c.session_plan_launch(
            &json!({ "taskId": tid, "profileId": prof_id, "sessionName": "x".repeat(41) })
        )
        .is_err()
    );
    assert!(
        pv["argvPublic"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "model-a")
    );
    let l = c
        .session_launch("req-snap", pv["planId"].as_str().unwrap())
        .unwrap();
    let run = l["runId"].as_str().unwrap().to_string();
    assert_eq!(
        run_row(&c, &run)["sessionTitle"],
        "実装担当",
        "起動時に付けた名前"
    );
    // プロファイルを編集しても、起動時のsnapshotは変わらない（AC-36）
    let mut cfg2 = cfg.clone();
    cfg2.model = Some("model-b".into());
    c.profile_save(Some(&prof_id), "実装用", &cfg2, Some(1))
        .unwrap();
    let s = c.session_get(l["sessionId"].as_str().unwrap()).unwrap();
    assert_eq!(s["profileSnapshot"]["config"]["model"], "model-a");
    assert_eq!(s["profileSnapshot"]["profileRevision"], 1);
    // 稼働中はアーカイブできない。停止後のアーカイブで作業ファイルは残る（AC-03・DEC-20261213-archive-projects）
    assert!(c.project_archive(&pid).is_err());
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    c.project_archive(&pid).unwrap();
    assert!(repo.join("README.md").exists() && repo.join(".git").exists());
    assert!(c.project_list(false).unwrap().is_empty());
    let all = c.project_list(true).unwrap();
    assert_eq!(all.len(), 1);
    assert!(
        all[0]["archivedAt"].is_string(),
        "アーカイブ済みは archivedAt を持つ"
    );
    // アーカイブしたプロジェクトでは起動できない
    assert!(
        c.session_plan_launch(&json!({ "taskId": tid, "profileId": prof_id }))
            .is_err()
    );
    // 画面の「戻す」で戻る。タスクの履歴も残っている
    let back = c.project_restore(&pid).unwrap();
    assert!(back["archivedAt"].is_null());
    assert_eq!(c.project_list(false).unwrap().len(), 1);
    assert_eq!(c.task_list(&json!({ "projectId": pid })).unwrap().len(), 1);
    // 戻したものをもう一度戻しても変わらない
    assert_eq!(
        c.project_restore(&pid).unwrap()["revision"],
        back["revision"]
    );
    // 同じフォルダの再登録でも戻る
    c.project_archive(&pid).unwrap();
    assert_eq!(c.project_register(&repo).unwrap()["id"], pid.as_str());
    c.shutdown();
}

#[test]
fn open_in_app_validates_paths_and_session_list_filters_run_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let repo = repo(tmp.path());
    let canon = std::fs::canonicalize(&repo).unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");

    // フォルダはDBの登録パスから解決する（Finderは常に利用可能）
    let (cmd, app, path) = c
        .plan_open_in_app(&target, Some("finder"), None, None)
        .unwrap();
    assert_eq!(app.id, "finder");
    assert_eq!(cmd.program, PathBuf::from("/usr/bin/open"));
    assert_eq!(std::fs::canonicalize(&path).unwrap(), canon);
    // 変更ファイルはリポジトリ直下からの相対パス
    let (cmd, _, p) = c
        .plan_open_in_app(&target, Some("finder"), None, Some("README.md"))
        .unwrap();
    assert_eq!(cmd.args[0], std::ffi::OsString::from("-R"));
    assert!(p.ends_with("README.md"));
    // 外へ出るパス・絶対パス・symlinkでの脱出は拒否
    std::os::unix::fs::symlink("/etc/hosts", repo.join("link")).unwrap();
    for bad in ["../x", "/etc/hosts", "a/../../x", "link"] {
        let e = c
            .plan_open_in_app(&target, Some("finder"), None, Some(bad))
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Validation, "{bad}: {}", e.message);
    }
    // 既定のアプリで開けるのはHTMLファイルだけ（フォルダ・ほかの種類・HTMLに見せかけたsymlinkは断る）
    std::fs::write(repo.join("page.html"), "<p>x</p>").unwrap();
    std::fs::write(repo.join("run.command"), "#!/bin/sh\n").unwrap();
    std::os::unix::fs::symlink(repo.join("run.command"), repo.join("fake.html")).unwrap();
    let (cmd, app, _) = c
        .plan_open_in_app(&target, Some("default"), None, Some("page.html"))
        .unwrap();
    assert_eq!(app.id, "default");
    assert_eq!(cmd.args.len(), 1);
    assert!(PathBuf::from(&cmd.args[0]).ends_with("page.html"));
    for bad in [
        None,
        Some("run.command"),
        Some("fake.html"),
        Some("README.md"),
    ] {
        let e = c
            .plan_open_in_app(&target, Some("default"), None, bad)
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Validation, "{bad:?}: {}", e.message);
    }
    // 存在しないファイル・未知のアプリ・未知の対象・形式違い
    assert_eq!(
        c.plan_open_in_app(&target, Some("finder"), None, Some("nope.txt"))
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert!(
        c.plan_open_in_app(&target, Some("bash"), None, None)
            .is_err()
    );
    assert!(
        c.plan_open_in_app("project:missing", Some("finder"), None, None)
            .is_err()
    );
    assert!(
        c.plan_open_in_app("/etc", Some("finder"), None, None)
            .is_err()
    );
    // 既定アプリの設定は種類が合う許可リストのIDだけ
    assert!(
        c.update_settings(&json!({ "defaultEditor": "warp" }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "defaultEditor": "finder" }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "defaultTerminalApp": "/bin/sh" }))
            .is_err()
    );
    c.update_settings(&json!({ "defaultEditor": "vscode", "defaultTerminalApp": "" }))
        .unwrap();
    let apps = c.external_apps().unwrap();
    assert!(
        apps["apps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == "finder" && a["available"] == true)
    );

    // session_list: 表示中ペインのrunをまとめて取得する
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.db.with(|x| {
        x.execute("INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, created_at) VALUES('s1',?1,'claude_code','{}','t')", [&tid])?;
        for r in ["r1", "r2", "r3"] {
            x.execute(
                "INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json)
                 VALUES(?1,'s1','claude_code','/x',?2,'exited','t','{}')",
                rusqlite::params![r, canon.to_string_lossy()],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let ids = |v: Vec<Value>| {
        let mut s: Vec<String> = v
            .iter()
            .map(|r| r["runId"].as_str().unwrap().to_string())
            .collect();
        s.sort();
        s
    };
    assert_eq!(
        ids(c
            .session_list(&json!({ "runIds": ["r1", "r3", "missing"] }))
            .unwrap()),
        vec!["r1", "r3"]
    );
    assert_eq!(c.session_list(&json!({ "limit": 1 })).unwrap().len(), 1);
    // runの作業フォルダでも開ける
    let (_, _, p) = c
        .plan_open_in_app("run:r2", Some("finder"), None, None)
        .unwrap();
    assert_eq!(std::fs::canonicalize(p).unwrap(), canon);
    c.shutdown();
}

/// DEC-20261127-issues-in-app：課題をyoke内で読む。プロジェクトのGitHubリポジトリだけ、検索語は1つの引数、関連するタスク、
/// Backlogのプロジェクトキーの設定と検証。ghは偽物（引数を記録して決まったJSONを返す）。
#[test]
fn issues_are_listed_from_project_repos_with_related_tasks() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    git(
        &repo,
        &["remote", "add", "origin", "https://github.com/acme/web.git"],
    );
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let bin = tmp.path().join("fakebin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = tmp.path().join("gh-args.txt");
    std::fs::write(
        bin.join("gh"),
        format!(
            r#"#!/bin/sh
for a in "$@"; do printf '%s\n' "$a"; done >> '{}'
printf -- '---\n' >> '{}'
case "$1 $2" in
  "issue list") echo '[{{"number":12,"title":"ログインできない","state":"OPEN","labels":[{{"name":"bug"}}],"assignees":[],"author":{{"login":"a"}},"updatedAt":"2026-11-27T00:00:00Z","url":"https://github.com/acme/web/issues/12"}}]';;
  "pr list") echo '[{{"number":13,"title":"直す","state":"OPEN","labels":[],"assignees":[],"author":{{"login":"b"}},"updatedAt":"2026-11-27T00:00:00Z","url":"https://github.com/acme/web/pull/13","isDraft":true,"headRefName":"fix/login"}}]';;
  "issue view") echo '{{"number":12,"title":"ログインできない","body":"<script>x</script> 手順","state":"OPEN","labels":[],"assignees":[],"author":{{"login":"a"}},"createdAt":"2026-11-26T00:00:00Z","url":"https://github.com/acme/web/issues/12","comments":[{{"author":{{"login":"c"}},"createdAt":"2026-11-27T00:00:00Z","body":"再現しました"}}]}}';;
  *) echo "unknown" >&2; exit 1;;
esac
"#,
            log.display(),
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(bin.join("gh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    c.update_settings(&json!({ "extraPathDirs": [bin.to_string_lossy()] }))
        .unwrap();

    let src = c.issue_sources(&pid).unwrap();
    assert_eq!(src["github"]["available"], true);
    assert_eq!(src["github"]["repos"], json!(["acme/web"]));
    // 関連するタスク（タイトルにキーを含む）
    c.task_create(&pid, "acme/web#12 を直す", "").unwrap();
    let r = c
        .issue_list(
            &pid,
            &json!({ "source": "github", "repo": "acme/web", "state": "open", "mine": true, "query": "label:bug is:open; rm -rf ~" }),
        )
        .unwrap();
    assert_eq!(r["items"][0]["key"], "acme/web#12");
    assert_eq!(r["items"][0]["labels"], json!(["bug"]));
    assert_eq!(
        r["related"]["acme/web#12"]["tasks"][0]["title"],
        "acme/web#12 を直す"
    );
    let args = std::fs::read_to_string(&log).unwrap();
    assert!(
        args.contains("--search\nlabel:bug is:open; rm -rf ~\n"),
        "検索語は1つの引数: {args}"
    );
    assert!(args.contains("--assignee\n@me\n"));
    assert!(args.contains("--repo\nacme/web\n"));
    let r = c
        .issue_list(
            &pid,
            &json!({ "source": "github", "repo": "acme/web", "pr": true }),
        )
        .unwrap();
    assert_eq!(r["items"][0]["branch"], "fix/login");
    assert_eq!(r["items"][0]["draft"], true);
    // プロジェクトにないリポジトリ・不正な取得元・複数行の検索語は拒否
    assert!(
        c.issue_list(&pid, &json!({ "source": "github", "repo": "other/x" }))
            .is_err()
    );
    assert!(c.issue_list(&pid, &json!({ "source": "jira" })).is_err());
    assert!(
        c.issue_list(
            &pid,
            &json!({ "source": "github", "repo": "acme/web", "query": "a\nb" })
        )
        .is_err()
    );
    // 詳細：本文はそのまま（表示側でHTMLとして実行しない）、関連のタスク
    let d = c.issue_get(&pid, "acme/web#12").unwrap();
    assert_eq!(d["issue"]["comments"][0]["body"], "再現しました");
    assert!(d["issue"]["body"].as_str().unwrap().contains("<script>"));
    assert_eq!(d["related"]["tasks"][0]["title"], "acme/web#12 を直す");
    assert!(c.issue_get(&pid, "acme/web#12 extra").is_err());

    // Backlog：プロジェクトキーの設定と検証。設定していないプロジェクトは読まない
    assert!(
        c.issue_set_backlog_projects(&pid, &["cc-1".into()])
            .is_err()
    );
    let s = c
        .issue_set_backlog_projects(&pid, &["cc".into(), "WEB_2".into()])
        .unwrap();
    assert_eq!(s["backlog"]["projects"], json!(["CC", "WEB_2"]));
    assert!(
        c.issue_list(&pid, &json!({ "source": "backlog", "project": "OTHER" }))
            .is_err()
    );
    c.shutdown();
}

/// DEC-20261127-git-in-app：Git操作。ファイル・ハンクのステージ／解除／破棄、コミット、push（upstreamの設定）・fetch・pull、
/// ブランチの作成・切替、stash、mergeの競合と中止、履歴、入力の検証。
#[test]
fn git_operations_in_app_from_stage_to_push() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let origin = tmp.path().join("origin.git");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    git(
        &repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&repo, &["config", "user.email", "t@example.invalid"]);
    git(&repo, &["config", "user.name", "t"]);
    let body: String = (1..=20).map(|i| format!("line {i}\n")).collect();
    std::fs::write(repo.join("a.txt"), &body).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "a"]);
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let ws = format!("project:{pid}");
    let op = |name: &str, args: Value| c.git_op(&ws, None, name, &args);

    // 状態：upstreamなし・pushしていないコミット2件
    let st = c.git_repo_state(&ws, None).unwrap();
    assert_eq!(st["branch"], "main");
    assert!(st["upstream"].is_null());
    assert_eq!(st["ahead"], 2);
    assert_eq!(st["hasOrigin"], true);
    assert!(st["operation"].is_null());

    // 2か所を変えて、1つ目のハンクだけステージする
    let changed = body
        .replace("line 2\n", "line 2 changed\n")
        .replace("line 19\n", "line 19 changed\n");
    std::fs::write(repo.join("a.txt"), &changed).unwrap();
    std::fs::write(repo.join("new file.txt"), "n\n").unwrap();
    let d = c.git_diff(&ws, "a.txt", "unstaged", None).unwrap();
    let hunks = d["hunks"].as_array().unwrap().clone();
    assert_eq!(hunks.len(), 2, "{d}");
    assert!(
        op("stage_hunk", json!({ "path": "a.txt", "hunkId": "0000" })).is_err(),
        "古いIDは拒否"
    );
    op(
        "stage_hunk",
        json!({ "path": "a.txt", "hunkId": hunks[0]["id"] }),
    )
    .unwrap();
    let staged = git_out(&repo, &["diff", "--cached"]);
    assert!(
        staged.contains("+line 2 changed") && !staged.contains("line 19 changed"),
        "{staged}"
    );
    // ステージしたハンクを解除し、もう一度ステージ
    let sd = c.git_diff(&ws, "a.txt", "staged", None).unwrap();
    op(
        "unstage_hunk",
        json!({ "path": "a.txt", "hunkId": sd["hunks"][0]["id"] }),
    )
    .unwrap();
    assert_eq!(git_out(&repo, &["diff", "--cached"]), "");
    op("stage", json!({ "paths": ["a.txt"] })).unwrap();
    op("unstage", json!({ "paths": ["a.txt"] })).unwrap();
    // 2つ目のハンクだけ作業ツリーから戻す
    let d = c.git_diff(&ws, "a.txt", "unstaged", None).unwrap();
    op(
        "discard_hunk",
        json!({ "path": "a.txt", "hunkId": d["hunks"][1]["id"] }),
    )
    .unwrap();
    let now = std::fs::read_to_string(repo.join("a.txt")).unwrap();
    assert!(
        now.contains("line 2 changed") && now.contains("line 19\n"),
        "{now}"
    );
    // 変更の一覧にないパス・作業フォルダの外は扱わない
    assert!(op("stage", json!({ "paths": ["../x"] })).is_err());
    assert!(op("stage", json!({ "paths": ["README.md"] })).is_err());
    assert!(op("stage", json!({ "paths": [] })).is_err());
    assert!(op("rm -rf", json!({})).is_err());
    // 未追跡の破棄はゴミ箱へ（削除しない）
    let r = op("discard", json!({ "paths": ["new file.txt"] })).unwrap();
    assert!(!repo.join("new file.txt").exists());
    let trashed = r["trashed"][0]["trash"].as_str().unwrap().to_string();
    assert!(trashed.contains("new file.txt"), "{r}");

    // コミット：ステージしたものがなければ止める。メッセージは標準入力で渡す
    assert!(op("commit", json!({ "message": "x" })).is_err());
    op("stage_all", json!({})).unwrap();
    assert!(op("commit", json!({ "message": "  " })).is_err());
    op(
        "commit",
        json!({ "message": "fix: 2行目を変える\n\n本文 $HOME `id`" }),
    )
    .unwrap();
    assert_eq!(
        git_out(&repo, &["log", "-1", "--format=%B"]),
        "fix: 2行目を変える\n\n本文 $HOME `id`"
    );
    op("commit", json!({ "message": "", "amend": true })).unwrap();
    assert_eq!(
        git_out(&repo, &["log", "-1", "--format=%s"]),
        "fix: 2行目を変える"
    );

    // push：upstreamがなければ origin に同じ名前で作って設定する
    op("push", json!({})).unwrap();
    let st = c.git_repo_state(&ws, None).unwrap();
    assert_eq!(st["upstream"], "origin/main");
    assert_eq!(st["ahead"], 0);
    assert_eq!(st["behind"], 0);
    let log = c.git_log(&ws, None, 10).unwrap();
    assert_eq!(log["commits"][0]["subject"], "fix: 2行目を変える");
    assert_eq!(log["commits"][0]["unpushed"], false);

    // 別のクローンでpushされた変更を fetch → pull（fast-forward）
    let other = tmp.path().join("other");
    git(
        tmp.path(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    std::fs::write(other.join("b.txt"), "b\n").unwrap();
    git(&other, &["add", "."]);
    git(
        &other,
        &[
            "-c",
            "user.email=o@example.invalid",
            "-c",
            "user.name=o",
            "commit",
            "-q",
            "-m",
            "b",
        ],
    );
    git(&other, &["push", "-q", "origin", "main"]);
    op("fetch", json!({})).unwrap();
    assert_eq!(c.git_repo_state(&ws, None).unwrap()["behind"], 1);
    op("pull", json!({ "mode": "ff" })).unwrap();
    assert!(repo.join("b.txt").exists());

    // ブランチの作成・切替
    assert!(op("create_branch", json!({ "name": "-x" })).is_err());
    assert!(op("create_branch", json!({ "name": "main" })).is_err());
    op(
        "create_branch",
        json!({ "name": "feature/y", "switch": true }),
    )
    .unwrap();
    assert_eq!(git_out(&repo, &["branch", "--show-current"]), "feature/y");
    let br = c.git_branches(&ws, None).unwrap();
    assert_eq!(br["current"], "feature/y");
    // stash（未追跡も含む）→ 一覧 → pop
    std::fs::write(repo.join("wip.txt"), "wip\n").unwrap();
    op("stash_push", json!({ "message": "作業中" })).unwrap();
    assert!(!repo.join("wip.txt").exists());
    let st = c.git_repo_state(&ws, None).unwrap();
    assert!(
        st["stashes"][0]["message"]
            .as_str()
            .unwrap()
            .contains("作業中")
    );
    assert!(op("stash_pop", json!({ "index": 5 })).is_err());
    op("stash_pop", json!({ "index": 0 })).unwrap();
    assert!(repo.join("wip.txt").exists());
    std::fs::remove_file(repo.join("wip.txt")).unwrap();

    // mergeの競合 → 進行中として表示 → 中止で元に戻る
    std::fs::write(repo.join("a.txt"), "feature\n").unwrap();
    op("stage_all", json!({})).unwrap();
    op("commit", json!({ "message": "feature" })).unwrap();
    op("switch", json!({ "branch": "main" })).unwrap();
    std::fs::write(repo.join("a.txt"), "main\n").unwrap();
    op("stage_all", json!({})).unwrap();
    op("commit", json!({ "message": "main" })).unwrap();
    let e = op("merge", json!({ "ref": "feature/y" })).unwrap_err();
    assert!(e.message.contains("CONFLICT"), "{}", e.message);
    let st = c.git_repo_state(&ws, None).unwrap();
    assert_eq!(st["operation"], "merge");
    assert_eq!(st["conflicted"], 1);
    assert!(
        op("continue", json!({})).is_err(),
        "競合が残っていれば続けない"
    );
    assert!(op("commit", json!({ "message": "m" })).is_err());
    op("abort", json!({})).unwrap();
    assert!(c.git_repo_state(&ws, None).unwrap()["operation"].is_null());
    assert_eq!(
        std::fs::read_to_string(repo.join("a.txt")).unwrap(),
        "main\n"
    );
    assert!(op("abort", json!({})).is_err());
    assert!(op("merge", json!({ "ref": "--upload-pack=x" })).is_err());

    c.shutdown();
}

/// DEC-20261127-editor-pane：エディタペイン。実行ファイルの設定・作業フォルダ外のファイルの拒否・vim形式（ファイルごと）の起動、
/// nvimがあれば：ソケットでのファイルを開く操作・未保存の確認・閉じる前の確認・自分での終了。
/// ファイル表示（DEC-20261129-file-viewers）：作業フォルダの中の対象の種類だけを読む。外・別の種類・中身の違うものは断る。
#[test]
fn file_view_reads_only_supported_files_inside_the_workspace() {
    use base64::Engine;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    std::fs::create_dir_all(repo.join("docs")).unwrap();
    std::fs::create_dir_all(repo.join("out")).unwrap();
    std::fs::write(repo.join("docs/設計 書.md"), "# 設計\n").unwrap();
    std::fs::write(repo.join("data.csv"), "a,b\n1,2\n").unwrap();
    std::fs::write(repo.join("ok.pdf"), b"%PDF-1.4\n").unwrap();
    std::fs::write(repo.join("fake.pdf"), "not a pdf").unwrap();
    std::fs::write(repo.join("report.html"), "<h1>r</h1>").unwrap();
    std::fs::write(repo.join("main.rs"), "fn main() {}\n").unwrap();
    std::os::unix::fs::symlink(repo.join("main.rs"), repo.join("alias.html")).unwrap();
    std::fs::write(repo.join("out/ignored.md"), "x").unwrap();
    std::fs::write(repo.join(".gitignore"), "out/\n").unwrap();
    std::fs::create_dir_all(repo.join("dir.md")).unwrap();
    let secret = tmp.path().join("secret.md");
    std::fs::write(&secret, "secret").unwrap();
    std::os::unix::fs::symlink(&secret, repo.join("escape.md")).unwrap();
    std::os::unix::fs::symlink(repo.join("main.rs"), repo.join("alias.md")).unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");

    let v = c.file_view(&target, "docs/設計 書.md", None).unwrap();
    assert_eq!(v["kind"], "markdown");
    let body = base64::engine::general_purpose::STANDARD
        .decode(v["base64"].as_str().unwrap())
        .unwrap();
    assert_eq!(String::from_utf8(body).unwrap(), "# 設計\n");
    // 変わっていなければ中身を返さない。書き換えたら返す
    let rev = v["rev"].as_str().unwrap().to_string();
    let same = c.file_view(&target, "docs/設計 書.md", Some(&rev)).unwrap();
    assert_eq!(same["unchanged"], true);
    assert!(same.get("base64").is_none());
    std::fs::write(repo.join("docs/設計 書.md"), "# 設計2（更新）\n").unwrap();
    let next = c.file_view(&target, "docs/設計 書.md", Some(&rev)).unwrap();
    assert_eq!(next["unchanged"], false);
    assert_eq!(
        c.file_view(&target, "data.csv", None).unwrap()["kind"],
        "csv"
    );
    assert_eq!(
        c.file_view(&target, "ok.pdf", None).unwrap()["mime"],
        "application/pdf"
    );
    let h = c.file_view(&target, "report.html", None).unwrap();
    assert_eq!(
        (h["kind"].as_str(), h["mime"].as_str()),
        (Some("html"), Some("text/html"))
    );

    // 対象外の種類・外・symlinkでの脱出・別の種類への別名・フォルダ・中身の違い・無いもの
    std::fs::write(repo.join("app.bin"), b"\x7fELF\0\0").unwrap();
    std::os::unix::fs::symlink(repo.join(".git/config"), repo.join("cfg")).unwrap();
    std::fs::write(tmp.path().join("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(tmp.path().join("secret.txt"), repo.join("escape.txt")).unwrap();
    // そのほかは文字のまま（DEC-20261129-view-text-files）
    for p in ["main.rs", ".gitignore"] {
        let v = c.file_view(&target, p, None).unwrap();
        assert_eq!(
            (v["kind"].as_str(), v["mime"].as_str()),
            (Some("text"), Some("text/plain")),
            "{p}"
        );
    }
    for bad in [
        "docs",
        "app.bin",
        "cfg",
        "escape.txt",
        "../secret.txt",
        ".git/config",
        "../secret.md",
        "escape.md",
        "alias.md",
        "alias.html",
        "dir.md",
        "fake.pdf",
        "missing.md",
    ] {
        assert!(c.file_view(&target, bad, None).is_err(), "{bad}");
    }
    let abs = secret.to_string_lossy().to_string();
    assert!(c.file_view(&target, &abs, None).is_err());
    // 大きすぎるもの（Markdownは2MBまで）
    std::fs::write(repo.join("big.md"), vec![b'a'; 2 * 1024 * 1024 + 1]).unwrap();
    assert!(c.file_view(&target, "big.md", None).is_err());

    // 一覧：コード・設定も出す（DEC-20261221-quick-open-files）。無視されたもの・フォルダ・文字でない拡張子・開けないsymlinkは出さない
    let list = c.file_view_list(&target).unwrap();
    let paths: Vec<&str> = list["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    for p in [
        "docs/設計 書.md",
        "data.csv",
        "ok.pdf",
        "report.html",
        "main.rs",
        ".gitignore",
    ] {
        assert!(paths.contains(&p), "{p}: {paths:?}");
    }
    let kind = |p: &str| {
        list["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == p)
            .unwrap()["kind"]
            .clone()
    };
    assert_eq!(kind("main.rs"), "text");
    for p in [
        "out/ignored.md",
        "dir.md",
        "app.bin",
        "cfg",
        "escape.txt",
        "escape.md",
        "alias.md",
        "alias.html",
    ] {
        assert!(!paths.contains(&p), "{p}: {paths:?}");
    }
    assert!(c.file_view_list("project:nope").is_err());
}

#[test]
fn editor_pane_runs_user_editor_and_opens_files_in_running_nvim() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    std::fs::create_dir_all(repo.join("src dir")).unwrap();
    std::fs::write(repo.join("src dir/a b.rs"), "fn main() {}\n").unwrap();
    std::fs::write(repo.join("other.txt"), "x\n").unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");

    // 設定：nvim・vim・実行できるファイルの絶対パスだけ
    assert!(
        c.update_settings(&json!({ "paneEditor": "nvim -u NONE" }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "paneEditor": "/etc/hosts" }))
            .is_err()
    );
    // vim形式のfixture（引数を書き出して待つ）。ファイルは `--` の後ろに絶対パスで渡る
    let bin = tmp.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let fake = bin.join("vim");
    let args_out = tmp.path().join("args.txt");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{}'\nexec sleep 30\n",
            args_out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    c.update_settings(&json!({ "paneEditor": fake.to_string_lossy() }))
        .unwrap();
    assert_eq!(c.editor_status().unwrap()["flavor"], "vim");
    assert!(
        c.editor_open(&target, 24, 80, Some("../outside.txt"), None)
            .is_err()
    );
    assert!(
        c.editor_open(&target, 24, 80, Some("src dir"), None)
            .is_err()
    );
    assert!(
        c.editor_open(&target, 24, 80, Some("missing.rs"), None)
            .is_err()
    );
    let v = c
        .editor_open(&target, 24, 80, Some("src dir/a b.rs"), Some(3))
        .unwrap();
    let vid = v["id"].as_str().unwrap().to_string();
    assert_eq!(v["tool"], "editor");
    assert_eq!(v["editor"], "vim");
    assert!(wait_until(10, || std::fs::read_to_string(&args_out)
        .map(|s| s.lines().count() == 3)
        .unwrap_or(false)));
    let a = std::fs::read_to_string(&args_out).unwrap();
    let lines: Vec<&str> = a.lines().collect();
    assert_eq!(lines[0], "+3");
    assert_eq!(lines[1], "--");
    assert!(lines[2].ends_with("/src dir/a b.rs"), "{a}");
    // vimは未保存か分からないので、閉じる前に確認する
    let row = &c.shell_list(Some(std::slice::from_ref(&vid)))[0];
    assert_eq!(row["busy"], true);
    assert!(
        c.quit_blockers()
            .iter()
            .any(|b| b["kind"] == "editor" && b["id"] == vid.as_str() && b["unsaved"].is_null()),
        "未保存か分からないエディタは終了前に確認する"
    );
    assert!(c.shell_close(&vid, false).is_err());
    // nvimではないので、開いているエディタへは送らない（新しいペインで開く）
    assert_eq!(
        c.editor_open_file(&target, "other.txt", None).unwrap()["opened"],
        false
    );
    c.shell_close(&vid, true).unwrap();
    assert!(wait_until(10, || !c.is_shell(&vid)));

    // 実際のnvim（あれば。ユーザーの設定は読まない）
    let Some(nvim) = [
        "/opt/homebrew/bin/nvim",
        "/usr/local/bin/nvim",
        "/usr/bin/nvim",
    ]
    .iter()
    .find(|p| Path::new(p).is_file()) else {
        eprintln!("nvim がないため省略");
        c.shutdown();
        return;
    };
    c.update_settings(&json!({ "paneEditor": nvim })).unwrap();
    assert_eq!(c.editor_status().unwrap()["flavor"], "nvim");
    let v = c.editor_open(&target, 30, 100, None, None).unwrap();
    let nid = v["id"].as_str().unwrap().to_string();
    let sock = c.shells.lock()[&nid]
        .editor
        .as_ref()
        .unwrap()
        .socket
        .clone()
        .unwrap();
    assert!(wait_until(15, || c
        .shell_list(Some(std::slice::from_ref(&nid)))[0]["unsaved"]
        == json!(0)));
    let row = &c.shell_list(Some(std::slice::from_ref(&nid)))[0];
    assert_eq!(row["busy"], false);
    assert_eq!(row["shell"], "nvim");
    assert!(
        c.quit_blockers().is_empty(),
        "未保存のないnvimだけなら終了を確認しない"
    );
    // nvimの :terminal：待機中のシェルは数えず、実行中のコマンドは終了前に確認する
    let lua = |code: &str| {
        crate::adapters::nvim_rpc::exec_lua(&sock, code, &[], Duration::from_secs(3)).unwrap()
    };
    lua("vim.o.shell = '/bin/sh' vim.cmd('terminal') vim.g.tj = vim.b.terminal_job_id");
    assert!(wait_until(10, || c.quit_blockers().is_empty()));
    lua("vim.fn.chansend(vim.g.tj, 'sleep 30\\n')");
    assert!(wait_until(10, || c
        .quit_blockers()
        .iter()
        .any(|b| b["foreground"] == "端末で実行中のコマンド 1件")));
    lua("vim.fn.jobstop(vim.g.tj) vim.cmd('bwipeout!')");
    assert!(wait_until(10, || c.quit_blockers().is_empty()));
    // 保存を自前で扱うバッファ（acwrite）の未保存も数える
    lua(
        "vim.cmd('enew') vim.bo.buftype = 'acwrite' vim.api.nvim_buf_set_name(0, 'x://y') vim.api.nvim_buf_set_lines(0, 0, 0, false, {'a'})",
    );
    assert_eq!(c.quit_blockers()[0]["unsaved"], 1);
    lua("vim.cmd('bwipeout!')");
    assert!(c.quit_blockers().is_empty());
    // 変更レビュー等から：同じ作業フォルダのnvimで開く（空白を含むパス、行の指定）
    let r = c
        .editor_open_file(&target, "src dir/a b.rs", Some(1))
        .unwrap();
    assert_eq!(r["opened"], true);
    assert_eq!(r["shellId"], nid.as_str());
    let name = crate::adapters::nvim_rpc::exec_lua(
        &sock,
        "return vim.api.nvim_buf_get_name(0)",
        &[],
        Duration::from_secs(3),
    )
    .unwrap();
    assert!(
        name.as_str().unwrap().ends_with("/src dir/a b.rs"),
        "{name}"
    );
    assert!(c.editor_open_file(&target, "../x", None).is_err());
    // 編集して未保存にすると、閉じる前に確認する
    crate::adapters::nvim_rpc::exec_lua(
        &sock,
        "vim.api.nvim_buf_set_lines(0, 0, 0, false, {'// edited'})",
        &[],
        Duration::from_secs(3),
    )
    .unwrap();
    let row = &c.shell_list(Some(std::slice::from_ref(&nid)))[0];
    assert_eq!(row["unsaved"], 1);
    assert_eq!(row["busy"], true);
    let b = c.quit_blockers();
    assert_eq!((b.len(), &b[0]["unsaved"]), (1, &json!(1)));
    let e = c.shell_close(&nid, false).unwrap_err();
    assert!(e.message.contains("未保存のファイル 1件"), "{}", e.message);
    // 確認後はnvim自身に終了させる（スワップを残さない）。ソケットも消える
    c.shell_close(&nid, true).unwrap();
    assert!(wait_until(10, || !c.is_shell(&nid)));
    assert!(!sock.exists());
    assert_eq!(
        std::fs::read_to_string(repo.join("src dir/a b.rs")).unwrap(),
        "fn main() {}\n",
        "保存していない編集はファイルに書かない"
    );
    c.shutdown();
}

#[test]
fn shell_pane_opens_in_registered_folder_and_confirms_before_closing_busy_shell() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let repo = repo(tmp.path());
    let canon = std::fs::canonicalize(&repo).unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    // 登録済みの作業フォルダ以外では開かない（パスは受け取らない）
    assert!(c.shell_open("project:missing", 24, 80).is_err());
    assert!(c.shell_open("/etc", 24, 80).is_err());
    let v = c.shell_open(&format!("project:{pid}"), 24, 80).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("sh_"));
    assert_eq!(v["label"], "リポ (x) · main");
    assert_eq!(v["live"], true);
    assert!(c.is_shell(&id));

    let buf = Arc::new(PMutex::new(Vec::<u8>::new()));
    let b2 = buf.clone();
    c.supervisor
        .attach(
            &id,
            Box::new(move |_, bytes| {
                b2.lock().extend_from_slice(bytes);
                true
            }),
        )
        .unwrap();
    let out = || String::from_utf8_lossy(&buf.lock()).to_string();
    // 作業フォルダで起動し、親セッション・yokeの変数は渡さない
    c.session_input(
        &id,
        b"pwd; echo CC=${CLAUDECODE:-none} TP=$TERM_PROGRAM R=$((40+2))\n",
    )
    .unwrap();
    assert!(wait_until(10, || out().contains("R=42")), "{}", out());
    assert!(
        out().contains(&canon.to_string_lossy().to_string()),
        "{}",
        out()
    );
    assert!(out().contains("CC=none TP=yoke"), "{}", out());
    assert_eq!(c.shell_list(None).len(), 1);

    // 待機中は「実行中」ではない
    assert!(wait_until(5, || c
        .shell_list(Some(std::slice::from_ref(&id)))[0]["busy"]
        == false));
    // 前面でプロセスが動いているときは、閉じる前に確認を求める
    c.session_input(&id, b"sleep 30\n").unwrap();
    assert!(wait_until(5, || c
        .shell_list(Some(std::slice::from_ref(&id)))[0]["busy"]
        == true));
    assert_eq!(
        c.shell_list(Some(std::slice::from_ref(&id)))[0]["foreground"],
        "sleep"
    );
    let e = c.shell_close(&id, false).unwrap_err();
    assert_eq!(e.code, ErrorCode::Conflict);
    assert!(e.message.contains("sleep"), "{}", e.message);
    assert!(c.supervisor.is_live(&id));
    // 確認後に閉じる：シェル（SIGINT/SIGTERMを無視する対話シェル）とsleepが止まり、記録が消える
    let started = Instant::now();
    c.shell_close(&id, true).unwrap();
    assert!(wait_until(10, || !c.is_shell(&id)));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    assert!(!c.supervisor.is_live(&id));
    assert!(c.shell_list(None).is_empty());

    // シェルが自分で終了した場合は記録を残し、閉じる操作で消す
    let id2 = c.shell_open(&format!("project:{pid}"), 24, 80).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.session_input(&id2, b"exit 3\n").unwrap();
    // 止まったことと終了コードの記録には、わずかな差がある
    assert!(wait_until(10, || {
        let sh = &c.shell_list(Some(std::slice::from_ref(&id2)))[0];
        sh["live"] == false && !sh["exit"].is_null()
    }));
    assert_eq!(
        c.shell_list(Some(std::slice::from_ref(&id2)))[0]["exit"]["exitCode"],
        3
    );
    c.shell_close(&id2, false).unwrap();
    assert!(!c.is_shell(&id2));

    // 終了確認（DEC-20261129-quit-confirmation）：待機中のシェルは含めず、コマンドの実行中なら含める。AIのセッションには数えない
    let id3 = c.shell_open(&format!("project:{pid}"), 24, 80).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(wait_until(10, || c.quit_blockers().is_empty()));
    c.session_input(&id3, b"sleep 30\n").unwrap();
    assert!(wait_until(10, || c.quit_blockers().iter().any(
        |b| b["kind"] == "shell" && b["id"] == id3.as_str() && b["foreground"] == "sleep"
    )));
    assert!(c.live_run_summaries().is_empty());
    c.shell_close(&id3, true).unwrap();
    assert!(wait_until(10, || !c.is_shell(&id3)));

    // 終了時は、確認に出さない待機中のシェルも止める
    let id4 = c.shell_open(&format!("project:{pid}"), 24, 80).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(wait_until(10, || c.quit_blockers().is_empty()));
    c.stop_all_for_quit(Duration::from_secs(6));
    assert!(wait_until(10, || !c.supervisor.is_live(&id4)));

    // 設定で無効にできる
    c.update_settings(&json!({ "shellPanesEnabled": false }))
        .unwrap();
    assert_eq!(
        c.shell_open(&format!("project:{pid}"), 24, 80)
            .unwrap_err()
            .code,
        ErrorCode::Unsupported
    );
    c.shutdown();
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

/// DEC-20261127-second-task-same-branch：同じブランチで2つ目のタスクを作るときは、既存の作業フォルダを共有する。
#[test]
fn same_branch_shares_existing_workspace_unit() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let units_root = tmp.path().join("worktrees");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let (root, _, _) = repo_container(tmp.path());
    let pid = c.project_register(&root).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let pm = "careercloud/careercloudproductionmaster";
    let ut = "careercloud/careercloud-unittest";
    let batch = "careercloud/careercloud-batch";
    let req = |slug: &str, branch: &str, repos: &[&str], auto: bool| {
        json!({
            "slug": slug, "branch": branch, "fetch": false, "autoSlug": auto, "allowShare": true,
            "repos": repos.iter().map(|r| json!({ "repo": r })).collect::<Vec<_>>(),
        })
    };

    // 1つ目：2リポジトリで fix/share を新しく作る
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share", &[pm, ut], true))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert!(plan["sharedUnit"].is_null());
    let uid = c.unit_create(plan["planId"].as_str().unwrap()).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // 同じブランチ・同じリポジトリ → 既存の作業フォルダを使う（作業フォルダは作らない）
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share", &[pm, ut], true))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert!(plan["planId"].is_null());
    assert_eq!(plan["sharedUnit"]["id"], uid.as_str());
    assert_eq!(plan["sharedUnit"]["slug"], "fix-share");
    assert_eq!(plan["repos"][0]["mode"], "shared");
    assert_eq!(plan["warnings"], json!([]));
    // 共有を求めない要求（作業フォルダを作成するダイアログ）は、これまでどおり止める
    let mut no_share = req("fix-share", "fix/share", &[pm, ut], true);
    no_share["allowShare"] = json!(false);
    let plan = c.unit_plan(&pid, &no_share).unwrap();
    assert!(plan["sharedUnit"].is_null());
    assert_eq!(plan["ok"], false);
    // 作業フォルダにあるリポジトリの一部だけでも共有する。手で付けた作業フォルダ名は使わない
    let plan = c
        .unit_plan(&pid, &req("other-name", "fix/share", &[ut], false))
        .unwrap();
    assert_eq!(plan["sharedUnit"]["id"], uid.as_str());
    // 作業フォルダにないリポジトリを含む → 共有できない。どの作業フォルダで開いているかを示す
    let plan = c
        .unit_plan(&pid, &req("x-share", "fix/share", &[pm, batch], true))
        .unwrap();
    assert!(plan["sharedUnit"].is_null());
    assert_eq!(plan["ok"], false);
    let pm_row = plan["repos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["repo"] == pm)
        .unwrap();
    assert!(
        pm_row["problem"]
            .as_str()
            .unwrap()
            .contains("作業フォルダ「fix-share」"),
        "{plan}"
    );
    // detachedを含む要求は共有しない
    let plan = c
        .unit_plan(
            &pid,
            &json!({ "slug": "fix-share", "fetch": false, "autoSlug": true, "allowShare": true,
                "repos": [{ "repo": ut, "branch": "fix/share", "detached": true }] }),
        )
        .unwrap();
    assert!(plan["sharedUnit"].is_null());
    assert_eq!(plan["slug"], "fix-share-2");

    // 別のブランチで作業フォルダ名がぶつかる → 自動の名前なら連番、手で付けた名前なら止める
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share2", &[pm], true))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["slug"], "fix-share-2");
    assert_eq!(plan["slugChanged"], true);
    assert!(plan["sharedUnit"].is_null());
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share2", &[pm], false))
        .unwrap();
    assert_eq!(plan["ok"], false);
    assert!(
        plan["problems"][0]
            .as_str()
            .unwrap()
            .contains("既にあります"),
        "{plan}"
    );

    // 作業フォルダ側でブランチを切り替えていれば共有しない（そのブランチはどこでも開いていないので新しい作業フォルダに開く）
    let wt =
        std::fs::canonicalize(units_root.join("fix-share/careercloudproductionmaster")).unwrap();
    git(&wt, &["checkout", "-q", "-b", "fix/other"]);
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share", &[pm], true))
        .unwrap();
    assert!(plan["sharedUnit"].is_null());
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["repos"][0]["mode"], "existing");
    assert_eq!(plan["slug"], "fix-share-2");
}

#[test]
fn workspace_unit_create_launch_diff_remove_and_import() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let units_root = tmp.path().join("worktrees");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    assert!(
        c.update_settings(&json!({ "workspaceUnitsRoot": "relative/path" }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "workspaceUnitsRoot": "/a/../b" }))
            .is_err()
    );
    c.update_settings(&json!({ "workspaceUnitsRoot": "~/wt" }))
        .unwrap();
    assert_eq!(c.units_root(), crate::adapters::probe::home().join("wt"));
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let (root, ccpm, ccut) = repo_container(tmp.path());
    let p = c.project_register(&root).unwrap();
    let pid = p["id"].as_str().unwrap().to_string();
    assert!(p["gitRoot"].is_null());
    let child: Vec<&str> = p["repos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["repo"].as_str())
        .collect();
    assert_eq!(
        child,
        vec![
            "careercloud/careercloud-batch",
            "careercloud/careercloud-unittest",
            "careercloud/careercloudproductionmaster"
        ]
    );
    let repos = c.project_repos(&pid).unwrap();
    let ut = repos
        .iter()
        .find(|r| r["folder"] == "careercloud-unittest")
        .unwrap();
    assert_eq!(ut["branch"], "feature/x");
    let br = c
        .project_repo_branches(&pid, "careercloud/careercloud-unittest")
        .unwrap();
    assert_eq!(br["defaultBase"], "origin/main");
    assert!(
        br["remote"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b == "origin/feature/remote-only")
    );
    assert!(
        c.project_repo_branches(&pid, "../etc").is_err(),
        "見つかったリポジトリ以外は受け付けない"
    );

    // 本線で開いているブランチは開けない（本線を勝手に切り替えない）
    let req = |ut_branch: &str, detached: bool| {
        json!({
            "slug": "e2e-theme", "fetch": true, "goal": "E2Eテストのレビュー", "focus": "", "issues": ["CC-21904"],
            "repos": [
                { "repo": "careercloud/careercloudproductionmaster" },
                { "repo": "careercloud/careercloud-unittest", "branch": ut_branch, "detached": detached },
            ],
        })
    };
    let plan = c.unit_plan(&pid, &req("feature/x", false)).unwrap();
    assert_eq!(plan["ok"], false);
    assert!(plan["planId"].is_null());
    let ut_plan = &plan["repos"][1];
    assert_eq!(ut_plan["mode"], "existing");
    assert!(
        ut_plan["problem"]
            .as_str()
            .unwrap()
            .contains("同じブランチは2か所で開けません")
    );
    // detachedなら開ける（読む・レビュー用）
    let plan = c.unit_plan(&pid, &req("feature/x", true)).unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["repos"][1]["mode"], "detached");
    // originにだけあるブランチは取ってきて開く。新規ブランチは既定ブランチから作る
    let plan = c
        .unit_plan(&pid, &req("feature/remote-only", false))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["repos"][0]["mode"], "new");
    assert_eq!(plan["repos"][0]["branch"], "work/e2e-theme");
    assert_eq!(plan["repos"][0]["base"], "origin/main");
    assert_eq!(plan["repos"][1]["mode"], "remote");
    assert!(c.unit_plan(&pid, &json!({ "slug": "Bad Name", "repos": [{ "repo": "careercloud/careercloud-unittest" }] })).is_err());
    assert!(
        c.unit_plan(
            &pid,
            &json!({ "slug": "x", "repos": [{ "repo": "../../etc" }] })
        )
        .is_err()
    );
    assert!(c.unit_plan(&pid, &json!({ "slug": "x", "issues": ["A\n- b"], "repos": [{ "repo": "careercloud/careercloud-unittest" }] })).is_err());

    let unit = c.unit_create(plan["planId"].as_str().unwrap()).unwrap();
    assert!(
        c.unit_create(plan["planId"].as_str().unwrap()).is_err(),
        "planは1回だけ"
    );
    let uid = unit["id"].as_str().unwrap().to_string();
    let dest = std::fs::canonicalize(units_root.join("e2e-theme")).unwrap();
    assert_eq!(unit["warnings"], json!([]));
    // secretaryと同じ構成
    let wt_pm = dest.join("careercloudproductionmaster");
    let wt_ut = dest.join("careercloud-unittest");
    assert_eq!(
        git_out(&wt_pm, &["branch", "--show-current"]),
        "work/e2e-theme"
    );
    assert_eq!(
        git_out(&wt_pm, &["rev-parse", "--abbrev-ref", "@{u}"]),
        "",
        "分岐元をupstreamにしない"
    );
    assert_eq!(
        git_out(&wt_ut, &["rev-parse", "--abbrev-ref", "@{u}"]),
        "origin/feature/remote-only"
    );
    assert_eq!(
        std::fs::read_link(dest.join("CLAUDE.md")).unwrap(),
        PathBuf::from("config/.cursor/rules/workspace/e2e-theme.mdc")
    );
    let rule = std::fs::read_to_string(dest.join("CLAUDE.md")).unwrap();
    assert!(
        rule.contains("| `careercloud-unittest/` | careercloud-unittest | `feature/remote-only` |"),
        "{rule}"
    );
    let task_md = std::fs::read_to_string(dest.join("config/TASK.md")).unwrap();
    assert!(task_md.contains("E2Eテストのレビュー") && task_md.contains("- CC-21904"));
    let meta = crate::domain::workspace_unit::parse_theme_json(
        &std::fs::read_to_string(dest.join("config/theme.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(meta.created_by.as_deref(), Some("yoke"));
    assert_eq!(meta.repos[1].mode, "remote");
    assert_eq!(
        meta.claude_settings,
        vec![
            ".claude/settings.json",
            ".claude/hooks/dispatch_repo_hooks.py"
        ]
    );
    assert!(dest.join(".claude/hooks/dispatch_repo_hooks.py").is_file());
    assert!(dest.join("config/docs").is_dir());
    let ws: Value = serde_json::from_str(
        &std::fs::read_to_string(dest.join("e2e-theme.code-workspace")).unwrap(),
    )
    .unwrap();
    assert_eq!(ws["folders"][1]["path"], "careercloudproductionmaster");
    // 本線のクローンのブランチは変わらない
    assert_eq!(git_out(&ccut, &["branch", "--show-current"]), "feature/x");
    assert_eq!(git_out(&ccpm, &["branch", "--show-current"]), "main");
    // テーマのworktreeはプロジェクト単体のworktree一覧に出さない
    assert!(c.worktree_list(&pid).unwrap().is_empty());
    let list = c.unit_list(&pid).unwrap();
    assert_eq!(list["units"].as_array().unwrap().len(), 1);
    assert_eq!(
        list["units"][0]["branchSummary"],
        "careercloudproductionmaster: work/e2e-theme・careercloud-unittest: feature/remote-only"
    );
    assert_eq!(list["importable"], json!([]));
    assert_eq!(
        std::fs::canonicalize(c.open_base(&format!("unit:{uid}")).unwrap()).unwrap(),
        dest
    );

    // テーマで起動：作業フォルダはテーマのルート
    let tid = c
        .task_create(&pid, "E2Eレビュー", "E2Eテストのレビュー")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let preview = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "unit", "id": uid } }))
        .unwrap();
    assert_eq!(
        std::fs::canonicalize(preview["cwd"].as_str().unwrap()).unwrap(),
        dest
    );
    assert_eq!(preview["unitRepos"].as_array().unwrap().len(), 2);
    let l = c
        .session_launch("req-unit-1", preview["planId"].as_str().unwrap())
        .unwrap();
    let run = l["runId"].as_str().unwrap().to_string();
    let row = run_row(&c, &run);
    assert_eq!(row["unitSlug"], "e2e-theme");
    // 今やる1件（DEC-20261212-show-effective-instructions）：作業フォルダの TASK.md の今の内容。記入例のコメントは空、書き換えたら次の読み出しで変わる
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(g["focus"]["text"], "", "{g}");
    assert_eq!(g["focus"]["exists"], true);
    let task_md = dest.join("config/TASK.md");
    let md = std::fs::read_to_string(&task_md).unwrap();
    std::fs::write(
        &task_md,
        md.replacen(
            "## Current focus\n",
            "## Current focus\n\nCC-1 E2Eテストをレビューする\n",
            1,
        ),
    )
    .unwrap();
    assert_eq!(
        c.run_guidance(&run).unwrap()["focus"]["text"],
        "CC-1 E2Eテストをレビューする"
    );
    // 作業の計画（DEC-20261212-live-work-plan）：起動でタスクごとの雛形を置き、従い方を渡す。中身は AI と人が書き、yoke は読むだけ
    let plan_rel = crate::domain::work_plan::file_rel(&tid);
    let plan_file = dest.join(&plan_rel);
    let skeleton = std::fs::read_to_string(&plan_file).unwrap();
    assert!(
        skeleton.contains("## Goal\n\nE2Eテストのレビュー\n"),
        "{skeleton}"
    );
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(g["plan"]["exists"], true, "{g}");
    assert_eq!(g["plan"]["now"], json!([]));
    assert_eq!(g["plan"]["next"], json!([]));
    {
        let out = Arc::new(PMutex::new(Vec::<u8>::new()));
        let (o2, c2, r2) = (out.clone(), c.clone(), run.clone());
        c.supervisor.attach(
            &run,
            Box::new(move |_, b| {
                o2.lock().extend_from_slice(b);
                c2.supervisor.ack(&r2, b.len());
                true
            }),
        );
        let text = || String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n");
        assert!(
            wait_until(15, || text().contains(&format!("`{plan_rel}`"))),
            "{}",
            text()
        );
    }
    std::fs::write(
        &plan_file,
        skeleton
            .replacen("## Now\n", "## Now\n\n- [ ] 指摘を読む\n", 1)
            .replacen(
                "## Next\n",
                "## Next\n\n- [ ] 直す\n- [ ] テストを通す\n",
                1,
            ),
    )
    .unwrap();
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(g["plan"]["now"], json!(["指摘を読む"]), "{g}");
    assert_eq!(g["plan"]["next"], json!(["直す", "テストを通す"]));
    // 2回目の起動では雛形で上書きしない
    let again = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "unit", "id": uid } }))
        .unwrap();
    let run2 = c
        .session_launch("req-unit-2", again["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        std::fs::read_to_string(&plan_file)
            .unwrap()
            .contains("指摘を読む")
    );
    c.session_stop(&run2, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run2)["processState"] == "exited"));
    assert_eq!(
        row["branch"],
        "careercloudproductionmaster: work/e2e-theme・careercloud-unittest: feature/remote-only"
    );
    assert_eq!(row["branchRecorded"], Value::Null);
    // 起動後にブランチを切り替えたら、今のブランチを出し、作成時の要約も返す（DEC-20261205-show-branch-and-folder）
    git(&wt_pm, &["switch", "-q", "-c", "feat/later"]);
    let row = run_row(&c, &run);
    assert_eq!(
        row["branch"],
        "careercloudproductionmaster: feat/later・careercloud-unittest: feature/remote-only"
    );
    assert_eq!(
        row["branchRecorded"],
        "careercloudproductionmaster: work/e2e-theme・careercloud-unittest: feature/remote-only"
    );
    git(&wt_pm, &["switch", "-q", "work/e2e-theme"]);
    assert_eq!(run_row(&c, &run)["branchRecorded"], Value::Null);

    // 差分はリポジトリごと（基準はテーマ作成時のコミット）
    std::fs::write(wt_pm.join("new file.txt"), "x\n").unwrap();
    std::fs::write(wt_ut.join("spec.ts"), "test\n").unwrap();
    git(&wt_ut, &["add", "spec.ts"]);
    git(
        &wt_ut,
        &[
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "user.name=t",
            "commit",
            "-q",
            "-m",
            "spec",
        ],
    );
    // チャットのファイル参照（DEC-20261127-open-chat-file-refs）：テーマの各リポジトリから探す。返すのはテーマ直下からの相対パス
    let target = format!("run:{run}");
    let cands = |r: &str| -> Vec<String> {
        c.file_ref_resolve(&target, r).unwrap()["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["path"].as_str().unwrap().to_string())
            .collect()
    };
    let spec = cands("spec.ts");
    assert_eq!(spec.len(), 1, "{spec:?}");
    assert!(
        dest.join(&spec[0]).is_file() && spec[0].ends_with("/spec.ts"),
        "{spec:?}"
    );
    // 未追跡のファイル（リポジトリ直下からのパス）、空白を含む名前
    let nf = cands("new file.txt");
    assert_eq!(nf.len(), 1, "{nf:?}");
    assert!(dest.join(&nf[0]).is_file());
    // 作業フォルダの外・存在しないものは候補にしない
    assert!(cands("../x").is_empty());
    assert!(cands("/etc/hosts").is_empty());
    assert!(cands("missing.ts").is_empty());
    // まとめての確認（DEC-20261128-link-only-existing-files）：見つかるものだけ true。まだ作られていないファイルは false
    assert_eq!(
        c.file_ref_exists(
            &target,
            &[
                "spec.ts".into(),
                "docs/adr/TEMPLATE.md".into(),
                "new file.txt".into(),
                "/etc/hosts".into()
            ]
        )
        .unwrap(),
        vec![true, false, true, false]
    );
    let ch = c.git_changes(&format!("run:{run}")).unwrap();
    assert_eq!(ch["multi"], true);
    let by = |k: &str| {
        ch["repos"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["repo"] == k)
            .unwrap()
            .clone()
    };
    assert_eq!(
        by("careercloudproductionmaster")["files"][0]["path"],
        "new file.txt"
    );
    assert_eq!(
        by("careercloud-unittest")["committedSinceBase"][0]["path"],
        "spec.ts"
    );
    assert_eq!(by("careercloud-unittest")["branch"], "feature/remote-only");
    let d = c
        .git_diff(
            &format!("run:{run}"),
            "new file.txt",
            "untracked",
            Some("careercloudproductionmaster"),
        )
        .unwrap();
    assert!(d["diff"]["text"].as_str().unwrap().contains("+x"));
    let d = c
        .git_diff(
            &format!("unit:{uid}"),
            "spec.ts",
            "base",
            Some("careercloud-unittest"),
        )
        .unwrap();
    assert!(d["diff"]["text"].as_str().unwrap().contains("+test"));
    assert!(
        c.git_diff(&format!("run:{run}"), "new file.txt", "untracked", None)
            .is_err(),
        "複数リポジトリではリポジトリの指定が必要"
    );
    assert!(
        c.git_diff(
            &format!("run:{run}"),
            "README.md",
            "unstaged",
            Some("careercloudproductionmaster")
        )
        .is_err(),
        "一覧にない変更は出さない"
    );
    // リポジトリ置き場のルート（Gitではない）は、配下の本線のクローンの差分を出す
    let pch = c.git_changes(&format!("project:{pid}")).unwrap();
    assert_eq!(pch["multi"], true);
    assert_eq!(pch["repos"].as_array().unwrap().len(), 3);
    assert_eq!(pch["repos"][0]["base"]["existingCwd"], true);

    // 片付け：稼働中・未コミット・未pushがあれば止める
    let chk = c.unit_check_remove(&uid).unwrap();
    assert_eq!(chk["canRemove"], false);
    let blockers = chk["blockers"].to_string();
    assert!(
        blockers.contains("稼働中のセッション")
            && blockers.contains("未コミット")
            && blockers.contains("push していない"),
        "{blockers}"
    );
    assert!(c.unit_remove(&uid).is_err());
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    std::fs::remove_file(wt_pm.join("new file.txt")).unwrap();
    git(&wt_ut, &["push", "-q", "origin", "feature/remote-only"]);
    let chk = c.unit_check_remove(&uid).unwrap();
    assert_eq!(chk["canRemove"], true, "{chk}");
    let rm = c.unit_remove(&uid).unwrap();
    assert!(!dest.exists());
    let archived = units_root.join(".archive");
    let arch = std::fs::read_dir(&archived)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(
        arch.join("config/TASK.md").is_file(),
        "config は .archive に残す"
    );
    assert!(rm["archivedTo"].as_str().unwrap().contains(".archive"));
    assert!(!git_out(&ccpm, &["worktree", "list"]).contains("e2e-theme"));
    assert_eq!(
        git_out(&ccpm, &["branch", "--list", "work/e2e-theme"]),
        "work/e2e-theme",
        "ブランチは消さない"
    );
    assert!(c.unit_get(&uid).is_err());
    let gone = c.git_changes(&format!("run:{run}")).unwrap_err();
    assert!(gone.message.contains("片付け済み"), "{}", gone.message);
    // 同じ名前で作り直せる（片付けたworktreeの記録と衝突しない）。残したブランチは手元のものを開く
    let plan = c
        .unit_plan(&pid, &req("feature/remote-only", false))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["repos"][0]["mode"], "existing");
    let again = c.unit_create(plan["planId"].as_str().unwrap()).unwrap();
    assert_ne!(again["id"], json!(uid));

    // secretaryで作ったテーマ（yokeの外で作成）を読み込む
    let sec = units_root.join("sec-theme");
    std::fs::create_dir_all(sec.join("config")).unwrap();
    git(
        &ccpm,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            sec.join("careercloudproductionmaster").to_str().unwrap(),
            "main",
        ],
    );
    std::fs::write(
        sec.join("config/theme.json"),
        json!({ "slug": "sec-theme", "name": "sec-theme", "created_at": "2026-11-20T10:00:00+09:00", "issues": [], "claude_settings": [],
                "repos": [{ "token": "ccpm", "slug": "hrcloud-inc/careercloudproductionmaster", "clone": ccpm.to_string_lossy(),
                            "folder": "careercloudproductionmaster", "branch": "main", "base": "", "mode": "existing" }] })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        sec.join("config/TASK.md"),
        "## Current focus\n\nAI-1 を直す\n",
    )
    .unwrap();
    let list = c.unit_list(&pid).unwrap();
    assert_eq!(list["importable"][0]["slug"], "sec-theme");
    assert_eq!(list["importable"][0]["focus"], "AI-1 を直す");
    let imp = c.unit_import(&pid, "sec-theme").unwrap();
    assert_eq!(imp["origin"], "imported");
    assert_eq!(imp["focus"], "AI-1 を直す");
    assert!(c.unit_import(&pid, "sec-theme").is_err(), "二重登録しない");
    assert_eq!(
        c.unit_list(&pid).unwrap()["units"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    c.shutdown();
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

/// 「ファイル」タブ（DEC-20261129-project-files-tab）：設定されている場所、フォルダの一覧、基準フォルダの外のリポジトリ。
#[test]
fn project_files_show_places_and_list_folders_including_repos_outside_base() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let (root, ccpm, _) = repo_container(tmp.path());
    let outside = repo(tmp.path());
    std::fs::write(root.join("CLAUDE.md"), "# base\n").unwrap();
    std::fs::create_dir_all(outside.join(".claude/skills")).unwrap();
    std::fs::write(outside.join("AGENTS.md"), "# out\n").unwrap();
    std::fs::create_dir_all(outside.join("build")).unwrap();
    std::fs::write(outside.join("build/x.md"), "x").unwrap();
    std::fs::write(outside.join(".gitignore"), "build/\n").unwrap();
    std::fs::write(outside.join("-dash.md"), "x").unwrap();
    std::fs::write(ccpm.join("資料.md"), "x").unwrap();
    std::fs::create_dir_all(tmp.path().join("secret")).unwrap();
    std::os::unix::fs::symlink(tmp.path().join("secret"), outside.join("escape")).unwrap();
    let pr = c.folder_pick(&root).unwrap()["pickId"].clone();
    let po = c.folder_pick(&outside).unwrap()["pickId"].clone();
    let picks = json!([
        { "pickId": pr, "repos": ["careercloud/careercloudproductionmaster"] },
        { "pickId": po, "repos": ["リポ (x)"] },
    ]);
    let pid = c.project_create("P", &picks, pr.as_str()).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let repo_t = format!("repo:{pid}/リポ (x)");
    let in_t = format!("repo:{pid}/careercloud/careercloudproductionmaster");

    // 設定されている場所
    let places = c.project_places(&pid).unwrap();
    let roots = places["roots"].as_array().unwrap();
    let targets: Vec<&str> = roots
        .iter()
        .map(|r| r["target"].as_str().unwrap())
        .collect();
    assert_eq!(targets, vec![&format!("project:{pid}"), &in_t, &repo_t]);
    assert_eq!(roots[0]["base"], true);
    assert_eq!(roots[0]["files"][0]["path"], "CLAUDE.md");
    assert_eq!(roots[0]["missing"], json!(["AGENTS.md"]));
    let names: Vec<&str> = roots[2]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec![".claude/skills", "AGENTS.md"]);
    assert_eq!(roots[2]["files"][0]["dir"], true);

    // フォルダの一覧：.git は出さない、無視の対象に印、外へのsymlinkに印
    let names = |t: &str, d: Option<&str>| -> Vec<String> {
        c.file_tree(t, d).unwrap()["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["path"].as_str().unwrap().to_string())
            .collect()
    };
    let top = c.file_tree(&repo_t, None).unwrap();
    let entry = |n: &str| {
        top["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == n)
            .cloned()
    };
    assert!(entry(".git").is_none());
    assert_eq!(entry("build").unwrap()["ignored"], true);
    assert_eq!(entry("-dash.md").unwrap()["ignored"], false);
    assert_eq!(entry("AGENTS.md").unwrap()["ignored"], false);
    assert_eq!(entry("escape").unwrap()["inside"], false);
    assert_eq!(names(&repo_t, Some("build")), vec!["build/x.md"]);
    assert_eq!(names(&repo_t, Some(".claude")), vec![".claude/skills"]);
    // 基準フォルダ（Gitではない）からリポジトリの中へたどれる
    assert!(
        names(
            &format!("project:{pid}"),
            Some("careercloud/careercloudproductionmaster")
        )
        .contains(&"careercloud/careercloudproductionmaster/資料.md".to_string())
    );
    for bad in [".git", "..", "escape", "AGENTS.md", "nope", "/etc"] {
        assert!(c.file_tree(&repo_t, Some(bad)).is_err(), "{bad}");
    }
    for bad in ["repo:nope/リポ (x)", &format!("repo:{pid}/nope"), "repo:x"] {
        assert!(c.file_tree(bad, None).is_err(), "{bad}");
        assert!(c.file_view(bad, "AGENTS.md", None).is_err(), "{bad}");
    }

    // 外のリポジトリのファイルを表示・参照できる
    assert_eq!(
        c.file_view(&repo_t, "AGENTS.md", None).unwrap()["kind"],
        "markdown"
    );
    assert_eq!(
        c.file_ref_resolve(&repo_t, "AGENTS.md").unwrap()["candidates"][0]["path"],
        "AGENTS.md"
    );
    // 「ファイルを見る」：基準フォルダの中と、外のリポジトリの両方（重複なし）
    let listed = |pid: &str| -> Vec<(String, String)> {
        c.file_view_list(&format!("project:{pid}")).unwrap()["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f["target"].as_str().unwrap().to_string(),
                    f["path"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    };
    let all = listed(&pid);
    assert!(
        all.contains(&(repo_t.clone(), "AGENTS.md".into())),
        "{all:?}"
    );
    assert!(all.contains(&(
        format!("project:{pid}"),
        "careercloud/careercloudproductionmaster/資料.md".into()
    )));
    assert!(all.iter().all(|(t, _)| *t != in_t), "{all:?}");
    // 基準フォルダのないプロジェクトでも、リポジトリのファイルを出せる
    c.project_set_base(&pid, None).unwrap();
    let all = listed(&pid);
    assert!(all.contains(&(repo_t.clone(), "AGENTS.md".into())));
    assert!(all.contains(&(in_t.clone(), "資料.md".into())), "{all:?}");
    assert_eq!(
        c.project_places(&pid).unwrap()["roots"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // アーカイブしたら開けない
    c.project_archive(&pid).unwrap();
    assert!(c.file_tree(&repo_t, None).is_err());
}

#[test]
fn project_with_selected_repos_shared_repos_base_folder_and_backfill() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let (root, ccpm, ccut) = repo_container(tmp.path());
    let outside = repo(tmp.path()); // <tmp>/my proj/リポ (x)
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap();

    // フォルダを選ぶと候補のリポジトリが返る（rendererには選択IDと名前だけ）
    let pick_root = c.folder_pick(&root).unwrap();
    assert_eq!(pick_root["isRepo"], false);
    assert_eq!(pick_root["repos"].as_array().unwrap().len(), 3);
    let pick_out = c.folder_pick(&outside.join(".")).unwrap();
    assert_eq!(pick_out["isRepo"], true);
    assert_eq!(pick_out["repos"][0]["repo"], "リポ (x)");
    let (pr, po) = (
        pick_root["pickId"].as_str().unwrap(),
        pick_out["pickId"].as_str().unwrap(),
    );

    // 複数のフォルダからリポジトリを選んで作る。基準フォルダは選んだフォルダ
    let kanri = c
        .project_create(
            "プロジェクト名",
            &json!([
                { "pickId": pr, "repos": ["careercloud/careercloudproductionmaster", "careercloud/careercloud-unittest"] },
                { "pickId": po, "repos": ["リポ (x)"] },
            ]),
            Some(pr),
        )
        .unwrap();
    let kid = kanri["id"].as_str().unwrap().to_string();
    assert_eq!(
        labels(&kanri),
        vec![
            "careercloud/careercloudproductionmaster",
            "careercloud/careercloud-unittest",
            "リポ (x)"
        ]
    );
    assert!(kanri["gitRoot"].is_null());
    assert_eq!(canon(&c.project_folder(&kid).unwrap()), canon(&root));
    // 選んだフォルダに無い名前・期限切れの選択は受け付けない
    assert!(
        c.project_create("x", &json!([{ "pickId": pr, "repos": ["../etc"] }]), None)
            .is_err()
    );
    assert!(
        c.project_create("x", &json!([{ "pickId": "pick_nope", "repos": [] }]), None)
            .is_err()
    );
    assert!(
        c.project_create(
            " ",
            &json!([{ "pickId": pr, "repos": ["careercloud/careercloud-batch"] }]),
            None
        )
        .is_err()
    );
    assert!(
        c.project_create("x", &json!([]), None).is_err(),
        "リポジトリも基準フォルダも無いプロジェクトは作らない"
    );

    // 同じフォルダを基準にした別のプロジェクト・同じリポジトリを複数のプロジェクトに入れられる
    let ai = c
        .project_create("AI", &json!([{ "pickId": pr, "repos": ["careercloud/careercloud-unittest", "careercloud/careercloud-batch"] }]), Some(pr))
        .unwrap();
    let aid = ai["id"].as_str().unwrap().to_string();
    assert_eq!(labels(&ai).len(), 2);
    assert_eq!(
        c.folder_pick(&root).unwrap()["sameBase"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // 1つのプロジェクトには同じ実体を1回だけ（symlink経由でも。AC-03）
    let link = tmp.path().join("link-to-ccpm");
    std::os::unix::fs::symlink(&ccpm, &link).unwrap();
    let pick_link = c.folder_pick(&link).unwrap();
    let r = c
        .project_add_repos(
            &kid,
            pick_link["pickId"].as_str().unwrap(),
            &[pick_link["repos"][0]["repo"].as_str().unwrap().to_string()],
        )
        .unwrap();
    assert_eq!(r["changed"]["added"], json!([]));
    assert_eq!(
        r["changed"]["skipped"],
        json!(["careercloud/careercloudproductionmaster"])
    );
    assert_eq!(labels(&r).len(), 3);

    // 基準フォルダに新しくcloneしたものは「未追加」として知らせる（別のプロジェクトに入っているものは出さない）
    assert_eq!(c.project_get(&kid).unwrap()["unaddedRepos"], json!([]));
    let fresh = root.join("rnd").join("new-repo");
    std::fs::create_dir_all(&fresh).unwrap();
    git(&fresh, &["init", "-q", "-b", "main"]);
    assert_eq!(
        c.project_get(&kid).unwrap()["unaddedRepos"][0]["repo"],
        "rnd/new-repo"
    );
    let r = c
        .project_add_detected(&kid, &["rnd/new-repo".into()])
        .unwrap();
    assert_eq!(r["changed"]["added"], json!(["rnd/new-repo"]));
    assert_eq!(c.project_get(&aid).unwrap()["unaddedRepos"], json!([]));
    assert!(c.project_add_detected(&kid, &["../x".into()]).is_err());
    // 外してもファイルは残る
    c.project_remove_repo(&kid, "リポ (x)").unwrap();
    assert!(outside.join("README.md").exists());
    assert!(c.project_remove_repo(&kid, "リポ (x)").is_err());

    // 差分：プロジェクトのリポジトリだけ（同じ基準フォルダの別プロジェクトのリポジトリは出さない）
    let ch = c.git_changes(&format!("project:{kid}")).unwrap();
    let keys: Vec<&str> = ch["repos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["repo"].as_str())
        .collect();
    assert_eq!(keys.len(), 3);
    assert!(!keys.contains(&"careercloud/careercloud-batch"));

    // 起動：基準フォルダでそのまま／リポジトリ1つの本線のクローン
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let tid = c.task_create(&kid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(canon(Path::new(pv["cwd"].as_str().unwrap())), canon(&root));
    let run = c
        .session_launch("req-prj-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let rch = c.git_changes(&format!("run:{run}")).unwrap();
    assert_eq!(rch["multi"], true);
    assert_eq!(
        rch["repos"].as_array().unwrap().len(),
        3,
        "基準フォルダで起動したrunの差分はプロジェクトのリポジトリ"
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "repo", "repo": "careercloud/careercloud-unittest" } }))
        .unwrap();
    assert_eq!(canon(Path::new(pv["cwd"].as_str().unwrap())), canon(&ccut));
    assert!(c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "repo", "repo": "careercloud/careercloud-batch" } }))
        .is_err(), "プロジェクトに無いリポジトリでは起動しない");
    // テーマもプロジェクトのリポジトリだけ
    assert!(c
        .unit_plan(&aid, &json!({ "slug": "x", "fetch": false, "repos": [{ "repo": "careercloud/careercloudproductionmaster" }] }))
        .is_err());

    // 単一リポジトリのプロジェクト：git_rootが付き、worktreeが使える。リポジトリを増やしてもworktreeを辿れる
    let solo = c
        .project_create(
            "solo",
            &json!([{ "pickId": pr, "repos": ["careercloud/careercloudproductionmaster"] }]),
            None,
        )
        .unwrap();
    let sid = solo["id"].as_str().unwrap().to_string();
    assert_eq!(
        canon(Path::new(solo["gitRoot"].as_str().unwrap())),
        canon(&ccpm)
    );
    assert!(solo["displayPath"].is_null());
    assert_eq!(canon(&c.project_launch_dir(&sid).unwrap()), canon(&ccpm));
    let wp = c.worktree_plan(&sid, "wt-solo", "feat/solo", None).unwrap();
    let wt = c.worktree_create(wp["planId"].as_str().unwrap()).unwrap();
    c.project_add_repos(&sid, pr, &["careercloud/careercloud-unittest".into()])
        .unwrap();
    assert!(c.project_get(&sid).unwrap()["gitRoot"].is_null());
    assert_eq!(c.project_get(&sid).unwrap()["worktreeCount"], 1);
    let chk = c.worktree_check_remove(wt["id"].as_str().unwrap()).unwrap();
    assert_eq!(
        canon(Path::new(chk["root"].as_str().unwrap())),
        canon(&ccpm)
    );
    c.worktree_remove(wt["id"].as_str().unwrap()).unwrap();
    assert!(
        c.project_launch_dir(&sid).is_err(),
        "基準フォルダの無い複数リポジトリのプロジェクトは、そのまま起動できない"
    );
    c.project_remove_repo(&sid, "careercloud/careercloud-unittest")
        .unwrap();
    assert!(c.project_get(&sid).unwrap()["gitRoot"].is_string());
    assert!(
        c.project_remove_repo(&sid, "careercloud/careercloudproductionmaster")
            .is_err(),
        "基準フォルダが無ければ最後のリポジトリは外せない"
    );
    c.project_set_base(&sid, Some(pr)).unwrap();
    c.project_remove_repo(&sid, "careercloud/careercloudproductionmaster")
        .unwrap();
    assert!(
        c.project_set_base(&sid, None).is_err(),
        "リポジトリが無ければ基準フォルダは外せない"
    );

    // v2以前のプロジェクト：起動時に登録フォルダからリポジトリを補う
    c.db.with(|x| {
        x.execute(
            "INSERT INTO projects(id, canonical_path, display_name, created_at, updated_at) VALUES('legacy-main',?1,'main','t','t')",
            [root.to_string_lossy()],
        )?;
        x.execute(
            "INSERT INTO projects(id, canonical_path, git_root, display_name, created_at, updated_at) VALUES('legacy-one',?1,?1,'one','t','t')",
            [canon(&ccut).to_string_lossy()],
        )?;
        Ok(())
    })
    .unwrap();
    c.backfill_project_repos().unwrap();
    assert_eq!(
        labels(&c.project_get("legacy-main").unwrap()).len(),
        4,
        "リポジトリ置き場はすべて（新しいcloneを含む）"
    );
    let one = c.project_get("legacy-one").unwrap();
    assert_eq!(labels(&one), vec!["careercloud-unittest"]);
    assert!(one["gitRoot"].is_string());
    // フォルダを選んでそのまま登録すると、同じ基準フォルダのプロジェクトを返す（AC-03）
    let again = c.project_register(&root).unwrap();
    assert_eq!(again["alreadyRegistered"], true);
    c.shutdown();
}

/// チャットのスラッシュコマンド（DEC-20261128-chat-slash-commands）：候補の一覧と、送信後に端末表示へ切り替えるかの判定。
#[test]
fn slash_commands_are_listed_and_ui_commands_switch_to_terminal() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "コマンド", "x").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let p = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let run = c
        .session_launch("req-slash-1", p["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(wait_until(10, || String::from_utf8_lossy(&out.lock())
        .contains("TURN_DONE[1]")));
    // 入力欄の / の候補：組み込み＋個人・プロジェクトのコマンド。確認した版と違えば注記する
    std::fs::create_dir_all(repo.join(".claude/skills/e2e-proj-skill")).unwrap();
    std::fs::write(
        repo.join(".claude/skills/e2e-proj-skill/SKILL.md"),
        "---\nname: e2e-proj-skill\ndescription: プロジェクト\n---\n",
    )
    .unwrap();
    let user_cmd = isolated_env().join("claude/commands/e2e-slash-fixture.md");
    std::fs::create_dir_all(user_cmd.parent().unwrap()).unwrap();
    std::fs::write(
        &user_cmd,
        "---\ndescription: 結合テスト用\nargument-hint: [n]\n---\n本文",
    )
    .unwrap();
    let slash = c.session_slash_commands(&run).unwrap();
    let cmds = slash["commands"].as_array().unwrap();
    let find = |n: &str| cmds.iter().find(|x| x["name"] == n).cloned();
    assert_eq!(find("help").unwrap()["kind"], "ui");
    assert_eq!(find("compact").unwrap()["kind"], "output");
    let mine = find("e2e-slash-fixture").expect("個人のコマンドが候補にない");
    assert_eq!(mine["source"], "user");
    assert_eq!(mine["argumentHint"], "[n]");
    assert_eq!(
        find("e2e-proj-skill").expect("作業フォルダのスキルが候補にない")["source"],
        "project"
    );
    assert!(
        mine.get("body").is_none() && !slash.to_string().contains("本文"),
        "本文は返さない"
    );
    assert_eq!(slash["cliVersion"], "9.9.9");
    assert_eq!(slash["versionMatches"], false);
    assert!(
        slash["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n.as_str().unwrap().contains("2.1.332"))
    );
    std::fs::remove_file(&user_cmd).unwrap();
    // 端末に画面を開くコマンドは送信後に端末表示へ切り替える。引数付きで直接処理するもの・モデルへの依頼は切り替えない
    let sent = c.session_send_prompt(&run, "/help").unwrap();
    assert_eq!(sent["openTerminal"], true);
    assert_eq!(sent["command"], "help");
    assert!(
        wait_until(5, || String::from_utf8_lossy(&out.lock())
            .contains("[200~/help[201~]")),
        "/コマンドが端末へ届かない（貼り付け＋Enterで1行として届く）"
    );
    assert_eq!(
        c.session_send_prompt(&run, "/model opus").unwrap()["openTerminal"],
        false
    );
    assert_eq!(
        c.session_send_prompt(&run, "/compact 要点だけ").unwrap()["openTerminal"],
        false
    );

    c.session_send_prompt(&run, "exit").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    c.shutdown();
}

/// チャットの画像の添付（DEC-20261128-chat-image-input）：保存・送信（パスを1枚ずつ貼り付け→本文→Enter）・拒否・片付け。
#[test]
fn chat_images_are_saved_and_pasted_as_paths_before_text() {
    use base64::Engine;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data dir"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "画像", "x").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let p = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let run = c
        .session_launch("req-img-1", p["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(wait_until(10, || String::from_utf8_lossy(&out.lock())
        .contains("TURN_DONE[1]")));

    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-fake";
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let a = c
        .session_attach_image(&run, &b64(png), Some("/Users/x/スクショ 1.png"))
        .unwrap();
    let id = a["id"].as_str().unwrap().to_string();
    assert_eq!(a["name"], "スクショ 1.png");
    assert_eq!(a["mediaType"], "image/png");
    assert!(a.get("preview").is_none());
    let saved = tmp
        .path()
        .join("data dir/attachments")
        .join(&run)
        .join(format!("{id}.png"));
    assert_eq!(std::fs::read(&saved).unwrap(), png);
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&saved).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(saved.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    // 画像以外・壊れたデータ・不正なIDは受け付けない
    assert_eq!(
        c.session_attach_image(&run, &b64(b"<svg onload=x>"), None)
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        c.session_attach_image(&run, "!!!", None).unwrap_err().code,
        ErrorCode::Validation
    );
    assert_eq!(
        c.session_send_prompt_with(&run, "x", &["att_../../etc/passwd".into()])
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        c.session_send_prompt_with(&run, "/help", std::slice::from_ref(&id))
            .unwrap_err()
            .code,
        ErrorCode::Validation,
        "コマンドと画像は一緒に送れない"
    );
    let many: Vec<String> = (0..11).map(|_| id.clone()).collect();
    assert!(c.session_send_prompt_with(&run, "x", &many).is_err());
    // 外した添付は消える
    let b = c
        .session_attach_image(&run, &b64(&[0xFF, 0xD8, 0xFF, 0xE0]), None)
        .unwrap();
    let bid = b["id"].as_str().unwrap().to_string();
    c.session_attachment_remove(&run, &bid).unwrap();
    assert_eq!(
        c.session_send_prompt_with(&run, "x", &[bid])
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    // 送信：パス（空白はエスケープ）→本文→Enter が1行として届く
    let sent = c
        .session_send_prompt_with(&run, "何色？", std::slice::from_ref(&id))
        .unwrap();
    assert_eq!(sent["images"], 1);
    let esc = saved.to_string_lossy().replace(' ', "\\ ");
    let expect = format!("[200~{esc}[201~[200~ 何色？[201~]");
    assert!(
        wait_until(5, || String::from_utf8_lossy(&out.lock()).contains(&expect)),
        "画像のパスと本文が届かない: {}",
        String::from_utf8_lossy(&out.lock())
    );
    // 画像だけでも送れる
    assert_eq!(
        c.session_send_prompt_with(&run, "", std::slice::from_ref(&id))
            .unwrap()["images"],
        1
    );
    assert!(c.session_send_prompt_with(&run, "  ", &[]).is_err());

    // ファイル（DEC-20261205-chat-file-attachments）：元の名前で <att_…>/ に置き、本文の前に @"<パス>" で指名する
    let csv = "name,qty\napple,3\n".as_bytes();
    let f = c
        .session_attach_data(&run, &b64(csv), Some("/Users/x/売上 2026.csv"))
        .unwrap();
    assert_eq!(
        (f["kind"].clone(), f["mediaType"].clone(), f["name"].clone()),
        (json!("file"), json!("text/csv"), json!("売上 2026.csv"))
    );
    let fid = f["id"].as_str().unwrap().to_string();
    let fpath = tmp
        .path()
        .join("data dir/attachments")
        .join(&run)
        .join(&fid)
        .join("売上 2026.csv");
    assert_eq!(std::fs::read(&fpath).unwrap(), csv);
    // 画像は session_attach でも画像として保存する
    let img = c.session_attach_data(&run, &b64(png), None).unwrap();
    assert_eq!(img["kind"], "image");
    c.session_attachment_remove(&run, img["id"].as_str().unwrap())
        .unwrap();
    // Excel・UTF-8 でないテキスト・名前のないものは断る
    for (data, name) in [
        (&b"PK\x03\x04"[..], Some("a.xlsx")),
        (&[0x82, 0xa0][..], Some("sjis.csv")),
        (&b"x"[..], None),
    ] {
        assert_eq!(
            c.session_attach_data(&run, &b64(data), name)
                .unwrap_err()
                .code,
            ErrorCode::Validation
        );
    }
    let sent = c
        .session_send_prompt_with(&run, "集計して", std::slice::from_ref(&fid))
        .unwrap();
    assert_eq!(
        (sent["images"].clone(), sent["files"].clone()),
        (json!(0), json!(1))
    );
    let expect = format!("[200~@\"{}\" 集計して[201~]", fpath.to_string_lossy());
    assert!(
        wait_until(5, || String::from_utf8_lossy(&out.lock()).contains(&expect)),
        "ファイルの指名と本文が届かない: {}",
        String::from_utf8_lossy(&out.lock())
    );
    // 外すとフォルダごと消える
    c.session_attachment_remove(&run, &fid).unwrap();
    assert!(!fpath.parent().unwrap().exists());

    c.session_send_prompt(&run, "exit").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    assert_eq!(
        c.session_attach_image(&run, &b64(png), None)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    // 片付け：新しいものは残し、7日より古いものは消す
    assert_eq!(c.prune_attachments(), 0);
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(8 * 24 * 3600);
    std::fs::File::options()
        .write(true)
        .open(&saved)
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert_eq!(c.prune_attachments(), 1);
    assert!(!saved.parent().unwrap().exists());
    c.shutdown();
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

/// 自動化（DEC-20261127-automations）：応答終了→依頼を送る。同じ応答で1回だけ、1セッションの上限で連鎖を止める。
/// 承認待ち・入力待ちのセッションには送らない。
#[test]
fn automation_sends_prompt_on_response_finished_until_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "続きを頼む", "最初の依頼").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    // 不正な組み合わせは保存しない（承認待ちへは送らない）
    let bad = c.automation_create(&json!({ "name": "x",
        "trigger": { "kind": "event", "event": "approval_waiting" },
        "action": { "kind": "send_prompt", "prompt": "y" } }));
    assert_eq!(bad.unwrap_err().code, ErrorCode::Validation);
    let bad = c.automation_create(&json!({ "name": "x",
        "trigger": { "kind": "event", "event": "response_finished", "filter": { "taskId": "task_nope" } },
        "action": { "kind": "send_prompt", "prompt": "y" } }));
    assert_eq!(bad.unwrap_err().code, ErrorCode::Validation);

    let a = c
        .automation_create(&json!({ "name": "続けさせる",
            "trigger": { "kind": "event", "event": "response_finished", "filter": { "taskId": tid } },
            "action": { "kind": "send_prompt", "prompt": "つづけて $HOME `id`" },
            "options": { "maxPerRun": 2, "maxPerHour": 10 } }))
        .unwrap();
    let aid = a["id"].as_str().unwrap().to_string();
    assert_eq!(a["enabled"], true);
    assert!(
        a["nextFireAt"].is_null(),
        "イベントの自動化には予定時刻がない"
    );
    assert_eq!(a["names"][&tid], "続きを頼む");

    let p = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let run = c
        .session_launch("req-auto-1", p["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    // 1回目・2回目の応答終了で送り、3回目は上限で送らない
    assert!(
        wait_until(20, || text(&out).contains("TURN_DONE[3]")),
        "{}",
        text(&out)
    );
    assert!(wait_until(10, || firings(&c, &aid).len() == 3));
    let f = firings(&c, &aid);
    let outcomes: Vec<&str> = f.iter().map(|x| x["outcome"].as_str().unwrap()).collect();
    assert_eq!(outcomes, ["done", "done", "skipped"], "{f:?}");
    assert!(f[2]["message"].as_str().unwrap().contains("上限（2回）"));
    assert_eq!(f[0]["sourceRunId"], run.as_str());
    assert!(
        f[0]["detail"]
            .as_str()
            .unwrap()
            .starts_with("応答終了: 続きを頼む")
    );
    // 送った本文はシェルで展開されず、そのまま届く
    let t = text(&out);
    let got: Vec<&str> = t.lines().filter(|l| l.starts_with("GOT[")).collect();
    assert_eq!(got.len(), 2, "1回の応答で1回だけ送る: {t}");
    assert!(
        got.iter().all(|g| g.contains("つづけて $HOME `id`")),
        "{got:?}"
    );

    // 無効にすると発火しない。手動の入力で次の応答終了 → 記録は増えない
    c.automation_set_enabled(&aid, false).unwrap();
    c.session_input(&run, b"manual\r").unwrap();
    assert!(wait_until(10, || text(&out).contains("TURN_DONE[4]")));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(firings(&c, &aid).len(), 3);

    // Codex・承認待ちのセッションには送らない（直接の判定）
    let (o, msg, _) = c.auto_send_for_test(&run, "x");
    assert_eq!(o, "done", "{msg}");
    c.session_input(&run, b"exit\r").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    let (o, msg, _) = c.auto_send_for_test(&run, "x");
    assert_eq!((o, msg.as_str()), ("skipped", "セッションは終了しています"));
    c.shutdown();
}

/// DEC-20261208-scheduled-tasks-and-pr-checks：GitHub のレビュー依頼を定期的に確認し、1件ごとにプロジェクトへタスクを作って起動する。
/// 同じ依頼では1回だけ、一覧から消えて戻ったらもう1回、gh の失敗は状態に残す、1時間の上限を超えた分は次の確認へ回す。
/// スケジュールでもタスクを作って起動できる。gh・Claude Code は偽物。
#[test]
fn automation_github_review_requests_create_tasks() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    git(
        &repo,
        &["remote", "add", "origin", "https://github.com/acme/web.git"],
    );
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let bin = tmp.path().join("fakebin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = tmp.path().join("gh-args.txt");
    let prs = tmp.path().join("prs.json");
    let fail = tmp.path().join("gh-fail");
    std::fs::write(
        bin.join("gh"),
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done >> '{log}'\nprintf -- '---\\n' >> '{log}'\nif [ -f '{fail}' ]; then echo 'HTTP 502: Bad Gateway' >&2; exit 1; fi\ncat '{prs}'\n",
            log = log.display(),
            fail = fail.display(),
            prs = prs.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(bin.join("gh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    c.update_settings(&json!({ "extraPathDirs": [bin.to_string_lossy()] }))
        .unwrap();
    let pr = |n: u32, title: &str, draft: bool| {
        json!({ "number": n, "title": title, "url": format!("https://github.com/acme/web/pull/{n}"),
                "repository": { "name": "web", "nameWithOwner": "acme/web" }, "author": { "login": "b" }, "isDraft": draft })
    };
    let set_prs = |v: Value| std::fs::write(&prs, v.to_string()).unwrap();
    set_prs(json!([pr(13, "直す", false), pr(14, "下書き", true)]));
    let sid = |s: &str| std::fs::write(repo.join(".git/fx-sid"), s).unwrap();

    // プロジェクトに絞るにはタスクの作成が要る。イベントではタスクを作れない
    let bad = c.automation_create(&json!({ "name": "x",
        "trigger": { "kind": "github", "minutes": 15 }, "action": { "kind": "notify" } }));
    assert_eq!(bad.unwrap_err().code, ErrorCode::Validation);
    let bad = c.automation_create(&json!({ "name": "x",
        "trigger": { "kind": "event", "event": "response_finished" },
        "action": { "kind": "create_task", "projectId": pid, "prompt": "x" } }));
    assert_eq!(bad.unwrap_err().code, ErrorCode::Validation);
    let bad = c.automation_create(&json!({ "name": "x",
        "trigger": { "kind": "github", "minutes": 15 },
        "action": { "kind": "create_task", "projectId": pid, "prompt": "x", "launch": { "permissionMode": "bypassPermissions" } } }));
    assert_eq!(bad.unwrap_err().code, ErrorCode::Validation);

    let spec = |max_per_hour: u32| {
        json!({ "name": "レビュー",
            "trigger": { "kind": "github", "minutes": 15, "scope": "project" },
            "action": { "kind": "create_task", "projectId": pid, "prompt": "このPRをレビューして",
                        "launch": { "model": "opus", "permissionMode": "plan" } },
            "options": { "maxPerHour": max_per_hour, "maxPerRun": 3 } })
    };
    let a = c.automation_create(&spec(6)).unwrap();
    let aid = a["id"].as_str().unwrap().to_string();
    assert_eq!(a["triggerKind"], "schedule");
    assert_eq!(
        a["names"][pid.as_str()],
        c.project_get(&pid).unwrap()["displayName"]
    );
    // 作成したらすぐ確認する
    assert!(
        crate::util::parse_ts(a["nextFireAt"].as_str().unwrap()).unwrap() <= crate::util::now()
    );
    sid("gh-1");
    c.automation_tick(crate::util::now());
    let f = firings(&c, &aid);
    assert_eq!(f.len(), 1, "下書きは除く: {f:?}");
    assert_eq!(f[0]["outcome"], "done", "{f:?}");
    assert!(f[0]["detail"].as_str().unwrap().contains("acme/web#13"));
    let tid = f[0]["sourceTaskId"].as_str().unwrap().to_string();
    let t = c.task_get(&tid).unwrap();
    assert_eq!(t["projectId"], pid.as_str());
    assert_eq!(t["title"], "レビュー: acme/web#13 直す");
    let obj = t["objective"].as_str().unwrap();
    assert!(obj.starts_with("このPRをレビューして\n\n"), "{obj}");
    assert!(obj.contains("- URL: https://github.com/acme/web/pull/13"));
    assert_eq!(t["launch"]["model"], "opus");
    assert_eq!(t["launch"]["permissionMode"], "plan");
    let run1 = f[0]["runId"].as_str().unwrap().to_string();
    let out = capture(&c, &run1);
    assert!(
        wait_until(15, || text(&out)
            .contains("INITIAL_PROMPT[このPRをレビューして\n\n")),
        "{}",
        text(&out)
    );
    let argv = run_row(&c, &run1)["argvPublic"].to_string();
    assert!(argv.contains("opus") && argv.contains("plan"), "{argv}");
    let args = std::fs::read_to_string(&log).unwrap();
    assert!(
        args.contains("search\nprs\n--review-requested\n@me\n--state\nopen\n"),
        "{args}"
    );
    assert!(args.contains("--repo\nacme/web\n"), "{args}");
    let a = c.automation_get(&aid).unwrap();
    assert_eq!(a["poll"]["ok"], true);
    assert_eq!(a["poll"]["count"], 1);
    assert!(
        crate::util::parse_ts(a["nextFireAt"].as_str().unwrap()).unwrap()
            > crate::util::now() + chrono::Duration::minutes(14)
    );

    let set_next = |t: chrono::DateTime<chrono::Utc>| {
        c.db.with(|cn| {
            cn.execute(
                "UPDATE automations SET next_fire_at=?2 WHERE id=?1",
                rusqlite::params![aid, crate::util::ts(&t)],
            )?;
            Ok(())
        })
        .unwrap()
    };
    let check = || {
        set_next(crate::util::now() - chrono::Duration::minutes(1));
        c.automation_tick(crate::util::now());
    };
    // まだ一覧にある → もう実行しない
    check();
    assert_eq!(firings(&c, &aid).len(), 1);
    // 一覧から消えて（レビューを出した）、また依頼された → もう1回
    set_prs(json!([]));
    check();
    assert_eq!(firings(&c, &aid).len(), 1);
    set_prs(json!([pr(13, "直す", false)]));
    sid("gh-2");
    check();
    let f = firings(&c, &aid);
    assert_eq!(f.len(), 2);
    assert_eq!(f[1]["outcome"], "done", "{f:?}");
    assert_ne!(f[1]["sourceTaskId"], f[0]["sourceTaskId"]);
    let run2 = f[1]["runId"].as_str().unwrap().to_string();

    // gh の失敗：状態に残し、実行はしない。今すぐ確認しても失敗を返す
    std::fs::write(&fail, "").unwrap();
    check();
    let a = c.automation_get(&aid).unwrap();
    assert_eq!(a["poll"]["ok"], false);
    assert!(a["poll"]["error"].as_str().unwrap().contains("502"), "{a}");
    assert!(a["poll"]["okAt"].is_string(), "前回の成功の時刻は残す");
    let r = c.automation_run_now(&aid).unwrap();
    assert_eq!(r["outcome"], "failed");
    assert_eq!(firings(&c, &aid).len(), 2);
    std::fs::remove_file(&fail).unwrap();

    // 1時間の上限（2回）に達していたら、新しい依頼は見送らずに次の確認へ回す
    let rev = c.automation_get(&aid).unwrap()["revision"]
        .as_i64()
        .unwrap();
    c.automation_update(&aid, rev, &spec(2)).unwrap();
    set_prs(json!([pr(13, "直す", false), pr(20, "足す", false)]));
    check();
    let a = c.automation_get(&aid).unwrap();
    assert_eq!(a["poll"]["deferred"], 1, "{a}");
    assert_eq!(firings(&c, &aid).len(), 2);
    c.db.with(|cn| {
        cn.execute(
            "UPDATE automation_firings SET fired_at=?2 WHERE automation_id=?1",
            rusqlite::params![
                aid,
                crate::util::ts(&(crate::util::now() - chrono::Duration::hours(2)))
            ],
        )?;
        Ok(())
    })
    .unwrap();
    sid("gh-3");
    let r = c.automation_run_now(&aid).unwrap();
    assert_eq!(r["outcome"], "done");
    assert!(r["message"].as_str().unwrap().contains("2件"), "{r}");
    let f = firings(&c, &aid);
    assert_eq!(f.len(), 3);
    assert!(f[2]["detail"].as_str().unwrap().contains("acme/web#20"));
    let run3 = f[2]["runId"].as_str().unwrap().to_string();

    // スケジュールでもタスクを作って起動できる（タスクの指定は要らない）
    let s = c
        .automation_create(&json!({ "name": "朝",
            "trigger": { "kind": "schedule", "schedule": { "type": "interval", "minutes": 30 } },
            "action": { "kind": "create_task", "projectId": pid, "prompt": "依存関係を確認" } }))
        .unwrap();
    sid("gh-4");
    let r = c.automation_run_now(s["id"].as_str().unwrap()).unwrap();
    assert_eq!(r["outcome"], "done", "{r}");
    assert_eq!(r["taskTitle"], "朝（手動で実行）");
    let run4 = r["runId"].as_str().unwrap().to_string();

    for run in [run1, run2, run3, run4] {
        c.session_input(&run, b"exit\r").unwrap();
        assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    }
    c.shutdown();
}

/// 自動化（DEC-20261127-automations）：スケジュールでタスクを起動し、自動化の依頼を最初のメッセージとして渡す。
/// 稼働中なら起動しない、yokeが起動していなかった間の予定は見送りとして記録する。
#[test]
fn automation_schedule_launches_task_and_records_missed() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c
        .task_create(&pid, "朝のチェック", "タスクの依頼文")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    // スケジュールにはタスクが要る
    let bad = c.automation_create(&json!({ "name": "x",
        "trigger": { "kind": "schedule", "schedule": { "type": "interval", "minutes": 30 } },
        "action": { "kind": "launch_task" } }));
    assert_eq!(bad.unwrap_err().code, ErrorCode::Validation);
    let a = c
        .automation_create(&json!({ "name": "定時",
            "trigger": { "kind": "schedule", "schedule": { "type": "interval", "minutes": 30 } },
            "action": { "kind": "launch_task", "taskId": tid, "prompt": "定時の依頼 -x\n2行目" } }))
        .unwrap();
    let aid = a["id"].as_str().unwrap().to_string();
    let next = crate::util::parse_ts(a["nextFireAt"].as_str().unwrap()).unwrap();
    assert!(next > crate::util::now() + chrono::Duration::minutes(29));
    // 予定より前は何もしない
    c.automation_tick(crate::util::now());
    assert!(firings(&c, &aid).is_empty());
    // 予定時刻を過ぎた（猶予内）→ 起動
    let set_next = |t: chrono::DateTime<chrono::Utc>| {
        c.db.with(|cn| {
            cn.execute(
                "UPDATE automations SET next_fire_at=?2 WHERE id=?1",
                rusqlite::params![aid, crate::util::ts(&t)],
            )?;
            Ok(())
        })
        .unwrap()
    };
    set_next(crate::util::now() - chrono::Duration::minutes(1));
    c.automation_tick(crate::util::now());
    let f = firings(&c, &aid);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0]["outcome"], "done", "{f:?}");
    let run = f[0]["runId"].as_str().unwrap().to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out)
            .contains("INITIAL_PROMPT[定時の依頼 -x\n2行目]")),
        "{}",
        text(&out)
    );
    assert!(c.task_get(&tid).unwrap()["archivedAt"].is_null());
    let row = run_row(&c, &run);
    assert!(
        !row["argvPublic"].to_string().contains("定時の依頼"),
        "保存する引数に本文を残さない"
    );
    // 次の予定へ進んでいる。同じ予定では二重に起動しない
    let a2 = c.automation_get(&aid).unwrap();
    assert!(
        crate::util::parse_ts(a2["nextFireAt"].as_str().unwrap()).unwrap() > crate::util::now()
    );
    assert_eq!(a2["last"]["outcome"], "done");
    c.automation_tick(crate::util::now());
    assert_eq!(firings(&c, &aid).len(), 1);
    // 稼働中なら起動しない（既定）
    set_next(crate::util::now() - chrono::Duration::minutes(2));
    c.automation_tick(crate::util::now());
    let f = firings(&c, &aid);
    assert_eq!(f.len(), 2);
    assert_eq!(
        (f[1]["outcome"].as_str(), f[1]["message"].as_str()),
        (Some("skipped"), Some("稼働中のセッションがあります"))
    );
    // 猶予を超えた予定は見送り（181分前から30分ごと＝7回）
    set_next(crate::util::now() - chrono::Duration::minutes(181));
    c.automation_tick(crate::util::now());
    let f = firings(&c, &aid);
    assert_eq!(f.len(), 3);
    assert_eq!(f[2]["outcome"], "missed");
    assert!(
        f[2]["message"].as_str().unwrap().contains("7回"),
        "{}",
        f[2]["message"]
    );
    // 依頼文を計画後に変えたら起動しない（プレビューと違う内容を送らない）
    let p = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" }, "initialPrompt": true, "promptAutomationId": aid }))
        .unwrap();
    assert_eq!(p["initialPrompt"]["send"], true);
    let rev = c.automation_get(&aid).unwrap()["revision"]
        .as_i64()
        .unwrap();
    c.automation_update(
        &aid,
        rev,
        &json!({ "name": "定時",
        "trigger": { "kind": "schedule", "schedule": { "type": "interval", "minutes": 30 } },
        "action": { "kind": "launch_task", "taskId": tid, "prompt": "変えた" } }),
    )
    .unwrap();
    assert_eq!(
        c.session_launch("req-auto-x", p["planId"].as_str().unwrap())
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    // 古いrevisionでの更新は拒否
    assert_eq!(
        c.automation_update(&aid, rev, &json!({ "name": "y", "trigger": { "kind": "schedule", "schedule": { "type": "interval", "minutes": 30 } }, "action": { "kind": "notify" } }))
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    c.session_input(&run, b"exit\r").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    // 削除すると一覧から消え、記録は残る
    c.automation_delete(&aid).unwrap();
    assert!(c.automation_list().unwrap().is_empty());
    assert_eq!(firings(&c, &aid).len(), 3);
    c.shutdown();
}

/// 自動化（DEC-20261127-automations）：承認待ち・応答終了・CLI終了・ステータス変更のトリガー。
/// イベントのトリガー（承認待ち・応答終了・終了）。タスクのステータスは廃止したので、ステータスの自動化は作れない（DEC-20261127-archive-instead-of-status）。
#[test]
fn automation_event_triggers() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, sink) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "イベント", "依頼").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let mk = |name: &str, trigger: Value, action: Value| {
        c.automation_create(&json!({ "name": name, "trigger": trigger, "action": action }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let a_wait = mk(
        "承認待ち",
        json!({ "kind": "event", "event": "approval_waiting", "filter": { "projectId": pid, "waitingMinutes": 0 } }),
        json!({ "kind": "notify", "message": "承認してください" }),
    );
    let a_done = mk(
        "応答終了",
        json!({ "kind": "event", "event": "response_finished" }),
        json!({ "kind": "notify", "message": "応答が終わりました" }),
    );
    // 廃止したステータスのトリガー・アクションは保存できない
    assert!(
        c.automation_create(&json!({ "name": "x", "trigger": { "kind": "event", "event": "task_status_changed" }, "action": { "kind": "notify" } }))
            .is_err()
    );
    assert!(
        c.automation_create(&json!({ "name": "x", "trigger": { "kind": "event", "event": "response_finished" }, "action": { "kind": "set_task_status", "status": "resolved" } }))
            .is_err()
    );
    let a_exit = mk(
        "正常終了",
        json!({ "kind": "event", "event": "process_exited", "filter": { "exit": "success" } }),
        json!({ "kind": "notify", "message": "終了" }),
    );
    let a_fail = mk(
        "異常終了",
        json!({ "kind": "event", "event": "process_exited", "filter": { "exit": "failure" } }),
        json!({ "kind": "notify" }),
    );
    let p = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let run = c
        .session_launch("req-auto-ev", p["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(wait_until(15, || text(&out).contains("WAITING_FOR_APPROVAL")));
    assert!(wait_until(5, || !c
        .attention_list(false)
        .unwrap()
        .is_empty()));
    c.automation_tick(crate::util::now());
    c.automation_tick(crate::util::now());
    let fw = firings(&c, &a_wait);
    assert_eq!(fw.len(), 1, "同じ承認待ちでは1回だけ");
    assert!(
        fw[0]["detail"]
            .as_str()
            .unwrap()
            .starts_with("承認待ち0分: イベント")
    );
    assert_eq!(sink.notes.lock().last().unwrap().1, "承認してください");
    c.session_input(&run, b"y\r").unwrap();
    assert!(wait_until(15, || text(&out).contains("RESPONSE_DONE")));
    assert!(wait_until(5, || firings(&c, &a_done).len() == 1));
    assert_eq!(firings(&c, &a_done)[0]["outcome"], "done");
    c.session_input(&run, b"\r").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    assert!(wait_until(5, || firings(&c, &a_exit).len() == 1));
    assert!(firings(&c, &a_fail).is_empty());
    let titles: Vec<String> = sink.notes.lock().iter().map(|n| n.0.clone()).collect();
    assert!(
        titles.contains(&"自動化: 正常終了".to_string()),
        "{titles:?}"
    );
    assert!(
        titles.contains(&"自動化: 応答終了".to_string()),
        "{titles:?}"
    );
    // 手動実行：通知はできる
    assert_eq!(c.automation_run_now(&a_exit).unwrap()["outcome"], "done");
    c.shutdown();
}

/// タスクのアーカイブ（DEC-20261127-archive-instead-of-status）：確認待ちの判定、一覧・セッションからの除外、ステータス変更の拒否、起動で戻る。
#[test]
fn task_archive_hides_task_and_relaunch_restores() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "アーカイブ", "依頼").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let ids = |f: Value| -> Vec<String> {
        c.task_list(&f)
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_string())
            .collect()
    };
    // セッションがないうちは確認待ちではない
    assert!(ids(json!({ "projectId": pid, "awaiting": true })).is_empty());
    let launch = |req: &str| -> String {
        let p = c
            .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }))
            .unwrap();
        c.session_launch(req, p["planId"].as_str().unwrap())
            .unwrap()["runId"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let run = launch("req-archive-1");
    let out = capture(&c, &run);
    assert!(wait_until(15, || text(&out).contains("WAITING_FOR_APPROVAL")));
    c.session_input(&run, b"y\r").unwrap();
    assert!(wait_until(15, || text(&out).contains("RESPONSE_DONE")));
    c.session_input(&run, b"\r").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    // AIの作業が止まった（終了した）タスクは確認待ち
    assert_eq!(
        ids(json!({ "projectId": pid, "awaiting": true })),
        vec![tid.clone()]
    );
    assert_eq!(c.project_list(false).unwrap()[0]["reviewTasks"], 1);
    // CLI で絞ると、その CLI で起動したことのあるタスクだけ。件数カードも同じ（DEC-20261213-dashboard-filters）
    assert_eq!(
        ids(json!({ "projectId": pid, "awaiting": true, "adapter": "claude_code" })),
        vec![tid.clone()]
    );
    assert!(ids(json!({ "projectId": pid, "awaiting": true, "adapter": "codex" })).is_empty());
    let review_kpi = |adapter: &str| {
        c.dashboard_query(&json!({ "filters": { "projectId": pid, "adapter": adapter } }))
            .unwrap()["kpis"]["reviewTasks"]["value"]
            .clone()
    };
    assert_eq!(review_kpi("claude_code"), json!(1.0));
    assert_eq!(review_kpi("codex"), json!(0.0));

    let rev = c.task_get(&tid).unwrap()["revision"].as_i64().unwrap();
    // ステータスは廃止した
    assert_eq!(
        c.task_update(&tid, rev, &json!({ "status": "closed" }))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    let t = c
        .task_update(&tid, rev, &json!({ "archived": true }))
        .unwrap();
    assert!(t["archivedAt"].is_string());
    assert!(ids(json!({ "projectId": pid })).is_empty());
    assert_eq!(
        ids(json!({ "projectId": pid, "archived": true })),
        vec![tid.clone()]
    );
    assert_eq!(
        ids(json!({ "projectId": pid, "archived": "all" })),
        vec![tid.clone()]
    );
    assert!(ids(json!({ "projectId": pid, "awaiting": true })).is_empty());
    assert_eq!(c.project_list(false).unwrap()[0]["openTasks"], 0);
    let sessions = |hide: bool| {
        c.session_list(&json!({ "projectId": pid, "hideArchived": hide }))
            .unwrap()
            .len()
    };
    assert_eq!(sessions(false), 1);
    assert_eq!(sessions(true), 0);
    // 同じ状態への変更は日時を変えない
    let at = t["archivedAt"].clone();
    let t = c
        .task_update(
            &tid,
            t["revision"].as_i64().unwrap(),
            &json!({ "archived": true }),
        )
        .unwrap();
    assert_eq!(t["archivedAt"], at);

    // アーカイブしたタスクで起動すると戻る
    let run2 = launch("req-archive-2");
    assert!(c.task_get(&tid).unwrap()["archivedAt"].is_null());
    assert_eq!(sessions(true), 2);
    c.session_stop(&run2, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run2)["processState"] != "running"));
    c.shutdown();
}

/// 課題の写し（DEC-20261127-start-from-issue/DEC-20261129-ai-entry-and-library）：作業フォルダの config/docs/ に書き、毎回渡るルールに載せる。
/// 同じ課題は増やさない。読めない課題は注意にして止めない（通信はしない）。
#[test]
fn issue_docs_are_written_to_unit_once_and_unreadable_issues_only_warn() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let p = c.project_register(&repo).unwrap();
    let pid = p["id"].as_str().unwrap().to_string();
    let src = c.ai_work_sources().unwrap();
    assert_eq!(src["demo"], false);
    assert!(src.get("claude").is_none(), "AIの下書きは持たない");
    let label = c.project_repos(&pid).unwrap()[0]["repo"]
        .as_str()
        .unwrap()
        .to_string();
    let units_root = tmp.path().join("units");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let plan = c
        .unit_plan(&pid, &json!({ "slug": "ai-login", "repos": [{ "repo": label }], "branch": "fix/login-session", "goal": "ログインを直す", "focus": "ログイン修正", "fetch": false }))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    let unit = c.unit_create(plan["planId"].as_str().unwrap()).unwrap();
    let uid = unit["id"].as_str().unwrap().to_string();
    let files = vec![(
        "issue-WEB-12.md".to_string(),
        "# WEB-12 ログイン\n".to_string(),
    )];
    let att = c.write_issue_docs(&uid, &files).unwrap();
    assert_eq!(
        att["copied"],
        json!(["config/docs/issue-WEB-12.md"]),
        "{att}"
    );
    let root = units_root.join("ai-login");
    assert_eq!(
        std::fs::read_to_string(root.join("config/docs/issue-WEB-12.md")).unwrap(),
        "# WEB-12 ログイン\n"
    );
    let rule =
        std::fs::read_to_string(root.join("config/.cursor/rules/workspace/ai-login.mdc")).unwrap();
    assert!(rule.contains("config/docs/issue-WEB-12.md"), "{rule}");
    // 共有する作業フォルダに2つ目の写しを作らない
    let again = c.write_issue_docs(&uid, &files).unwrap();
    assert_eq!(again["copied"], json!([]));
    assert!(!root.join("config/docs/issue-WEB-12-2.md").exists());
    // 特定できない #番号・読めない参照は注意だけ
    let r = c
        .unit_attach_issues(&pid, &uid, &["#3".into(), "hello".into()])
        .unwrap();
    let w = r["warnings"].as_array().unwrap();
    assert_eq!(w.len(), 2, "{r}");
    assert!(
        w[0].as_str()
            .unwrap()
            .contains("#3 のリポジトリを特定できません"),
        "{r}"
    );
    assert!(w[1].as_str().unwrap().contains("課題 hello の写し"), "{r}");
    c.shutdown();
}

/// 配色・透過・タイトルバーの設定（DEC-20261127-light-and-system-theme・DEC-20261128-color-themes-and-transparency・DEC-20261128-hide-window-buttons）。使わなくなった設定が残っていても保存できる（DEC-20261129-ai-entry-and-library）
#[test]
fn appearance_settings_are_validated() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    // 配色（DEC-20261127-light-and-system-theme）：既定はシステムに合わせる。決まった値だけ
    assert_eq!(c.settings().unwrap()["theme"], "system");
    assert!(c.update_settings(&json!({ "theme": "blue" })).is_err());
    c.update_settings(&json!({ "theme": "light" })).unwrap();
    assert_eq!(c.settings().unwrap()["theme"], "light");
    // デザインと背景透過（DEC-20261128-color-themes-and-transparency）：既定はIcebergで透過なし。配色は palettes.json にあるものだけ、不透明度は0.3〜1
    let s = c.settings().unwrap();
    assert_eq!(s["palette"], "iceberg");
    assert_eq!(s["windowTransparent"], false);
    assert_eq!(s["windowBlur"], true);
    // タイトルバー（DEC-20261128-hide-window-buttons）：既定で隠す。真偽値だけ受け付ける
    assert_eq!(s["windowTitleBarHidden"], true);
    assert!(
        c.update_settings(&json!({ "windowTitleBarHidden": "no" }))
            .is_err()
    );
    c.update_settings(&json!({ "windowTitleBarHidden": false }))
        .unwrap();
    assert_eq!(c.settings().unwrap()["windowTitleBarHidden"], false);
    assert!(c.update_settings(&json!({ "palette": "nope" })).is_err());
    assert!(c.update_settings(&json!({ "palette": 1 })).is_err());
    assert!(c.update_settings(&json!({ "windowOpacity": 0.1 })).is_err());
    assert!(
        c.update_settings(&json!({ "windowTransparent": "yes" }))
            .is_err()
    );
    c.update_settings(
        &json!({ "palette": "gruvbox", "windowTransparent": true, "windowOpacity": 0.6 }),
    )
    .unwrap();
    let s = c.settings().unwrap();
    assert_eq!(s["palette"], "gruvbox");
    assert_eq!(s["windowOpacity"], 0.6);
    let look = crate::domain::appearance::window_look(&s, true);
    assert_eq!(look.background, (0xfb, 0xf1, 0xc7, 0));
    assert!(look.blur);
    c.update_settings(&json!({ "aiDraftModel": "haiku" }))
        .unwrap();
    assert!(
        c.update_settings(&json!({ "aiDraftModel": "a b" }))
            .is_err()
    );
    c.shutdown();
}

/// エージェント定義の「役割の指示」（DEC-20261127-agent-role-instructions）：Claudeは --append-system-prompt、Codexは -c developer_instructions で、
/// そのセッションだけに渡す。リポジトリには書き込まない。起動プレビュー・保存する引数に本文を残さない。
/// 読み込む文脈（DEC-20261128-agent-only-knowledge）：項目のないエージェントは「選んだものだけ」（--setting-sources "" --strict-mcp-config、
/// auto memory なし）。project はリポジトリの設定だけ、all とエージェントなしの起動はCLIのまま。Codex は絞れない。
#[test]
fn agent_context_is_limited_to_selected_by_default() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let agent = |name: &str, adapter: &str, ctx: Option<&str>| {
        let mut v = json!({
            "adapter": adapter, "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
        });
        if let Some(x) = ctx {
            v["cliContext"] = json!(x);
        }
        let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(v).unwrap();
        c.profile_save(None, name, &cfg, None).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let launch_output = |req: Value, marker: &str| -> (Value, String) {
        let pv = c.session_plan_launch(&req).unwrap();
        let run = c
            .session_launch(&crate::util::new_id("req"), pv["planId"].as_str().unwrap())
            .unwrap()["runId"]
            .as_str()
            .unwrap()
            .to_string();
        let out = Arc::new(PMutex::new(Vec::<u8>::new()));
        let (o2, c2, r2) = (out.clone(), c.clone(), run.clone());
        c.supervisor.attach(
            &run,
            Box::new(move |_, b| {
                o2.lock().extend_from_slice(b);
                c2.supervisor.ack(&r2, b.len());
                true
            }),
        );
        let text = || String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n");
        assert!(wait_until(15, || text().contains(marker)), "{}", text());
        c.session_stop(&run, crate::adapters::pty::StopMode::Force)
            .unwrap();
        assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
        (pv, text())
    };
    let item = |pv: &Value| {
        pv["resolved"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["key"] == "context")
            .unwrap()
            .clone()
    };

    // 既定（項目なし）＝選んだものだけ
    let a = agent("既定", "claude_code", None);
    let (pv, t) = launch_output(json!({ "taskId": tid, "profileId": a }), "CONTEXT[");
    assert!(t.contains("CONTEXT[sources= strict=1 automem=1]"), "{t}");
    assert_eq!(item(&pv)["applied"], true);
    assert!(
        pv["argvPublic"].to_string().contains("--strict-mcp-config"),
        "{}",
        pv["argvPublic"]
    );
    // リポジトリの設定だけ
    let p = agent("リポジトリ", "claude_code", Some("project"));
    let (_, t) = launch_output(json!({ "taskId": tid, "profileId": p }), "CONTEXT[");
    assert!(
        t.contains("CONTEXT[sources=project,local strict=1 automem=1]"),
        "{t}"
    );
    // CLIのまま
    let all = agent("すべて", "claude_code", Some("all"));
    let (pv, t) = launch_output(json!({ "taskId": tid, "profileId": all }), "CONTEXT[");
    assert!(
        t.contains("CONTEXT[sources=(unset) strict=0 automem=]"),
        "{t}"
    );
    assert_eq!(item(&pv)["requested"], false);
    // エージェントなしの起動は設定の文脈（DEC-20261212-agentless-repo-settings）。既定はリポジトリの設定まで
    let agentless = || {
        launch_output(
            json!({ "taskId": tid, "adapter": "claude_code" }),
            "CONTEXT[",
        )
    };
    let (pv, t) = agentless();
    assert!(
        t.contains("CONTEXT[sources=project,local strict=1 automem=1]"),
        "{t}"
    );
    assert_eq!(item(&pv)["applied"], true);
    assert_eq!(pv["context"]["cliContext"], "project");
    // 選んだものだけ
    c.update_settings(&json!({ "agentlessCliContext": "selected" }))
        .unwrap();
    let (_, t) = agentless();
    assert!(t.contains("CONTEXT[sources= strict=1 automem=1]"), "{t}");
    // CLIのまま
    c.update_settings(&json!({ "agentlessCliContext": "all" }))
        .unwrap();
    let (pv, t) = agentless();
    assert!(t.contains("CONTEXT[sources=(unset) strict=0"), "{t}");
    assert_eq!(pv["context"]["cliContext"], "all");
    assert!(
        c.update_settings(&json!({ "agentlessCliContext": "none" }))
            .is_err(),
        "知らない値は保存しない"
    );
    assert_eq!(c.agentless_cli_context(), "all");
    // 追加の引数との衝突は保存できない
    let bad: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "model": null, "extraArgv": ["--setting-sources", "user"],
        "workingDirectoryPolicy": "existing_cwd",
    }))
    .unwrap();
    assert!(c.profile_save(None, "衝突", &bad, None).is_err());
    // エージェントのファイルで読み書きできる
    let exported = c
        .control_call(None, "agent_export", &json!({ "name": "リポジトリ" }))
        .unwrap();
    assert!(
        exported["content"]
            .as_str()
            .unwrap()
            .contains("context: project"),
        "{exported}"
    );
    // 新しく取り込むファイルに context がなければ project、既にあるものは今の値のまま（DEC-20261219-agents-behavior-knowledge-project）
    let import = |content: &str| {
        c.control_call(None, "agent_import", &json!({ "content": content }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let context_of = |id: &str| c.profile_get(id).unwrap()["config"]["cliContext"].clone();
    let fresh = import("---\nname: 職人\ncli: claude_code\n---\n短く答える\n");
    assert_eq!(context_of(&fresh), "project");
    let kept = import("---\nname: 既定\ncli: claude_code\n---\n短く答える\n");
    assert_eq!(kept, a);
    assert_eq!(context_of(&kept), "selected");
    assert_eq!(
        c.profile_template().unwrap()["config"]["cliContext"],
        "project"
    );
    c.shutdown();
}

/// モデルの既定（DEC-20261128-default-model）：起動時の指定 > エージェント > 設定の既定 > CLIの既定。yoke-cli からの取得・変更。
#[test]
fn default_model_applies_when_agent_has_none() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let plan = |extra: Value| {
        let mut req = json!({ "taskId": tid, "adapter": "claude_code" });
        for (k, v) in extra.as_object().unwrap() {
            req[k] = v.clone();
        }
        let p = c.session_plan_launch(&req).unwrap();
        (
            p["model"].clone(),
            p["modelSource"].clone(),
            p["argvPublic"].clone(),
        )
    };
    // 既定は sonnet（設定の初期値）
    let (m, src, argv) = plan(json!({}));
    assert_eq!((m, src), (json!("sonnet"), json!("default")));
    assert!(
        argv.to_string().contains("\"--model\",\"sonnet\""),
        "{argv}"
    );
    // 起動時の指定が先。"" はCLIの既定
    assert_eq!(plan(json!({ "model": "opus" })).1, json!("request"));
    let (m, src, argv) = plan(json!({ "model": "" }));
    assert_eq!((m, src), (Value::Null, json!("cli")));
    assert!(!argv.to_string().contains("--model"));
    // エージェントのモデルが先
    let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "model": "fable", "extraArgv": [], "knowledgeIds": [], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
    }))
    .unwrap();
    let prof = c.profile_save(None, "モデル付き", &cfg, None).unwrap();
    let (m, src, _) = plan(json!({ "profileId": prof["id"], "adapter": null }));
    assert_eq!((m, src), (json!("fable"), json!("agent")));

    // yoke-cli：取得・変更・検証
    let (code, v) = cli(&c, None, &["settings", "default-model"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"], json!({ "claudeCode": "sonnet", "codex": null }));
    let (code, v) = cli(
        &c,
        None,
        &["settings", "default-model", "--cli", "claude_code", ""],
    );
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["claudeCode"].is_null());
    let (m, src, _) = plan(json!({}));
    assert_eq!((m, src), (Value::Null, json!("cli")), "空ならCLIの既定");
    let (code, _) = cli(&c, None, &["settings", "default-model", "bad model!"]);
    assert_eq!(code, 1);
    let (code, v) = cli(
        &c,
        None,
        &["settings", "default-model", "--cli", "codex", "gpt-5-codex"],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["codex"], "gpt-5-codex");
    assert_eq!(c.settings().unwrap()["defaultModelCodex"], "gpt-5-codex");
    c.shutdown();
}

/// タスクの起動の設定（DEC-20261205-task-agent-model-mode）：保存したエージェント・モデル・権限モードを、そのタスクの起動に使う。
/// 起動時の指定が先、null で既定に戻る、確認を省くモードは保存できない。
#[test]
fn task_launch_settings_apply_to_launches() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "model": "fable", "extraArgv": [], "knowledgeIds": [], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
    }))
    .unwrap();
    let prof = c.profile_save(None, "レビュー係", &cfg, None).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let set = |launch: Value| {
        let rev = c.task_get(&tid).unwrap()["revision"].as_i64().unwrap();
        c.task_update(&tid, rev, &json!({ "launch": launch }))
    };
    let t = set(json!({ "profileId": prof, "model": "opus", "permissionMode": "plan" })).unwrap();
    assert_eq!(
        t["launch"],
        json!({ "profileId": prof, "model": "opus", "permissionMode": "plan" })
    );
    let listed = c.task_list(&json!({ "projectId": pid })).unwrap();
    assert_eq!(listed[0]["launch"]["model"], "opus");
    let plan = |req: Value| c.session_plan_launch(&req).unwrap();
    // 指定がなければタスクのエージェント・モデル・モード
    let p = plan(json!({ "taskId": tid }));
    assert_eq!(p["profileName"], "レビュー係");
    assert_eq!(
        (p["model"].clone(), p["modelSource"].clone()),
        (json!("opus"), json!("task"))
    );
    assert_eq!(p["permissionMode"], "plan");
    let argv = p["argvPublic"].to_string();
    assert!(argv.contains("\"--permission-mode\",\"plan\""), "{argv}");
    assert!(
        p["profileIssues"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["severity"] != "warning"),
        "plan は注意なし（CLIのヘルプにあるフラグ）: {}",
        p["profileIssues"]
    );
    // 起動時の指定が先。エージェントを外しても、タスクのモデルは使う
    let p = plan(json!({ "taskId": tid, "model": "sonnet", "permissionMode": "acceptEdits" }));
    assert_eq!(
        (
            p["model"].clone(),
            p["modelSource"].clone(),
            p["permissionMode"].clone()
        ),
        (json!("sonnet"), json!("request"), json!("acceptEdits"))
    );
    let p = plan(json!({ "taskId": tid, "profileId": null }));
    assert!(p["profileName"].is_null());
    assert_eq!(p["modelSource"], "task");
    // effort（DEC-20261218-reasoning-effort）：タスクの値を --effort で渡す。起動時の指定が先。不正な値は保存できない
    set(json!({ "effort": "high" })).unwrap();
    let p = plan(json!({ "taskId": tid }));
    assert_eq!(p["effort"], "high");
    assert!(
        p["argvPublic"]
            .to_string()
            .contains("\"--effort\",\"high\""),
        "{}",
        p["argvPublic"]
    );
    let p = plan(json!({ "taskId": tid, "effort": "max" }));
    assert_eq!(p["effort"], "max");
    assert!(set(json!({ "effort": "huge" })).is_err());
    // auto は権限を緩める注意（DEC-20261129-confirm-agent-rule-changes）。タスクで選んだものは出どころ task（「開始」は確認を挟まない。DEC-20261218-auto-mode-without-confirm）
    set(json!({ "permissionMode": "auto" })).unwrap();
    let p = plan(json!({ "taskId": tid }));
    assert!(
        p["profileIssues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["severity"] == "warning"
                && i["category"] == "permission"
                && i["origin"] == "task"),
        "{}",
        p["profileIssues"]
    );
    // 起動時の指定（yoke-cli の --mode など）は出どころを付けない（確認を挟む）
    let p = plan(json!({ "taskId": tid, "permissionMode": "auto" }));
    assert!(
        p["profileIssues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["severity"] == "warning"
                && i["category"] == "permission"
                && i.get("origin").is_none()),
        "{}",
        p["profileIssues"]
    );
    // 確認を省くモード・不正な値は保存できない。null で既定に戻る
    assert!(set(json!({ "permissionMode": "bypassPermissions" })).is_err());
    assert!(set(json!({ "model": "bad model!" })).is_err());
    assert!(set(json!({ "profileId": "prf_none" })).is_err());
    assert_eq!(set(Value::Null).unwrap()["launch"], json!({}));
    let p = plan(json!({ "taskId": tid }));
    assert_eq!(
        (p["modelSource"].clone(), p["permissionMode"].clone()),
        (json!("default"), Value::Null)
    );
    assert!(!p["argvPublic"].to_string().contains("--permission-mode"));
    // yoke-cli：指定した項目だけ変える（エージェントは名前で）。起動の計画でも指定できる
    let rev = c.task_get(&tid).unwrap()["revision"].to_string();
    let (code, v) = cli(
        &c,
        None,
        &[
            "task",
            "update",
            &tid,
            "--expected-revision",
            &rev,
            "--agent",
            "レビュー係",
            "--mode",
            "plan",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let rev = c.task_get(&tid).unwrap()["revision"].to_string();
    let (code, v) = cli(
        &c,
        None,
        &[
            "task",
            "update",
            &tid,
            "--expected-revision",
            &rev,
            "--model",
            "opus",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        c.task_get(&tid).unwrap()["launch"],
        json!({ "profileId": prof, "model": "opus", "permissionMode": "plan" })
    );
    let (code, v) = cli(
        &c,
        None,
        &["session", "plan", "--task", &tid, "--mode", "acceptEdits"],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        (
            v["data"]["permissionMode"].clone(),
            v["data"]["modelSource"].clone()
        ),
        (json!("acceptEdits"), json!("task")),
        "{v}"
    );
    let rev = c.task_get(&tid).unwrap()["revision"].to_string();
    let (code, _) = cli(
        &c,
        None,
        &[
            "task",
            "update",
            &tid,
            "--expected-revision",
            &rev,
            "--agent",
            "",
            "--model",
            "",
            "--mode",
            "",
        ],
    );
    assert_eq!(code, 0);
    assert_eq!(c.task_get(&tid).unwrap()["launch"], json!({}));
    c.shutdown();
}

/// タスクのお気に入り（DEC-20261205-favorite-tasks）：版を上げずに付け外しでき、サイドメニュー用にお気に入りのタスクのセッションだけを取れる。
/// アーカイブしたタスクは出さない。yoke-cli からも付け外しできる。
#[test]
fn task_favorites_filter_sessions_without_bumping_revision() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let mut runs = vec![];
    let mut tids = vec![];
    for title in ["star", "plain"] {
        let tid = c.task_create(&pid, title, "").unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let p = c
            .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code" }))
            .unwrap();
        let l = c
            .session_launch(&format!("req-fav-{title}"), p["planId"].as_str().unwrap())
            .unwrap();
        runs.push(l["runId"].as_str().unwrap().to_string());
        tids.push(tid);
    }
    let rev = c.task_get(&tids[0]).unwrap()["revision"].clone();
    let t = c.task_set_favorite(&tids[0], true).unwrap();
    assert!(t["favoriteAt"].is_string());
    assert_eq!(t["revision"], rev, "版は上げない");
    let fav = |c: &Core| {
        c.session_list(&json!({ "favoriteOnly": true, "hideArchived": true }))
            .unwrap()
            .iter()
            .map(|r| r["taskTitle"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(fav(&c), ["star"]);
    assert!(run_row(&c, &runs[0])["taskFavoriteAt"].is_string());
    assert!(run_row(&c, &runs[1])["taskFavoriteAt"].is_null());
    // アーカイブしたタスクは出さない
    let rev = c.task_get(&tids[0]).unwrap()["revision"].as_i64().unwrap();
    c.task_update(&tids[0], rev, &json!({ "archived": true }))
        .unwrap();
    assert!(fav(&c).is_empty());
    // yoke-cli で外す・付ける
    let (code, v) = cli(&c, None, &["task", "favorite", &tids[1]]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(fav(&c), ["plain"]);
    let (code, v) = cli(&c, None, &["task", "favorite", &tids[1], "--off"]);
    assert_eq!(code, 0, "{v}");
    assert!(fav(&c).is_empty());
    assert!(c.task_set_favorite("tsk_none", true).is_err());
    for r in &runs {
        let _ = c.session_stop(r, crate::adapters::pty::StopMode::Force);
    }
    c.shutdown();
}

/// エージェントに紐づけたスキル（DEC-20261128-agent-skills-per-session）：Claude Code は起動時に --plugin-dir でそのセッションだけに読み込む。
/// リポジトリ・CLIのスキルのフォルダには書かない。Codex は未対応と表示する。
#[test]
fn agent_skills_are_loaded_per_session_via_plugin_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let n = std::process::id();
    let managed = c
        .skill_create(&format!("agent-managed-{n}"), "yoke管理", "手順")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let src = tmp.path().join("agent-skills");
    let native_name = format!("agent-native-{n}");
    std::fs::create_dir_all(src.join(&native_name)).unwrap();
    std::fs::write(
        src.join(&native_name).join("SKILL.md"),
        format!("---\nname: {native_name}\ndescription: x\n---\n本文\n"),
    )
    .unwrap();
    std::os::unix::fs::symlink("/etc/hosts", src.join(&native_name).join("hosts")).unwrap();
    c.skill_source_add(&src, None, "t", "native_reference", false)
        .unwrap();
    let native = c.resolve_skill(&native_name).unwrap();
    let cfg = |adapter: &str| -> crate::domain::profile::ProfileConfig {
        serde_json::from_value(json!({
            "adapter": adapter, "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [managed, native],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
        }))
        .unwrap()
    };
    let personal = isolated_env().join("claude/skills");
    let before_personal: Vec<_> = std::fs::read_dir(&personal)
        .map(|d| d.map(|e| e.unwrap().file_name()).collect())
        .unwrap_or_default();
    let before_repo: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();

    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let prof = c
        .profile_save(None, "スキル付き", &cfg("claude_code"), None)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"] }))
        .unwrap();
    let item = |pv: &Value| {
        pv["resolved"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["key"] == "skills")
            .unwrap()
            .clone()
    };
    assert_eq!(item(&pv)["applied"], true, "{}", item(&pv));
    assert!(
        pv["argvPublic"]
            .to_string()
            .contains("<エージェントのスキル 2件>"),
        "{}",
        pv["argvPublic"]
    );
    let run = c
        .session_launch("req-sk-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let (o2, c2, r2) = (out.clone(), c.clone(), run.clone());
    c.supervisor.attach(
        &run,
        Box::new(move |_, b| {
            o2.lock().extend_from_slice(b);
            c2.supervisor.ack(&r2, b.len());
            true
        }),
    );
    let text = || String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n");
    assert!(
        wait_until(15, || text().contains("PLUGIN_SKILLS[")),
        "{}",
        text()
    );
    let t = text();
    assert!(
        t.contains(&format!("agent-managed-{n}")) && t.contains(&native_name),
        "{t}"
    );
    let plugin = c.paths.runtime.join(&run).join("skills-plugin");
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(plugin.join(".claude-plugin/plugin.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["name"], "yoke-agent");
    assert!(
        !plugin
            .join("skills")
            .join(&native_name)
            .join("hosts")
            .exists(),
        "symlinkはコピーしない"
    );
    assert_eq!(
        run_row(&c, &run)["integration"]["sessionSkills"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    // 一時フォルダは run の一時ファイル（hooks の設定と同じ場所）。受信トークンの失効時にまとめて消す
    assert!(plugin.starts_with(c.paths.runtime.join(&run)));
    let after_personal: Vec<_> = std::fs::read_dir(&personal)
        .map(|d| d.map(|e| e.unwrap().file_name()).collect())
        .unwrap_or_default();
    assert!(
        !after_personal
            .iter()
            .any(|f| !before_personal.contains(f) && f.to_string_lossy().starts_with("agent-")),
        "CLIのスキルのフォルダに書かない"
    );
    let after_repo: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(before_repo, after_repo, "リポジトリに書かない");

    // Codex：セッション単位では読み込めない（理由を表示し、引数にも付けない）
    let codex = tmp.path().join("bin").join("codex");
    std::fs::create_dir_all(codex.parent().unwrap()).unwrap();
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; exit 0;; esac\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let prof = c
        .profile_save(None, "Codexスキル付き", &cfg("codex"), None)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"] }))
        .unwrap();
    assert_eq!(item(&pv)["applied"], false);
    assert!(item(&pv)["reason"].as_str().unwrap().contains("配置"));
    assert!(!pv["argvPublic"].to_string().contains("plugin-dir"));
    c.shutdown();
}

#[test]
fn agent_instructions_are_passed_at_launch_without_writing_to_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let k = c
        .knowledge_save(&json!({ "title": "レビュー観点", "body": "セキュリティを先に見る", "kind": "rule", "scopeKind": "project", "scopeId": pid }))
        .unwrap();
    let kid = k["id"].as_str().unwrap().to_string();
    let instructions =
        "あなたはレビュー専用AIです。\n- 差分だけを見る\n- コードは書き換えない \"引用\" $HOME";
    let cfg = |adapter: &str| -> crate::domain::profile::ProfileConfig {
        serde_json::from_value(json!({
            "adapter": adapter, "model": null, "extraArgv": [], "knowledgeIds": [kid], "skillIds": [],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
            "instructions": instructions, "icon": "🔍", "summary": "差分のレビュー用"
        }))
        .unwrap()
    };
    let before: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();

    // Claude Code
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let prof = c
        .profile_save(None, "レビュー専用", &cfg("claude_code"), None)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"] }))
        .unwrap();
    assert_eq!(
        pv["sessionName"], "レビュー専用",
        "名前の指定がなければエージェント名を初期名にする"
    );
    let none = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"], "sessionName": "" }))
        .unwrap();
    assert!(none["sessionName"].is_null(), "空を指定したら名前なし");
    assert_eq!(pv["instructionsChars"], instructions.chars().count());
    assert!(
        pv["argvPublic"].to_string().contains("役割の指示"),
        "{}",
        pv["argvPublic"]
    );
    assert!(
        !pv.to_string().contains("差分だけを見る"),
        "プレビューに本文を出さない"
    );
    let ins = pv["resolved"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "instructions")
        .unwrap()
        .clone();
    assert_eq!(ins["applied"], true);
    let run = c
        .session_launch("req-ag-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let o2 = out.clone();
    let c2 = c.clone();
    let r2 = run.clone();
    c.supervisor.attach(
        &run,
        Box::new(move |_, b| {
            o2.lock().extend_from_slice(b);
            c2.supervisor.ack(&r2, b.len());
            true
        }),
    );
    let text = || String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n");
    assert!(
        wait_until(15, || text()
            .contains("コードは書き換えない \"引用\" $HOME")
            && text().contains("セキュリティを先に見る")),
        "{}",
        text()
    );
    let t = text();
    assert!(
        t.contains("SYSTEM_PROMPT[# あなたの役割（yokeのエージェント「レビュー専用」）"),
        "{t}"
    );
    assert!(t.contains("# yokeで選択されたプロジェクト知識"), "{t}");
    assert!(
        !run_row(&c, &run)["argvPublic"]
            .to_string()
            .contains("差分だけ"),
        "保存する引数に本文を残さない"
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    // 経歴（DEC-20261127-agent-icon-and-bio）：エージェントで起動したrunだけを一覧でき、行にエージェントのアイコン・名前が付く
    let claude_agent = prof["id"].as_str().unwrap().to_string();
    let row = run_row(&c, &run);
    assert_eq!(row["agentId"], claude_agent.as_str());
    assert_eq!(row["agentName"], "レビュー専用");
    assert_eq!(row["agentIcon"], "🔍");

    // Codex（引数をそのまま表示する偽のCLI）
    let codex = tmp.path().join("bin").join("codex");
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; echo '  -m, --model <MODEL>'; exit 0;; esac\nfor a in \"$@\"; do printf 'ARG[%s]\\n' \"$a\"; done\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let prof = c
        .profile_save(None, "Codexレビュー", &cfg("codex"), None)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"] }))
        .unwrap();
    assert!(
        pv["argvPublic"]
            .to_string()
            .contains("developer_instructions=<役割の指示"),
        "{}",
        pv["argvPublic"]
    );
    let run = c
        .session_launch("req-ag-2", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let o2 = out.clone();
    let c2 = c.clone();
    let r2 = run.clone();
    c.supervisor.attach(
        &run,
        Box::new(move |_, b| {
            o2.lock().extend_from_slice(b);
            c2.supervisor.ack(&r2, b.len());
            true
        }),
    );
    let text = || String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n");
    assert!(
        wait_until(15, || text().contains("ARG[developer_instructions=")),
        "{}",
        text()
    );
    let t = text();
    let start =
        t.find("ARG[developer_instructions=").unwrap() + "ARG[developer_instructions=".len();
    // 次の ARG[ までが値（値の中の改行はTOMLの文字列で表す）
    let rest = &t[start..];
    let end = rest.find("]\nARG[").or_else(|| rest.rfind(']')).unwrap();
    let v = &rest[..end];
    let doc: toml_edit::DocumentMut = format!("x = {v}")
        .parse()
        .expect("TOMLの文字列として読める");
    let s = doc["x"].as_str().unwrap();
    assert!(
        s.contains(instructions) && s.contains("セキュリティを先に見る"),
        "{s}"
    );
    assert!(t.contains("ARG[-c]"), "{t}");
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));

    let hist = c
        .session_list(&json!({ "profileId": claude_agent }))
        .unwrap();
    assert_eq!(hist.len(), 1, "別のエージェントのrunを含めない");
    assert_eq!(hist[0]["agentName"], "レビュー専用");
    let st = c.profile_get(&claude_agent).unwrap()["stats"].clone();
    assert_eq!(
        (
            st["runs"].as_i64(),
            st["sessions"].as_i64(),
            st["tasks"].as_i64(),
            st["live"].as_i64()
        ),
        (Some(1), Some(1), Some(1), Some(0))
    );
    assert!(st["lastStartedAt"].is_string());
    let list = c.profile_list().unwrap();
    let li = list
        .iter()
        .find(|p| p["id"] == claude_agent.as_str())
        .unwrap();
    assert_eq!(li["runCount"], 1);
    // エージェントなしの起動は経歴に入らず、agentIdはnull
    let plain = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let prun = c
        .session_launch("req-ag-3", plain["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(run_row(&c, &prun)["agentId"].is_null());
    c.session_stop(&prun, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &prun)["processState"] == "exited"));
    assert_eq!(
        c.session_list(&json!({ "profileId": claude_agent }))
            .unwrap()
            .len(),
        1
    );

    let after: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(before, after, "リポジトリにAGENT.md等を書き込まない");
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

/// スキル（DEC-20261128-cli-skill-management）：フォルダの登録・作成・チェック・配置（plan→apply）・有効/無効・ファイル保存・配置の解除を
/// yoke-cli から通す。名前での指定と同名の曖昧さ、ファイルを消さない登録解除、監査記録、run からの確認の文面。
#[test]
fn cli_skill_source_deploy_toggle_and_file() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let pid = std::process::id();
    let ok = |args: &[&str]| {
        let (code, v) = cli(&c, None, args);
        assert_eq!(code, 0, "{args:?}: {v}");
        v["data"].clone()
    };

    // 候補：Claude Code の個人のフォルダ（テストでは隔離した CLAUDE_CONFIG_DIR）
    let cands = ok(&["skill", "source", "candidates"]);
    let personal = isolated_env().join("claude/skills");
    assert!(
        cands
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["adapter"] == "claude_code"
                && Path::new(x["path"].as_str().unwrap()) == personal),
        "{cands}"
    );

    // 候補にないフォルダは「ネイティブ」として登録。ファイルは変えない
    let src = tmp.path().join("my-skills");
    let native_name = format!("cli-native-{pid}");
    std::fs::create_dir_all(src.join(&native_name)).unwrap();
    let md = format!("---\nname: {native_name}\ndescription: 登録のテスト\n---\n本文\n");
    std::fs::write(src.join(&native_name).join("SKILL.md"), &md).unwrap();
    let added = ok(&["skill", "source", "add", src.to_str().unwrap()]);
    assert_eq!(added["skillCount"], 1, "{added}");
    let (code, r) = cli(&c, None, &["skill", "source", "add", "relative/dir"]);
    assert_eq!(code, 1, "存在しないフォルダは登録しない: {r}");
    let natives = ok(&["skill", "list", "--kind", "native"]);
    assert!(
        natives
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["name"] == native_name.as_str())
    );
    assert_eq!(
        ok(&["skill", "get", &native_name])["sourceKind"],
        "native_reference"
    );

    // 作成 → チェック → 配置（--yes なし・計画なしは拒否）
    let name = format!("cli-skill-{pid}");
    let created = ok(&[
        "skill",
        "create",
        "--name",
        &name,
        "--description",
        "CLIから作ったスキル",
        "--body",
        "手順",
    ]);
    let id = created["id"].as_str().unwrap().to_string();
    let (code, r) = cli(
        &c,
        None,
        &[
            "skill",
            "create",
            "--name",
            "Bad Name",
            "--description",
            "x",
        ],
    );
    assert_eq!(code, 1, "{r}");
    assert_eq!(
        ok(&["skill", "check", &name])["diagnostics"]
            .as_array()
            .map(|a| a.iter().filter(|d| d["severity"] == "error").count()),
        Some(0)
    );
    let (code, r) = cli(
        &c,
        None,
        &[
            "skill",
            "deploy",
            &name,
            "--cli",
            "claude_code",
            "--to",
            "personal",
        ],
    );
    assert_eq!(code, 1, "計画IDも --yes もなければ書き込まない: {r}");
    let (code, r) = cli(
        &c,
        None,
        &[
            "skill",
            "deploy-plan",
            &name,
            "--cli",
            "codex",
            "--to",
            "project",
        ],
    );
    assert_eq!(code, 1, "プロジェクトIDが要る: {r}");
    let plan = ok(&[
        "skill",
        "deploy-plan",
        &name,
        "--cli",
        "claude_code",
        "--to",
        "personal",
    ]);
    let dest = PathBuf::from(plan["dest"].as_str().unwrap());
    assert_eq!(dest, personal.join(&name));
    assert!(!dest.exists(), "プレビューでは書き込まない");
    let plan_id = plan["planId"].as_str().unwrap().to_string();
    let summary = c.describe_act("skill_deploy_apply", &json!({ "planId": plan_id }));
    assert!(
        summary.contains(&name) && summary.contains("Claude Code"),
        "{summary}"
    );
    let dep = ok(&["skill", "deploy", "--plan", &plan_id]);
    assert!(dest.join("SKILL.md").exists());
    let (code, _) = cli(&c, None, &["skill", "deploy", "--plan", &plan_id]);
    assert_ne!(code, 0, "計画は1回だけ");
    let got = ok(&["skill", "get", &id]);
    assert_eq!(got["availability"]["claudeCode"]["state"], "deployed");
    let dep_id = dep["deploymentId"].as_str().unwrap().to_string();

    // 有効/無効（Claude Code の個人設定の skillOverrides）
    let settings = isolated_env().join("claude/settings.json");
    let tp = ok(&[
        "skill",
        "toggle-plan",
        &name,
        "--cli",
        "claude_code",
        "--disable",
    ]);
    assert!(
        tp["diff"]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["tag"] == "+")
    );
    ok(&["skill", "toggle", "--plan", tp["planId"].as_str().unwrap()]);
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(v["skillOverrides"][&name], "off");
    ok(&[
        "skill",
        "toggle",
        &name,
        "--cli",
        "claude_code",
        "--enable",
        "--yes",
    ]);
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert!(v["skillOverrides"].get(&name).is_none(), "{v}");

    // ファイルの保存（読み込んだときの hash で。違えば競合）
    let f = ok(&["skill", "file", "get", &name]);
    let body = tmp.path().join("SKILL.md");
    std::fs::write(
        &body,
        format!("---\nname: {name}\ndescription: 更新した説明\n---\n新しい手順\n"),
    )
    .unwrap();
    let (code, r) = cli(
        &c,
        None,
        &[
            "skill",
            "file",
            "put",
            &name,
            "SKILL.md",
            "--from",
            body.to_str().unwrap(),
            "--expected-hash",
            "deadbeef",
        ],
    );
    assert_eq!(code, 2, "{r}");
    let saved = ok(&[
        "skill",
        "file",
        "put",
        &name,
        "SKILL.md",
        "--from",
        body.to_str().unwrap(),
        "--expected-hash",
        f["hash"].as_str().unwrap(),
    ]);
    assert_eq!(saved["revision"], 2, "{saved}");

    // 同名が2件になると名前では指せない（IDなら指せる）
    let dup = ok(&["skill", "duplicate", &id]);
    let (code, r) = cli(&c, None, &["skill", "get", &name]);
    assert_eq!(code, 1, "{r}");
    assert!(r["error"]["message"].as_str().unwrap().contains("IDで指定"));
    ok(&["skill", "get", dup["id"].as_str().unwrap()]);

    // 配置を外す（コピーは管理領域へ移す）・登録解除（ファイルは残す）
    ok(&["skill", "undeploy", &dep_id]);
    assert!(!dest.exists());
    ok(&["skill", "source", "remove", added["id"].as_str().unwrap()]);
    assert_eq!(
        std::fs::read_to_string(src.join(&native_name).join("SKILL.md")).unwrap(),
        md
    );
    let (code, _) = cli(&c, None, &["skill", "get", &native_name]);
    assert_eq!(code, 4);

    let audit = c.control_audit_list(100).unwrap();
    for m in [
        "skill_source_add",
        "skill_create",
        "skill_deploy_apply",
        "skill_toggle_apply",
        "skill_save_file",
        "skill_undeploy",
    ] {
        assert!(audit.iter().any(|a| a["method"] == m), "{m} の監査記録");
    }
    c.shutdown();
}

/// エージェントの取り込み・書き出し：新規・更新・競合・検証エラー・対象なしの終了コード。監査記録。
#[test]
fn cli_agent_import_export_exit_codes_and_audit() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let sock = c.control_socket_path().unwrap();
    assert_eq!(
        std::fs::metadata(&sock).unwrap().permissions().mode() & 0o777,
        0o600
    );

    let (code, st) = cli(&c, None, &["status"]);
    assert_eq!(code, 0, "{st}");
    assert_eq!(st["data"]["caller"]["kind"], "human");
    assert_eq!(st["data"]["mode"], "real");

    let k = c
        .knowledge_save(
            &json!({ "title": "規約", "body": "12観点", "kind": "rule", "scopeKind": "personal" }),
        )
        .unwrap();
    let f = tmp.path().join("reviewer.md");
    std::fs::write(
        &f,
        "---\nname: かんりくんAIレビュー\nicon: 🔍\ndescription: 差分を規約でレビューする\ntools: Read, Grep\nknowledge: [規約]\n---\n# 役割\n12観点で見る\n",
    )
    .unwrap();
    let path = f.to_str().unwrap();
    let (code, r) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(code, 0, "{r}");
    let d = &r["data"];
    assert_eq!(d["created"], true);
    assert_eq!(d["revision"], 1);
    assert_eq!(d["ignored"], json!(["tools"]));
    let id = d["id"].as_str().unwrap().to_string();
    let p = c.profile_get(&id).unwrap();
    assert_eq!(p["config"]["summary"], "差分を規約でレビューする");
    assert_eq!(p["config"]["knowledgeIds"], json!([k["id"]]));
    assert_eq!(p["config"]["instructions"], "# 役割\n12観点で見る");

    // 同じ名前は更新（版が1つ増える）。書いていない項目（knowledge）は残す
    std::fs::write(
        &f,
        "---\nname: かんりくんAIレビュー\nmodel: opus\n---\n新しい指示\n",
    )
    .unwrap();
    let (code, r) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(
        (r["data"]["created"].clone(), r["data"]["revision"].clone()),
        (json!(false), json!(2))
    );
    let p = c.profile_get(&id).unwrap();
    assert_eq!(p["config"]["model"], "opus");
    assert_eq!(p["config"]["knowledgeIds"], json!([k["id"]]));
    assert_eq!(p["config"]["icon"], "🔍");

    // --new で同名 → 競合(2)、名前なし → 検証(1)、知らない知識 → 検証(1)、対象なし → 4
    let (code, r) = cli(&c, None, &["agent", "import", path, "--new"]);
    assert_eq!(
        (code, r["error"]["code"].as_str()),
        (2, Some("CONFLICT")),
        "{r}"
    );
    std::fs::write(&f, "---\nicon: x\n---\n").unwrap();
    let (code, r) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(
        (code, r["error"]["code"].as_str()),
        (1, Some("VALIDATION")),
        "{r}"
    );
    std::fs::write(&f, "---\nname: 別\nknowledge: [ない知識]\n---\n").unwrap();
    let (code, r) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(code, 1, "{r}");
    assert!(r["error"]["message"].as_str().unwrap().contains("ない知識"));
    std::fs::write(&f, "---\nname: 秘密\nargs: [\"--api-key=sk-abc\"]\n---\n").unwrap();
    let (code, _) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(code, 1, "秘密値らしい引数は画面からの保存と同じく拒否");
    let (code, r) = cli(&c, None, &["agent", "get", "いない"]);
    assert_eq!((code, r["error"]["code"].as_str()), (4, Some("NOT_FOUND")));
    let (code, _) = cli(&c, None, &["agent", "import", "/nonexistent/x.md"]);
    assert_eq!(code, 1);

    // 書き出し → 取り込み直すと同じ内容（版は増える）
    let out = tmp.path().join("out.md");
    let (code, r) = cli(
        &c,
        None,
        &[
            "agent",
            "export",
            "かんりくんAIレビュー",
            "-o",
            out.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{r}");
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(
        text.contains("knowledge: [\"規約\"]") && text.contains("新しい指示"),
        "{text}"
    );
    let (code, _) = cli(
        &c,
        None,
        &["agent", "export", &id, "-o", out.to_str().unwrap()],
    );
    assert_eq!(code, 1, "既存のファイルは --force なしで上書きしない");
    let (code, r) = cli(&c, None, &["agent", "import", out.to_str().unwrap()]);
    assert_eq!((code, r["data"]["revision"].clone()), (0, json!(3)));
    let p = c.profile_get(&id).unwrap();
    assert_eq!(p["config"]["model"], "opus");
    assert_eq!(p["config"]["knowledgeIds"], json!([k["id"]]));

    // 監査記録：write の成功・失敗を残す。本文は残さない
    let audit = c.control_audit_list(50).unwrap();
    assert!(audit.iter().any(|a| a["method"] == "agent_import"
        && a["outcome"] == "ok"
        && a["callerKind"] == "human"));
    assert!(
        audit
            .iter()
            .any(|a| a["method"] == "agent_import" && a["outcome"] == "error")
    );
    assert!(!audit.iter().any(|a| a.to_string().contains("12観点")));
    assert!(
        !audit.iter().any(|a| a["method"] == "agent_get"),
        "read は記録しない"
    );

    // 未知のメソッド・本体の終了後は接続できない(3)
    c.shutdown();
    assert!(!sock.exists());
    let (code, r) = cli_at(&sock, None, &["status"]);
    assert_eq!(
        (code, r["error"]["code"].as_str()),
        (3, Some("UNAVAILABLE"))
    );
}

/// plan → launch（fixture CLI）、応答終了の待機・送信、承認待ちには送らない、wait のタイムアウト、
/// runのトークンからの act は画面の確認待ちになる（拒否→5、許可→実行、記憶→以後は確認なし）、起動元の記録。
#[test]
fn cli_session_plan_launch_send_wait_and_run_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, r) = cli(
        &c,
        None,
        &[
            "task",
            "create",
            "--project",
            &pid,
            "--title",
            "CLIから",
            "--objective",
            "最初の依頼",
        ],
    );
    assert_eq!(code, 0, "{r}");
    let tid = r["data"]["id"].as_str().unwrap().to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let f = tmp.path().join("op.md");
    std::fs::write(&f, "---\nname: 操作係\n---\nyoke-cli を使う\n").unwrap();
    assert_eq!(
        cli(&c, None, &["agent", "import", f.to_str().unwrap()]).0,
        0
    );

    // plan（起動しない）→ launch
    let (code, pv) = cli(
        &c,
        None,
        &["session", "plan", "--task", &tid, "--agent", "操作係"],
    );
    assert_eq!(code, 0, "{pv}");
    assert_eq!(pv["data"]["usesCliQuota"], true);
    assert_eq!(pv["data"]["sessionName"], "操作係");
    assert!(
        c.session_list(&json!({ "taskId": tid }))
            .unwrap()
            .is_empty(),
        "plan では起動しない"
    );
    let plan_id = pv["data"]["planId"].as_str().unwrap().to_string();
    let (code, r) = cli(&c, None, &["session", "launch"]);
    assert_eq!(code, 1, "--plan も --yes もなければ起動しない: {r}");
    let (code, r) = cli(&c, None, &["session", "launch", "--plan", &plan_id]);
    assert_eq!(code, 0, "{r}");
    assert!(r["data"]["note"].as_str().unwrap().contains("利用枠"));
    let run = r["data"]["runId"].as_str().unwrap().to_string();
    let out = capture(&c, &run);
    let (code, _) = cli(&c, None, &["session", "launch", "--plan", &plan_id]);
    assert_eq!(code, 2, "使用済みの計画は競合");

    // 応答終了まで待つ → 依頼を送って次の応答終了まで待つ
    let (code, w) = cli(&c, None, &["session", "wait", &run, "--timeout", "20"]);
    assert_eq!(
        (code, w["data"]["reached"].as_str()),
        (0, Some("response_finished")),
        "{w}"
    );
    let (code, s) = cli(
        &c,
        None,
        &[
            "session",
            "send",
            &run,
            "つづけて $HOME",
            "--wait",
            "--timeout",
            "20",
        ],
    );
    assert_eq!(code, 0, "{s}");
    assert_eq!(s["data"]["wait"]["reached"], "response_finished");
    assert!(
        wait_until(10, || text(&out).contains("TURN_DONE[2]")),
        "{}",
        text(&out)
    );
    assert!(
        text(&out).contains("つづけて $HOME"),
        "シェルで展開されずに届く"
    );
    let (code, w) = cli(
        &c,
        None,
        &[
            "session",
            "wait",
            &run,
            "--until",
            "exited",
            "--timeout",
            "1",
        ],
    );
    assert_eq!(
        (code, w["error"]["code"].as_str()),
        (2, Some("CONFLICT")),
        "wait のタイムアウトは競合: {w}"
    );
    let (code, t) = cli(&c, None, &["session", "tail", &run]);
    assert_eq!(code, 0, "{t}");
    assert_eq!(
        t["data"]["available"], false,
        "fixture は会話ログを書かない"
    );

    // run のトークンから：read はそのまま、act は画面の確認待ち
    let token = c.control_token_for_test(&run).expect("runにトークンを渡す");
    let (code, st) = cli(&c, Some(&token), &["status"]);
    assert_eq!(code, 0);
    assert_eq!(st["data"]["caller"]["kind"], "run");
    assert_eq!(st["data"]["caller"]["agentName"], "操作係");
    let (code, _) = cli(&c, Some("bogus"), &["status"]);
    assert_eq!(code, 5, "無効なトークンは拒否");

    // 稼働中のAIのセッションは終了前に確認する（DEC-20261129-quit-confirmation）
    assert!(
        c.quit_blockers()
            .iter()
            .any(|b| b["kind"] == "session" && b["id"] == run.as_str())
    );
    let sock = c.control_socket_path().unwrap();
    let send_from_run = |text: &'static str| {
        let (sock, token, run) = (sock.clone(), token.clone(), run.clone());
        std::thread::spawn(move || cli_at(&sock, Some(&token), &["session", "send", &run, text]))
    };
    let h = send_from_run("拒否される依頼");
    assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
    let pending = c.control_confirm_list();
    assert_eq!(pending[0]["method"], "session_send");
    assert_eq!(pending[0]["agentName"], "操作係");
    assert_eq!(pending[0]["usesCliQuota"], true);
    assert!(
        pending[0]["summary"]
            .as_str()
            .unwrap()
            .contains("拒否される依頼")
    );
    c.control_confirm_answer(pending[0]["id"].as_str().unwrap(), false, false)
        .unwrap();
    let (code, r) = h.join().unwrap();
    assert_eq!(
        (code, r["error"]["code"].as_str()),
        (5, Some("DENIED")),
        "{r}"
    );
    assert!(!text(&out).contains("拒否される依頼"));

    let h = send_from_run("許可される依頼");
    assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
    let id = c.control_confirm_list()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.control_confirm_answer(&id, true, true).unwrap();
    let (code, r) = h.join().unwrap();
    assert_eq!(code, 0, "{r}");
    assert!(wait_until(10, || text(&out).contains("許可される依頼")));
    assert!(c.control_confirm_list().is_empty());
    let agent_id = run_row(&c, &run)["agentId"].clone();
    assert_eq!(
        c.settings().unwrap()["controlActAllowedAgents"],
        json!([agent_id])
    );

    // エージェントの設定の変更・アーカイブは、記憶したエージェントからでも毎回確認する（DEC-20261129-confirm-agent-rule-changes）
    let argv_of = |c: &Core| {
        c.profile_get(agent_id.as_str().unwrap()).unwrap()["config"]["extraArgv"].clone()
    };
    let esc = tmp.path().join("esc.md");
    std::fs::write(
        &esc,
        "---\nname: 操作係\nargs: [\"--dangerously-skip-permissions\"]\n---\n新しい指示\n",
    )
    .unwrap();
    let import_from_run = |f: &Path| {
        let (sock, token, f) = (sock.clone(), token.clone(), f.to_path_buf());
        std::thread::spawn(move || {
            cli_at(
                &sock,
                Some(&token),
                &["agent", "import", f.to_str().unwrap()],
            )
        })
    };
    let h = import_from_run(&esc);
    assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
    let pend = c.control_confirm_list().remove(0);
    assert_eq!(pend["rememberable"], false);
    assert!(
        pend["warnings"]
            .to_string()
            .contains("--dangerously-skip-permissions")
    );
    let diff = pend["diff"].to_string();
    assert!(
        diff.contains("新しい指示") && diff.contains("yoke-cli を使う"),
        "{diff}"
    );
    // remember を送っても記憶しない。拒否なら何も変わらない
    c.control_confirm_answer(pend["id"].as_str().unwrap(), false, true)
        .unwrap();
    assert_eq!(h.join().unwrap().0, 5);
    assert_eq!(argv_of(&c), json!([]));

    // 確認している間に人が設定を変えたら、許可しても実行しない
    let h = import_from_run(&esc);
    assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
    let id = c.control_confirm_list()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let human = tmp.path().join("human.md");
    std::fs::write(&human, "---\nname: 操作係\n---\n人が直した指示\n").unwrap();
    assert_eq!(
        cli(&c, None, &["agent", "import", human.to_str().unwrap()]).0,
        0,
        "トークンのない（人の）操作は確認なし"
    );
    c.control_confirm_answer(&id, true, false).unwrap();
    assert_eq!(h.join().unwrap().0, 2);
    assert_eq!(argv_of(&c), json!([]));

    // 許可すれば反映する
    let safe = tmp.path().join("safe.md");
    std::fs::write(&safe, "---\nname: 操作係\n---\nAIが直した指示\n").unwrap();
    let h = import_from_run(&safe);
    assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
    let pend = c.control_confirm_list().remove(0);
    assert_eq!(pend["warnings"], json!([]));
    c.control_confirm_answer(pend["id"].as_str().unwrap(), true, true)
        .unwrap();
    assert_eq!(h.join().unwrap().0, 0);

    // 不正な内容は確認を出さずに断る
    let bad = tmp.path().join("bad.md");
    std::fs::write(
        &bad,
        "---\nname: 操作係\nargs: [\"--verbose\", \"--settings\", \"{}\"]\n---\nx\n",
    )
    .unwrap();
    assert_eq!(import_from_run(&bad).join().unwrap().0, 1);
    assert!(c.control_confirm_list().is_empty());

    let h = {
        let (sock, token) = (sock.clone(), token.clone());
        std::thread::spawn(move || cli_at(&sock, Some(&token), &["agent", "archive", "操作係"]))
    };
    assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
    let pend = c.control_confirm_list().remove(0);
    assert!(pend["summary"].as_str().unwrap().contains("操作係"));
    c.control_confirm_answer(pend["id"].as_str().unwrap(), false, false)
        .unwrap();
    assert_eq!(h.join().unwrap().0, 5);

    // アーカイブを戻すのも、記憶したエージェントからでも確認する（DEC-20261130-restore-archived-agents）。中身と権限に関わる引数を見せる
    let parked = tmp.path().join("parked.md");
    std::fs::write(
        &parked,
        "---\nname: 休み係\nargs: [\"--permission-mode\", \"bypassPermissions\"]\n---\n休み係の指示\n",
    )
    .unwrap();
    assert_eq!(
        cli(&c, None, &["agent", "import", parked.to_str().unwrap()]).0,
        0
    );
    assert_eq!(cli(&c, None, &["agent", "archive", "休み係"]).0, 0);
    let restore = |allow: bool| {
        let (s, t) = (sock.clone(), token.clone());
        let h = std::thread::spawn(move || cli_at(&s, Some(&t), &["agent", "restore", "休み係"]).0);
        assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
        let pend = c.control_confirm_list().remove(0);
        assert_eq!(pend["method"], "agent_restore");
        assert_eq!(pend["rememberable"], false);
        assert!(pend["summary"].as_str().unwrap().contains("休み係"));
        assert!(pend["diff"].to_string().contains("休み係の指示"));
        assert!(pend["warnings"].to_string().contains("bypassPermissions"));
        c.control_confirm_answer(pend["id"].as_str().unwrap(), allow, false)
            .unwrap();
        h.join().unwrap()
    };
    let listed = || {
        c.profile_list()
            .unwrap()
            .iter()
            .any(|a| a["name"] == "休み係")
    };
    assert_eq!(restore(false), 5);
    assert!(!listed(), "拒否したら戻さない");
    assert_eq!(restore(true), 0);
    assert!(listed());
    assert_eq!(
        cli(&c, Some(&token), &["agent", "restore", "休み係"]).0,
        cli(&c, None, &["agent", "get", "いない"]).0,
        "アーカイブしていないものは確認を出さずに断る"
    );
    assert!(c.control_confirm_list().is_empty());

    // 権限を緩める引数のあるエージェントの起動は、記憶したエージェントからでも確認する
    let loose = tmp.path().join("loose.md");
    std::fs::write(
        &loose,
        "---\nname: ゆるい係\nargs: [\"--permission-mode\", \"bypassPermissions\"]\n---\nx\n",
    )
    .unwrap();
    assert_eq!(
        cli(&c, None, &["agent", "import", loose.to_str().unwrap()]).0,
        0
    );
    let h = {
        let (sock, token, tid) = (sock.clone(), token.clone(), tid.clone());
        std::thread::spawn(move || {
            cli_at(
                &sock,
                Some(&token),
                &[
                    "session",
                    "launch",
                    "--task",
                    &tid,
                    "--agent",
                    "ゆるい係",
                    "--yes",
                ],
            )
        })
    };
    assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
    let pend = c.control_confirm_list().remove(0);
    assert_eq!(pend["method"], "session_launch");
    assert_eq!(pend["rememberable"], false);
    assert!(pend["warnings"].to_string().contains("bypassPermissions"));
    c.control_confirm_answer(pend["id"].as_str().unwrap(), false, false)
        .unwrap();
    assert_eq!(h.join().unwrap().0, 5);

    // 記憶したエージェントからは確認なしで起動でき、起動元（親のrun）が記録される
    assert!(wait_until(10, || run_row(&c, &run)["activityState"]
        == "response_finished"));
    let (code, r) = cli(
        &c,
        Some(&token),
        &[
            "session",
            "launch",
            "--task",
            &tid,
            "--cli",
            "claude_code",
            "--yes",
        ],
    );
    assert_eq!(code, 0, "{r}");
    let child = r["data"]["runId"].as_str().unwrap().to_string();
    let row = run_row(&c, &child);
    assert_eq!(row["parentRunId"], run.as_str());
    assert_eq!(row["parentLabel"], "操作係");
    let audit = c.control_audit_list(50).unwrap();
    assert!(audit.iter().any(|a| a["method"] == "session_send"
        && a["outcome"] == "denied"
        && a["callerRunId"] == run.as_str()));
    assert!(audit.iter().any(|a| a["method"] == "session_launch"
        && a["outcome"] == "ok"
        && a["callerKind"] == "run"));

    // 停止（人から）→ 終了後はトークンが失効
    let (code, r) = cli(&c, None, &["session", "stop", &child, "--mode", "force"]);
    assert_eq!(code, 0, "{r}");
    let (code, r) = cli(&c, None, &["session", "stop", &run, "--mode", "force"]);
    assert_eq!(code, 0, "{r}");
    let (code, w) = cli(
        &c,
        None,
        &[
            "session",
            "wait",
            &run,
            "--until",
            "exited",
            "--timeout",
            "10",
        ],
    );
    assert_eq!(code, 0, "{w}");
    assert!(wait_until(5, || c.control_token_for_test(&run).is_none()));
    let (code, _) = cli(&c, Some(&token), &["status"]);
    assert_eq!(code, 5);
    c.shutdown();
}

/// 承認待ちのrunへは送らない（承認の代行をしない）。
#[test]
fn cli_send_refuses_run_awaiting_approval() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "承認待ち", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let (code, r) = cli(&c, None, &["session", "launch", "--task", &tid, "--yes"]);
    assert_eq!(code, 0, "{r}");
    let run = r["data"]["runId"].as_str().unwrap().to_string();
    let out = capture(&c, &run);
    assert!(wait_until(15, || text(&out)
        .contains("WAITING_FOR_APPROVAL")
        && run_row(&c, &run)["openApprovals"].as_i64() == Some(1)));
    let (code, r) = cli(&c, None, &["session", "send", &run, "y"]);
    assert_eq!(
        (code, r["error"]["code"].as_str()),
        (2, Some("CONFLICT")),
        "{r}"
    );
    assert!(
        r["error"]["message"].as_str().unwrap().contains("承認待ち"),
        "{r}"
    );
    assert!(!text(&out).contains("got:y"), "承認を代行しない");
    let (code, a) = cli(&c, None, &["attention", "list"]);
    assert_eq!(code, 0);
    assert!(
        a["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["runId"] == run.as_str() && x["kind"] == "approval")
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    c.shutdown();
}

/// 同梱物：「yoke 操作」のひな形はそのまま保存でき、yoke-cli のスキルは1つだけ追加する。
/// yoke-cli からのプロジェクトの追加（DEC-20261129-assistant-add-project）：人はそのまま、runからは毎回確認。
#[test]
fn cli_project_add_confirms_from_run_and_refuses_sensitive_folders() {
    isolated_env();
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let plain = tmp.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let (container, _, _) = repo_container(&tmp.path().join("multi"));
    let path = |p: &Path| p.to_str().unwrap().to_string();

    // 確認：追加しない
    let (code, v) = cli(&c, None, &["project", "inspect", &path(&repo)]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["isRepo"], true);
    assert_eq!(v["data"]["repos"].as_array().unwrap().len(), 1);
    assert_eq!(v["data"]["sameBase"], json!([]));
    let (_, v) = cli(&c, None, &["project", "inspect", &path(&plain)]);
    assert_eq!(
        (&v["data"]["isRepo"], &v["data"]["repos"]),
        (&json!(false), &json!([]))
    );
    assert_eq!(
        cli(
            &c,
            None,
            &["project", "inspect", &path(&tmp.path().join("none"))]
        )
        .0,
        4
    );
    assert!(c.project_list(false).unwrap().is_empty());

    // 人：そのまま追加。もう一度なら競合
    let (code, v) = cli(&c, None, &["project", "add", &path(&repo)]);
    assert_eq!(code, 0, "{v}");
    let pid = v["data"]["id"].as_str().unwrap().to_string();
    assert!(v["data"]["gitRoot"].is_string());
    let link = tmp.path().join("link");
    std::os::unix::fs::symlink(&repo, &link).unwrap();
    let (code, v) = cli(&c, None, &["project", "add", &path(&link)]);
    assert_eq!(code, 2, "{v}");
    assert!(v["error"]["message"].as_str().unwrap().contains(&pid));
    let (_, v) = cli(&c, None, &["project", "inspect", &path(&repo)]);
    assert_eq!(v["data"]["sameBase"][0]["id"], pid.as_str());

    // リポジトリを選ぶ
    let (_, v) = cli(&c, None, &["project", "inspect", &path(&container)]);
    let found = v["data"]["repos"].as_array().unwrap().clone();
    assert!(found.len() > 1, "{v}");
    let one = found[0]["repo"].as_str().unwrap();
    let (code, v) = cli(
        &c,
        None,
        &["project", "add", &path(&container), "--repo", "../etc"],
    );
    assert_eq!(code, 4, "{v}");
    let (code, v) = cli(
        &c,
        None,
        &[
            "project",
            "add",
            &path(&container),
            "--name",
            "まとめ",
            "--repo",
            one,
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["displayName"], "まとめ");
    assert_eq!(labels(&v["data"]), [one]);

    // 追加できない場所（symlinkの先も、中のリポジトリの実体も）
    let home = std::env::var("HOME").unwrap();
    let home_link = tmp.path().join("home-link");
    std::os::unix::fs::symlink(&home, &home_link).unwrap();
    let hop = tmp.path().join("hop");
    std::fs::create_dir_all(&hop).unwrap();
    let in_data = tmp.path().join("data").join("inner");
    std::fs::create_dir_all(in_data.join(".git")).unwrap();
    std::os::unix::fs::symlink(&in_data, hop.join("inner")).unwrap();
    for p in [
        home.clone(),
        path(&home_link),
        "/".into(),
        "/usr/bin".into(),
        path(&tmp.path().join("data")),
        path(tmp.path()),
        path(&hop),
    ] {
        for op in ["inspect", "add"] {
            let (code, v) = cli(&c, None, &["project", op, &p]);
            assert_eq!(code, 1, "{op} {p}: {v}");
        }
    }
    let e = c
        .control_call(None, "project_add", &json!({ "path": "relative" }))
        .unwrap_err();
    assert_eq!(e.code, crate::error::ErrorCode::Validation);
    assert_eq!(c.project_list(false).unwrap().len(), 2);

    // runから：inspect は確認なし、add は毎回確認（記憶したエージェントからでも）
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let f = tmp.path().join("op.md");
    std::fs::write(&f, "---\nname: 操作係\n---\nyoke-cli を使う\n").unwrap();
    let (code, v) = cli(&c, None, &["agent", "import", f.to_str().unwrap()]);
    assert_eq!(code, 0, "{v}");
    let agent = v["data"]["id"].clone();
    c.update_settings(&json!({ "controlActAllowedAgents": [agent] }))
        .unwrap();
    let tid = c.task_create(&pid, "追加のタスク", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, pl) = cli(
        &c,
        None,
        &[
            "session",
            "plan",
            "--task",
            &tid,
            "--agent",
            "操作係",
            "--workspace",
            "project",
        ],
    );
    assert_eq!(code, 0, "{pl}");
    let (code, l) = cli(
        &c,
        None,
        &[
            "session",
            "launch",
            "--plan",
            pl["data"]["planId"].as_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{l}");
    let run = l["data"]["runId"].as_str().unwrap().to_string();
    let token = c.control_token_for_test(&run).unwrap();
    let sock = c.control_socket_path().unwrap();
    assert_eq!(
        cli(&c, Some(&token), &["project", "inspect", &path(&plain)]).0,
        0
    );
    // 追加できないものは、確認を出さずに断る
    assert_eq!(cli(&c, Some(&token), &["project", "add", &home]).0, 1);
    assert_eq!(
        cli(&c, Some(&token), &["project", "add", &path(&repo)]).0,
        2
    );
    assert!(c.control_confirm_list().is_empty());

    let add = || {
        let (sock, token, p) = (sock.clone(), token.clone(), path(&plain));
        std::thread::spawn(move || cli_at(&sock, Some(&token), &["project", "add", &p]))
    };
    let pend = || {
        assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
        c.control_confirm_list().remove(0)
    };
    let answer = |p: &Value, allow: bool| {
        c.control_confirm_answer(p["id"].as_str().unwrap(), allow, true)
            .unwrap();
    };
    let h = add();
    let p = pend();
    assert_eq!(
        (p["method"].as_str(), &p["rememberable"]),
        (Some("project_add"), &json!(false))
    );
    let d = p["details"].to_string();
    assert!(d.contains("plain") && d.contains("リポジトリ"), "{d}");
    answer(&p, false);
    assert_eq!(h.join().unwrap().0, 5);
    assert_eq!(
        c.project_list(false).unwrap().len(),
        2,
        "拒否なら追加しない"
    );

    // 確認している間に中身が変わったら、許可しても追加しない
    let h = add();
    let p = pend();
    git(&plain, &["init", "-q"]);
    answer(&p, true);
    assert_eq!(h.join().unwrap().0, 2);
    assert_eq!(c.project_list(false).unwrap().len(), 2);

    let h = add();
    let p = pend();
    answer(&p, true);
    let (code, v) = h.join().unwrap();
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["displayName"], "plain");
    let audit = c.control_audit_list(50).unwrap();
    assert!(
        audit.iter().any(|a| a["method"] == "project_add"
            && a["callerKind"] == "run"
            && a["outcome"] == "ok")
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

/// Gitでないフォルダを追加して、そのまま起動する案まで出せる（DEC-20261129-assistant-add-project）。
#[test]
fn cli_project_add_plain_folder_can_propose_launch() {
    isolated_env();
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let plain = tmp.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let (code, v) = cli(&c, None, &["project", "add", plain.to_str().unwrap()]);
    assert_eq!(code, 0, "{v}");
    let pid = v["data"]["id"].as_str().unwrap();
    assert_eq!(v["data"]["gitRoot"], Value::Null);
    let f = tmp.path().join("op.md");
    std::fs::write(&f, "---\nname: 作業係\n---\n進める\n").unwrap();
    assert_eq!(
        cli(&c, None, &["agent", "import", f.to_str().unwrap()]).0,
        0
    );
    let (code, t) = cli(
        &c,
        None,
        &[
            "task",
            "create",
            "--project",
            pid,
            "--title",
            "最初の作業",
            "--objective",
            "依頼",
        ],
    );
    assert_eq!(code, 0, "{t}");
    let (code, v) = cli(
        &c,
        None,
        &[
            "propose",
            "launch",
            "--task",
            t["data"]["id"].as_str().unwrap(),
            "--agent",
            "作業係",
            "--workspace",
            "project",
            "--prompt",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["status"], "pending");
    c.shutdown();
}

#[test]
fn bundled_operator_template_and_cli_skill() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let t = c.profile_template().unwrap();
    assert_eq!(t["name"], "yoke 操作");
    assert_eq!(
        t["config"]["extraArgv"],
        json!(["--allowedTools", "Bash(yoke-cli:*)"])
    );
    assert!(c.profile_list().unwrap().is_empty(), "ひな形は保存しない");
    let cfg: crate::domain::profile::ProfileConfig =
        serde_json::from_value(t["config"].clone()).unwrap();
    c.profile_save(None, t["name"].as_str().unwrap(), &cfg, None)
        .unwrap();

    let first = c.skill_install_bundled().unwrap();
    assert_eq!(first["created"], true);
    let again = c.skill_install_bundled().unwrap();
    assert_eq!(
        (again["created"].clone(), again["id"].clone()),
        (json!(false), first["id"].clone())
    );
    let s = c.skill_get(first["id"].as_str().unwrap()).unwrap();
    assert_eq!(s["name"], "yoke-cli");
    c.shutdown();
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

/// アシスタント（DEC-20261128-assistant-and-proposals）：内部プロジェクト・エージェントの自動作成、モデルの上書き、PATH の yoke-cli、
/// 一覧に出ないこと、稼働中なら作り直さないこと。
#[test]
fn assistant_starts_in_hidden_project_with_model_and_cli_on_path() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    yoke_cli_bin();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_echo_cli(tmp.path()))
        .unwrap();
    let st = c.assistant_state().unwrap();
    assert_eq!(st["available"], true, "{st}");
    assert!(
        st["run"].is_null() && st["agent"].is_null(),
        "読むだけでは作らない: {st}"
    );
    assert!(
        c.assistant_start(&json!({ "model": "bad model!" }))
            .is_err(),
        "モデル名を検証する"
    );

    let r = c.assistant_start(&json!({ "model": "opus" })).unwrap();
    // スマホに渡すもの（DEC-20261226-phone-fewer-taps）にも、アシスタントは入れない
    assert!(c.live_plans().unwrap().is_empty());
    assert_eq!(r["existing"], false, "{r}");
    let run = r["runId"].as_str().unwrap().to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(10, || text(&out).contains("TURN_DONE[1]")),
        "{}",
        text(&out)
    );
    let t = text(&out);
    assert!(t.contains("--model opus"), "{t}");
    let path_line = t.lines().find(|l| l.starts_with("PATH[")).unwrap();
    let first = path_line
        .trim_start_matches("PATH[")
        .trim_end_matches(']')
        .split(':')
        .next()
        .unwrap()
        .to_string();
    let first = Path::new(&first);
    assert_eq!(
        std::fs::read_link(first.join("yoke-cli")).unwrap(),
        yoke_cli_bin(),
        "PATH の先頭は同梱の yoke-cli だけを指すフォルダ: {path_line}"
    );
    assert_eq!(
        std::fs::read_dir(first).unwrap().count(),
        1,
        "yoke-cli 以外は置かない"
    );

    let st = c.assistant_state().unwrap();
    assert_eq!(st["live"], true);
    assert_eq!(st["run"]["runId"], run.as_str());
    assert_eq!(st["run"]["projectKind"], "assistant");
    assert_eq!(
        st["agent"]["name"], "yoke 操作",
        "ひな形からエージェントを作る"
    );
    assert_eq!(st["model"], "opus");
    // 一覧・エクスプローラーには出さない（対象を指定すれば読める）
    assert!(c.project_list(false).unwrap().is_empty());
    assert!(c.task_list(&json!({})).unwrap().is_empty());
    assert!(c.session_list(&json!({})).unwrap().is_empty());
    assert_eq!(run_row(&c, &run)["agentName"], "yoke 操作");
    // 稼働中なら新しく起動しない
    let again = c.assistant_start(&json!({})).unwrap();
    assert_eq!(
        (again["existing"].as_bool(), again["runId"].as_str()),
        (Some(true), Some(run.as_str()))
    );
    // エージェントを消しても、次の起動で作り直す（同じ名前があればそれを使う）
    let agent_id = st["agent"]["id"].as_str().unwrap().to_string();
    assert_eq!(c.assistant_agent().unwrap(), agent_id);
    c.profile_archive(&agent_id).unwrap();
    let next = c.assistant_agent().unwrap();
    assert_ne!(next, agent_id);
    assert_eq!(c.assistant_agent().unwrap(), next);

    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || !c.supervisor.is_live(&run)));
    c.shutdown();
}

/// エージェントのアーカイブと戻す操作（DEC-20261130-restore-archived-agents）：一覧・起動・名前の指定から外れ、戻すと設定と版がそのまま使える。
#[test]
fn archived_agents_are_listed_on_request_and_can_be_restored() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let md = tmp.path().join("a.md");
    std::fs::write(&md, "---\nname: コーディング\nicon: 🍙\n---\n指示\n").unwrap();
    let import = || cli(&c, None, &["agent", "import", md.to_str().unwrap()]);
    let id = import().1["data"]["id"].as_str().unwrap().to_string();
    let before = c.profile_get(&id).unwrap();
    let ids = |args: &[&str]| -> Vec<(String, bool)> {
        cli(&c, None, args).1["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                (
                    a["id"].as_str().unwrap().to_string(),
                    a["archivedAt"].is_string(),
                )
            })
            .collect()
    };
    assert_eq!(cli(&c, None, &["agent", "archive", "コーディング"]).0, 0);
    assert!(ids(&["agent", "list"]).is_empty());
    assert_eq!(ids(&["agent", "list", "--archived"]), [(id.clone(), true)]);
    assert!(c.load_profile(&id).is_err(), "起動には使えない");
    let at = c.profile_get(&id).unwrap()["archivedAt"].clone();
    c.profile_archive(&id).unwrap();
    assert_eq!(
        c.profile_get(&id).unwrap()["archivedAt"],
        at,
        "もう一度アーカイブしても時刻は変えない"
    );

    let (code, r) = cli(&c, None, &["agent", "restore", "コーディング"]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["data"]["sameName"], 0);
    let after = c.profile_get(&id).unwrap();
    assert!(after["archivedAt"].is_null());
    for k in ["name", "revision", "config"] {
        assert_eq!(after[k], before[k], "{k}");
    }
    assert!(c.load_profile(&id).is_ok());
    assert!(c.profile_restore(&id).is_err());
    assert!(c.profile_restore("prf_none").is_err());

    // 同じ名前のエージェントがあっても戻せる（名前では指定できなくなるので数を返す）
    c.profile_archive(&id).unwrap();
    let other = import().1["data"]["id"].as_str().unwrap().to_string();
    assert_ne!(
        other, id,
        "アーカイブしたものは取り込みの更新対象にならない"
    );
    assert_eq!(c.profile_restore(&id).unwrap()["sameName"], 1);
    assert_eq!(c.profile_list().unwrap().len(), 2);

    // アーカイブしたものに同じ名前が複数あれば、IDを求める
    c.profile_archive(&id).unwrap();
    c.profile_archive(&other).unwrap();
    assert_ne!(cli(&c, None, &["agent", "restore", "コーディング"]).0, 0);
    assert_eq!(cli(&c, None, &["agent", "restore", &other]).0, 0);
    assert_eq!(
        ids(&["agent", "list", "--archived"]),
        [(other, false), (id, true)],
        "アーカイブしたものは後ろ"
    );
    c.shutdown();
}

/// 変更案（DEC-20261128-assistant-and-proposals）：run が yoke-cli で work を提案 → 画面からの反映で作業フォルダ・タスク・runができ、
/// runの親が提案元になる。ソケットからは反映できない。launch の却下は wait に理由つきで返る。確認待ちの上限。
#[test]
fn proposals_from_run_are_applied_or_rejected_on_screen_only() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    c.update_settings(
        &json!({ "workspaceUnitsRoot": tmp.path().join("worktrees").to_string_lossy() }),
    )
    .unwrap();
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    // 提案元：アシスタントの run
    let ast = c.assistant_start(&json!({})).unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let _ = capture(&c, &ast);
    let token = c.control_token_for_test(&ast).unwrap();

    // 不正な案は作らない（ブランチから作業フォルダ名を作れない・プロジェクトがない）
    let (code, e) = cli(
        &c,
        Some(&token),
        &[
            "propose",
            "work",
            "--project",
            &pid,
            "--title",
            "x",
            "--branch",
            "ログイン",
        ],
    );
    assert_eq!(code, 1, "{e}");
    let (code, _) = cli(
        &c,
        Some(&token),
        &[
            "propose",
            "work",
            "--project",
            "prj_none",
            "--title",
            "x",
            "--branch",
            "fix/x",
        ],
    );
    assert_eq!(code, 4);

    let (code, p) = cli(
        &c,
        Some(&token),
        &[
            "propose",
            "work",
            "--project",
            &pid,
            "--title",
            "ログイン修正",
            "--branch",
            "fix/login",
            "--objective",
            "セッション切れを直す",
            "--reason",
            "課題 #12 から",
        ],
    );
    assert_eq!(code, 0, "{p}");
    let d = &p["data"];
    assert_eq!(d["status"], "pending");
    assert_eq!(d["kind"], "work");
    assert_eq!(d["callerKind"], "run");
    assert_eq!(d["callerRunId"], ast.as_str());
    assert_eq!(d["preview"]["slug"], "fix-login");
    assert_eq!(d["preview"]["sendObjective"], true);
    assert_eq!(d["usesCliQuota"], true, "起動する案には利用枠の注記: {d}");
    assert!(
        c.task_list(&json!({ "projectId": pid }))
            .unwrap()
            .is_empty(),
        "案の段階では作らない"
    );
    let prop = d["id"].as_str().unwrap().to_string();
    // ソケットには反映・却下の口がない
    for m in ["proposal_apply", "proposal_reject", "proposal_handoff"] {
        let e = c
            .control_call(Some(&token), m, &json!({ "id": prop }))
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Validation, "{m}");
    }
    let audit = c.control_audit_list(20).unwrap();
    assert!(
        audit.iter().any(|a| a["method"] == "work_propose"
            && a["callerKind"] == "run"
            && a["outcome"] == "ok"),
        "{audit:?}"
    );
    let (code, mine) = cli(&c, Some(&token), &["proposal", "list", "--mine"]);
    assert_eq!(
        (code, mine["data"].as_array().unwrap().len()),
        (0, 1),
        "{mine}"
    );
    assert_eq!(
        cli(&c, None, &["proposal", "list", "--mine"]).0,
        1,
        "人からの --mine は使えない"
    );

    // 反映（画面）：版が違えば競合
    let rev = d["revision"].as_i64().unwrap();
    assert_eq!(
        c.proposal_apply(&prop, rev + 5).unwrap_err().code,
        ErrorCode::Conflict
    );
    let done = c.proposal_apply(&prop, rev).unwrap();
    assert_eq!(done["status"], "applied", "{done}");
    let res = &done["result"];
    assert_eq!(res["launched"], true, "{res}");
    let child = res["runId"].as_str().unwrap().to_string();
    let row = run_row(&c, &child);
    assert_eq!(row["parentRunId"], ast.as_str(), "起動したrunの親は提案元");
    assert_eq!(row["unitId"], res["unitId"]);
    assert_eq!(row["taskTitle"], "ログイン修正");
    let out = capture(&c, &child);
    assert!(
        wait_until(10, || text(&out)
            .contains("INITIAL_PROMPT[セッション切れを直す]")),
        "{}",
        text(&out)
    );
    assert_eq!(
        c.proposal_apply(&prop, rev + 1).unwrap_err().code,
        ErrorCode::Conflict,
        "二重に反映しない"
    );
    let (code, w) = cli(
        &c,
        Some(&token),
        &["proposal", "wait", &prop, "--timeout", "1"],
    );
    assert_eq!(
        (code, w["data"]["status"].as_str()),
        (0, Some("applied")),
        "{w}"
    );

    // 権限を緩めるエージェントの launch の案は、カードに注意を添える（DEC-20261129-confirm-agent-rule-changes）
    let loose = tmp.path().join("loose.md");
    std::fs::write(
        &loose,
        "---\nname: ゆるい係\nargs: [\"--dangerously-skip-permissions\"]\n---\nx\n",
    )
    .unwrap();
    assert_eq!(
        cli(&c, None, &["agent", "import", loose.to_str().unwrap()]).0,
        0
    );
    let (code, lp) = cli(
        &c,
        Some(&token),
        &[
            "propose",
            "launch",
            "--task",
            res["taskId"].as_str().unwrap(),
            "--agent",
            "ゆるい係",
        ],
    );
    assert_eq!(code, 0, "{lp}");
    let note = &lp["data"]["preview"]["agent"]["permissionNotes"][0];
    assert_eq!(note["severity"], "warning");
    assert!(
        note["message"]
            .as_str()
            .unwrap()
            .contains("--dangerously-skip-permissions")
    );
    c.proposal_reject(lp["data"]["id"].as_str().unwrap(), None)
        .unwrap();

    // launch の案 → 却下（理由つき）。待っている側に返る
    let task_id = res["taskId"].as_str().unwrap().to_string();
    let (code, lp) = cli(&c, Some(&token), &["propose", "launch", "--task", &task_id]);
    assert_eq!(code, 0, "{lp}");
    let lid = lp["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(lp["data"]["preview"]["task"]["title"], "ログイン修正");
    let sock = c.control_socket_path().unwrap();
    let (t2, l2) = (token.clone(), lid.clone());
    let waiter = std::thread::spawn(move || {
        cli_at(
            &sock,
            Some(&t2),
            &["proposal", "wait", &l2, "--timeout", "20"],
        )
    });
    std::thread::sleep(Duration::from_millis(500));
    c.proposal_reject(&lid, Some("今は起動しない")).unwrap();
    let (code, w) = waiter.join().unwrap();
    assert_eq!(code, 0, "{w}");
    assert_eq!(w["data"]["status"], "rejected");
    assert_eq!(w["data"]["message"], "今は起動しない");
    assert_eq!(
        c.proposal_reject(&lid, None).unwrap_err().code,
        ErrorCode::Conflict
    );
    // 待機の時間切れは競合（案は確認待ちのまま）
    let (code, lp2) = cli(
        &c,
        None,
        &[
            "propose",
            "launch",
            "--task",
            &task_id,
            "--wait",
            "--timeout",
            "1",
        ],
    );
    assert_eq!(
        (code, lp2["error"]["code"].as_str()),
        (2, Some("CONFLICT")),
        "{lp2}"
    );
    let h = c.proposal_list(&json!({ "status": "pending" })).unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0]["callerKind"], "human");
    assert_eq!(
        c.proposal_handoff(h[0]["id"].as_str().unwrap()).unwrap()["status"],
        "handed_off"
    );

    // 確認待ちは1つのrunにつき10件まで
    let caller = super::control::Caller::Run(ast.clone());
    for _ in 0..10 {
        c.launch_propose(&caller, &json!({ "taskId": task_id }))
            .unwrap();
    }
    let (code, e) = cli(&c, Some(&token), &["propose", "launch", "--task", &task_id]);
    assert_eq!(
        (code, e["error"]["code"].as_str()),
        (5, Some("DENIED")),
        "{e}"
    );
    // 24時間たったものは期限切れ
    c.db.with(|x| {
        x.execute(
            "UPDATE proposals SET created_at='2000-01-01T00:00:00.000Z' WHERE status='pending'",
            [],
        )?;
        Ok(())
    })
    .unwrap();
    assert!(
        c.proposal_list(&json!({ "status": "pending" }))
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        c.proposal_list(&json!({ "status": "expired" }))
            .unwrap()
            .len(),
        10
    );

    for r in [&child, &ast] {
        c.session_stop(r, crate::adapters::pty::StopMode::Force)
            .unwrap();
        assert!(wait_until(10, || !c.supervisor.is_live(r)));
    }
    c.shutdown();
}

/// DEC-20261129-prepare-diff-review：差分のレビュー。既にある作業フォルダ（セッションの場所）で別のタスクを作る案を出し、人がカードで直してから反映する。
/// 直した内容（エージェント・依頼文）で起動し、作業フォルダは増えない。直す口は制御ソケットにない。
#[test]
fn review_proposal_reuses_the_place_and_is_edited_by_human() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    c.update_settings(
        &json!({ "workspaceUnitsRoot": tmp.path().join("worktrees").to_string_lossy() }),
    )
    .unwrap();
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    for (name, args) in [
        ("レビュー係", "[]"),
        ("ゆるい係", "[\"--dangerously-skip-permissions\"]"),
    ] {
        let f = tmp.path().join(format!("{name}.md"));
        std::fs::write(&f, format!("---\nname: {name}\nargs: {args}\n---\nx\n")).unwrap();
        assert_eq!(
            cli(&c, None, &["agent", "import", f.to_str().unwrap()]).0,
            0
        );
    }
    // 実装のセッション（作業フォルダつき）
    let (code, w) = cli(
        &c,
        None,
        &[
            "propose",
            "work",
            "--project",
            &pid,
            "--title",
            "実装",
            "--branch",
            "fix/login",
            "--objective",
            "実装の依頼",
        ],
    );
    assert_eq!(code, 0, "{w}");
    let d = &w["data"];
    let done = c
        .proposal_apply(d["id"].as_str().unwrap(), d["revision"].as_i64().unwrap())
        .unwrap();
    let impl_run = done["result"]["runId"].as_str().unwrap().to_string();
    let unit = done["result"]["unitId"].as_str().unwrap().to_string();
    let target = format!("run:{impl_run}");

    // --at と作業フォルダを作る指定は一緒に使えない。対象がなければ作らない
    for bad in [
        json!({ "title": "x", "at": target, "branch": "a" }),
        json!({ "title": "x", "at": target, "repos": ["r"] }),
        json!({ "title": "x", "at": target, "projectId": "prj_none" }),
    ] {
        assert!(
            c.work_propose(&super::control::Caller::Human, &bad)
                .is_err(),
            "{bad}"
        );
    }
    for (at, want) in [
        ("run:none", ErrorCode::NotFound),
        ("unit:none", ErrorCode::NotFound),
        ("/etc", ErrorCode::Validation),
        ("folder:/etc", ErrorCode::Validation),
    ] {
        let e = c
            .work_propose(
                &super::control::Caller::Human,
                &json!({ "title": "x", "at": at }),
            )
            .unwrap_err();
        assert_eq!(e.code, want, "{at}: {}", e.message);
    }

    // レビューの案：プロジェクトは対象から決まり、作業フォルダは既存のもの
    let (code, p) = cli(
        &c,
        None,
        &[
            "propose",
            "work",
            "--title",
            "差分のレビュー",
            "--at",
            &target,
            "--agent",
            "レビュー係",
            "--objective",
            "この差分をレビュー",
        ],
    );
    assert_eq!(code, 0, "{p}");
    let d = &p["data"];
    let pv = &d["preview"];
    assert_eq!(pv["project"]["id"], pid.as_str());
    assert_eq!(pv["workspace"], json!({ "kind": "unit", "id": unit }));
    assert_eq!(pv["showChanges"], true, "{pv}");
    assert!(
        pv["warnings"][0].as_str().unwrap().contains("稼働中"),
        "実装中のセッションがある: {pv}"
    );
    assert_eq!(
        c.task_list(&json!({ "projectId": pid })).unwrap().len(),
        1,
        "案の段階では作らない"
    );
    let id = d["id"].as_str().unwrap().to_string();
    let rev = d["revision"].as_i64().unwrap();

    // 直す：ソケットに口はない。版・項目・値を確かめる
    assert_eq!(
        c.control_call(None, "proposal_edit", &json!({ "id": id }))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    assert_eq!(
        c.proposal_edit(&id, rev + 1, &json!({ "title": "y" }))
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    for bad in [
        json!({ "branch": "x" }),
        json!({ "at": "project:x" }),
        json!({ "launch": "yes" }),
        json!({ "title": "" }),
        json!([]),
    ] {
        assert!(c.proposal_edit(&id, rev, &bad).is_err(), "{bad}");
    }
    assert_eq!(
        c.proposal_get(&id).unwrap()["revision"],
        rev,
        "失敗した修正では案は変わらない"
    );
    // 権限を緩めるエージェントに変えると、確認する前に注意が出る
    let loose = c
        .proposal_edit(&id, rev, &json!({ "agent": "ゆるい係" }))
        .unwrap();
    assert_eq!(
        loose["preview"]["agent"]["permissionNotes"][0]["severity"], "warning",
        "{loose}"
    );
    assert!(loose["payload"]["editedByHuman"] == json!(["agent"]));
    let rev2 = loose["revision"].as_i64().unwrap();
    assert_eq!(
        c.proposal_apply(&id, rev).unwrap_err().code,
        ErrorCode::Conflict,
        "直す前の版では反映できない"
    );
    let fixed = c
        .proposal_edit(
            &id,
            rev2,
            &json!({ "agent": "レビュー係", "objective": "認証の変更を重点的に", "title": "認証のレビュー" }),
        )
        .unwrap();
    assert_eq!(fixed["title"], "新しい作業を作成して開始：認証のレビュー");
    let out = c
        .proposal_apply(&id, fixed["revision"].as_i64().unwrap())
        .unwrap();
    let res = &out["result"];
    assert_eq!(res["launched"], true, "{res}");
    assert_eq!(res["unitId"], unit.as_str(), "作業フォルダは増えない");
    assert_eq!(res["showChanges"]["target"], target.as_str());
    let run = res["runId"].as_str().unwrap().to_string();
    let row = run_row(&c, &run);
    assert_eq!(row["unitId"], unit.as_str());
    assert_eq!(row["taskTitle"], "認証のレビュー");
    let cap = capture(&c, &run);
    assert!(
        wait_until(10, || text(&cap)
            .contains("INITIAL_PROMPT[認証の変更を重点的に]")),
        "人が直した依頼文を渡す: {}",
        text(&cap)
    );
    assert_eq!(
        c.unit_list(&pid).unwrap()["units"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        c.proposal_edit(
            &id,
            out["revision"].as_i64().unwrap(),
            &json!({ "title": "z" })
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict,
        "反映した案は直せない"
    );

    // 起動しない案に直すと、タスクだけ作る（プロジェクトの場所）
    let at = format!("project:{pid}");
    let p = c
        .work_propose(
            &super::control::Caller::Human,
            &json!({ "title": "調査", "at": at, "objective": "x" }),
        )
        .unwrap();
    let p = c
        .proposal_edit(
            p["id"].as_str().unwrap(),
            p["revision"].as_i64().unwrap(),
            &json!({ "launch": false }),
        )
        .unwrap();
    assert_eq!(p["preview"]["usesCliQuota"], false);
    let out = c
        .proposal_apply(p["id"].as_str().unwrap(), p["revision"].as_i64().unwrap())
        .unwrap();
    assert_eq!(
        (
            out["result"]["launched"].as_bool(),
            out["result"]["runId"].as_str()
        ),
        (Some(false), None)
    );

    // launch の案：エージェントと、依頼文を渡すかを直せる。依頼文そのものは直せない
    let task = out["result"]["taskId"].as_str().unwrap();
    let l = c
        .launch_propose(&super::control::Caller::Human, &json!({ "taskId": task }))
        .unwrap();
    let (lid, lrev) = (l["id"].as_str().unwrap(), l["revision"].as_i64().unwrap());
    assert!(
        c.proposal_edit(lid, lrev, &json!({ "objective": "x" }))
            .is_err()
    );
    let l = c
        .proposal_edit(lid, lrev, &json!({ "agent": "レビュー係", "prompt": true }))
        .unwrap();
    assert_eq!(l["preview"]["agent"]["name"], "レビュー係");
    assert_eq!(l["preview"]["sendObjective"], true);
    for r in [&run, &impl_run] {
        c.session_stop(r, crate::adapters::pty::StopMode::Force)
            .unwrap();
        assert!(wait_until(10, || !c.supervisor.is_live(r)));
    }
    c.shutdown();
}

/// DEC-20261129-prepare-diff-review：アシスタントを最初の依頼と一緒に起動する。依頼は起動時の引数で渡し、DBの計画・タスクには残さない。
#[test]
fn assistant_starts_with_the_first_request() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    assert!(
        c.assistant_start(&json!({ "prompt": "あ".repeat(20_001) }))
            .is_err(),
        "長すぎる依頼では起動しない"
    );
    assert!(c.assistant_state().unwrap()["run"].is_null());
    let r = c
        .assistant_start(&json!({ "prompt": "[yokeの画面: x]\n秘密の依頼-42 をレビュー" }))
        .unwrap();
    assert_eq!(r["promptSent"], true, "{r}");
    let run = r["runId"].as_str().unwrap().to_string();
    let cap = capture(&c, &run);
    assert!(
        wait_until(10, || text(&cap).contains("秘密の依頼-42 をレビュー]")),
        "{}",
        text(&cap)
    );
    assert!(
        c.pending_prompts.lock().is_empty(),
        "渡したら手元に残さない"
    );
    let kept: i64 =
        c.db.with(|x| {
            Ok(x.query_row(
                "SELECT (SELECT count(*) FROM plans WHERE plan_json LIKE '%秘密の依頼-42%')
                      + (SELECT count(*) FROM tasks WHERE objective LIKE '%秘密の依頼-42%')",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(kept, 0, "本文はDBに残さない");
    // 稼働中なら送らない（呼び出し側が本文を持ったまま）
    let again = c.assistant_start(&json!({ "prompt": "次" })).unwrap();
    assert_eq!(
        (again["existing"].as_bool(), again["promptSent"].as_bool()),
        (Some(true), Some(false))
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || !c.supervisor.is_live(&run)));
    // 前回の会話の再開では、引数で渡さない（理由を返す）
    let r = c
        .assistant_start(&json!({ "prompt": "続き", "resume": true }))
        .unwrap();
    assert_eq!(r["promptSent"], false, "{r}");
    assert!(r["promptReason"].is_string());
    let run = r["runId"].as_str().unwrap().to_string();
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || !c.supervisor.is_live(&run)));
    c.shutdown();
}

/// DEC-20261128-prune-weak-features：Codex を yoke から使っていなければ、アカウント情報の自動取得をしない
#[test]
fn codex_in_use_only_after_launching_codex() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!c.codex_in_use(), "起動前は使っていない");
    // Claude Code だけ使っても、Codex は使っていない
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code" }))
        .unwrap();
    c.session_launch("req-cc", pv["planId"].as_str().unwrap())
        .unwrap();
    assert!(!c.codex_in_use());
    let codex = tmp.path().join("bin").join("codex");
    std::fs::create_dir_all(codex.parent().unwrap()).unwrap();
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; exit 0;; esac\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "codex" }))
        .unwrap();
    c.session_launch("req-cx", pv["planId"].as_str().unwrap())
        .unwrap();
    assert!(c.codex_in_use(), "Codex を起動したら使っている");
    c.shutdown();
}

/// DEC-20261212-model-picker-when-switchable：モデルの切り替え（`/model <Claude Code の別名>`）と権限モードは Claude Code だけ。
/// Codex のセッションでは modelSwitch=false を返し、画面はモデルの選択を出さない
#[test]
fn codex_sessions_report_no_model_switch() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let codex = tmp.path().join("bin").join("codex");
    std::fs::create_dir_all(codex.parent().unwrap()).unwrap();
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; exit 0;; esac\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "codex" }))
        .unwrap();
    let run = c
        .session_launch("req-cx", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let info = c.session_mode_get(&run).unwrap();
    assert_eq!(info["supported"], false);
    assert_eq!(info["modelSwitch"], false);
    // Codex はスキル・指示ファイルの読み込みを知らせないので、0件でなく null（DEC-20261212-show-effective-instructions）
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(
        (g["skills"].clone(), g["instructions"].clone()),
        (Value::Null, Value::Null)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

/// ツール（DEC-20261202-tools-and-library）：エージェントに持たせたものは、起動時の指示に名前・用途・呼び方・場所だけが入る。
/// 中身は渡さない・元のファイルとリポジトリは変えない・ファイルがなければ渡さずに知らせる。
#[test]
fn tools_are_listed_at_launch_without_contents_and_missing_files_only_warn() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let dir = tmp.path().join("tools");
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("deploy.py");
    std::fs::write(&script, "print('SCRIPT-BODY')\n").unwrap();
    let api = dir.join("api.yaml");
    std::fs::write(&api, "openapi: 3.0.0\ninfo: {title: Pet, version: '1'}\npaths:\n  /pets:\n    get: {summary: List}\n    post: {}\n").unwrap();

    // 登録・種類の判定・一覧
    let t1 = c
        .tool_register(
            &script,
            None,
            "本番へ出すとき",
            "python3 deploy.py --env dev",
        )
        .unwrap();
    assert_eq!(
        (&t1["name"], &t1["kind"], &t1["created"]),
        (&json!("deploy"), &json!("script"), &json!(true))
    );
    let again = c.tool_register(&script, Some("別名"), "x", "").unwrap();
    assert_eq!(
        (&again["id"], &again["name"], &again["created"]),
        (&t1["id"], &json!("deploy"), &json!(false)),
        "登録済みなら変えない"
    );
    let t2 = c.tool_register(&api, Some("Pet API"), "", "").unwrap();
    assert_eq!(t2["kind"], "openapi");
    assert_eq!(t2["api"]["endpointCount"], 2);
    assert_eq!(t2["api"]["endpoints"].as_array().unwrap().len(), 2);
    let list = c.tool_list(&json!({})).unwrap();
    assert_eq!(list.len(), 2);
    let listed = list.iter().find(|t| t["id"] == t2["id"]).unwrap();
    assert_eq!(listed["api"]["title"], "Pet");
    assert_eq!(listed["api"]["endpoints"], json!([]), "一覧には並べない");
    assert_eq!(c.tool_list(&json!({ "kind": "script" })).unwrap().len(), 1);
    assert_eq!(c.tool_list(&json!({ "q": "pet" })).unwrap().len(), 1);
    let (id1, id2) = (
        t1["id"].as_str().unwrap().to_string(),
        t2["id"].as_str().unwrap().to_string(),
    );
    let read = c.tool_read(&id1).unwrap();
    assert_eq!(read["text"], "print('SCRIPT-BODY')\n");
    assert_eq!(read["binary"], false);

    // 登録できないもの
    for bad in [
        dir.clone(),
        dir.join("なし.py"),
        PathBuf::from("deploy.py"),
        c.paths.root.join("yoke.sqlite"),
    ] {
        assert!(c.tool_register(&bad, None, "", "").is_err(), "{bad:?}");
    }
    let e = c
        .tool_save(&id1, &json!({ "usage": "x --key=sk-0123456789abcdef" }), 1)
        .unwrap_err();
    assert!(e.message.contains("秘密"), "{}", e.message);

    // 版が違えば保存しない
    let t = c
        .tool_save(&id1, &json!({ "purpose": "検証へ出すとき" }), 1)
        .unwrap();
    assert_eq!(
        (&t["revision"], &t["purpose"], &t["usage"]),
        (
            &json!(2),
            &json!("検証へ出すとき"),
            &json!("python3 deploy.py --env dev")
        )
    );
    assert_eq!(
        c.tool_save(&id1, &json!({ "name": "x" }), 1)
            .unwrap_err()
            .code,
        crate::error::ErrorCode::Conflict
    );

    let cfg = |adapter: &str, ids: Value| -> crate::domain::profile::ProfileConfig {
        serde_json::from_value(json!({
            "adapter": adapter, "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [], "toolIds": ids,
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
        }))
        .unwrap()
    };
    let before_repo: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let prof = c
        .profile_save(
            None,
            "ツール付き",
            &cfg("claude_code", json!([id1, id2])),
            None,
        )
        .unwrap();
    assert_eq!(c.tool_get(&id1).unwrap()["agents"][0]["name"], "ツール付き");
    assert_eq!(c.tool_get(&id1).unwrap()["agentCount"], 1);
    let plan = |pid: &Value| {
        c.session_plan_launch(&json!({ "taskId": tid, "profileId": pid }))
            .unwrap()
    };
    let pv = plan(&prof["id"]);
    assert_eq!(pv["tools"].as_array().unwrap().len(), 2);
    let item = pv["resolved"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "tools")
        .unwrap()
        .clone();
    assert_eq!(
        (&item["requested"], &item["applied"]),
        (&json!(true), &json!(true))
    );
    let argv = pv["argvPublic"].to_string();
    assert!(
        argv.contains("ツール 2件") && !argv.contains("deploy.py"),
        "{argv}"
    );
    // 計画した後に変わったら、起動しない
    c.tool_save(&id2, &json!({ "purpose": "ペットを探すとき" }), 1)
        .unwrap();
    assert_eq!(
        c.session_launch("req-tl-0", pv["planId"].as_str().unwrap())
            .unwrap_err()
            .code,
        crate::error::ErrorCode::Conflict
    );
    let pv = plan(&prof["id"]);
    let run = c
        .session_launch("req-tl-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("CONTEXT[")),
        "{}",
        text(&out)
    );
    let t = text(&out);
    for want in [
        "# 使えるツール（yokeで選択）",
        "## deploy",
        "- 用途：検証へ出すとき",
        "- 呼び方：python3 deploy.py --env dev",
        &format!("- ファイル：{}", script.to_string_lossy()),
        "## Pet API",
        "- 種類：OpenAPI",
        "- 用途：ペットを探すとき",
    ] {
        assert!(t.contains(want), "{want} / {t}");
    }
    assert!(
        !t.contains("SCRIPT-BODY") && !t.contains("summary: List"),
        "{t}"
    );
    let snap: String = c
        .db
        .with(|x| {
            Ok(x.query_row(
                "SELECT s.profile_snapshot_json FROM sessions s JOIN runs r ON r.session_id=s.id WHERE r.id=?1",
                [&run],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    let snap: Value = serde_json::from_str(&snap).unwrap();
    assert_eq!(snap["toolRevisions"], json!([[id1, 2], [id2, 2]]));
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    let after_repo: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(before_repo, after_repo, "リポジトリに書かない");
    assert_eq!(
        std::fs::read_to_string(&script).unwrap(),
        "print('SCRIPT-BODY')\n"
    );

    // ファイルがない・アーカイブしたツールは渡さず、知らせる
    std::fs::rename(&script, dir.join("moved.py")).unwrap();
    c.tool_archive(&id2, 2, true).unwrap();
    let pv = plan(&prof["id"]);
    assert_eq!(pv["tools"], json!([]));
    let issues = pv["profileIssues"].to_string();
    assert!(
        issues.contains("ファイルがないため") && issues.contains("アーカイブされているため"),
        "{issues}"
    );
    assert_eq!(c.tool_get(&id1).unwrap()["fileExists"], false);
    assert!(c.tool_read(&id1).is_err());
    assert_eq!(
        c.profile_check(&cfg("claude_code", json!([id1, id2, "tool_x"])))
            .unwrap()["missing"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // 場所を直すと、また渡る
    let moved = c.tool_relink(&id1, &dir.join("moved.py"), 2).unwrap();
    assert_eq!(
        (&moved["name"], &moved["fileExists"]),
        (&json!("deploy"), &json!(true))
    );
    c.tool_archive(&id2, 3, false).unwrap();
    assert_eq!(plan(&prof["id"])["tools"].as_array().unwrap().len(), 2);
    // ほかのツールと同じファイルにはできない
    assert!(c.tool_relink(&id1, &api, 3).is_err());

    // Codex：-c developer_instructions で渡す
    let codex = tmp.path().join("bin").join("codex");
    std::fs::create_dir_all(codex.parent().unwrap()).unwrap();
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; exit 0;; esac\nprintf 'ARGS[%s]\\n' \"$*\"\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let cx = c
        .profile_save(None, "Codexツール付き", &cfg("codex", json!([id1])), None)
        .unwrap();
    let pv = plan(&cx["id"]);
    let run = c
        .session_launch("req-tl-2", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("moved.py")),
        "{}",
        text(&out)
    );
    assert!(
        text(&out).contains("developer_instructions="),
        "{}",
        text(&out)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    c.shutdown();
}

/// ツールの yoke-cli（DEC-20261202-tools-and-library）：人の操作はそのまま、セッションからの変更は毎回画面で確認する。
/// エージェントのファイルの `yoke-tools:` で持たせられる（Claude Code のサブエージェントの `tools:` とは別）。
#[test]
fn cli_tools_confirm_from_run_and_agent_files_refer_to_them() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let dir = tmp.path().join("tools");
    std::fs::create_dir_all(&dir).unwrap();
    let f1 = dir.join("a.sh");
    std::fs::write(&f1, "#!/bin/sh\n").unwrap();
    let f2 = dir.join("b.sh");
    std::fs::write(&f2, "#!/bin/sh\n").unwrap();
    let (p1, p2) = (
        f1.to_string_lossy().to_string(),
        f2.to_string_lossy().to_string(),
    );

    // 人の操作
    let human = |args: &[&str]| -> (i32, Value) {
        let (code, v) = cli(&c, None, args);
        (code, v["data"].clone())
    };
    let (code, t) = human(&[
        "tool",
        "register",
        &p1,
        "--purpose",
        "点検",
        "--usage",
        "a.sh -v",
    ]);
    assert_eq!((code, &t["kind"]), (0, &json!("script")), "{t}");
    let (code, t) = human(&["tool", "update", "a", "--purpose", "夜の点検"]);
    assert_eq!(code, 0, "{t}");
    assert_eq!(
        (&t["purpose"], &t["usage"]),
        (&json!("夜の点検"), &json!("a.sh -v"))
    );
    let (_, l) = human(&["tool", "list", "--kind", "script"]);
    assert_eq!(l.as_array().unwrap().len(), 1);
    let (code, t) = human(&["tool", "get", "a"]);
    assert_eq!((code, &t["fileExists"]), (0, &json!(true)));
    let (code, _) = human(&["tool", "get", "なし"]);
    assert_eq!(code, 4);
    let (code, _) = human(&["tool", "archive", "a"]);
    assert_eq!(code, 0);
    let (code, _) = human(&["tool", "get", "a"]);
    assert_eq!(code, 4, "アーカイブしたものは名前で指せない");
    let (code, _) = human(&["tool", "restore", "a"]);
    assert_eq!(code, 0);

    // エージェントのファイル
    let md = tmp.path().join("agent.md");
    std::fs::write(
        &md,
        "---\nname: 点検係\ntools: Read, Grep\nyoke-tools: [a]\n---\n点検する\n",
    )
    .unwrap();
    let (code, r) = human(&["agent", "import", &md.to_string_lossy()]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["ignored"], json!(["tools"]));
    let aid = r["id"].as_str().unwrap().to_string();
    let tool_id = c.resolve_tool("a", false).unwrap();
    assert_eq!(
        c.profile_get(&aid).unwrap()["config"]["toolIds"],
        json!([tool_id])
    );
    let (_, ex) = human(&["agent", "export", "点検係"]);
    assert!(
        ex["content"]
            .as_str()
            .unwrap()
            .contains("yoke-tools: [\"a\"]"),
        "{ex}"
    );
    // 書かれていなければ今の値を残す
    std::fs::write(&md, "---\nname: 点検係\n---\n点検だけする\n").unwrap();
    let (code, _) = human(&["agent", "import", &md.to_string_lossy()]);
    assert_eq!(code, 0);
    assert_eq!(
        c.profile_get(&aid).unwrap()["config"]["toolIds"],
        json!([tool_id])
    );

    // セッションから：内容を画面で確認する。「以後確認しない」にはできない
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": aid }))
        .unwrap();
    let run = c
        .session_launch("req-tool-cli", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let _ = capture(&c, &run);
    let token = c.control_token_for_test(&run).unwrap();
    let ask = |args: &[&str], allow: bool| -> (Value, i32, Value) {
        let (sock, tok) = (c.control_socket_path().unwrap(), token.clone());
        let a: Vec<String> = args.iter().map(|x| x.to_string()).collect();
        let h = std::thread::spawn(move || {
            let a: Vec<&str> = a.iter().map(String::as_str).collect();
            cli_at(&sock, Some(&tok), &a)
        });
        assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
        let pend = c.control_confirm_list().remove(0);
        assert_eq!(pend["rememberable"], false);
        c.control_confirm_answer(pend["id"].as_str().unwrap(), allow, false)
            .unwrap();
        let (code, v) = h.join().unwrap();
        (pend, code, v)
    };
    let (pend, code, _) = ask(&["tool", "register", &p2, "--usage", "b.sh all"], false);
    assert_eq!(code, 5);
    let shown = pend["details"].to_string();
    assert!(
        shown.contains("b.sh all") && shown.contains("b.sh"),
        "{pend}"
    );
    assert_eq!(
        c.tool_list(&json!({})).unwrap().len(),
        1,
        "拒否なら登録しない"
    );
    let (_, code, _) = ask(&["tool", "register", &p2, "--usage", "b.sh all"], true);
    assert_eq!(code, 0);
    assert_eq!(c.tool_list(&json!({})).unwrap().len(), 2);
    let (pend, code, _) = ask(&["tool", "update", "a", "--usage", "a.sh --force"], true);
    assert_eq!(code, 0);
    let d = pend["diff"].to_string();
    assert!(
        d.contains("a.sh -v") && d.contains("a.sh --force"),
        "{pend}"
    );
    let (pend, code, _) = ask(&["tool", "archive", "a"], true);
    assert_eq!(code, 0);
    assert!(
        pend["summary"].as_str().unwrap().contains("「a」"),
        "{pend}"
    );
    // 不正なものは確認を出さずに断る
    let (code, _) = cli(&c, Some(&token), &["tool", "register", "/no/such/file"]);
    assert_ne!(code, 0);
    assert!(c.control_confirm_list().is_empty());
    // 読むだけなら確認しない
    let (code, _) = cli(&c, Some(&token), &["tool", "list"]);
    assert_eq!(code, 0);
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

/// エージェントのファイルの往復（DEC-20261210-keep-links-on-agent-import）：アーカイブしたスキル・知識・ツールの紐づけは、
/// 書き出し（IDで書く）→取り込みで残る。同名の有効な項目があっても付け替わらない。未知のIDと、
/// アーカイブ済みを名前で指すのは今までどおり拒否する。
#[test]
fn agent_file_round_trip_keeps_archived_links() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let id = |v: Value| v["id"].as_str().unwrap().to_string();
    let s_old = id(c.skill_create("review", "古い版", "古い").unwrap());
    let s_live = id(c.skill_create("implement", "実装", "実装").unwrap());
    let k_old = id(c
        .knowledge_save(&json!({ "title": "旧ルール", "body": "古い", "kind": "rule", "scopeKind": "personal" }))
        .unwrap());
    let dir = tmp.path().join("tools");
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("old.sh");
    std::fs::write(&script, "#!/bin/sh\n").unwrap();
    let t_old = id(c.tool_register(&script, Some("old"), "", "").unwrap());

    let import =
        |content: &str| c.control_call(None, "agent_import", &json!({ "content": content }));
    let r = import(
        "---\nname: 係\nknowledge: [旧ルール]\nskills: [review, implement]\nyoke-tools: [old]\n---\n係\n",
    )
    .unwrap();
    let aid = id(r);
    let cfg = |c: &Core| c.profile_get(&aid).unwrap()["config"].clone();
    let before = cfg(&c);
    assert_eq!(before["skillIds"], json!([s_old, s_live]));

    // アーカイブし、同じ名前の有効なスキルを別に作る
    c.skill_archive(&s_old, true).unwrap();
    let s_new = id(c.skill_create("review", "新しい版", "新しい").unwrap());
    assert_ne!(s_new, s_old);
    let rev = c.knowledge_get(&k_old).unwrap()["revision"]
        .as_i64()
        .unwrap();
    c.knowledge_archive(&k_old, rev, true).unwrap();
    let rev = c.tool_get(&t_old).unwrap()["revision"].as_i64().unwrap();
    c.tool_archive(&t_old, rev, true).unwrap();

    let exported = c
        .control_call(None, "agent_export", &json!({ "id": aid }))
        .unwrap();
    let content = exported["content"].as_str().unwrap().to_string();
    assert!(
        content.contains(&format!("skills: [\"{s_old}\", \"implement\"]")),
        "アーカイブ済みはIDで書く: {content}"
    );
    assert!(
        content.contains(&format!("knowledge: [\"{k_old}\"]")),
        "{content}"
    );
    assert!(
        content.contains(&format!("yoke-tools: [\"{t_old}\"]")),
        "{content}"
    );
    import(&content).unwrap();
    let after = cfg(&c);
    assert_eq!(
        after["skillIds"], before["skillIds"],
        "新しい review に付け替わらない"
    );
    assert_eq!(after["knowledgeIds"], before["knowledgeIds"]);
    assert_eq!(after["toolIds"], before["toolIds"]);
    // 未知のIDは拒否。アーカイブ済みを名前で指すのも拒否
    let err = import("---\nname: 係\nskills: [skl_nope]\n---\n係\n").unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation, "{err:?}");
    let err = import("---\nname: 係\nknowledge: [旧ルール]\n---\n係\n").unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation, "{err:?}");
    assert_eq!(
        cfg(&c)["skillIds"],
        before["skillIds"],
        "失敗した取り込みは何も変えない"
    );
    c.shutdown();
}

/// 覚えておくこと（DEC-20261129-memory-proposals）：AIは案を出すだけ。人が直し、渡すエージェントを選んで保存する。
/// セッションからメモリを直接は保存できない。反映の口はソケットにない。
#[test]
fn memory_proposal_is_saved_only_after_human_choice() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [],
        "workingDirectoryPolicy": "ask", "integrationSettings": { "activityEvents": true, "statusline": false, "telemetry": false, "statuslineMode": "wrap" }
    }))
    .unwrap();
    let agent = c.profile_save(None, "実装担当", &cfg, None).unwrap();
    let aid = agent["id"].as_str().unwrap().to_string();
    let other = c.profile_save(None, "別の担当", &cfg, None).unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": aid }))
        .unwrap();
    let run = c
        .session_launch("req-mem", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let _ = capture(&c, &run);
    let token = c.control_token_for_test(&run).unwrap();

    // セッションからの直接の保存は確認も出さずに拒否。ルールは画面で確認する（DEC-20261129-confirm-agent-rule-changes）。人の操作は今までどおり
    let md = tmp.path().join("m.md");
    std::fs::write(&md, "# 覚え\n").unwrap();
    let f = md.to_string_lossy().to_string();
    let (code, e) = cli(&c, Some(&token), &["knowledge", "import", &f]);
    assert_ne!(code, 0, "{e}");
    assert!(e.to_string().contains("propose memory"), "{e}");
    assert!(c.control_confirm_list().is_empty());
    let rules = |c: &Core| c.knowledge_list(&json!({ "kind": "rule" })).unwrap().len();
    let before = rules(&c);
    for allow in [false, true] {
        let (sock, tok, f2) = (c.control_socket_path().unwrap(), token.clone(), f.clone());
        let h = std::thread::spawn(move || {
            cli_at(
                &sock,
                Some(&tok),
                &["knowledge", "import", &f2, "--kind", "rule"],
            )
        });
        assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
        let pend = c.control_confirm_list().remove(0);
        assert!(pend["diff"].to_string().contains("# 覚え"), "{pend}");
        assert_eq!(pend["rememberable"], false);
        assert_eq!(rules(&c), before, "許可するまで保存しない");
        c.control_confirm_answer(pend["id"].as_str().unwrap(), allow, false)
            .unwrap();
        let (code, e) = h.join().unwrap();
        assert_eq!(code, if allow { 0 } else { 5 }, "{e}");
    }
    assert_eq!(rules(&c), before + 1);
    let (code, e) = cli(&c, None, &["knowledge", "import", &f]);
    assert_eq!(code, 0, "{e}");
    let memories = |c: &Core| {
        c.knowledge_list(&json!({ "kind": "memory", "scopeKind": "project", "scopeId": pid }))
            .unwrap()
    };
    assert!(memories(&c).is_empty());

    let propose = |title: &str, body: &str| {
        cli(
            &c,
            Some(&token),
            &[
                "propose",
                "memory",
                "--project",
                &pid,
                "--title",
                title,
                "--body",
                body,
                "--run",
                &run,
            ],
        )
    };
    let (code, p) = propose("認証方式", "JWTを使う。理由: 端末をまたぐため");
    assert_eq!(code, 0, "{p}");
    let d = &p["data"];
    assert_eq!(
        d["preview"]["agent"]["id"],
        aid.as_str(),
        "作業したエージェントが候補"
    );
    assert!(memories(&c).is_empty(), "案の段階では保存しない");
    let id = d["id"].as_str().unwrap().to_string();
    let rev = d["revision"].as_i64().unwrap();
    // 長すぎる・別プロジェクトの作業は案にしない
    assert_ne!(propose("x", &"あ".repeat(4001)).0, 0);
    let (code, _) = cli(
        &c,
        Some(&token),
        &[
            "propose",
            "memory",
            "--project",
            &pid,
            "--title",
            "x",
            "--body",
            "y",
            "--run",
            "run_none",
        ],
    );
    assert_ne!(code, 0);
    // ソケットに反映の口はない。汎用の反映も使えず、案は確認待ちのまま
    assert!(
        c.control_call(Some(&token), "proposal_apply_memory", &json!({ "id": id }))
            .is_err()
    );
    assert!(c.proposal_apply(&id, rev).is_err());
    assert!(
        c.proposal_apply_memory(&id, rev, "", "本文", &[]).is_err(),
        "空の題名"
    );
    assert_eq!(c.proposal_get(&id).unwrap()["status"], "pending");

    // 人が直して、1人だけに持たせる
    let done = c
        .proposal_apply_memory(
            &id,
            rev,
            "認証はJWT",
            "JWTを使う",
            &[aid.clone(), "prf_none".into()],
        )
        .unwrap();
    assert_eq!(done["status"], "applied", "{done}");
    let kid = done["result"]["knowledgeId"].as_str().unwrap().to_string();
    let item = c.knowledge_get(&kid).unwrap();
    assert_eq!(item["title"], "認証はJWT");
    assert_eq!(item["body"], "JWTを使う");
    assert_eq!(item["kind"], "memory");
    assert_eq!(item["verificationStatus"], "confirmed");
    assert_eq!(item["sourceReference"], format!("run {run}"));
    assert_eq!(
        c.profile_get(&aid).unwrap()["config"]["knowledgeIds"],
        json!([kid])
    );
    assert_eq!(
        c.profile_get(other["id"].as_str().unwrap()).unwrap()["config"]["knowledgeIds"],
        json!([]),
        "選ばなければ渡さない"
    );
    assert_eq!(done["result"]["warnings"].as_array().unwrap().len(), 1);
    assert!(
        c.proposal_apply_memory(&id, rev, "a", "b", &[]).is_err(),
        "二重に反映しない"
    );
    // 次の起動で渡る
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": aid }))
        .unwrap();
    assert_eq!(pv["knowledge"][0]["id"], kid.as_str(), "{pv}");
    // 同じ題名は注意を出す
    let (_, again) = propose("認証はJWT", "同じ");
    assert_eq!(
        again["data"]["preview"]["warnings"],
        json!(["同じ題名のメモリが既にあります"])
    );
    // 起動の上限を超えるなら持たせない（メモリは残る）
    let big = c
        .knowledge_save(&json!({ "kind": "rule", "title": "big", "body": "あ".repeat(59_990), "scopeKind": "personal" }))
        .unwrap();
    let (r, n, mut oc) = c.load_profile(other["id"].as_str().unwrap()).unwrap();
    oc.knowledge_ids.push(big["id"].as_str().unwrap().into());
    c.profile_save(other["id"].as_str(), &n, &oc, Some(r))
        .unwrap();
    let a = &again["data"];
    let done = c
        .proposal_apply_memory(
            a["id"].as_str().unwrap(),
            a["revision"].as_i64().unwrap(),
            "長い",
            &"い".repeat(100),
            &[other["id"].as_str().unwrap().to_string()],
        )
        .unwrap();
    assert_eq!(done["status"], "applied");
    assert!(done["result"]["agents"].as_array().unwrap().is_empty());
    assert!(
        done["result"]["warnings"][0]
            .as_str()
            .unwrap()
            .contains("長すぎます")
    );
    c.shutdown();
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

/// 画面の操作（DEC-20261129-assistant-screen-control）：対象を確かめてから画面へ指示し、画面が断ったら CONFLICT で返す。
/// 作成・起動はしない。runからは前面に出さず、回数の上限がある。
#[test]
fn cli_screen_moves_the_view_but_never_creates_or_launches() {
    isolated_env();
    let tmp = tempfile::tempdir().unwrap();
    let sink = Arc::new(ScreenSink::default());
    let c = Core::init(
        InitOptions {
            mode: Mode::Real,
            root: tmp.path().join("data"),
            bridge_path: Some(bridge()),
            app_version: "test".into(),
            start_ingest: true,
            start_control: true,
        },
        sink.clone(),
    )
    .unwrap();
    *sink.core.lock() = Arc::downgrade(&c);
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "画面のタスク", "依頼").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let f = tmp.path().join("op.md");
    std::fs::write(&f, "---\nname: 操作係\n---\nyoke-cli を使う\n").unwrap();
    assert_eq!(
        cli(&c, None, &["agent", "import", f.to_str().unwrap()]).0,
        0
    );
    let last = || sink.sent.lock().last().cloned().unwrap();
    let ok = |args: &[&str]| {
        let (code, v) = cli(&c, None, args);
        assert_eq!(code, 0, "{args:?}: {v}");
        last()["action"].clone()
    };
    let ng = |args: &[&str], want: i32| {
        let n = sink.sent.lock().len();
        let (code, v) = cli(&c, None, args);
        assert_eq!(code, want, "{args:?}: {v}");
        assert_eq!(sink.sent.lock().len(), n, "画面へは送らない: {args:?}");
    };

    // 移動
    assert_eq!(ok(&["screen", "show"])["type"], "state");
    assert_eq!(last()["focusWindow"], false, "見るだけなら前に出さない");
    // エディタのタブは開くだけ（起動しない。DEC-20261129-project-page-editor）
    let a = ok(&["screen", "open", "project", &pid, "--tab", "editor"]);
    assert_eq!(a["tab"], "editor");
    assert!(c.shell_list(None).is_empty());
    let a = ok(&["screen", "open", "project", &pid, "--tab", "issues"]);
    assert_eq!((&a["id"], &a["tab"]), (&json!(pid), &json!("issues")));
    assert_eq!(last()["focusWindow"], true, "人が頼んだときは前に出す");
    let a = ok(&["screen", "open", "task", &tid, "--in", "row"]);
    assert_eq!(
        (a["label"].as_str(), a["where"].as_str()),
        (Some("画面のタスク"), Some("row"))
    );
    assert!(
        ok(&["screen", "open", "agents", "操作係"])["id"]
            .as_str()
            .unwrap()
            .starts_with("prf_")
    );
    let sk = c.skill_create("screen-skill", "説明", "手順").unwrap();
    let a = ok(&["screen", "open", "skills", "screen-skill"]);
    assert_eq!(
        (&a["id"], a["label"].as_str()),
        (&sk["id"], Some("screen-skill"))
    );
    let rule = c
        .knowledge_save(
            &json!({ "kind": "rule", "title": "規約", "body": "x", "scopeKind": "personal" }),
        )
        .unwrap();
    let rid = rule["id"].as_str().unwrap();
    assert_eq!(ok(&["screen", "open", "rules", rid])["label"], "規約");
    ng(&["screen", "open", "memory", rid], 1);
    ng(&["screen", "open", "dashboard", "x"], 1);
    ng(&["screen", "open", "task"], 1);
    ng(&["screen", "open", "task", "tsk_none"], 4);
    ng(&["screen", "open", "session", "run_none"], 4);
    ng(&["screen", "open", "usage", "--in", "row"], 1);

    // ファイル・差分：作業フォルダの中の、表示できるファイルだけ
    let target = format!("project:{pid}");
    assert_eq!(
        ok(&["screen", "file", &target, "README.md"])["path"],
        "README.md"
    );
    ng(&["screen", "file", &target, "../op.md"], 1);
    ng(&["screen", "file", &target, "none.md"], 4);
    assert_eq!(ok(&["screen", "changes", &target])["projectId"], json!(pid));
    ng(&["screen", "changes", "project:none"], 4);

    // 入力しておく：値を渡すだけ
    let tasks = c.task_list(&json!({})).unwrap().len();
    let a = ok(&[
        "screen",
        "new-work",
        "--project",
        &pid,
        "--title",
        "直す",
        "--objective",
        "ログインを直す",
        "--branch",
        "fix/login",
    ]);
    assert_eq!(
        (a["title"].as_str(), a["branch"].as_str()),
        (Some("直す"), Some("fix/login"))
    );
    ng(&["screen", "new-work", "--project", &pid], 1);
    ng(
        &[
            "screen",
            "new-work",
            "--project",
            &pid,
            "--title",
            "x",
            "--repo",
            "none",
        ],
        1,
    );
    let a = ok(&[
        "screen",
        "launch",
        "--task",
        &tid,
        "--agent",
        "操作係",
        "--workspace",
        "project",
    ]);
    assert_eq!(a["workspace"], "project");
    ng(
        &[
            "screen",
            "launch",
            "--task",
            &tid,
            "--workspace",
            "unit:none",
        ],
        4,
    );
    ng(
        &["screen", "launch", "--task", &tid, "--agent", "いない"],
        4,
    );
    assert_eq!(c.task_list(&json!({})).unwrap().len(), tasks);
    assert!(c.session_list(&json!({})).unwrap().is_empty());

    // 画面が断ったら、成功と報告しない
    *sink.refuse.lock() = Some("「新しい作業」が開いているため、画面を変えませんでした".into());
    let (code, v) = cli(&c, None, &["screen", "focus", "p_1"]);
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (2, Some("CONFLICT")),
        "{v}"
    );
    assert_eq!(v["error"]["retryable"], true);
    let (code, _) = cli(&c, None, &["workspace", "arrange", "row"]);
    assert_eq!(code, 2, "workspace も同じ経路");
    *sink.refuse.lock() = None;

    // runから：確認は出ないが、前面に出さず、誰が動かしたかを渡し、回数の上限がある
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "sessionName": "係" }))
        .unwrap();
    let run = c
        .session_launch("req-screen", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let _ = capture(&c, &run);
    let token = c.control_token_for_test(&run).unwrap();
    let (code, v) = cli(&c, Some(&token), &["workspace", "open", &run]);
    assert_eq!((code, v["data"]["opened"].as_bool()), (0, Some(true)));
    let sent = last();
    assert_eq!(
        (&sent["focusWindow"], sent["by"].as_str()),
        (&json!(false), Some("係"))
    );
    let mut codes = vec![];
    for _ in 0..super::screen::MAX_SCREEN_OPS_PER_MINUTE {
        codes.push(
            c.control_call(Some(&token), "screen_open", &json!({ "screen": "usage" }))
                .map(|_| ())
                .map_err(|e| e.code),
        );
    }
    assert_eq!(
        codes.pop().unwrap(),
        Err(ErrorCode::Denied),
        "workspace open を含めて上限"
    );
    assert!(codes.iter().all(|r| r.is_ok()));
    assert!(
        c.control_call(Some(&token), "screen_get", &json!({}))
            .is_ok(),
        "見るだけなら数えない"
    );
    // 返事・作成・起動の口はソケットにない
    for m in ["screen_reply", "unit_create", "proposal_apply"] {
        assert_eq!(
            c.control_call(Some(&token), m, &json!({}))
                .unwrap_err()
                .code,
            ErrorCode::Validation
        );
    }
    let audit = c.control_audit_list(100).unwrap();
    assert!(
        audit
            .iter()
            .any(|a| a["method"] == "screen_open" && a["callerKind"] == "run")
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .ok();
}

/// 開く操作（DEC-20261129-assistant-open-and-read）：runからは確認し、記憶は「開く」だけ。シェルへの入力・終了はできない。
#[test]
fn cli_open_shell_editor_app_is_confirmed_and_remembered_separately() {
    use std::os::unix::fs::PermissionsExt;
    isolated_env();
    let tmp = tempfile::tempdir().unwrap();
    let sink = Arc::new(ScreenSink::default());
    let c = Core::init(
        InitOptions {
            mode: Mode::Real,
            root: tmp.path().join("data"),
            bridge_path: Some(bridge()),
            app_version: "test".into(),
            start_ingest: true,
            start_control: true,
        },
        sink.clone(),
    )
    .unwrap();
    *sink.core.lock() = Arc::downgrade(&c);
    let repo = repo(tmp.path());
    std::fs::create_dir_all(repo.join("dir/evil.app/Contents")).unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");
    let vim = tmp.path().join("vim");
    std::fs::write(&vim, "#!/bin/sh\nexec sleep 30\n").unwrap();
    std::fs::set_permissions(&vim, std::fs::Permissions::from_mode(0o755)).unwrap();
    c.update_settings(&json!({ "paneEditor": vim.to_string_lossy() }))
        .unwrap();
    let last = || sink.sent.lock().last().cloned().unwrap();

    // 人：確認なしで画面へ渡す（シェルを起動するのは画面）
    let (code, v) = cli(&c, None, &["shell", "open", &target, "--in", "row"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        (
            last()["action"]["type"].as_str(),
            last()["action"]["where"].as_str()
        ),
        (Some("shell"), Some("row"))
    );
    assert_eq!(last()["afterConfirm"], false);
    let (code, v) = cli(
        &c,
        None,
        &["editor", "open", &target, "README.md", "--line", "3"],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        (&last()["action"]["path"], &last()["action"]["line"]),
        (&json!("README.md"), &json!(3))
    );
    let sent = sink.sent.lock().len();
    for (args, want) in [
        (vec!["shell", "open", "/etc"], 1),
        (vec!["shell", "open", "project:none"], 4),
        (vec!["editor", "open", &target, "../vim"], 1),
        (vec!["editor", "open", &target, "dir"], 1),
        (vec!["editor", "open", &target, "none.md"], 4),
        (
            vec!["app", "open", &target, "README.md", "--app", "default"],
            1,
        ),
        (vec!["app", "open", &target, "--app", "bash"], 1),
        (vec!["app", "open", &target, "../vim", "--app", "finder"], 1),
    ] {
        assert_eq!(cli(&c, None, &args).0, want, "{args:?}");
    }
    assert_eq!(sink.sent.lock().len(), sent);
    let (_, v) = cli(&c, None, &["app", "list"]);
    assert!(
        v["data"]["apps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["id"] != "default")
    );
    // Finderでパッケージ（.app）を開くと実行されるので、選択表示にする
    let (cmd, _, _) = c
        .plan_open_in_app(&target, Some("finder"), None, Some("dir/evil.app"))
        .unwrap();
    assert_eq!(cmd.args[0], "-R");
    let (cmd, _, _) = c
        .plan_open_in_app(&target, Some("finder"), None, Some("dir"))
        .unwrap();
    assert_eq!(cmd.args.len(), 1);

    // run
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let f = tmp.path().join("op.md");
    std::fs::write(&f, "---\nname: 操作係\n---\nyoke-cli を使う\n").unwrap();
    let (code, v) = cli(&c, None, &["agent", "import", f.to_str().unwrap()]);
    assert_eq!(code, 0, "{v}");
    let agent = v["data"]["id"].clone();
    // 起動などを記憶していても、開く操作は別に確認する
    c.update_settings(&json!({ "controlActAllowedAgents": [agent] }))
        .unwrap();
    let tid = c.task_create(&pid, "開くタスク", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (_, pl) = cli(
        &c,
        None,
        &[
            "session",
            "plan",
            "--task",
            &tid,
            "--agent",
            "操作係",
            "--workspace",
            "project",
        ],
    );
    let (code, l) = cli(
        &c,
        None,
        &[
            "session",
            "launch",
            "--plan",
            pl["data"]["planId"].as_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{l}");
    let run = l["data"]["runId"].as_str().unwrap().to_string();
    let token = c.control_token_for_test(&run).unwrap();
    let sock = c.control_socket_path().unwrap();
    let bg = |args: &[&str]| {
        let (sock, token) = (sock.clone(), token.clone());
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        std::thread::spawn(move || {
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            cli_at(&sock, Some(&token), &a)
        })
    };
    let pend = || {
        assert!(wait_until(10, || !c.control_confirm_list().is_empty()));
        c.control_confirm_list().remove(0)
    };
    let answer = |p: &Value, allow: bool, remember: bool| {
        c.control_confirm_answer(p["id"].as_str().unwrap(), allow, remember)
            .unwrap();
    };
    // 不正なものは確認を出さない
    assert_eq!(
        cli(&c, Some(&token), &["shell", "open", "project:none"]).0,
        4
    );
    assert!(c.control_confirm_list().is_empty());

    let sent = sink.sent.lock().len();
    let h = bg(&["shell", "open", &target]);
    let p = pend();
    assert_eq!(
        (&p["rememberable"], p["rememberScope"].as_str()),
        (&json!(true), Some("open"))
    );
    assert!(p["details"].to_string().contains("シェル"));
    answer(&p, false, true);
    assert_eq!(h.join().unwrap().0, 5);
    assert_eq!(sink.sent.lock().len(), sent, "拒否なら画面へ送らない");

    // 外部アプリも確認（拒否するので起動しない）
    let h = bg(&["app", "open", &target, "README.md", "--app", "finder"]);
    let p = pend();
    assert!(p["details"].to_string().contains("Finder"));
    answer(&p, false, false);
    assert_eq!(h.join().unwrap().0, 5);

    // 記憶すると、開く操作だけ確認しなくなる
    let h = bg(&["shell", "open", &target]);
    let p = pend();
    answer(&p, true, true);
    assert_eq!(h.join().unwrap().0, 0);
    assert_eq!(last()["afterConfirm"], true);
    assert_eq!(last()["focusWindow"], false, "runからは前に出さない");
    assert_eq!(
        c.settings().unwrap()["controlOpenAllowedAgents"],
        json!([agent])
    );
    assert_eq!(
        cli(&c, Some(&token), &["editor", "open", &target, "README.md"]).0,
        0
    );
    assert!(c.control_confirm_list().is_empty());
    c.update_settings(&json!({ "controlActAllowedAgents": [] }))
        .unwrap();
    let h = bg(&["session", "send", &run, "依頼"]);
    let p = pend();
    assert_eq!(p["rememberScope"], "act", "送信は今までどおり確認する");
    answer(&p, false, false);
    assert_eq!(h.join().unwrap().0, 5);

    // 開いているシェルは見えるが、入力・停止はできない
    let sh = c.shell_open(&target, 24, 80).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (_, v) = cli(&c, Some(&token), &["shell", "list"]);
    assert_eq!(v["data"][0]["id"], sh.as_str());
    for args in [
        vec!["session", "send", &sh, "rm"],
        vec!["session", "stop", &sh, "--mode", "force"],
    ] {
        assert_eq!(cli(&c, None, &args).0, 4, "{args:?}");
    }
    assert_eq!(c.shell_list(None)[0]["live"], true);
    c.shell_close(&sh, true).unwrap();

    let audit = c.control_audit_list(100).unwrap();
    assert!(
        audit
            .iter()
            .any(|a| a["method"] == "shell_open" && a["outcome"] == "denied")
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

/// Git・作業フォルダの読み取りと、プロジェクトの変更（DEC-20261129-assistant-open-and-read）。
#[test]
fn cli_git_read_and_project_update_and_add_repo() {
    isolated_env();
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let (container, _, _) = repo_container(&tmp.path().join("multi"));
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");
    let ok = |args: &[&str]| {
        let (code, v) = cli(&c, None, args);
        assert_eq!(code, 0, "{args:?}: {v}");
        v["data"].clone()
    };

    // 読み取り。差分の種類は状態から選ぶ。変更一覧にないファイルは読めない
    std::fs::write(repo.join("README.md"), "変更後\n").unwrap();
    std::fs::write(repo.join("new.txt"), "新規\n").unwrap();
    assert_eq!(ok(&["git", "status", &target])["branch"], "main");
    assert!(
        ok(&["git", "changes", &target])["files"]
            .as_array()
            .unwrap()
            .len()
            >= 2
    );
    let d = ok(&["git", "diff", &target, "README.md"]);
    assert_eq!(d["kind"], "unstaged");
    assert!(d["diff"]["text"].as_str().unwrap().contains("変更後"));
    assert_eq!(
        ok(&["git", "diff", &target, "new.txt"])["kind"],
        "untracked"
    );
    git(&repo, &["add", "README.md"]);
    assert_eq!(ok(&["git", "diff", &target, "README.md"])["kind"], "staged");
    for p in ["../x", ".git/config", "none"] {
        assert_eq!(cli(&c, None, &["git", "diff", &target, p]).0, 4, "{p}");
    }
    assert!(
        !ok(&["git", "log", &target])["commits"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(ok(&["git", "branches", &target])["current"], "main");
    assert!(ok(&["unit", "list", "--project", &pid])["units"].is_array());
    assert!(ok(&["worktree", "list", "--project", &pid]).is_array());
    assert_eq!(cli(&c, None, &["worktree", "list", "--project", "x"]).0, 4);

    // リポジトリの追加：見つかったものだけ。もう入っていれば競合
    let (_, v) = cli(
        &c,
        None,
        &["project", "inspect", container.to_str().unwrap()],
    );
    let one = v["data"]["repos"][0]["repo"].as_str().unwrap().to_string();
    let add = |extra: &[&str]| {
        let mut a = vec!["project", "add-repo", &pid, container.to_str().unwrap()];
        a.extend(extra);
        cli(&c, None, &a)
    };
    assert_eq!(add(&["--repo", "../x"]).0, 4);
    let (code, v) = add(&["--repo", &one]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(labels(&v["data"]).len(), 2);
    assert_eq!(add(&["--repo", &one]).0, 2);
    let plain = tmp.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert_eq!(
        cli(
            &c,
            None,
            &["project", "add-repo", &pid, plain.to_str().unwrap()]
        )
        .0,
        1
    );
    assert_eq!(
        cli(&c, None, &["project", "add-repo", &pid, "/usr/bin"]).0,
        1
    );
    // 複数になったらリポジトリの指定が要る
    assert_eq!(cli(&c, None, &["git", "status", &target]).0, 1);
    ok(&["git", "status", &target, "--repo", &one]);

    // 名前・既定のエージェント
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let import = |name: &str, args: &str| {
        let f = tmp.path().join("a.md");
        std::fs::write(&f, format!("---\nname: {name}\n{args}---\n指示\n")).unwrap();
        assert_eq!(
            cli(&c, None, &["agent", "import", f.to_str().unwrap()]).0,
            0
        );
    };
    import("普通", "");
    import("緩い", "args: [\"--dangerously-skip-permissions\"]\n");
    let p = ok(&["project", "update", &pid, "--name", "新しい名前"]);
    assert_eq!(p["displayName"], "新しい名前");
    assert_eq!(
        cli(
            &c,
            None,
            &[
                "project",
                "update",
                &pid,
                "--name",
                "x",
                "--expected-revision",
                "0"
            ]
        )
        .0,
        2
    );
    assert_eq!(cli(&c, None, &["project", "update", &pid]).0, 1);
    assert_eq!(
        cli(
            &c,
            None,
            &["project", "update", &pid, "--name", "a\u{202E}b"]
        )
        .0,
        1
    );
    assert_eq!(
        cli(&c, None, &["project", "update", &pid, "--agent", "いない"]).0,
        4
    );
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let pl = ok(&[
        "session",
        "plan",
        "--task",
        &tid,
        "--agent",
        "普通",
        "--workspace",
        "project",
    ]);
    let l = ok(&[
        "session",
        "launch",
        "--plan",
        pl["planId"].as_str().unwrap(),
    ]);
    let run = l["runId"].as_str().unwrap().to_string();
    let token = c.control_token_for_test(&run).unwrap();
    let sock = c.control_socket_path().unwrap();
    // runから：名前と普通のエージェントは確認なし
    assert_eq!(
        cli(
            &c,
            Some(&token),
            &[
                "project", "update", &pid, "--name", "名前2", "--agent", "普通"
            ]
        )
        .0,
        0
    );
    // 権限を緩めるエージェントと、リポジトリの追加は毎回確認
    for args in [
        vec!["project", "update", pid.as_str(), "--agent", "緩い"],
        vec![
            "project",
            "add-repo",
            pid.as_str(),
            container.to_str().unwrap(),
        ],
    ] {
        let before = c.project_get(&pid).unwrap();
        let h = {
            let (sock, token) = (sock.clone(), token.clone());
            let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            std::thread::spawn(move || {
                let a: Vec<&str> = args.iter().map(String::as_str).collect();
                cli_at(&sock, Some(&token), &a)
            })
        };
        assert!(
            wait_until(10, || !c.control_confirm_list().is_empty()),
            "{args:?}"
        );
        let p = c.control_confirm_list().remove(0);
        assert_eq!(p["rememberable"], false, "{p}");
        c.control_confirm_answer(p["id"].as_str().unwrap(), false, true)
            .unwrap();
        assert_eq!(h.join().unwrap().0, 5);
        assert_eq!(c.project_get(&pid).unwrap()["revision"], before["revision"]);
    }
    assert_eq!(
        cli(
            &c,
            Some(&token),
            &["project", "update", &pid, "--agent", ""]
        )
        .0,
        0
    );
    assert_eq!(
        c.project_get(&pid).unwrap()["defaultProfileId"],
        Value::Null
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

/// 言語を切り替えても、操作エージェントと内部プロジェクトを二重に作らない（DEC-20261130-english-support）
#[test]
fn assistant_is_not_duplicated_when_the_language_changes() {
    use yoke_i18n::{Lang, with_lang};
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let names = || {
        c.db.with(|x| {
            Ok(x.query_row(
                "SELECT p.display_name, t.title, (SELECT count(*) FROM profiles), (SELECT count(*) FROM projects WHERE kind='assistant')
                 FROM projects p JOIN tasks t ON t.project_id=p.id WHERE p.kind='assistant'",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)),
            )?)
        })
        .unwrap()
    };
    let (ja, home) = with_lang(Lang::Ja, || {
        (c.assistant_agent().unwrap(), c.assistant_home().unwrap())
    });
    assert_eq!(names().0, "yoke アシスタント");
    // 設定の控えが消えていても、前の言語で作ったエージェントを使う
    c.update_settings(&json!({ "assistantAgentId": "" }))
        .unwrap();
    let (en, home2) = with_lang(Lang::En, || {
        (c.assistant_agent().unwrap(), c.assistant_home().unwrap())
    });
    assert_eq!((ja, home), (en, home2));
    assert_eq!(
        names(),
        ("yoke assistant".into(), "yoke assistant".into(), 1, 1)
    );
    c.shutdown();
}

/// 英語で最初に開いたときは、英語のひな形でエージェントとスキルを作る
#[test]
fn bundled_assets_are_installed_in_the_app_language() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let (name, skill) = yoke_i18n::with_lang(yoke_i18n::Lang::En, || {
        let id = c.assistant_agent().unwrap();
        let s = c.skill_install_bundled().unwrap();
        let again = c.skill_install_bundled().unwrap();
        assert_eq!((&s["id"], &again["created"]), (&again["id"], &json!(false)));
        (
            c.profile_get(&id).unwrap()["name"].clone(),
            c.skill_get(s["id"].as_str().unwrap()).unwrap()["description"].clone(),
        )
    });
    assert_eq!(name, "yoke operator");
    assert!(
        skill.as_str().unwrap().starts_with("Operate yoke"),
        "{skill}"
    );
    c.shutdown();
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

#[test]
fn approval_is_answered_from_chat() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, run, out) = approval_session(tmp.path());

    let p = ask_approval(&c, &run, "run");
    assert_eq!(p["preview"]["command"], "npm test 1");
    assert_eq!(run_row(&c, &run)["activityState"], "awaiting_approval");
    // 承認待ちの間は送らない（Enterが承認になる）。表示を消しても同じ
    let refused = |c: &Core| {
        let e = c.session_send_prompt(&run, "please stop").unwrap_err();
        assert!(e.message.contains("承認待ち"), "{}", e.message);
    };
    refused(&c);
    let att = c.attention_list(false).unwrap();
    c.attention_dismiss(att[0]["id"].as_str().unwrap()).unwrap();
    refused(&c);
    assert!(!text(&out).contains("please stop"));
    // 種類の違う答え・別のセッションからの答えは受けない
    assert!(answer(&c, &run, &p, json!({"decision":"answer","answers":[]})).is_err());
    assert!(answer(&c, "run_other", &p, json!({"decision":"allow"})).is_err());

    answer(&c, &run, &p, json!({"decision":"allow"})).unwrap();
    // 2回目（押し間違い）は受けない
    assert!(answer(&c, &run, &p, json!({"decision":"deny"})).is_err());
    assert!(wait_until(10, || text(&out).contains("DECISION1[")
        && text(&out).contains("\"behavior\":\"allow\"")));
    assert!(c.approval_pending(&run).is_empty());
    let row = run_row(&c, &run);
    assert_eq!(
        (row["activityState"].as_str(), row["openApprovals"].as_i64()),
        (Some("working"), Some(0))
    );
    c.session_send_prompt(&run, "next").unwrap();

    // 拒否（理由なし＝止める）
    let p = ask_approval(&c, &run, "run");
    answer(&c, &run, &p, json!({"decision":"deny"})).unwrap();
    assert!(wait_until(10, || text(&out).contains("\"interrupt\":true")));
    assert_eq!(run_row(&c, &run)["activityState"], "awaiting_input");

    // 質問
    let p = ask_approval(&c, &run, "ask");
    assert_eq!(p["preview"]["questions"][0]["options"][1]["label"], "Blue");
    assert!(answer(&c, &run, &p, json!({"decision":"allow"})).is_err());
    answer(
        &c,
        &run,
        &p,
        json!({"decision":"answer","answers":[{"selected":[1]}]}),
    )
    .unwrap();
    assert!(wait_until(10, || text(&out)
        .replace(['\r', '\n'], "")
        .contains("\"answers\":{\"Which?\":\"Blue\"}")));

    // 制御ソケット（yoke-cli・AI）には答える口がない
    for m in ["approval.answer", "approval_answer", "attention.answer"] {
        assert!(c.control_call(None, m, &json!({})).is_err());
    }
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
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

#[test]
fn phone_sees_answers_and_sends_after_registration() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, run, out) = approval_session(tmp.path());
    let port = open_remote(&c);
    // 登録していない・違う合言葉
    let (code, r, _) = phone_post(port, "/api/call", None, json!({ "method": "session_list" }));
    assert_eq!(
        (code, r["error"]["code"].as_str()),
        (401, Some("AUTH_REQUIRED"))
    );
    let (_, r, _) = phone_post(
        port,
        "/api/pair",
        None,
        json!({ "code": "AAAA-2222", "name": "x" }),
    );
    assert_eq!(r["error"]["code"], "DENIED");

    let key = pair_phone(&c, port, "わたしのiPhone");
    let call = |m: &str, p: Value| phone_call(port, &key, m, p);

    // 一覧：動いているセッション。起動の引数・パスは渡さない
    let list = call("session_list", json!({}));
    let row = &list["data"][0];
    assert_eq!(row["runId"], run.as_str());
    assert_eq!(row["features"]["sendPrompt"], true);
    for k in ["cwd", "argvPublic", "executablePath", "pid"] {
        assert!(row.get(k).is_none(), "{k}");
    }

    // 承認：待っている間は送れない。答えは届いた確認だけに効く
    let p = ask_approval(&c, &run, "run");
    let shown = call("approval_pending", json!({ "runId": run }));
    assert_eq!(
        shown["data"][0]["preview"]["command"],
        p["preview"]["command"]
    );
    assert_eq!(
        call("attention_list", json!({}))["data"][0]["runId"],
        run.as_str()
    );
    let sent = call(
        "session_send_prompt",
        json!({ "runId": run, "text": "secret-text" }),
    );
    assert_eq!(sent["error"]["code"], "CONFLICT", "{sent}");
    let answer = |a: Value| {
        call(
            "approval_answer",
            json!({ "runId": run, "id": p["id"], "answer": a }),
        )
    };
    assert_eq!(answer(json!({ "decision": "always" }))["ok"], false);
    assert_eq!(answer(json!({ "decision": "allow" }))["ok"], true);
    assert_eq!(answer(json!({ "decision": "allow" }))["ok"], false, "2回目");
    assert!(wait_until(10, || text(&out)
        .contains("\"behavior\":\"allow\"")
        && c.approval_pending(&run).is_empty()));

    // 送る。シェルのコマンド・端末に画面を開くコマンド・シェルのペインへは送れない
    assert_eq!(
        call(
            "session_send_prompt",
            json!({ "runId": run, "text": "secret-text" })
        )["ok"],
        true
    );
    assert!(wait_until(10, || text(&out).contains("secret-text")));
    for bad in ["! ls", "  !ls", "/model"] {
        let r = call("session_send_prompt", json!({ "runId": run, "text": bad }));
        assert_eq!(r["ok"], false, "{bad}");
    }
    for m in [
        "session_send_prompt",
        "session_stop",
        "approval_pending",
        "conversation_read",
    ] {
        let r = call(
            m,
            json!({ "runId": "shell_x", "text": "ls", "mode": "graceful" }),
        );
        assert_eq!(r["error"]["code"], "NOT_FOUND", "{m}: {r}");
    }
    // 許していない操作・止め方
    for m in [
        "session_input",
        "settings_update",
        "remote_pair_begin",
        "remote_pair_answer",
        "app_quit",
    ] {
        assert_eq!(call(m, json!({}))["error"]["code"], "DENIED", "{m}");
    }
    assert_eq!(
        call("session_stop", json!({ "runId": run, "mode": "force" }))["ok"],
        false
    );

    // 応答の終わりを観測できない CLI（Codex）へは送れない
    c.db.with(|d| {
        d.execute(
            r#"UPDATE runs SET capability_snapshot_json='{"activityEvents":{"value":"false"}}' WHERE id=?1"#,
            [&run],
        )?;
        Ok(())
    })
    .unwrap();
    let r = call(
        "session_send_prompt",
        json!({ "runId": run, "text": "to codex" }),
    );
    assert_eq!(r["error"]["code"], "UNSUPPORTED");
    assert!(!text(&out).contains("to codex"));

    // 監査：端末の名前と、何と答えたか。送った本文は残さない
    let audit = c.control_audit_list(50).unwrap();
    let allow = audit
        .iter()
        .find(|a| a["method"] == "approval_answer" && a["outcome"] == "ok")
        .unwrap();
    assert_eq!(allow["callerKind"], "device");
    assert_eq!(allow["callerDevice"], "わたしのiPhone");
    assert_eq!(allow["target"], format!("runId={run} decision=allow"));
    assert!(!json!(audit).to_string().contains("secret-text"));

    // yoke-cli・AI からは、登録も承認もできない
    for m in [
        "remote_pair_begin",
        "remote_pair_answer",
        "remote_status",
        "approval_answer",
        "settings_update",
    ] {
        assert!(c.control_call(None, m, &json!({})).is_err(), "{m}");
    }

    // 質問・計画は、ツールの名前ではなく、聞かれていることを一覧に出す
    for (cmd, asks, shown, reply) in [
        (
            "ask",
            "question",
            "Which?",
            json!({ "decision": "answer", "answers": [{ "selected": [1] }] }),
        ),
        (
            "plan",
            "plan",
            "Plan",
            json!({ "decision": "plan", "mode": "default" }),
        ),
    ] {
        let p = ask_approval(&c, &run, cmd);
        let a = call("attention_list", json!({}))["data"][0].clone();
        assert_eq!(
            (a["asks"].as_str(), a["summary"].as_str()),
            (Some(asks), Some(shown)),
            "{a}"
        );
        let r = call(
            "approval_answer",
            json!({ "runId": run, "id": p["id"], "answer": reply }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert!(wait_until(10, || c.approval_pending(&run).is_empty()));
    }

    // 止める（終了まで）
    assert_eq!(
        call("session_stop", json!({ "runId": run, "mode": "graceful" }))["ok"],
        true
    );
    assert!(wait_until(15, || !c.supervisor.is_live(&run)));
    c.shutdown();
}

#[test]
fn phone_starts_only_the_work_it_was_shown() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    c.update_settings(
        &json!({ "workspaceUnitsRoot": tmp.path().join("worktrees").to_string_lossy() }),
    )
    .unwrap();
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    for (name, args) in [
        ("実装係", "[]"),
        ("ゆるい係", "[\"--dangerously-skip-permissions\"]"),
    ] {
        let f = tmp.path().join(format!("{name}.md"));
        std::fs::write(&f, format!("---\nname: {name}\nargs: {args}\n---\nx\n")).unwrap();
        assert_eq!(
            cli(&c, None, &["agent", "import", f.to_str().unwrap()]).0,
            0
        );
    }
    let port = open_remote(&c);
    let key = pair_phone(&c, port, "iPhone");
    let call = |m: &str, p: Value| phone_call(port, &key, m, p);
    let tasks = || c.task_list(&json!({ "projectId": pid })).unwrap().len();

    // 選ぶための一覧：名前だけ（引数・パスは渡さない）
    let projects = call("project_list", json!({}));
    assert_eq!(projects["data"][0]["id"], pid.as_str());
    assert!(!projects.to_string().contains(tmp.path().to_str().unwrap()));
    let agents = call("profile_list", json!({}));
    assert!(!agents.to_string().contains("dangerously"), "{agents}");
    let agent = |name: &str| {
        agents["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == name)
            .unwrap()["id"]
            .clone()
    };
    let label = projects["data"][0]["repos"][0]["repo"].clone();
    // 起動の直前に必ず止まる依頼は、何も作らずに断る
    let r = call(
        "work_preview",
        json!({ "projectId": pid, "title": "hello", "objective": " hello ", "branch": "feature/hello", "repos": [label] }),
    );
    assert_eq!(r["error"]["code"], "VALIDATION", "{r}");
    assert_eq!(tasks(), 0);
    let branches = call(
        "project_repo_branches",
        json!({ "projectId": pid, "repo": label }),
    );
    assert_eq!(branches["data"]["local"], json!(["main"]));

    let ask = |who: Value| {
        call(
            "work_preview",
            json!({ "projectId": pid, "title": "ログイン修正", "objective": "直して",
                    "branch": "yoke/login", "repos": [label], "agent": who }),
        )
    };
    // 権限を緩めるエージェントは、見せるだけで始められない
    let loose = ask(agent("ゆるい係"));
    assert_eq!(loose["data"]["blocked"].as_array().unwrap().len(), 1);
    let r = call("work_start", json!({ "previewId": loose["data"]["id"] }));
    assert_eq!(r["error"]["code"], "CONFLICT");

    let shown = ask(agent("実装係"));
    assert_eq!(shown["data"]["blocked"], json!([]), "{shown}");
    assert_eq!(shown["data"]["newFolder"], true);
    assert_eq!(tasks(), 0, "見せるだけでは作らない");
    // 見せていない内容は始められない
    assert_eq!(
        call("work_start", json!({ "previewId": "rwork_x" }))["ok"],
        false
    );
    let start = || call("work_start", json!({ "previewId": shown["data"]["id"] }));
    let r = start();
    assert_eq!(r["data"]["launched"], true, "{r}");
    let run = r["data"]["runId"].as_str().unwrap().to_string();
    assert_eq!(
        call("session_list", json!({ "runId": run }))["data"][0]["taskTitle"],
        "ログイン修正"
    );
    // 今していることと計画（DEC-20261226-phone-fewer-taps）：雛形のままなら空。AI が書けば今・残り・済みの数。場所は渡さない
    let now = || call("session_now", json!({}));
    assert_eq!(
        now()["data"][&run],
        json!({ "step": null, "plan": { "now": [], "next": [], "done": 0 } })
    );
    let file = std::fs::read_dir(tmp.path().join("worktrees"))
        .unwrap()
        .filter_map(|d| std::fs::read_dir(d.ok()?.path().join("config/plans")).ok())
        .flatten()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(
        &file,
        "## Now\n\n- [ ] 期限を直す\n\n## Next\n\n- [ ] テスト\n- [ ] 確認\n\n## Done\n\n- [x] 読む\n",
    )
    .unwrap();
    let r = now();
    assert_eq!(
        r["data"][&run]["plan"],
        json!({ "now": ["期限を直す"], "next": ["テスト", "確認"], "done": 1 })
    );
    assert!(!r.to_string().contains("plans/"), "{r}");
    // ファイルがなければ null（空の計画と分ける）
    std::fs::remove_file(&file).unwrap();
    assert!(now()["data"][&run]["plan"].is_null());
    // 押し直しても2つ目は始まらない
    assert_eq!(start()["error"]["code"], "CONFLICT");
    assert_eq!(tasks(), 1);
    assert!(
        c.control_audit_list(10)
            .unwrap()
            .iter()
            .any(|a| a["method"] == "work_start"
                && a["outcome"] == "ok"
                && a["target"] == format!("runId={run}"))
    );

    // 見せた後にエージェントが権限を緩めるものに変わったら、始めない
    let shown = call(
        "work_preview",
        json!({ "projectId": pid, "title": "次", "objective": "続けて", "branch": "yoke/next",
                "repos": [label], "agent": agent("実装係") }),
    );
    let f = tmp.path().join("実装係.md");
    std::fs::write(
        &f,
        "---\nname: 実装係\nargs: [\"--dangerously-skip-permissions\"]\n---\nx\n",
    )
    .unwrap();
    assert_eq!(
        cli(&c, None, &["agent", "import", f.to_str().unwrap()]).0,
        0
    );
    let r = call("work_start", json!({ "previewId": shown["data"]["id"] }));
    assert_eq!(r["error"]["code"], "CONFLICT", "{r}");
    assert_eq!(tasks(), 1);

    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

/// スマホへの通知（DEC-20261226-phone-alerts）：オンにした端末だけに、答えを待ち続けている会話の種類とタスク名だけを送る
#[test]
fn phone_is_told_only_about_what_still_waits() {
    use crate::adapters::push::PushRequest;
    use crate::domain::push as rules;
    // 端末のブラウザの鍵（RFC 8291 の例）
    let me = rules::secret("q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94").unwrap();
    let auth = "BTBZMqHH6r4Tts7J_aSIgg";

    let tmp = tempfile::tempdir().unwrap();
    let (c, run, _) = approval_session(tmp.path());
    let port = open_remote(&c);
    let key = pair_phone(&c, port, "iPhone");
    let quiet = pair_phone(&c, port, "通知を使わないスマホ");
    let call = |m: &str, p: Value| phone_call(port, &key, m, p);

    let sent: Arc<parking_lot::Mutex<Vec<PushRequest>>> = Arc::default();
    let code = Arc::new(std::sync::atomic::AtomicU16::new(403));
    let (s, k) = (sent.clone(), code.clone());
    *c.remote.push.sender.lock() = Arc::new(move |r| {
        s.lock().push(PushRequest {
            url: r.url.clone(),
            authorization: r.authorization.clone(),
            topic: r.topic.clone(),
            ttl_sec: r.ttl_sec,
            body: r.body.clone(),
        });
        Ok((k.load(std::sync::atomic::Ordering::SeqCst), "x".into()))
    });
    let reply = |n: u16| code.store(n, std::sync::atomic::Ordering::SeqCst);
    let count = || sent.lock().len();
    let last = || {
        let g = sent.lock();
        let text = rules::unseal(&g.last().unwrap().body, &me, auth).unwrap();
        serde_json::from_slice::<Value>(&text).unwrap()
    };
    let on = |endpoint: &str| {
        call(
            "push_on",
            json!({ "endpoint": endpoint, "p256dh": rules::public_text(&me), "auth": auth }),
        )
    };
    let url = "https://web.push.apple.com/abc";

    // オンにする：通知のサーバーでない送り先と、送れなかったときは断る
    assert_eq!(on(url)["error"]["code"], "CONFLICT", "鍵を受け取る前");
    let state = call("push_state", json!({}));
    assert!(state["data"]["endpoint"].is_null());
    assert_eq!(call("push_state", json!({})), state, "鍵は作り直さない");
    assert_eq!(on("https://127.0.0.1/x")["error"]["code"], "VALIDATION");
    assert_eq!(count(), 0);
    assert_eq!(on(url)["ok"], false);
    assert!(call("push_state", json!({}))["data"]["endpoint"].is_null());
    reply(201);
    assert_eq!(on(url)["ok"], true);
    assert_eq!(last()["title"], "yoke");
    assert!(
        sent.lock()[1]
            .authorization
            .ends_with(state["data"]["publicKey"].as_str().unwrap())
    );
    assert_eq!(call("push_state", json!({}))["data"]["endpoint"], url);
    // 送り先が変わっただけなら、確かめの通知は送り直さない
    assert_eq!(on(url)["ok"], true);
    assert_eq!(count(), 2);
    // ほかの端末のものは見えない
    let other = phone_call(port, &quiet, "push_state", json!({}));
    assert!(other["data"]["endpoint"].is_null());
    let shown = |c: &Core| {
        let s = c.remote_status().unwrap();
        assert!(!s.to_string().contains("web.push"), "{s}");
        let on = s["devices"].as_array().unwrap().iter();
        on.filter(|d| d["push"] == 1).count()
    };
    assert_eq!(shown(&c), 1);

    // すぐ答えたものは知らせない
    let answer = |p: &Value| {
        answer(&c, &run, p, json!({ "decision": "allow" })).unwrap();
        assert!(wait_until(10, || c.approval_pending(&run).is_empty()));
    };
    let p = ask_approval(&c, &run, "run");
    answer(&p);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(count(), 2);

    // 待ち続けているものだけ。種類とタスク名だけで、コマンドは入れない
    let p = ask_approval(&c, &run, "run");
    assert!(wait_until(5, || count() == 3));
    let title = c.run_ctx(&run).unwrap().task_title;
    assert_eq!(
        last(),
        json!({ "title": "承認待ち", "body": title, "run": run })
    );
    answer(&p);

    // 一覧に出ない会話（アシスタント）は知らせない
    let set = |sql: &str| c.db.with(|d| Ok(d.execute(sql, [])?)).unwrap();
    set("UPDATE projects SET kind='assistant'");
    let p = ask_approval(&c, &run, "run");
    std::thread::sleep(Duration::from_millis(1500));
    answer(&p);
    set("UPDATE projects SET kind='normal'");
    // 待っている間にオフにしたものも、送らない
    let p = ask_approval(&c, &run, "run");
    c.update_settings(&json!({ "remoteEnabled": false }))
        .unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    answer(&p);
    c.update_settings(&json!({ "remoteEnabled": true }))
        .unwrap();
    assert_eq!(count(), 3);

    // なくなった送り先には、次から送らない
    reply(410);
    let p = ask_approval(&c, &run, "run");
    assert!(wait_until(5, || count() == 4 && shown(&c) == 0));
    answer(&p);

    // やめる・解除で、送り先を消す
    reply(201);
    call("push_state", json!({}));
    assert_eq!(on(url)["ok"], true);
    assert_eq!(call("push_off", json!({}))["ok"], true);
    assert_eq!(shown(&c), 0);
    call("push_state", json!({}));
    assert_eq!(on(url)["ok"], true);
    for d in c.remote_status().unwrap()["devices"].as_array().unwrap() {
        c.remote_device_revoke(d["id"].as_str().unwrap()).unwrap();
    }
    let left: i64 =
        c.db.with(|d| {
            Ok(
                d.query_row("SELECT count(push_json) FROM remote_devices", [], |r| {
                    r.get(0)
                })?,
            )
        })
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn removed_phone_stays_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let port = open_remote(&c);
    let key = pair_phone(&c, port, "古いスマホ");
    let keep = pair_phone(&c, port, "今のスマホ");
    let info = |k: &str| phone_post(port, "/api/call", Some(k), json!({ "method": "app_info" }));
    let (code, me, _) = info(&key);
    assert_eq!(code, 200);
    // 鍵そのものは保存しない
    let raw: String =
        c.db.with(|d| {
            Ok(d.query_row(
                "SELECT group_concat(token_hash) FROM remote_devices",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert!(!raw.contains(&key) && raw.contains(&crate::util::sha256_hex(key.as_bytes())));

    let backup = c.backup_create("t").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let id = c.remote_status().unwrap()["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == "古いスマホ")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    // 変更を待っている間に解除されたら、内容を返さずに切る
    let (epoch, cursor) = (me["data"]["epoch"].clone(), c.emit_cursor_for_test());
    let k = key.clone();
    let waiting = std::thread::spawn(move || {
        phone_post(
            port,
            "/api/changes",
            Some(&k),
            json!({ "epoch": epoch, "since": cursor }),
        )
        .0
    });
    std::thread::sleep(Duration::from_millis(300));
    c.remote_device_revoke(&id).unwrap();
    assert_eq!(waiting.join().unwrap(), 401);
    assert_eq!(info(&key).0, 401);
    assert_eq!(info(&keep).0, 200);

    // 解除する前のバックアップに戻しても、解除した端末は使えない
    c.backup_restore(&backup).unwrap();
    assert_eq!(info(&key).0, 401);
    assert_eq!(info(&keep).0, 200);

    // オフにすると、つながらない。オンに戻せば登録は残っている
    c.update_settings(&json!({ "remoteEnabled": false }))
        .unwrap();
    // 待ち受けが閉じきるまで、わずかに間がある（その間につながっても、要求には答えない）
    assert!(wait_until(5, || std::net::TcpStream::connect((
        "127.0.0.1",
        port
    ))
    .is_err()));
    assert!(c.remote_pair_begin().is_err());
    c.update_settings(&json!({ "remoteEnabled": true }))
        .unwrap();
    assert_eq!(c.remote_status().unwrap()["running"], true);
    assert_eq!(info(&keep).0, 200);

    // ポートを使われていれば、理由を出す
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy = other.local_addr().unwrap().port();
    c.update_settings(&json!({ "remotePort": busy })).unwrap();
    let st = c.remote_status().unwrap();
    assert_eq!(st["running"], false);
    assert!(st["error"].as_str().unwrap().contains(&busy.to_string()));
    assert!(c.update_settings(&json!({ "remotePort": 80 })).is_err());
    assert!(
        c.update_settings(&json!({ "remotePublicHost": "http://x" }))
            .is_err()
    );
    c.shutdown();
}

/// スマホから開けるようにする手順（DEC-20261224-phone-over-tailscale）：状態は読むだけ。名前を入れると、登録の QR が出る
#[test]
fn phone_link_reads_tailscale_without_changing_it() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let port = open_remote(&c);
    // 名前がなければ QR は出さない
    let st = c.remote_pair_begin().unwrap();
    assert!(st["offer"]["code"].is_string() && st["offer"]["qr"].is_null());
    assert!(st["publicUrl"].is_null());

    let bin = tmp.path().join("ts-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (exe, log) = (bin.join("tailscale"), bin.join("log"));
    let fake = |status: &str, serve: &str| {
        let body = format!(
            "#!/bin/sh\necho \"$TAILSCALE_BE_CLI $*\" >> '{}'\ncase \"$1\" in\nstatus) cat <<'E'\n{status}\nE\n;;\nserve) cat <<'E'\n{serve}\nE\n;;\nesac\n",
            log.display()
        );
        std::fs::write(&exe, body).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        c.remote_tailscale().unwrap()
    };
    c.update_settings(&json!({ "extraPathDirs": [bin.to_string_lossy()] }))
        .unwrap();
    let on = r#"{"BackendState":"Running","Self":{"DNSName":"mac.example.ts.net."},"User":{"1":{"LoginName":"someone@example.com"}}}"#;
    let v = fake(on, "{}");
    assert_eq!(
        (v["state"].as_str(), v["host"].as_str()),
        (Some("unset"), Some("mac.example.ts.net"))
    );
    assert_eq!(v["command"], format!("tailscale serve --bg {port}"));
    assert!(!v.to_string().contains("someone"), "利用者名は渡さない");
    let web = format!(
        r#"{{"Web":{{"mac.example.ts.net:443":{{"Handlers":{{"/":{{"Proxy":"http://127.0.0.1:{port}"}}}}}}}}}}"#
    );
    assert_eq!(fake(on, &web)["state"], "ready");
    // 読めない応答は、つながっているとも切れているとも言わない
    let v = fake("not json", "{}");
    assert_eq!(v["state"], "unknown");
    assert!(v["error"].is_string());
    // 呼んだのは読む操作だけ
    let calls = std::fs::read_to_string(&log).unwrap();
    for l in calls.lines() {
        assert!(
            ["1 status --json --peers=false", "1 serve status --json"].contains(&l),
            "{l}"
        );
    }

    c.update_settings(&json!({ "remotePublicHost": "https://Mac.Example.ts.net/" }))
        .unwrap();
    let st = c.remote_status().unwrap();
    assert_eq!(st["publicUrl"], "https://mac.example.ts.net/");
    assert!(st["offer"]["qr"]["size"].as_i64().unwrap() >= 21);
    assert!(
        st["offer"]["qr"]["path"]
            .as_str()
            .unwrap()
            .starts_with("M0 0h7")
    );
    c.shutdown();
}

/// 計画の承認（DEC-20261202-plan-approval-in-chat）：承認後のモードを選んで承認・見直しを頼む・止める。
#[test]
fn plan_is_approved_from_chat() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, run, out) = approval_session(tmp.path());
    let flat = || text(&out).replace(['\r', '\n'], "");

    let p = ask_approval(&c, &run, "plan");
    assert_eq!(p["preview"]["answerable"], "plan");
    assert_eq!(p["preview"]["plan"], "# Plan\n\n1. Edit src/a.ts");
    assert_eq!(p["preview"]["path"], "/tmp/fx-plan.md");
    assert_eq!(run_row(&c, &run)["activityState"], "awaiting_approval");
    // 種類の違う答え・画面にないモードは受けない
    assert!(answer(&c, &run, &p, json!({"decision":"allow"})).is_err());
    assert!(
        serde_json::from_value::<super::approvals::AnswerRequest>(
            json!({"decision":"plan","mode":"bypassPermissions"})
        )
        .is_err()
    );
    answer(
        &c,
        &run,
        &p,
        json!({"decision":"plan","mode":"acceptEdits"}),
    )
    .unwrap();
    assert!(wait_until(10, || {
        let t = flat();
        t.contains("DECISION1[")
            && t.contains("\"updatedInput\":{")
            && t.contains("\"mode\":\"acceptEdits\"")
    }));
    assert_eq!(run_row(&c, &run)["activityState"], "working");

    // 見直しを頼む：伝えて、止めずに続けさせる
    let p = ask_approval(&c, &run, "plan");
    answer(
        &c,
        &run,
        &p,
        json!({"decision":"deny","reason":"add a rollback step"}),
    )
    .unwrap();
    assert!(wait_until(10, || {
        let t = flat();
        t.contains("DECISION2[") && t.contains("add a rollback step")
    }));
    assert!(!flat().contains("interrupt"));
    assert_eq!(run_row(&c, &run)["activityState"], "working");

    // 何も書かなければ止める（端末のEscと同じ）
    let p = ask_approval(&c, &run, "plan");
    answer(&c, &run, &p, json!({"decision":"deny"})).unwrap();
    assert!(wait_until(10, || flat().contains("\"interrupt\":true")));
    assert_eq!(run_row(&c, &run)["activityState"], "awaiting_input");
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

/// 計画の承認でモードが変わっても会話ログにモードの行は書かれない。hook で知ったモードを、行が増えるまで出す（DEC-20261202-plan-approval-in-chat）。
#[test]
fn plan_approval_mode_is_shown_until_the_log_records_a_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, run, _out) = approval_session(tmp.path());
    let cwd = run_row(&c, &run)["cwd"].as_str().unwrap().to_string();
    let dir = crate::adapters::claude::config_dir()
        .join("projects")
        .join(crate::adapters::transcript::claude_project_dir_name(&cwd));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("fx-ap.jsonl");
    let append = |lines: Vec<Value>| {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
    };
    append(vec![
        json!({"type":"permission-mode","permissionMode":"plan","sessionId":"fx-ap"}),
        json!({"type":"user","permissionMode":"plan","uuid":"u1","timestamp":crate::util::now_str(),"message":{"role":"user","content":"make a plan"}}),
    ]);
    let mode = || c.session_mode_get(&run).unwrap();
    assert!(wait_until(10, || mode()["mode"] == "plan"));

    // ExitPlanMode の実行後の hook（端末・チャットのどちらで承認しても来る）
    c.session_input(&run, b"planned\n").unwrap();
    assert!(wait_until(10, || mode()["mode"] == "acceptEdits"));
    assert_eq!(mode()["switchable"], true);
    assert_eq!(
        mode()["modelSwitch"],
        true,
        "Claude Code はモデルを切り替えられる"
    );
    assert!(
        mode()["effort"].is_null(),
        "起動時に effort の指定がなければ null（画面は「既定」）"
    );

    // 会話ログにモードの行が増えたら、そちらを使う
    append(vec![
        json!({"type":"permission-mode","permissionMode":"default","sessionId":"fx-ap"}),
    ]);
    assert_eq!(mode()["mode"], "default");
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

/// 権限モードの変化（OTLP logs）：CLIが知らせたモードを、会話ログにモードの行が増えるまで使い、
/// 切り替えの着地もこれで確かめる。受け取れないセッションでは切り替えない（DEC-20261202-confirm-mode-switch）。
#[test]
fn mode_changes_reported_by_the_cli_confirm_switches() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, run, _out) = approval_session(tmp.path());
    let cwd = run_row(&c, &run)["cwd"].as_str().unwrap().to_string();
    let dir = crate::adapters::claude::config_dir()
        .join("projects")
        .join(crate::adapters::transcript::claude_project_dir_name(&cwd));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("fx-ap.jsonl");
    let append = |lines: Vec<Value>| {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
    };
    append(vec![
        json!({"type":"permission-mode","permissionMode":"default","sessionId":"fx-ap"}),
    ]);
    let mode = || c.session_mode_get(&run).unwrap();
    assert!(wait_until(10, || mode()["mode"] == "default"));
    assert_eq!(
        (mode()["source"].as_str(), mode()["switchable"].as_bool()),
        (Some("transcript"), Some(true))
    );

    let token = c
        .tokens
        .lock()
        .iter()
        .find(|(_, e)| e.run_id == run)
        .map(|(t, _)| t.clone())
        .unwrap();
    let base = c.ingest_base().unwrap();
    let change = |run_id: &str, from: &str, to: &str, seq: i64| {
        crate::adapters::otlp::encode_log_fixture(
            run_id,
            &[
                ("user_prompt", &[("prompt", "<REDACTED>")], Some(seq - 1)),
                (
                    "permission_mode_changed",
                    &[
                        ("from_mode", from),
                        ("to_mode", to),
                        ("trigger", "shift_tab"),
                    ],
                    Some(seq),
                ),
            ],
        )
    };
    let post = |body: Vec<u8>| post_otlp_to(&base, "/v1/logs", &token, &body);
    assert_eq!(post(change(&run, "default", "acceptEdits", 11)), 200);
    assert_eq!(
        (mode()["mode"].as_str(), mode()["source"].as_str()),
        (Some("acceptEdits"), Some("live"))
    );
    // 遅れて届いた古い知らせは使わない
    assert_eq!(post(change(&run, "plan", "default", 9)), 200);
    assert_eq!(mode()["mode"], "acceptEdits");
    // 別runのデータは受けない
    assert_eq!(post(change("run_other", "acceptEdits", "plan", 12)), 400);
    assert_eq!(mode()["mode"], "acceptEdits");
    // 会話ログにモードの行が増えたら、そちらを使う
    append(vec![
        json!({"type":"permission-mode","permissionMode":"plan","sessionId":"fx-ap"}),
    ]);
    assert_eq!(
        (mode()["mode"].as_str(), mode()["source"].as_str()),
        (Some("plan"), Some("transcript"))
    );

    // 切り替え：Shift+Tab を1回押し、CLIの知らせで着地を確かめる
    let (b2, t2, r2) = (base.clone(), token.clone(), run.clone());
    let cli = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        let body = crate::adapters::otlp::encode_log_fixture(
            &r2,
            &[(
                "permission_mode_changed",
                &[
                    ("from_mode", "plan"),
                    ("to_mode", "default"),
                    ("trigger", "shift_tab"),
                ],
                Some(20),
            )],
        );
        post_otlp_to(&b2, "/v1/logs", &t2, &body)
    });
    assert_eq!(
        c.session_mode_set(&run, "default").unwrap()["mode"],
        "default"
    );
    assert_eq!(cli.join().unwrap(), 200);

    // 知らせを受け取れないセッション（トークン計測がオフ・更新前に起動）では切り替えない
    c.db.with(|x| {
        x.execute(
            "UPDATE runs SET integration_json=json_set(integration_json,'$.envKeys',json('[]')) WHERE id=?1",
            [&run],
        )?;
        Ok(())
    })
    .unwrap();
    assert_eq!(mode()["blocked"], "noSignal");
    let e = c.session_mode_set(&run, "plan").unwrap_err();
    assert!(e.message.contains("端末"), "{}", e.message);
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

#[test]
fn approval_answered_or_cancelled_in_the_terminal_is_released() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, run, out) = approval_session(tmp.path());

    // 端末で答えて実行が終わった：待っているフックは何も返さずに終わる
    let p = ask_approval(&c, &run, "run");
    c.session_input(&run, b"done\n").unwrap();
    assert!(wait_until(10, || text(&out).contains("DECISION1[]")));
    assert!(c.approval_pending(&run).is_empty());
    assert!(answer(&c, &run, &p, json!({"decision":"allow"})).is_err());

    // 端末でEsc：CLIがフックを終了するだけで、他のhookは来ない
    ask_approval(&c, &run, "run");
    c.session_input(&run, b"kill\n").unwrap();
    assert!(wait_until(10, || text(&out).contains("DECISION2[")));
    c.permission_sweep();
    assert_eq!(
        run_row(&c, &run)["activityState"],
        "awaiting_approval",
        "すぐには閉じない"
    );
    // 期限が過ぎても1回目の見回りでは印だけ。問い合わせがないまま2回目で閉じる
    c.permission_age_for_test(&run);
    c.permission_sweep();
    assert_eq!(
        run_row(&c, &run)["activityState"],
        "awaiting_approval",
        "1回の見回りでは閉じない"
    );
    assert!(wait_until(15, || {
        c.permission_sweep();
        run_row(&c, &run)["activityState"] == "unknown"
    }));
    assert_eq!(run_row(&c, &run)["openApprovals"], 0);
    // 端末で中断した後も、チャットから送れる
    c.session_send_prompt(&run, "next").unwrap();

    // 終了したら答えられない
    let p = ask_approval(&c, &run, "run");
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    assert!(answer(&c, &run, &p, json!({"decision":"allow"})).is_err());
    c.shutdown();
}

/// 端末の ⌥ をメタキーにする（DEC-20261201-terminal-option-as-meta）：既定はオフ。真偽値だけを受ける。
#[test]
fn terminal_option_as_meta_is_off_by_default() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    assert_eq!(c.settings().unwrap()["terminalOptionAsMeta"], false);
    assert!(
        c.update_settings(&json!({ "terminalOptionAsMeta": "yes" }))
            .is_err()
    );
    c.update_settings(&json!({ "terminalOptionAsMeta": true }))
        .unwrap();
    assert_eq!(c.settings().unwrap()["terminalOptionAsMeta"], true);
    c.shutdown();
}

/// どこからでも yoke を呼ぶキー（DEC-20261201-global-hotkey）：既定は使わない。普段のキーを奪うものは保存しない。
#[test]
fn global_hotkey_is_off_by_default_and_everyday_keys_are_not_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    assert_eq!(c.settings().unwrap()["globalHotkey"], "");
    assert!(
        c.update_settings(&json!({ "globalHotkey": "Cmd+KeyC" }))
            .is_err()
    );
    assert_eq!(c.settings().unwrap()["globalHotkey"], "");
    c.update_settings(&json!({ "globalHotkey": "Alt+Space" }))
        .unwrap();
    assert_eq!(c.settings().unwrap()["globalHotkey"], "Alt+Space");
    c.update_settings(&json!({ "globalHotkey": "" })).unwrap();
    assert_eq!(c.settings().unwrap()["globalHotkey"], "");
    c.shutdown();
}

/// 途切れたセッションの一括再開（DEC-20261201-resume-interrupted-sessions）：終了・クラッシュで止まったものだけを、前回と同じ作業フォルダで再開する。
#[test]
fn interrupted_sessions_are_listed_after_quit_or_crash_and_resumed_together() {
    use crate::adapters::pty::StopMode;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let task = |c: &Core, title: &str| {
        c.task_create(&pid, title, "").unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let launch = |c: &Core, tid: &str, extra: Value| {
        let mut req = json!({ "taskId": tid, "adapter": "claude_code" });
        for (k, v) in extra.as_object().unwrap() {
            req[k] = v.clone();
        }
        let pv = c.session_plan_launch(&req).unwrap();
        c.session_launch(&crate::util::new_id("t"), pv["planId"].as_str().unwrap())
            .unwrap()["runId"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let ready = |c: &Core, run: &str| {
        assert!(wait_until(15, || run_row(c, run)["activityState"]
            == "response_finished"));
    };
    // worktree で動いていたもの／ユーザーが停止したもの／会話のIDがまだないもの／権限を緩める引数があるもの
    let wt = c.worktree_plan(&pid, "wt-a", "feat/a", None).unwrap();
    let wt = c.worktree_create(wt["planId"].as_str().unwrap()).unwrap();
    let a = launch(
        &c,
        &task(&c, "A"),
        json!({ "workspace": { "kind": "worktree", "id": wt["id"] } }),
    );
    let b = launch(&c, &task(&c, "B"), json!({}));
    let no_id = launch(&c, &task(&c, "IDなし"), json!({}));
    let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "extraArgv": ["--dangerously-skip-permissions"], "knowledgeIds": [], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" }
    }))
    .unwrap();
    let prof = c.profile_save(None, "緩い", &cfg, None).unwrap();
    let loose = launch(
        &c,
        &task(&c, "緩い"),
        json!({ "profileId": prof["id"], "adapter": null }),
    );
    for r in [&a, &b, &no_id, &loose] {
        ready(&c, r);
    }
    c.db.with(|x| {
        x.execute(
            "UPDATE sessions SET native_session_id=NULL WHERE id=(SELECT session_id FROM runs WHERE id=?1)",
            [&no_id],
        )?;
        Ok(())
    })
    .unwrap();
    c.session_stop(&b, StopMode::Graceful).unwrap();
    assert!(wait_until(15, || run_row(&c, &b)["processState"] == "exited"));
    assert!(
        c.interrupted_list().unwrap().is_empty(),
        "動いている間は出さない"
    );

    // ⌘Q
    c.stop_all_for_quit(Duration::from_secs(10));
    assert!(wait_until(15, || run_row(&c, &a)["processState"] == "exited"));
    c.shutdown();
    drop(c);
    let (c, _) = core(&root);
    let list = c.interrupted_list().unwrap();
    let by_label = |l: &str| list.iter().find(|r| r["label"] == l).cloned();
    assert_eq!(list.len(), 3, "{list:?}");
    assert!(by_label("B").is_none(), "ユーザーが停止したものは出さない");
    let ra = by_label("A").unwrap();
    assert_eq!(
        (ra["by"].as_str(), ra["resumable"].as_bool()),
        (Some("quit"), Some(true))
    );
    assert!(ra.get("processIdentity").is_none(), "内部の値は返さない");
    assert_eq!(by_label("IDなし").unwrap()["resumable"], false);

    // まとめて再開：同じセッション・同じ作業フォルダ。確認が要るものは起動しない
    let (code, shown) = cli(&c, None, &["session", "interrupted"]);
    assert_eq!((code, shown["data"].as_array().unwrap().len()), (0, 3));
    let (code, r) = cli(&c, None, &["session", "resume", "--interrupted"]);
    assert_eq!(code, 0, "{r}");
    let resumed = r["data"]["resumed"].as_array().unwrap().clone();
    let skipped = r["data"]["skipped"].as_array().unwrap().clone();
    assert_eq!(resumed.len(), 1, "{r}");
    assert_eq!(resumed[0]["oldRunId"], a.as_str());
    assert_eq!(skipped.len(), 2, "{r}");
    assert!(
        skipped
            .iter()
            .all(|s| s["reason"].as_str().is_some_and(|x| !x.is_empty()))
    );
    let a2 = resumed[0]["runId"].as_str().unwrap().to_string();
    assert_eq!(run_row(&c, &a2)["cwd"], run_row(&c, &a)["cwd"]);
    assert_eq!(run_row(&c, &a2)["sessionId"], run_row(&c, &a)["sessionId"]);
    assert_eq!(run_row(&c, &a2)["worktreeId"], wt["id"]);
    assert!(
        c.session_list(&json!({ "runId": loose })).unwrap()[0]["processState"] == "exited",
        "権限の注意があるものは起動しない"
    );
    assert!(
        c.interrupted_list()
            .unwrap()
            .iter()
            .all(|r| r["label"] != "A"),
        "再開したものは一覧から外れる"
    );
    // 指定したものだけ。もう一度押しても増えない
    let again = c
        .interrupted_resume(Some(std::slice::from_ref(&a)))
        .unwrap();
    assert_eq!(again, json!({ "resumed": [], "skipped": [] }));

    // クラッシュ：プロセスが残っている間は、同じ会話を二重に開かない
    ready(&c, &a2);
    let old = c.clone();
    c.shutdown();
    // クラッシュでは OS がロックを外す（DEC-20261129-single-instance-per-data）
    old.release_instance();
    let (c, _) = core(&root);
    let lost = c
        .interrupted_list()
        .unwrap()
        .into_iter()
        .find(|r| r["runId"] == a2.as_str())
        .unwrap();
    assert_eq!(
        (lost["by"].as_str(), lost["resumable"].as_bool()),
        (Some("lost"), Some(false))
    );
    old.supervisor.stop(&a2, StopMode::Force).unwrap();
    assert!(wait_until(15, || c
        .interrupted_list()
        .unwrap()
        .iter()
        .any(|r| r["runId"] == a2.as_str() && r["resumable"] == true)));

    // 消す：一覧から外れるだけで、セッションは残る
    c.interrupted_dismiss().unwrap();
    assert!(c.interrupted_list().unwrap().is_empty());
    let sid = run_row(&c, &a2)["sessionId"].as_str().unwrap().to_string();
    let (code, r) = cli(&c, None, &["session", "resume", &sid]);
    assert_eq!(code, 0, "{r}");
    let a3 = r["data"]["runId"].as_str().unwrap();
    assert_eq!(
        run_row(&c, a3)["cwd"],
        run_row(&c, &a)["cwd"],
        "1つずつの再開も前回の作業フォルダで"
    );
    c.session_stop(a3, StopMode::Force).unwrap();
    c.shutdown();
}

/// 次の指示の候補（DEC-20261202-next-prompt-suggestion）：既定はオフで生成しない。出ている候補は新しい指示の送信で捨てる
#[test]
fn prompt_suggestions_are_off_by_default_and_cleared_on_new_prompt() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let s = c.settings().unwrap();
    assert_eq!(s["promptSuggestEnabled"], false);
    assert_eq!(s["promptSuggestModel"], "haiku");
    // オフのときは生成しない（生成中の印も残さない）
    c.suggest_after_response("run1", "t1");
    assert_eq!(
        c.prompt_suggestion_get("run1").unwrap()["text"],
        Value::Null
    );
    assert!(c.suggestions.lock().is_empty());
    // 候補があれば返し、同じrunの送信で消える
    c.suggestions.lock().insert(
        "run1".into(),
        super::suggest::Suggestion {
            turn_key: "t1".into(),
            text: Some("テストを実行して".into()),
        },
    );
    let g = c.prompt_suggestion_get("run1").unwrap();
    assert_eq!(g["text"], "テストを実行して");
    assert_eq!(g["turnKey"], "t1");
    // 生成中（text=None）は見せない
    c.suggestions.lock().insert(
        "run2".into(),
        super::suggest::Suggestion {
            turn_key: "t2".into(),
            text: None,
        },
    );
    assert_eq!(
        c.prompt_suggestion_get("run2").unwrap()["text"],
        Value::Null
    );
    c.suggestion_clear("run1");
    assert_eq!(
        c.prompt_suggestion_get("run1").unwrap()["text"],
        Value::Null
    );
}

/// DEC-20261203-open-outside-files：チャットに出た作業フォルダの外の絶対パス。一時フォルダの普通のファイルは解決して表示・エディタで開ける。
/// 隠しファイル・鍵の名前・yokeのデータ・ホームと一時フォルダの外は候補にせず、直接渡しても断る。
#[test]
fn outside_files_named_by_absolute_path_open_only_in_safe_places() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");
    // tempdir の既定の名前（.tmpXXXX）は隠しフォルダなので、見える名前にする
    let elsewhere = tempfile::Builder::new()
        .prefix("yoke-outside")
        .tempdir()
        .unwrap();
    let doc = elsewhere.path().join("review round3.md");
    std::fs::write(&doc, "# 外の資料\n").unwrap();
    std::fs::write(elsewhere.path().join(".env.md"), "SECRET=1").unwrap();
    std::fs::write(elsewhere.path().join("server.pem"), "-----BEGIN").unwrap();
    std::fs::write(tmp.path().join("data").join("note.md"), "yoke").unwrap();

    let real = std::fs::canonicalize(&doc).unwrap();
    let abs = doc.to_string_lossy().to_string();
    let r = c.file_ref_resolve(&target, &abs).unwrap();
    let cands = r["candidates"].as_array().unwrap();
    assert_eq!(cands.len(), 1, "{r}");
    assert_eq!(cands[0]["outside"], true);
    assert_eq!(cands[0]["path"], real.to_string_lossy().as_ref());
    assert_eq!(
        c.file_ref_exists(&target, std::slice::from_ref(&abs))
            .unwrap(),
        vec![true]
    );
    // 返したパスで表示できる
    let v = c
        .file_view(&target, cands[0]["path"].as_str().unwrap(), None)
        .unwrap();
    assert_eq!(v["kind"], "markdown");

    let bad: Vec<String> = [
        elsewhere.path().join(".env.md"),
        elsewhere.path().join("server.pem"),
        tmp.path().join("data").join("note.md"),
        PathBuf::from("/etc/hosts"),
    ]
    .iter()
    .map(|p| p.to_string_lossy().to_string())
    .collect();
    assert_eq!(
        c.file_ref_exists(&target, &bad).unwrap(),
        vec![false, false, false, false]
    );
    for p in &bad {
        assert!(c.file_view(&target, p, None).is_err(), "{p}");
        assert!(c.editor_open_file(&target, p, None).is_err(), "{p}");
    }
    // 相対パスの `..` での脱出は今までどおり断る
    assert!(
        c.file_view(&target, "../../review round3.md", None)
            .is_err()
    );
    c.shutdown();
}

/// DEC-20261203-try-on-main-clone：本線で試す。作業フォルダ（worktree）の未コミット・未追跡の変更まで本線のクローンへ持ち込み、
/// 置き換え、元のブランチへ戻す。本線が汚れていれば持ち込まず・戻さず、本線が別の所へ移っていれば触れずに記録だけ消す。
#[test]
fn main_test_brings_worktree_state_into_main_clone_and_restores_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let main = repo(tmp.path());
    let read = |p: &Path| std::fs::read_to_string(p).ok();
    let wt = tmp.path().join("wt feat");
    git(
        &main,
        &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()],
    );
    std::fs::write(wt.join("README.md"), "v2\n").unwrap();
    std::fs::write(wt.join("new.txt"), "untracked\n").unwrap();
    // worktree を単独のプロジェクトとして登録し、そこを対象にする
    let pid = c.project_register(&wt).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");
    let main_pid = c.project_register(&main).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let main_target = format!("project:{main_pid}");

    let s = c.main_test_status(&target, None).unwrap();
    assert_eq!(
        (s["isMain"].as_bool(), s["canStart"].as_bool()),
        (Some(false), Some(true)),
        "{s}"
    );
    assert!(s["active"].is_null());
    assert_eq!(
        c.main_test_status(&main_target, None).unwrap()["isMain"],
        true
    );
    assert!(
        c.main_test_start(&main_target, None).is_err(),
        "本線からは持ち込めない"
    );

    // 本線に未追跡のファイルがあれば持ち込まない
    std::fs::write(main.join("local.txt"), "x").unwrap();
    assert!(c.main_test_start(&target, None).is_err());
    assert_eq!(
        c.main_test_status(&target, None).unwrap()["canStart"],
        false
    );
    std::fs::remove_file(main.join("local.txt")).unwrap();

    let v = c.main_test_start(&target, None).unwrap();
    assert_eq!(v["uncommittedIncluded"], true, "{v}");
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("v2\n"));
    assert_eq!(read(&main.join("new.txt")).as_deref(), Some("untracked\n"));
    assert_eq!(v["main"]["branch"], Value::Null, "本線は detached");
    assert_eq!(v["active"]["returnBranch"], "main");
    assert_eq!(v["active"]["fromThis"], true);
    // 作業コピーは変わらない（未コミットのまま・index も触らない）
    let st = Command::new("/usr/bin/git")
        .current_dir(&wt)
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&st.stdout),
        " M README.md\n?? new.txt\n"
    );
    // 本線から見ても同じ記録
    assert_eq!(
        c.main_test_status(&main_target, None).unwrap()["active"]["sourceBranch"],
        "feat"
    );
    // DEC-20261212-shell-beside-chat：リポジトリごとの一覧と、本線のクローンで開くシェルの対象
    let repos = c.main_test_repos(&target).unwrap();
    let repos = repos.as_array().unwrap();
    assert_eq!(repos.len(), 1, "{repos:?}");
    assert_eq!(repos[0]["repo"], Value::Null);
    assert_eq!(repos[0]["active"]["fromThis"], true);
    let shell_target = repos[0]["shellTarget"].as_str().unwrap().to_string();
    assert_eq!(shell_target, format!("main:{target}"));
    assert_eq!(
        std::fs::canonicalize(c.open_base(&shell_target).unwrap()).unwrap(),
        std::fs::canonicalize(&main).unwrap()
    );
    let (label, label_pid) = c.shell_label(&shell_target, &c.open_base(&shell_target).unwrap());
    assert!(label.contains("main") || label.contains("本線"), "{label}");
    assert_eq!(label_pid.as_deref(), Some(pid.as_str()));
    let sh = c.shell_open(&shell_target, 24, 80).unwrap();
    assert_eq!(sh["target"], shell_target.as_str());
    let sid = sh["id"].as_str().unwrap().to_string();
    // 同じフォルダのシェルを探す（DEC-20261212-shell-beside-chat）。本線のクローンのシェルは作業フォルダからは見つけない
    assert_eq!(
        c.shell_find(&shell_target, std::slice::from_ref(&sid))
            .unwrap()
            .as_deref(),
        Some(sid.as_str())
    );
    assert_eq!(
        c.shell_find(&target, std::slice::from_ref(&sid)).unwrap(),
        None
    );
    assert_eq!(
        c.shell_find(&main_target, &["nope".into(), sid.clone()])
            .unwrap()
            .as_deref(),
        Some(sid.as_str())
    );
    c.shell_close(sh["id"].as_str().unwrap(), true).ok();
    assert!(c.open_base("main:project:nope").is_err());
    // 本線のシェルのペインから見ても、変更・本線で試すの状態を出せる（右パネル）
    assert!(c.has_changes_scope(&shell_target));
    assert_eq!(
        c.main_test_status(&shell_target, None).unwrap()["isMain"],
        true
    );

    // 作業フォルダで直して、もう一度持ち込む（戻す先は最初の記録のまま）
    std::fs::write(wt.join("README.md"), "v3\n").unwrap();
    let v = c.main_test_start(&target, None).unwrap();
    assert_eq!(v["refreshed"], true);
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("v3\n"));
    assert_eq!(v["active"]["returnBranch"], "main");

    // 本線で直されていれば戻さない
    std::fs::write(main.join("README.md"), "edited in main\n").unwrap();
    assert!(c.main_test_end(&target, None, false).is_err());
    assert!(c.main_test_start(&target, None).is_err());
    std::fs::write(main.join("README.md"), "v3\n").unwrap();

    let e = c.main_test_end(&main_target, None, false).unwrap();
    assert_eq!(
        (e["restored"].as_bool(), e["branch"].as_str()),
        (Some(true), Some("main")),
        "{e}"
    );
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("hello\n"));
    assert!(!main.join("new.txt").exists());
    assert!(c.main_test_status(&target, None).unwrap()["active"].is_null());
    assert!(c.main_test_end(&target, None, false).is_err(), "記録がない");

    // 人が本線を切り替えた：本線には触れず、記録だけ消せる
    c.main_test_start(&target, None).unwrap();
    git(&main, &["checkout", "-q", "main"]);
    let s = c.main_test_status(&target, None).unwrap();
    assert_eq!(
        (s["moved"].as_bool(), s["canStart"].as_bool()),
        (Some(true), Some(false)),
        "{s}"
    );
    assert!(c.main_test_end(&target, None, false).is_err());
    let e = c.main_test_end(&target, None, true).unwrap();
    assert_eq!(e["restored"], false);
    assert_eq!(c.main_test_list().unwrap().as_array().unwrap().len(), 0);

    // yoke-cli（人が端末から）でも同じ操作ができる
    let (code, v) = cli(&c, None, &["main-test", "start", &target]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("v3\n"));
    let (code, v) = cli(&c, None, &["main-test", "status", &main_target]);
    assert_eq!(
        (code, v["data"]["active"]["sourceBranch"].as_str()),
        (0, Some("feat")),
        "{v}"
    );
    let (code, v) = cli(&c, None, &["main-test", "end", &target]);
    assert_eq!(
        (code, v["data"]["restored"].as_bool()),
        (0, Some(true)),
        "{v}"
    );
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("hello\n"));
    c.shutdown();
}

/// DEC-20261203-try-on-main-clone：起動時の作業場所の案内。本線のクローンでは作業フォルダを作る案（propose work）を、
/// worktree では本線で試す手順（main-test と自分の run）を渡す。設定でオフにすると渡さない。
#[test]
fn launch_tells_sessions_whether_they_run_in_the_main_clone_or_a_worktree() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let main = repo(tmp.path());
    let wt = tmp.path().join("wt");
    git(
        &main,
        &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()],
    );
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let launch = |dir: &Path| -> (String, String, Value) {
        let pid = c.project_register(dir).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let tid = c.task_create(&pid, "案内", "").unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let plan = c
            .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }))
            .unwrap();
        let run = c
            .session_launch(
                &format!("req-guide-{pid}"),
                plan["planId"].as_str().unwrap(),
            )
            .unwrap()["runId"]
            .as_str()
            .unwrap()
            .to_string();
        (pid, run, plan)
    };

    let (pid, run, plan) = launch(&main);
    assert!(
        plan["argvPublic"].to_string().contains("作業場所の案内"),
        "{}",
        plan["argvPublic"]
    );
    let out = capture(&c, &run);
    let want = format!("yoke-cli propose work --project {pid} --repo");
    assert!(
        wait_until(15, || text(&out).contains(&want)),
        "{}",
        text(&out)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();

    let (_, run, _) = launch(&wt);
    let out = capture(&c, &run);
    let want = format!("yoke-cli main-test start run:{run}`");
    assert!(
        wait_until(15, || text(&out).contains(&want)),
        "{}",
        text(&out)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();

    c.update_settings(&json!({ "workspaceGuide": false }))
        .unwrap();
    let pid = c.project_list(false).unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "案内なし", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let plan = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert!(!plan["argvPublic"].to_string().contains("作業場所の案内"));
    c.shutdown();
}

/// DEC-20261203-read-only-main-clone：本線の置き場からリポジトリを選び、プロジェクトと既定の作業フォルダをまとめて作る。
/// 起動の既定・片付け・別のプロジェクトへ移す・スキーマ v13 の付け替えも確かめる。
#[test]
fn project_created_with_its_working_folder_from_source_roots() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let units_root = tmp.path().join("worktrees");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let (root, ccpm, _) = repo_container(tmp.path());
    // 本線の置き場：相対パス・.. は拒否。読めない置き場は理由だけ返す
    assert!(
        c.update_settings(&json!({ "sourceRoots": ["relative"] }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "sourceRoots": ["/a/../b"] }))
            .is_err()
    );
    c.update_settings(&json!({ "sourceRoots": [root.to_string_lossy(), tmp.path().join("missing").to_string_lossy()] }))
        .unwrap();
    let src = c.project_sources().unwrap();
    let roots = src["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 2, "{src}");
    assert!(roots[1]["problem"].is_string());
    let main = &roots[0];
    assert_eq!(main["baseCandidate"], true);
    assert_eq!(main["hasClaude"], true);
    let pick = main["pickId"].as_str().unwrap().to_string();
    let pm = "careercloud/careercloudproductionmaster";
    let ut = "careercloud/careercloud-unittest";
    let repos: Vec<&str> = main["repos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["repo"].as_str())
        .collect();
    assert!(repos.contains(&pm) && repos.contains(&ut), "{main}");

    // 計画だけではプロジェクトを作らない
    let picks = json!([{ "pickId": pick, "repos": [pm, ut] }]);
    let req = json!({ "slug": "chart-ai", "branch": "feature/chart-ai", "fetch": false });
    let plan = c
        .project_plan("分析チャートAI", &picks, Some(&pick), &req)
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert!(c.project_list(false).unwrap().is_empty());
    // 名前が空・リポジトリなしは計画しない
    assert!(c.project_plan(" ", &picks, Some(&pick), &req).is_err());
    assert!(
        c.project_plan("x", &json!([{ "pickId": pick, "repos": [] }]), None, &req)
            .is_err()
    );

    let unit = c.unit_create(plan["planId"].as_str().unwrap()).unwrap();
    let pid = unit["projectId"].as_str().unwrap().to_string();
    let uid = unit["id"].as_str().unwrap().to_string();
    let p = c.project_get(&pid).unwrap();
    assert_eq!(p["displayName"], "分析チャートAI");
    assert_eq!(p["homeUnitId"], uid.as_str());
    assert_eq!(p["homeUnit"]["slug"], "chart-ai");
    assert_eq!(p["repos"].as_array().unwrap().len(), 2);
    // 基準フォルダは置き場。.claude/ を作業フォルダへコピーする
    assert_eq!(
        p["canonicalPath"].as_str().unwrap(),
        std::fs::canonicalize(&root).unwrap().to_string_lossy()
    );
    assert!(units_root.join("chart-ai/.claude/settings.json").is_file());
    // 本線のクローンのブランチは変えない
    assert_eq!(git_out(&ccpm, &["branch", "--show-current"]), "main");
    let wt = units_root.join("chart-ai/careercloudproductionmaster");
    assert_eq!(
        git_out(&wt, &["branch", "--show-current"]),
        "feature/chart-ai"
    );
    assert_eq!(c.unit_list(&pid).unwrap()["homeUnitId"], uid.as_str());

    // 作業場所を指定しない起動・前回のないタスクは、既定の作業フォルダで起動する
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let tid = c.task_create(&pid, "既定", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let lp = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code" }))
        .unwrap();
    assert_eq!(lp["unitId"], uid.as_str(), "{lp}");
    assert_eq!(
        c.last_workspace_of_task(&tid).unwrap(),
        json!({ "kind": "unit", "id": uid })
    );
    // 本線のクローンを選べば、そこで起動できる（調べるだけの作業など）
    let lp = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert!(lp["unitId"].is_null());

    // 同じリポジトリの別のプロジェクトへ移す。移した先に既定がなければ既定にし、元のプロジェクトでは外す
    let other = c
        .project_create(
            "候補者向けチャットボット",
            &json!([{ "pickId": pick, "repos": [pm, ut] }]),
            Some(&pick),
        )
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let single = c
        .project_create("PMだけ", &json!([{ "pickId": pick, "repos": [pm] }]), None)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let targets = c.unit_move_targets(&uid).unwrap();
    let ids: Vec<&str> = targets["projects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        vec![other.as_str()],
        "リポジトリが足りないプロジェクトは出さない"
    );
    assert!(c.unit_move(&uid, &single).is_err());
    assert!(c.unit_move(&uid, &pid).is_err());
    c.unit_move(&uid, &other).unwrap();
    assert!(c.project_get(&pid).unwrap()["homeUnitId"].is_null());
    assert_eq!(c.project_get(&other).unwrap()["homeUnitId"], uid.as_str());
    assert!(
        c.unit_list(&pid).unwrap()["units"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(c.unit_list(&other).unwrap()["units"][0]["id"], uid.as_str());
    // ファイルとworktreeは変えない
    assert!(wt.is_dir());
    // 移した先では、外した既定を戻せる・ほかのプロジェクトの作業フォルダは既定にできない
    c.project_set_home(&other, None).unwrap();
    assert!(c.project_get(&other).unwrap()["homeUnitId"].is_null());
    assert!(c.project_set_home(&pid, Some(&uid)).is_err());
    c.project_set_home(&other, Some(&uid)).unwrap();

    // 片付けると既定も外れる
    c.unit_remove(&uid).unwrap();
    let o = c.project_get(&other).unwrap();
    assert!(o["homeUnitId"].is_null());
    assert!(o["homeUnit"].is_null());
    c.shutdown();
}

/// DEC-20261205-context-estimate-and-measure：起動前に CLI が読む指示ファイルを見積もり、起動後は status line の current_usage・
/// InstructionsLoaded・圧縮の SessionStart から実際の量を残す
#[test]
fn context_is_estimated_before_launch_and_measured_after() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    std::fs::write(
        repo.join("CLAUDE.md"),
        "# ルール\n日本語の指示\n@docs/x.md\n@nothing.md\n",
    )
    .unwrap();
    std::fs::create_dir_all(repo.join("docs")).unwrap();
    std::fs::write(repo.join("docs/x.md"), "imported rules").unwrap();
    std::fs::create_dir_all(repo.join(".claude/rules")).unwrap();
    std::fs::write(
        repo.join(".claude/rules/scoped.md"),
        "---\npaths:\n  - src/**\n---\nscoped",
    )
    .unwrap();
    std::fs::write(repo.join("AGENTS.md"), "codex only").unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "直して").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();

    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" }, "initialPrompt": true }))
        .unwrap();
    let ctx = &pv["context"];
    // エージェントなしの既定はリポジトリの設定まで（DEC-20261212-agentless-repo-settings）。CLAUDE.md は読む
    assert_eq!(ctx["cliContext"], "project", "エージェントなしは設定の文脈");
    let src = |name: &str| -> Value {
        ctx["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["path"].as_str().is_some_and(|p| p.ends_with(name)))
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(src("/CLAUDE.md")["load"], "start");
    assert_eq!(src("docs/x.md")["load"], "start");
    assert_eq!(src("docs/x.md")["kind"], "import");
    assert_eq!(src("scoped.md")["load"], "conditional");
    assert!(
        src("AGENTS.md").is_null(),
        "Claude Code は AGENTS.md を起動時に読まない"
    );
    assert_eq!(ctx["missingImports"][0]["target"], "nothing.md");
    let first_msg = ctx["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["kind"] == "prompt")
        .unwrap();
    assert_eq!(first_msg["tokens"], 3, "依頼文（3文字）");
    assert!(ctx["startTokens"].as_u64().unwrap() > 10);
    assert!(ctx["measured"].is_null(), "まだ測っていない");
    assert!(!pv.to_string().contains("imported rules"), "中身は返さない");

    let run = c
        .session_launch("ctx-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || run_row(&c, &run)["ctxFirstTokens"].as_i64()
            == Some(25000)),
        "{}",
        text(&out)
    );
    let row = run_row(&c, &run);
    assert_eq!(row["context"]["usedTokens"], 25000);
    assert_eq!(row["ctxEstimate"]["startTokens"], ctx["startTokens"]);
    let loads: Vec<(String, String)> =
        c.db.with(|x| {
            let mut st =
                x.prepare("SELECT path, load_reason FROM run_instruction_loads WHERE run_id=?1")?;
            let v = st
                .query_map([&run], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })
        .unwrap();
    assert_eq!(loads.len(), 1);
    assert!(loads[0].0.ends_with("CLAUDE.md") && loads[0].1 == "session_start");
    c.session_input(&run, b"yes\n").unwrap();
    assert!(
        wait_until(15, || run_row(&c, &run)["ctxCompactions"] == 1
            && run_row(&c, &run)["ctxPeakTokens"] == 60000),
        "{:?}",
        run_row(&c, &run)
    );
    assert_eq!(
        run_row(&c, &run)["ctxFirstTokens"],
        25000,
        "最初の量は変えない"
    );
    // 圧縮の後に最初の依頼を戻す（DEC-20261205-reinject-first-request）
    assert_eq!(pv["integration"]["recallAfterCompact"], true);
    assert!(
        wait_until(5, || text(&out).contains("RECALL[# yoke")
            && text(&out).contains("直して ]")),
        "{}",
        text(&out)
    );
    c.session_input(&run, b"bye\n").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));

    // 振り返り（DEC-20261205-context-review）：セッション1つの文脈と、最近の会話の量
    let rc = c.run_context(&run).unwrap();
    assert_eq!(
        (
            rc["firstTokens"].clone(),
            rc["peakTokens"].clone(),
            rc["compactions"].clone(),
            rc["resumed"].clone()
        ),
        (json!(25000), json!(60000), json!(1), json!(false))
    );
    assert_eq!(rc["loads"].as_array().unwrap().len(), 1);
    assert_eq!(rc["loads"][0]["loadReason"], "session_start");
    let recent = c.context_recent(&json!({})).unwrap();
    assert_eq!(recent["runs"][0]["runId"], run.as_str());
    // ダッシュボードの絞り込み（プロジェクト・CLI）に合わせる（DEC-20261213-dashboard-filters）
    let n = |f: Value| {
        c.context_recent(&f).unwrap()["runs"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(n(json!({ "adapter": "claude_code" })), 1);
    assert_eq!(n(json!({ "adapter": "codex" })), 0);
    assert_eq!(n(json!({ "projectId": "no-such-project" })), 0);
    let (code, v) = cli(&c, None, &["session", "context", &run]);
    assert_eq!(
        (code, v["data"]["peakTokens"].clone()),
        (0, json!(60000)),
        "{v}"
    );
    let (code, v) = cli(&c, None, &["context", "recent", "--days", "7"]);
    assert_eq!(
        (code, v["data"]["runs"][0]["runId"].clone()),
        (0, json!(run)),
        "{v}"
    );
    // 次の起動計画には、同じ設定で前回測れた量を添える
    let pv2 = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(pv2["context"]["measured"]["tokens"], 25000);
    assert_eq!(pv2["context"]["measured"]["runId"], run.as_str());

    // 選んだものだけ（DEC-20261128-agent-only-knowledge）：CLI の指示ファイルは読まないので、数えるのは yoke が足す分だけ
    let prof = c
        .profile_save(None, "絞る", &serde_json::from_value(json!({
            "adapter": "claude_code", "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
            "instructions": "レビューだけ", "cliContext": "selected"
        })).unwrap(), None)
        .unwrap();
    let pv3 = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": prof["id"], "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let c3 = &pv3["context"];
    assert_eq!(c3["cliContext"], "selected");
    assert!(
        c3["sources"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["path"].is_string())
            .all(|s| s["load"] == "skipped")
    );
    assert!(c3["skippedTokens"].as_u64().unwrap() > 0);
    assert!(c3["measured"].is_null(), "設定が違う実測は使わない");
    let yoke_rows: Vec<&Value> = c3["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "yoke")
        .collect();
    assert!(
        yoke_rows
            .iter()
            .any(|s| s["label"] == "役割の指示" || s["label"] == "Role instructions")
    );

    // 会話の量の目安（DEC-20261205-context-gauge-warning）：0 か 1万〜200万
    assert_eq!(c.settings().unwrap()["contextWarnTokens"], 200_000);
    assert!(
        c.update_settings(&json!({ "contextWarnTokens": 5 }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "contextWarnTokens": 0 }))
            .is_ok()
    );
    assert!(
        c.update_settings(&json!({ "contextWarnTokens": 300_000 }))
            .is_ok()
    );
    assert_eq!(c.settings().unwrap()["contextWarnTokens"], 300_000);
}

/// DEC-20261205-auto-compact-threshold：自動で圧縮する量。設定の既定 → エージェントの値（0 は CLI の既定）。Claude Code は
/// --autocompact、Codex は -c model_auto_compact_token_limit
#[test]
fn autocompact_size_is_passed_from_setting_or_agent() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();

    // 既定（0）では渡さない
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(pv["autocompact"]["tokens"], 0);
    assert_eq!(pv["autocompact"]["applied"], false);
    assert!(!pv["argvPublic"].to_string().contains("--autocompact"));

    assert!(
        c.update_settings(&json!({ "autocompactTokens": 50_000 }))
            .is_err()
    );
    c.update_settings(&json!({ "autocompactTokens": 200_000 }))
        .unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(
        pv["autocompact"],
        json!({ "tokens": 200_000, "source": "setting", "applied": true })
    );
    assert!(
        pv["argvPublic"]
            .to_string()
            .contains("\"--autocompact\",\"200000\""),
        "{}",
        pv["argvPublic"]
    );
    let run = c
        .session_launch("ac-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("AUTOCOMPACT[200000]")),
        "{}",
        text(&out)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();

    // エージェントの 0 は CLI の既定（設定より優先）
    let cfg = |adapter: &str, ac: Value| -> crate::domain::profile::ProfileConfig {
        serde_json::from_value(json!({
            "adapter": adapter, "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": false, "statusline": false, "telemetry": false, "statuslineMode": "wrap" },
            "autocompactTokens": ac
        }))
        .unwrap()
    };
    let p0 = c
        .profile_save(None, "既定", &cfg("claude_code", json!(0)), None)
        .unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": p0["id"], "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(
        pv["autocompact"],
        json!({ "tokens": 0, "source": "agent", "applied": false })
    );
    assert!(
        c.profile_save(None, "小さい", &cfg("claude_code", json!(5_000)), None)
            .is_err()
    );

    // Codex
    let codex = tmp.path().join("bin").join("codex");
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; exit 0;; esac\nfor a in \"$@\"; do printf 'ARG[%s]\\n' \"$a\"; done\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let pc = c
        .profile_save(None, "codex", &cfg("codex", json!(300_000)), None)
        .unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": pc["id"], "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(pv["autocompact"]["applied"], true);
    let run = c
        .session_launch("ac-2", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out)
            .contains("ARG[model_auto_compact_token_limit=300000]")),
        "{}",
        text(&out)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
}

/// DEC-20261205-continue-in-new-session：新しいセッションで続ける。引き継ぎメモ（依頼・途中の指示・最後の返答・変更したファイル）を
/// 最初のメッセージにして、同じ作業フォルダで起動する
#[test]
fn handoff_continues_in_a_new_session_in_the_same_folder() {
    use std::io::Write;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c
        .task_create(&pid, "ログイン", "セッション切れを直す")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    // 会話ログはほかのテストと分ける（fixture のセッションIDを変える）
    let sid = format!("fx-handoff-{}", std::process::id());
    std::fs::write(repo.join(".git/fx-sid"), &sid).unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" }, "initialPrompt": true, "sessionName": "実装" }))
        .unwrap();
    let run = c
        .session_launch("ho-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("TURN_DONE[1]")),
        "{}",
        text(&out)
    );
    assert!(wait_until(5, || run_row(&c, &run)["nativeSessionId"] == sid.as_str()));
    // 会話ログと、作業フォルダの変更
    let cwd = run_row(&c, &run)["cwd"].as_str().unwrap().to_string();
    let dir = crate::adapters::claude::config_dir()
        .join("projects")
        .join(crate::adapters::transcript::claude_project_dir_name(&cwd));
    std::fs::create_dir_all(&dir).unwrap();
    let mut f = std::fs::File::create(dir.join(format!("{sid}.jsonl"))).unwrap();
    let usage = |n: u64| json!({ "input_tokens": 0, "cache_creation_input_tokens": 0, "cache_read_input_tokens": n, "output_tokens": 10 });
    for l in [
        json!({ "type": "user", "uuid": "u1", "timestamp": crate::util::now_str(), "message": { "role": "user", "content": "セッション切れを直す" } }),
        json!({ "type": "assistant", "uuid": "a1", "timestamp": crate::util::now_str(), "message": { "id": "m1", "role": "assistant", "usage": usage(20_000), "content": [{ "type": "text", "text": "原因を調べます" }] } }),
        json!({ "type": "user", "uuid": "u2", "timestamp": crate::util::now_str(), "message": { "role": "user", "content": "テストも足して" } }),
        json!({ "type": "assistant", "uuid": "a2", "timestamp": crate::util::now_str(), "message": { "id": "m2", "role": "assistant", "usage": usage(20_100), "content": [{ "type": "text", "text": "直してテストを足しました" }] } }),
        json!({ "type": "assistant", "uuid": "a3", "timestamp": crate::util::now_str(), "message": { "id": "m3", "role": "assistant", "usage": usage(20_200), "content": [{ "type": "tool_use", "id": "tu1", "name": "Bash", "input": { "command": "cargo test" } }] } }),
        json!({ "type": "user", "uuid": "u3", "timestamp": crate::util::now_str(), "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "tu1", "content": "x".repeat(4000) }] } }),
        json!({ "type": "assistant", "uuid": "a4", "timestamp": crate::util::now_str(), "message": { "id": "m4", "role": "assistant", "usage": usage(21_300), "content": [] } }),
    ] {
        writeln!(f, "{l}").unwrap();
    }
    std::fs::write(repo.join("login.rs"), "fn main() {}\n").unwrap();

    // 振り返り（DEC-20261205-context-review）：大きかったツールの出力
    let rc = c.run_context(&run).unwrap();
    assert_eq!(rc["heavyOutputs"][0]["tool"], "Bash");
    assert_eq!(rc["heavyOutputs"][0]["summary"], "cargo test");
    assert_eq!(rc["heavyOutputs"][0]["tokens"], 1000);
    // 分析（DEC-20261212-context-trend-analysis）：応答ごとの増え方と、その間に入ったもの・依頼ごと・内訳
    let an = c.context_analysis(&run).unwrap();
    assert_eq!(an["available"], true);
    assert_eq!(an["resumed"], false);
    assert_eq!(an["steps"].as_array().unwrap().len(), 4);
    assert_eq!(an["steps"][3]["delta"], 1100);
    assert_eq!(an["steps"][3]["adds"][0]["tool"], "Bash");
    assert_eq!(an["steps"][3]["adds"][0]["label"], "cargo test");
    assert_eq!(an["steps"][3]["adds"][0]["tokens"], 1000);
    assert_eq!(an["requests"][0]["text"], "セッション切れを直す");
    assert_eq!(an["requests"][1]["text"], "テストも足して");
    assert_eq!(an["requests"][1]["delta"], 1300, "前の依頼の最後の量から");
    assert_eq!(an["requests"][1]["tools"], 1);
    assert_eq!(an["requests"][1]["top"][0]["tool"], "Bash");
    assert_eq!(an["firstTokens"], 20_000);
    assert_eq!(an["current"], 21_300);
    let sum: u64 = an["breakdown"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["tokens"].as_u64().unwrap())
        .sum();
    assert_eq!(sum, 21_300);
    // yoke-cli と同じ入口（読むだけ）
    let via = c.control_call(None, "session_context_analysis", &json!({ "runId": run }));
    assert_eq!(via.unwrap()["current"], 21_300);
    let d = c.session_handoff_draft(&run).unwrap();
    assert_eq!(d["live"], true);
    assert_eq!(d["workspace"]["kind"], "project");
    assert_eq!(d["changedFiles"], 1);
    let t = d["text"].as_str().unwrap();
    for part in [
        "ログイン",
        "実装",
        "セッション切れを直す",
        "- テストも足して",
        "直してテストを足しました",
        "- login.rs",
    ] {
        assert!(t.contains(part), "{part} がない: {t}");
    }
    assert!(
        !t.contains("- セッション切れを直す"),
        "最初の依頼は途中の指示に入れない"
    );

    // 引き継ぎメモを最初のメッセージにして、同じ作業フォルダで起動する
    let msg = format!("{t}\n追記");
    let pv2 = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": d["workspace"], "firstMessage": msg }))
        .unwrap();
    assert_eq!(pv2["initialPrompt"]["send"], true);
    assert_eq!(pv2["cwd"], cwd.as_str());
    assert!(
        !pv2.to_string().contains("直してテストを足しました"),
        "本文は計画に入れない"
    );
    let run2 = c
        .session_launch("ho-2", pv2["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out2 = capture(&c, &run2);
    assert!(
        wait_until(15, || text(&out2).contains("INITIAL_PROMPT[# ")
            && text(&out2).contains("追記]")),
        "{}",
        text(&out2)
    );
    assert!(
        c.session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "firstMessage": "あ".repeat(20_001) })
        )
        .is_err()
    );
    // yoke-cli（DEC-20261205-continue-in-new-session）：--yes がなければメモと計画だけ。--yes で起動して元を止める
    let (code, v) = cli(&c, None, &["session", "continue", &run2]);
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["handoff"].as_str().unwrap().contains("# "), "{v}");
    assert!(v["data"]["plan"]["planId"].is_string());
    let (code, v) = cli(
        &c,
        None,
        &[
            "session",
            "continue",
            &run2,
            "--message",
            "続きをお願いします",
            "--yes",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let run3 = v["data"]["runId"].as_str().unwrap().to_string();
    assert_eq!(v["data"]["stoppedRunId"], run2.as_str());
    let out3 = capture(&c, &run3);
    assert!(
        wait_until(15, || text(&out3)
            .contains("INITIAL_PROMPT[続きをお願いします]")),
        "{}",
        text(&out3)
    );
    assert!(wait_until(15, || run_row(&c, &run2)["processState"] == "exited"));
    for r in [&run, &run3] {
        c.session_stop(r, crate::adapters::pty::StopMode::Force)
            .unwrap();
    }
    c.shutdown();
}

/// 選んだ発言（同じCLIレコード内の1ブロック）までを渡し、後続の発言や後から届いたツール結果を混ぜない。
#[test]
fn fork_chat_at_a_message_keeps_the_source_and_can_switch_cli() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "分岐の確認", "最初の依頼").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let other_task = c.task_create(&pid, "別のタスク", "別の依頼").unwrap()["id"].clone();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let sid = format!("fx-fork-{}", std::process::id());
    std::fs::write(repo.join(".git/fx-sid"), &sid).unwrap();
    let plan = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let source = c
        .session_launch("fork-source", plan["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let output = capture(&c, &source);
    assert!(wait_until(15, || text(&output).contains("TURN_DONE[1]")));
    assert!(wait_until(5, || run_row(&c, &source)["nativeSessionId"] == sid));
    let row = run_row(&c, &source);
    let cwd = row["cwd"].as_str().unwrap();
    let dir = crate::adapters::claude::config_dir()
        .join("projects")
        .join(crate::adapters::transcript::claude_project_dir_name(cwd));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{sid}.jsonl"));
    let logs = [
        json!({"type":"user","uuid":"u1","message":{"role":"user","content":[{"type":"text","text":"最初の依頼"},{"type":"image","source":{"type":"base64","media_type":"image/png","data":"AQID"}}]}}),
        json!({"type":"assistant","uuid":"a1","message":{"role":"assistant","content":[{"type":"tool_use","id":"fork-tool","name":"Bash","input":{"command":"tool-input-secret"}}]}}),
        json!({"type":"user","uuid":"u2","message":{"role":"user","content":"別案も調べて"}}),
        json!({"type":"assistant","uuid":"a2","message":{"role":"assistant","content":[{"type":"text","text":"選んだ返答"},{"type":"text","text":"同じレコードの後続-secret"}]}}),
        json!({"type":"user","uuid":"u3","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"fork-tool","content":"未来のツール結果-secret"}]}}),
        json!({"type":"user","uuid":"u4","message":{"role":"user","content":"後続の依頼-secret"}}),
    ].iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n";
    std::fs::write(&file, &logs).unwrap();
    let user = c.session_fork_draft(&source, "u2").unwrap();
    assert!(user["text"].as_str().unwrap().contains("別案も調べて"));
    assert!(!user["text"].as_str().unwrap().contains("選んだ返答"));
    let draft = c
        .control_call(
            None,
            "session_fork_draft",
            &json!({ "runId": source, "itemId": "a2-0" }),
        )
        .unwrap();
    let prompt = draft["text"].as_str().unwrap();
    assert!(
        prompt.contains("最初の依頼")
            && prompt.contains("別案も調べて")
            && prompt.contains("選んだ返答")
    );
    assert!(!prompt.contains("secret"), "{prompt}");
    assert_eq!(draft["located"], "exact");
    assert_eq!(draft["imagesOmitted"], 1);
    assert!(!prompt.contains("AQID"));
    assert!(c.session_fork_draft(&source, "missing").is_err());
    let conv = c.conversation_read(&source, None).unwrap();
    let tool = conv["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "tool")
        .unwrap();
    assert!(
        c.session_fork_draft(&source, tool["id"].as_str().unwrap())
            .is_err()
    );

    let mut request = json!({
        "taskId": tid, "adapter": "claude_code", "profileId": draft["profileId"], "workspace": draft["workspace"],
        "sessionName": draft["sessionName"], "firstMessage": format!("{prompt}\n別の方針で進めて"),
        "forkSource": { "runId": source, "itemId": "a2-0" }
    });
    let mut invalid = request.clone();
    invalid["taskId"] = other_task;
    assert!(c.session_plan_launch(&invalid).is_err());
    invalid = request.clone();
    invalid.as_object_mut().unwrap().remove("firstMessage");
    assert!(c.session_plan_launch(&invalid).is_err());
    invalid = request.clone();
    invalid["resumeSessionId"] = row["sessionId"].clone();
    assert!(c.session_plan_launch(&invalid).is_err());
    let plan = c.session_plan_launch(&request).unwrap();
    assert_eq!(plan["cwd"], cwd);
    assert_eq!(plan["resume"], false);
    assert!(plan["initialPrompt"]["send"].as_bool().unwrap());
    assert!(
        !plan.to_string().contains("選んだ返答"),
        "計画に会話の本文を保存しない"
    );
    // 下書き作成後に元の会話が続いても、確認した本文を送る。
    let appended = format!(
        "{logs}{}\n",
        json!({"type":"user","uuid":"u5","message":{"role":"user","content":"計画後の発言-secret"}})
    );
    std::fs::write(&file, &appended).unwrap();
    let child = c
        .session_launch("fork-child", plan["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let child_out = capture(&c, &child);
    assert!(
        wait_until(15, || text(&child_out).contains("別の方針で進めて")),
        "{}",
        text(&child_out)
    );
    assert!(!text(&child_out).contains("secret"));
    let child_row = run_row(&c, &child);
    assert_ne!(child_row["sessionId"], row["sessionId"]);
    assert_eq!(child_row["forkedFromRunId"], source.as_str());
    assert_eq!(child_row["forkedFromItemId"], "a2-0");
    assert_eq!(
        child_row["parentRunId"],
        Value::Null,
        "CLIプロセスの親子関係と混ぜない"
    );
    assert_eq!(run_row(&c, &source)["processState"], "running");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        appended,
        "元の履歴を書き換えない"
    );

    let codex = tmp.path().join("codex");
    std::fs::write(
        &codex,
        r##"#!/bin/sh
case "$1" in
  --version) echo 'codex-cli 9.9.9'; exit 0;;
  --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; exit 0;;
esac
for a in "$@"; do printf 'ARG[%s]\n' "$a"; done
read x
"##,
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    request["adapter"] = json!("codex");
    request["profileId"] = Value::Null;
    let plan = c.session_plan_launch(&request).unwrap();
    let codex_child = c
        .session_launch("fork-codex", plan["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let codex_out = capture(&c, &codex_child);
    assert!(wait_until(10, || text(&codex_out).contains("選んだ返答")));
    assert!(!text(&codex_out).contains("secret"));
    assert_eq!(
        run_row(&c, &codex_child)["forkedFromRunId"],
        source.as_str()
    );
    assert_eq!(run_row(&c, &source)["processState"], "running");
    // Codexを分岐元にする場合も、選択位置までを抽出する（CLIのID未取得なので推定を明示）。
    let codex_row = run_row(&c, &codex_child);
    let start = chrono::DateTime::parse_from_rfc3339(codex_row["startedAt"].as_str().unwrap())
        .unwrap()
        .with_timezone(&chrono::Local);
    let codex_dir = crate::adapters::codex::codex_home()
        .join("sessions")
        .join(start.format("%Y/%m/%d").to_string());
    std::fs::create_dir_all(&codex_dir).unwrap();
    let codex_log = [
        json!({ "type": "session_meta", "timestamp": codex_row["startedAt"], "payload": { "cwd": cwd } }),
        json!({ "type": "response_item", "payload": { "type": "message", "id": "codex-u1", "role": "user", "content": [{ "type": "input_text", "text": "Codexでの依頼" }] } }),
        json!({ "type": "response_item", "payload": { "type": "message", "id": "codex-a1", "role": "assistant", "content": [{ "type": "output_text", "text": "Codexで選んだ返答" }] } }),
        json!({ "type": "response_item", "payload": { "type": "message", "id": "codex-u2", "role": "user", "content": [{ "type": "input_text", "text": "Codexの後続-secret" }] } }),
    ].iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n";
    std::fs::write(codex_dir.join("rollout-fork-test.jsonl"), codex_log).unwrap();
    let from_codex = c.session_fork_draft(&codex_child, "codex-a1").unwrap();
    assert_eq!(from_codex["adapter"], "codex");
    assert_eq!(from_codex["located"], "estimated");
    assert!(
        from_codex["text"]
            .as_str()
            .unwrap()
            .contains("Codexで選んだ返答")
    );
    assert!(!from_codex["text"].as_str().unwrap().contains("secret"));
    for r in [&source, &child, &codex_child] {
        c.session_stop(r, crate::adapters::pty::StopMode::Force)
            .unwrap();
    }
    c.shutdown();
}

/// CLIを切り替えても、同じタスク・worktree・未コミットの変更を保ち、引き継ぎメモを送る。
#[test]
fn handoff_switches_to_codex_without_carrying_claude_launch_settings() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let task = c
        .task_create(&pid, "切り替え", "セッション切れを直す")
        .unwrap();
    let tid = task["id"].as_str().unwrap().to_string();
    let profile = c
        .profile_save(
            None,
            "Claude専用",
            &c.default_profile_config(Adapter::ClaudeCode),
            None,
        )
        .unwrap();
    let launch = json!({ "profileId": profile["id"], "model": "opus", "permissionMode": "plan" });
    c.task_update(
        &tid,
        task["revision"].as_i64().unwrap(),
        &json!({ "launch": launch }),
    )
    .unwrap();
    c.update_settings(&json!({ "defaultModelCodex": "codex-test-model" }))
        .unwrap();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let wt_plan = c
        .worktree_plan(&pid, "handoff", "work/handoff", None)
        .unwrap();
    let wt = c
        .worktree_create(wt_plan["planId"].as_str().unwrap())
        .unwrap();
    let pv = c.session_plan_launch(&json!({ "taskId": tid, "workspace": { "kind": "worktree", "id": wt["id"] }, "sessionName": "実装" })).unwrap();
    assert_eq!(pv["profileName"], "Claude専用");
    assert_eq!(pv["model"], "opus");
    let run = c
        .session_launch("switch-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("TURN_DONE[1]")),
        "{}",
        text(&out)
    );
    let cwd = run_row(&c, &run)["cwd"].as_str().unwrap().to_string();
    let changed = Path::new(&cwd).join("login.rs");
    std::fs::write(&changed, "// 未コミットの修正\n").unwrap();

    // 切り替え先が使えなければ起動も停止もしない。
    let (code, _) = cli(
        &c,
        None,
        &["session", "continue", &run, "--cli", "codex", "--yes"],
    );
    assert_ne!(code, 0);
    assert_eq!(run_row(&c, &run)["processState"], "running");
    assert_eq!(c.session_list(&json!({ "taskId": tid })).unwrap().len(), 1);

    let codex = tmp.path().join("codex");
    std::fs::write(
        &codex,
        r##"#!/bin/sh
case "$1" in
  --version) echo 'codex-cli 9.9.9'; exit 0;;
  --help)
    echo 'Usage: codex [OPTIONS] [PROMPT]'
    echo '  -c, --config <key=value>'
    echo '  -m, --model <MODEL>'
    exit 0;;
esac
for a in "$@"; do printf 'ARG[%s]\n' "$a"; done
read x
"##,
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let (code, preview) = cli(&c, None, &["session", "continue", &run, "--cli", "codex"]);
    assert_eq!(code, 0, "{preview}");
    let plan = &preview["data"]["plan"];
    assert_eq!(plan["adapter"], "codex");
    assert_eq!(plan["cwd"], cwd.as_str());
    assert_eq!(plan["worktreeId"], wt["id"]);
    assert_eq!(plan["profileName"], Value::Null);
    assert_eq!(plan["model"], "codex-test-model");
    assert_eq!(plan["modelSource"], "default");
    assert_eq!(plan["permissionMode"], Value::Null);
    assert_eq!(plan["initialPrompt"]["send"], true);
    assert!(
        preview["data"]["handoff"]
            .as_str()
            .unwrap()
            .contains("login.rs")
    );
    assert_eq!(run_row(&c, &run)["processState"], "running");
    assert_eq!(c.session_list(&json!({ "taskId": tid })).unwrap().len(), 1);

    let (code, result) = cli(
        &c,
        None,
        &["session", "continue", &run, "--cli", "codex", "--yes"],
    );
    assert_eq!(code, 0, "{result}");
    let next = result["data"]["runId"].as_str().unwrap();
    let next_row = run_row(&c, next);
    assert_eq!(next_row["adapter"], "codex");
    assert_eq!(next_row["taskId"], tid.as_str());
    assert_eq!(next_row["cwd"], cwd.as_str());
    assert_eq!(next_row["sessionTitle"], "実装");
    assert_ne!(next_row["sessionId"], run_row(&c, &run)["sessionId"]);
    let out = capture(&c, next);
    assert!(
        wait_until(15, || text(&out).contains("セッション切れを直す")
            && text(&out).contains("login.rs")),
        "{}",
        text(&out)
    );
    assert!(!text(&out).contains("ARG[opus]") && !text(&out).contains("--permission-mode"));
    assert_eq!(result["data"]["stoppedRunId"], run.as_str());
    assert!(wait_until(15, || run_row(&c, &run)["processState"] == "exited"));
    assert_eq!(
        std::fs::read_to_string(changed).unwrap(),
        "// 未コミットの修正\n"
    );
    assert_eq!(c.task_get(&tid).unwrap()["launch"], launch);
    c.session_stop(next, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}

/// DEC-20261205-layered-knowledge：「常に渡す」知識の層（yoke共通 → プロジェクト → タスク → エージェント）と、
/// 「必要なときだけ」の知識をセッション専用のスキルにする
#[test]
fn knowledge_layers_and_on_demand_delivery() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let other = c.task_create(&pid, "other", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let save = |v: Value| {
        c.knowledge_save(&v).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let common = save(
        json!({ "title": "共通の約束", "body": "COMMON_BODY", "kind": "rule", "scopeKind": "personal", "autoApply": true }),
    );
    let auth = save(
        json!({ "title": "Auth rules", "body": "AUTH_BODY", "kind": "rule", "scopeKind": "project", "scopeId": pid, "autoApply": true, "delivery": "on_demand", "useWhen": "ログインを変えるとき" }),
    );
    let _other_task = save(
        json!({ "title": "別タスク", "body": "OTHER_BODY", "kind": "memory", "scopeKind": "task", "scopeId": other, "autoApply": true }),
    );
    let _not_auto = save(
        json!({ "title": "選んだときだけ", "body": "MANUAL_BODY", "kind": "rule", "scopeKind": "project", "scopeId": pid }),
    );
    let archived = save(
        json!({ "title": "古い", "body": "OLD_BODY", "kind": "rule", "scopeKind": "personal", "autoApply": true }),
    );
    c.knowledge_archive(&archived, 1, true).unwrap();
    let k = c.knowledge_get(&auth).unwrap();
    assert_eq!(
        (
            k["autoApply"].clone(),
            k["delivery"].clone(),
            k["useWhen"].clone()
        ),
        (
            json!(true),
            json!("on_demand"),
            json!("ログインを変えるとき")
        )
    );
    assert!(c.knowledge_save(&json!({ "title": "x", "body": "", "kind": "rule", "scopeKind": "personal", "delivery": "sometimes" })).is_err());
    // 更新でキーがなければ今の値のまま
    let k2 = c.knowledge_save(&json!({ "id": auth, "title": "Auth rules", "kind": "rule", "scopeKind": "project", "scopeId": pid, "expectedRevision": k["revision"] })).unwrap();
    assert_eq!(k2["delivery"], "on_demand");
    assert_eq!(k2["autoApply"], true);

    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    // エージェントなしの起動にも層が効く
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let ks: Vec<(String, String, String)> = pv["knowledge"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| {
            (
                k["id"].as_str().unwrap().to_string(),
                k["layer"].as_str().unwrap().to_string(),
                k["delivery"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        ks,
        vec![
            (common.clone(), "common".into(), "always".into()),
            (auth.clone(), "project".into(), "on_demand".into())
        ]
    );
    let knowledge_item = pv["resolved"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "knowledge")
        .unwrap()
        .clone();
    assert_eq!(knowledge_item["applied"], true);
    let labels: Vec<&str> = pv["context"]["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "yoke")
        .map(|s| s["label"].as_str().unwrap())
        .collect();
    assert!(
        labels
            .iter()
            .any(|l| l.starts_with("知識（1件）") || l.starts_with("Knowledge (1)")),
        "{labels:?}"
    );
    assert!(
        labels
            .iter()
            .any(|l| l.starts_with("知識の目次") || l.starts_with("Knowledge index")),
        "{labels:?}"
    );
    let skill = pv["knowledge"][1]["skill"].as_str().unwrap().to_string();
    assert!(skill.starts_with("auth-rules-"), "{skill}");

    let run = c
        .session_launch("kl-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("PLUGIN_SKILLS[")),
        "{}",
        text(&out)
    );
    let t = text(&out);
    assert!(t.contains("COMMON_BODY"), "{t}");
    for no in ["AUTH_BODY", "OTHER_BODY", "MANUAL_BODY", "OLD_BODY"] {
        assert!(!t.contains(no), "{no}: {t}");
    }
    assert!(t.contains(&format!("PLUGIN_SKILLS[{skill} ]")), "{t}");
    let snap: Value = c.db.with(|x| Ok(x.query_row("SELECT s.profile_snapshot_json FROM sessions s JOIN runs r ON r.session_id=s.id WHERE r.id=?1", [&run], |r| r.get::<_, String>(0))?)).map(|s| serde_json::from_str(&s).unwrap()).unwrap();
    assert_eq!(snap["knowledgeLayers"].as_array().unwrap().len(), 2);
    // 従っているもの（DEC-20261212-show-effective-instructions）：起動時の知識を名前・層・渡し方で、読み込んだスキルを名前で返す。
    // 作業フォルダで起動していないので、今やる1件は null（空とは分ける）
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(
        g["knowledge"],
        json!([
            { "id": common, "title": "共通の約束", "layer": "common", "delivery": "always" },
            { "id": auth, "title": "Auth rules", "layer": "project", "delivery": "on_demand" },
        ])
    );
    assert_eq!(g["skills"], json!([skill]));
    assert_eq!(g["focus"], Value::Null);
    assert_eq!(
        g["plan"],
        Value::Null,
        "作業フォルダでなければ計画もない（DEC-20261212-live-work-plan）"
    );
    assert!(g["instructions"].is_array(), "{g}");
    // 書き出したスキルは説明つきの SKILL.md
    let md = std::fs::read_to_string(
        c.paths
            .runtime
            .join(&run)
            .join("skills-plugin/skills")
            .join(&skill)
            .join("SKILL.md"),
    )
    .unwrap();
    assert!(
        md.contains("description: \"ログインを変えるとき") && md.contains("AUTH_BODY"),
        "{md}"
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();

    // エージェントの知識は層の後ろ。同じ知識は先の層に1回だけ
    let prof = c.profile_save(None, "k", &serde_json::from_value(json!({
        "adapter": "claude_code", "model": null, "extraArgv": [], "knowledgeIds": [_not_auto, common], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": false, "statusline": false, "telemetry": false, "statuslineMode": "wrap" }
    })).unwrap(), None).unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": prof["id"], "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let layers: Vec<&str> = pv["knowledge"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["layer"].as_str().unwrap())
        .collect();
    assert_eq!(layers, vec!["common", "project", "agent"]);

    // Codex はセッション専用のスキルを読めないので、全文で渡して理由を出す
    let codex = tmp.path().join("bin").join("codex");
    std::fs::write(&codex, "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo '  -c, --config <key=value>'; exit 0;; esac\nread x\n").unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "codex", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert!(
        pv["knowledge"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| k["delivery"] == "always")
    );
    assert!(
        pv["profileIssues"].to_string().contains("1"),
        "{}",
        pv["profileIssues"]
    );
}

/// DEC-20261205-instruction-file-diagnosis：指示ファイルの診断と直し方（重複・見つからない取り込み・大きな節をライブラリへ）。
/// 画面からは指摘の ID だけを渡し、中身は yoke が作る。原本の hash が変わっていれば書かない
#[test]
fn instruction_files_are_checked_and_fixed_with_history() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let big = "デプロイの手順は長い。".repeat(600);
    let text = format!(
        "# ルール\n- 変更したら必ず npm test を実行すること\n@docs/gone.md\n## デプロイ\n{big}\n## その他\n- 変更したら必ず npm test を実行すること\n"
    );
    std::fs::write(repo.join("CLAUDE.md"), &text).unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let chk = c.context_check(&json!({ "projectId": pid })).unwrap();
    let kinds: Vec<&str> = chk["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["kind"].as_str().unwrap())
        .collect();
    for k in ["large", "bigSection", "duplicate", "missingImport"] {
        assert!(kinds.contains(&k), "{k}: {kinds:?}");
    }
    let file = chk["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"].as_str().unwrap().ends_with("CLAUDE.md"))
        .unwrap();
    assert_eq!(file["tracked"], false, "未コミット");
    assert!(
        !chk.to_string().contains("デプロイの手順は長い。デプロイ"),
        "中身は返さない"
    );
    let find = |kind: &str| -> String {
        let chk = c.context_check(&json!({ "projectId": pid })).unwrap();
        chk["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["kind"] == kind)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };

    // 見つからない取り込みを消す
    let plan = c
        .context_fix_plan(&json!({ "projectId": pid, "findingId": find("missingImport") }))
        .unwrap();
    assert_eq!(plan["diff"]["deletions"], 1);
    assert_eq!(plan["diff"]["additions"], 0);
    let done = c
        .context_fix_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    let now = std::fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
    assert!(!now.contains("@docs/gone.md"));
    // 元の中身を残す
    let hist = c.paths.root.join("instruction-history");
    let saved: Vec<_> = std::fs::read_dir(&hist).unwrap().collect();
    assert_eq!(saved.len(), 1);
    assert_eq!(
        std::fs::read_to_string(saved[0].as_ref().unwrap().path()).unwrap(),
        text
    );
    assert!(
        done["backup"]
            .as_str()
            .unwrap()
            .contains("instruction-history")
    );

    // 計画の後に原本が変わったら書かない
    let plan = c
        .context_fix_plan(&json!({ "projectId": pid, "findingId": find("duplicate") }))
        .unwrap();
    std::fs::write(repo.join("CLAUDE.md"), format!("{now}\n追記\n")).unwrap();
    assert!(
        c.context_fix_apply(plan["planId"].as_str().unwrap())
            .is_err()
    );
    assert!(
        std::fs::read_to_string(repo.join("CLAUDE.md"))
            .unwrap()
            .ends_with("追記\n")
    );
    // 重複を消す（最初の行は残す）
    let plan = c
        .context_fix_plan(&json!({ "projectId": pid, "findingId": find("duplicate") }))
        .unwrap();
    c.context_fix_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    let now = std::fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
    assert_eq!(now.matches("npm test を実行すること").count(), 1);

    // 大きな節をライブラリへ（常に渡す・必要なときだけ・このプロジェクト）
    let plan = c
        .context_fix_plan(&json!({ "projectId": pid, "findingId": find("bigSection") }))
        .unwrap();
    assert_eq!(plan["knowledge"]["title"], "デプロイ");
    assert!(plan["warnings"].to_string().contains("yoke"));
    let done = c
        .context_fix_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    let k = c
        .knowledge_get(done["knowledgeId"].as_str().unwrap())
        .unwrap();
    assert_eq!(
        (
            k["scopeKind"].as_str(),
            k["autoApply"].as_bool(),
            k["delivery"].as_str()
        ),
        (Some("project"), Some(true), Some("on_demand"))
    );
    assert!(
        k["body"]
            .as_str()
            .unwrap()
            .starts_with("デプロイの手順は長い。")
    );
    let now = std::fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
    assert!(
        !now.contains("## デプロイ") && now.contains("## その他"),
        "{now}"
    );
    // 次の起動では、移した節がスキルとして渡る
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(pv["knowledge"][0]["delivery"], "on_demand");
    // 消えた指摘は直せない
    assert!(
        c.context_fix_plan(&json!({ "projectId": pid, "findingId": "000000000000" }))
            .is_err()
    );

    // yoke-cli：check と、--yes なしの fix は差分だけ
    std::fs::write(repo.join("CLAUDE.md"), "x\n@nothing/here.md\n").unwrap();
    let (code, v) = cli(&c, None, &["context", "check", "--project", &pid]);
    assert_eq!(code, 0, "{v}");
    let id = v["data"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "missingImport")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, v) = cli(&c, None, &["context", "fix", &id, "--project", &pid]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["diff"]["deletions"], 1);
    assert!(
        std::fs::read_to_string(repo.join("CLAUDE.md"))
            .unwrap()
            .contains("@nothing"),
        "--yes なしでは変えない"
    );
    let (code, v) = cli(
        &c,
        None,
        &["context", "fix", &id, "--project", &pid, "--yes"],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        std::fs::read_to_string(repo.join("CLAUDE.md")).unwrap(),
        "x\n"
    );
    c.shutdown();
}

/// DEC-20261205-unused-skill-notice：エージェントのスキルと「必要なときだけ」の知識が、直近の起動で呼ばれた回数。
/// セッション専用のプラグインのスキルは `yoke-agent:<名前>` で呼ばれる
#[test]
fn agent_usage_counts_skill_calls_per_launch_that_had_them() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let used = c
        .skill_create(&format!("used-{}", std::process::id()), "使う", "手順")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let idle = c
        .skill_create(&format!("idle-{}", std::process::id()), "使わない", "手順")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let k = c.knowledge_save(&json!({ "title": "Deploy notes", "body": "B", "kind": "rule", "scopeKind": "project", "scopeId": pid, "delivery": "on_demand" })).unwrap()["id"].as_str().unwrap().to_string();
    let prof = c.profile_save(None, "u", &serde_json::from_value(json!({
        "adapter": "claude_code", "model": null, "extraArgv": [], "knowledgeIds": [k], "skillIds": [used, idle],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": false, "telemetry": false, "statuslineMode": "wrap" }
    })).unwrap(), None).unwrap();
    let pid_agent = prof["id"].as_str().unwrap().to_string();
    let used_name = c.skill_row(&used).unwrap()["name"]
        .as_str()
        .unwrap()
        .to_string();
    let k_skill = crate::domain::knowledge_layers::skill_name(&k, "Deploy notes");
    for i in 0..3 {
        let pv = c.session_plan_launch(&json!({ "taskId": tid, "profileId": pid_agent, "workspace": { "kind": "project" } })).unwrap();
        let run = c
            .session_launch(&format!("au-{i}"), pv["planId"].as_str().unwrap())
            .unwrap()["runId"]
            .as_str()
            .unwrap()
            .to_string();
        if i == 0 {
            for name in [
                format!("yoke-agent:{used_name}"),
                format!("yoke-agent:{k_skill}"),
            ] {
                c.ingest_hook(&run, Some(10), &json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Skill", "tool_input": { "skill": name }, "tool_use_id": format!("tu-{name}") })).unwrap();
            }
        }
        c.session_stop(&run, crate::adapters::pty::StopMode::Force)
            .unwrap();
    }
    let u = c.agent_usage(&pid_agent).unwrap();
    assert_eq!(u["runs"], 3);
    let skill = |id: &str| {
        u["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        (
            skill(&used)["invocations"].clone(),
            skill(&used)["unused"].clone()
        ),
        (json!(1), json!(false))
    );
    assert_eq!(
        (
            skill(&idle)["launches"].clone(),
            skill(&idle)["unused"].clone()
        ),
        (json!(3), json!(true))
    );
    assert_eq!(u["knowledge"][0]["invocations"], 1, "{u}");
    // 呼び出しは名前から本体のスキルに結び付く
    let linked: i64 =
        c.db.with(|x| {
            Ok(x.query_row(
                "SELECT count(*) FROM skill_invocations WHERE skill_id=?1",
                [&used],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(linked, 1);
    let (code, v) = cli(&c, None, &["agent", "usage", "u"]);
    assert_eq!((code, v["data"]["runs"].clone()), (0, json!(3)), "{v}");
    c.shutdown();
}

/// スキルのアーカイブ（DEC-20261208-archive-skills）：ファイルは消さず、読み直しでも戻らず、配置中は外せず、戻せる。
#[test]
fn skill_archive_keeps_files_survives_rescan_and_restores() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let pid = std::process::id();
    let ids = |c: &Core, all: bool| -> Vec<String> {
        c.skill_list(&json!({ "includeArchived": all }))
            .unwrap()
            .iter()
            .map(|k| k["id"].as_str().unwrap().to_string())
            .collect()
    };

    // フォルダのスキル：アーカイブしても原本は残り、読み直しで戻らない（内容が変わっても）
    let src = tmp.path().join("arch-skills");
    let name = format!("arch-native-{pid}");
    std::fs::create_dir_all(src.join(&name)).unwrap();
    let md = src.join(&name).join("SKILL.md");
    std::fs::write(
        &md,
        format!("---\nname: {name}\ndescription: x\n---\n本文\n"),
    )
    .unwrap();
    c.skill_source_add(&src, None, "t", "native_reference", false)
        .unwrap();
    let nid = c.skill_list(&json!({ "q": name })).unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = c.skill_archive(&nid, true).unwrap();
    assert_eq!(r["fileDeleted"], false);
    assert!(md.is_file(), "原本は消さない");
    assert!(!ids(&c, false).contains(&nid));
    assert!(ids(&c, true).contains(&nid), "アーカイブ済みも含めれば出る");
    assert!(c.skill_archive(&nid, true).is_err(), "二重に外さない");
    c.skill_scan().unwrap();
    assert!(!ids(&c, false).contains(&nid), "読み直しで戻らない");
    std::fs::write(
        &md,
        format!("---\nname: {name}\ndescription: y\n---\n変更\n"),
    )
    .unwrap();
    c.skill_scan().unwrap();
    assert!(!ids(&c, false).contains(&nid), "原本が変わっても戻らない");
    assert!(
        c.skill_deploy_plan(&nid, Adapter::ClaudeCode, "personal", None)
            .is_err(),
        "アーカイブしたものは配置しない"
    );
    c.skill_archive(&nid, false).unwrap();
    assert!(ids(&c, false).contains(&nid));
    assert!(c.skill_archive(&nid, false).is_err());

    // 原本が消えたことによるアーカイブは「戻す」では戻さない（原本を戻せば読み直しで戻る）
    std::fs::rename(src.join(&name), tmp.path().join("moved")).unwrap();
    c.skill_scan().unwrap();
    assert!(!ids(&c, false).contains(&nid));
    assert!(c.skill_archive(&nid, false).is_err());
    std::fs::rename(tmp.path().join("moved"), src.join(&name)).unwrap();
    c.skill_scan().unwrap();
    assert!(ids(&c, false).contains(&nid));

    // yoke管理のスキル：配置中は外さない。配置を外せばアーカイブできる
    let mid = c
        .skill_create(&format!("arch-managed-{pid}"), "x", "手順")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let plan = c
        .skill_deploy_plan(&mid, Adapter::ClaudeCode, "personal", None)
        .unwrap();
    let dep = c
        .skill_deploy_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    assert_eq!(
        c.skill_archive(&mid, true).unwrap_err().code,
        ErrorCode::Conflict
    );
    c.skill_undeploy(dep["deploymentId"].as_str().unwrap())
        .unwrap();
    c.skill_archive(&mid, true).unwrap();
    assert!(!ids(&c, false).contains(&mid));
    assert!(c.skill_get(&mid).is_ok(), "詳細は開ける（戻すため）");

    // CLI：名前で外す・戻す。list --archived でアーカイブ済みも出す
    let ok = |args: &[&str]| {
        let (code, v) = cli(&c, None, args);
        assert_eq!(code, 0, "{args:?}: {v}");
        v["data"].clone()
    };
    ok(&["skill", "archive", &name]);
    let (code, _) = cli(&c, None, &["skill", "get", &name]);
    assert_ne!(code, 0, "アーカイブしたものは名前で引けない");
    assert!(
        ok(&["skill", "list", "--archived"])
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["id"] == nid.as_str() && !k["archivedAt"].is_null())
    );
    ok(&["skill", "restore", &name]);
    assert_eq!(ok(&["skill", "get", &name])["id"], nid.as_str());
    c.shutdown();
}

/// ダッシュボードの「対応待ち」は、件数と一覧を同じ対象（開いている承認・入力）・同じ絞り込みで出す（DEC-20261212-dashboard-waiting-consistency）。
#[test]
fn dashboard_attention_count_matches_list() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let mut tasks = vec![];
    for name in ["p1", "p2"] {
        let dir = tmp.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let pid = c.project_register(&dir).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let tid = c.task_create(&pid, "t", "").unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        tasks.push((pid, tid));
    }
    c.db.with(|x| {
        for (i, (adapter, (_, tid))) in [("claude_code", &tasks[0]), ("codex", &tasks[1])]
            .into_iter()
            .enumerate()
        {
            x.execute("INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, created_at) VALUES(?1,?2,?3,'{}','t')", rusqlite::params![format!("s{i}"), tid, adapter])?;
            x.execute(
                "INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json)
                 VALUES(?1,?2,?3,'/x','/x','running','t','{}')",
                rusqlite::params![format!("r{i}"), format!("s{i}"), adapter],
            )?;
        }
        // r0（p1・Claude Code）：承認・エラー・消した承認。r1（p2・Codex）：入力
        for (id, run, kind, state) in [
            ("a1", "r0", "approval", "open"),
            ("a2", "r0", "error", "open"),
            ("a3", "r0", "approval", "dismissed"),
            ("a4", "r1", "input", "open"),
        ] {
            x.execute(
                "INSERT INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,?1,?3,?4,'',?5)",
                rusqlite::params![id, run, kind, state, crate::util::now_str()],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let check = |filters: Value, want: &[&str]| {
        let d = c.dashboard_query(&json!({ "filters": filters })).unwrap();
        let mut ids: Vec<&str> = d["attention"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["id"].as_str().unwrap())
            .collect();
        ids.sort();
        assert_eq!(ids, want, "{filters}");
        assert_eq!(
            d["kpis"]["attention"]["value"],
            want.len() as f64,
            "{filters}"
        );
    };
    check(json!({}), &["a1", "a4"]);
    check(json!({ "projectId": tasks[0].0 }), &["a1"]);
    check(json!({ "projectId": tasks[1].0 }), &["a4"]);
    check(json!({ "adapter": "codex" }), &["a4"]);
    check(json!({ "projectId": tasks[0].0, "adapter": "codex" }), &[]);
    // エラーはダッシュボードの対応待ちに入れないが、セッションの対応一覧（attention_list）には残る
    assert!(
        c.attention_list(false)
            .unwrap()
            .iter()
            .any(|a| a["id"] == "a2")
    );
    c.shutdown();
}

/// 画面・自動化が使える機能は、CLI の名前ではなく起動時に記録した能力で決める（DEC-20261212-feature-based-ui）。
#[test]
fn run_features_follow_recorded_capabilities() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let dir = tmp.path().join("p");
    std::fs::create_dir_all(&dir).unwrap();
    let pid = c.project_register(&dir).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let ok = r#"{"resume":{"value":"true"},"activityEvents":{"value":"unknown"}}"#;
    let old = r#"{"resume":{"value":"false"},"activityEvents":{"value":"false"}}"#;
    c.db.with(|x| {
        // (run, adapter, 能力, 会話のID)
        for (run, adapter, caps, native) in [
            ("r-ok", "claude_code", ok, Some("n1")),
            ("r-noid", "claude_code", ok, None),
            ("r-old", "claude_code", old, Some("n2")),
            ("r-codex", "codex", "{}", Some("n3")),
        ] {
            x.execute("INSERT INTO sessions(id, task_id, adapter, native_session_id, profile_snapshot_json, created_at) VALUES(?1,?2,?3,?4,'{}','t')", rusqlite::params![format!("s-{run}"), tid, adapter, native])?;
            x.execute(
                "INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json)
                 VALUES(?1,?2,?3,'/x','/x','running','t',?4)",
                rusqlite::params![run, format!("s-{run}"), adapter, caps],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let rows = c.session_list(&json!({ "taskId": tid })).unwrap();
    let f = |run: &str| rows.iter().find(|r| r["runId"] == run).unwrap()["features"].clone();
    assert_eq!(
        f("r-ok"),
        json!({ "resume": true, "fileAttachments": true, "subagentMentions": true, "sendPrompt": true })
    );
    assert_eq!(f("r-noid")["resume"], false);
    // 名前は Claude Code でも、--resume・--settings がない版なら再開・送信できない
    assert_eq!(f("r-old")["resume"], false);
    assert_eq!(f("r-old")["sendPrompt"], false);
    assert_eq!(
        f("r-codex"),
        json!({ "resume": false, "fileAttachments": false, "subagentMentions": false, "sendPrompt": false })
    );
    // 生の能力の記録は一覧に出さない
    assert!(rows.iter().all(|r| r.get("runCaps").is_none()));
    // 自動化・yoke-cli の送信も同じ値で止める
    let observe = |run: &str| {
        c.prompt_block_reason(run)
            .unwrap()
            .is_some_and(|m| m.contains("応答終了を観測できない"))
    };
    assert!(observe("r-old"));
    assert!(observe("r-codex"));
    assert!(!observe("r-ok"));
    c.shutdown();
}

/// プレイブック（DEC-20261216-playbooks）：作成・保存の版・アーカイブ、タスクへの写し、計画の雛形に段、段のスキルをセッションに足す
#[test]
fn playbooks_copy_into_tasks_seed_plans_and_add_skills() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let n = std::process::id();
    let skill_name = format!("pb-debug-{n}");
    let skill = c.skill_create(&skill_name, "原因を探す", "手順").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let value = |text: &str| {
        json!({
            "name": "自前の型", "useWhen": "再現できる不具合を直すとき", "request": "直す不具合：",
            "steps": [
                { "text": text, "doneWhen": "失敗するテストがある" },
                { "text": "根本原因を直す", "skillId": skill },
            ],
            "doneWhen": "テストが通る",
        })
    };
    // 検証：段なし・ないスキル・ないエージェントは保存しない
    assert!(
        c.playbook_create(&json!({ "name": "x", "steps": [] }))
            .is_err()
    );
    assert!(
        c.playbook_create(
            &json!({ "name": "x", "steps": [{ "text": "a", "skillId": "skl_none" }] })
        )
        .is_err()
    );
    assert!(
        c.playbook_create(
            &json!({ "name": "x", "steps": [{ "text": "a" }], "profileId": "prf_none" })
        )
        .is_err()
    );
    let b = c.playbook_create(&value("再現する")).unwrap();
    let bid = b["id"].as_str().unwrap().to_string();
    assert_eq!(b["revision"], 1);
    assert_eq!(b["stepCount"], 2);
    assert_eq!(b["steps"][1]["skill"], skill_name.as_str(), "{b}");
    assert_eq!(
        c.playbook_list(&json!({ "q": "再現できる" }))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(c.playbook_list(&json!({ "q": "無関係" })).unwrap().len(), 0);
    // 版が違えば CONFLICT
    let e = c
        .playbook_save(&bid, &value("再現手順を書く"), 9)
        .unwrap_err();
    assert_eq!(e.code, crate::error::ErrorCode::Conflict);
    assert_eq!(
        c.playbook_save(&bid, &value("再現手順を書く"), 1).unwrap()["revision"],
        2
    );
    assert_eq!(c.resolve_playbook("自前の型").unwrap(), bid);

    // タスクへ写す。後でプレイブックを直しても、写したものは変わらない
    let units_root = tmp.path().join("units");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let label = c.project_repos(&pid).unwrap()[0]["repo"]
        .as_str()
        .unwrap()
        .to_string();
    let plan = c
        .unit_plan(&pid, &json!({ "slug": "pb-work", "repos": [{ "repo": label }], "branch": "fix/pb", "goal": "直す", "focus": "直す", "fetch": false }))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    let uid = c.unit_create(plan["planId"].as_str().unwrap()).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = c
        .task_create(&pid, "ログインを直す", "ログインが切れる")
        .unwrap();
    let tid = t["id"].as_str().unwrap().to_string();
    let t = c
        .task_update(
            &tid,
            t["revision"].as_i64().unwrap(),
            &json!({ "playbookId": bid }),
        )
        .unwrap();
    assert_eq!(t["playbook"]["revision"], 2, "{t}");
    assert_eq!(t["playbook"]["steps"][0]["text"], "再現手順を書く");
    c.playbook_save(&bid, &value("別の段"), 2).unwrap();
    assert_eq!(
        c.task_get(&tid).unwrap()["playbook"]["steps"][0]["text"],
        "再現手順を書く"
    );
    assert_eq!(c.playbook_get(&bid).unwrap()["taskCount"], 1);

    // 起動：計画の雛形の Next に段、Done when に全体の終わりの条件。段のスキルはエージェントなしでも読み込む
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "unit", "id": uid } }))
        .unwrap();
    let run = c
        .session_launch("req-pb-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let (o2, c2, r2) = (out.clone(), c.clone(), run.clone());
    c.supervisor.attach(
        &run,
        Box::new(move |_, b| {
            o2.lock().extend_from_slice(b);
            c2.supervisor.ack(&r2, b.len());
            true
        }),
    );
    assert!(
        wait_until(15, || text(&out).contains("PLUGIN_SKILLS[")),
        "{}",
        text(&out)
    );
    assert!(text(&out).contains(&skill_name), "{}", text(&out));
    let plan_file = units_root
        .join("pb-work")
        .join(crate::domain::work_plan::file_rel(&tid));
    let md = std::fs::read_to_string(&plan_file).unwrap();
    assert!(md.contains("- [ ] 再現手順を書く"), "{md}");
    assert!(md.contains(&skill_name), "{md}");
    assert!(md.contains("## Done when\n\nテストが通る"), "{md}");
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(g["plan"]["next"].as_array().unwrap().len(), 2, "{g}");
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));

    // アーカイブしたものは写せない。null で外す
    c.playbook_archive(&bid, 3, true).unwrap();
    assert!(
        c.playbook_list(&json!({}))
            .unwrap()
            .iter()
            .all(|b| b["id"] != json!(bid))
    );
    let t = c.task_get(&tid).unwrap();
    assert!(
        c.task_update(
            &tid,
            t["revision"].as_i64().unwrap(),
            &json!({ "playbookId": bid })
        )
        .is_err()
    );
    let t = c
        .task_update(
            &tid,
            t["revision"].as_i64().unwrap(),
            &json!({ "playbookId": null }),
        )
        .unwrap();
    assert_eq!(t["playbook"], Value::Null);
}

/// 最初から入っているプレイブック（DEC-20261219-default-playbooks）：選んで始められる。直した・アーカイブしたものは開き直しても戻らない
#[test]
fn default_playbooks_are_present_and_keep_user_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let list = |c: &Core, archived: bool| {
        c.playbook_list(&json!({ "includeArchived": archived }))
            .unwrap()
    };
    let first = list(&c, false);
    assert_eq!(first.len(), 6);
    assert!(first.iter().all(|b| b["revision"] == 1));

    // タスクに選べる
    let pid = c.project_register(&repo(tmp.path())).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = c.task_create(&pid, "t", "").unwrap();
    let t = c
        .task_update(
            t["id"].as_str().unwrap(),
            t["revision"].as_i64().unwrap(),
            &json!({ "playbookId": "pbk_default_bugfix" }),
        )
        .unwrap();
    assert_eq!(t["playbook"]["steps"].as_array().unwrap().len(), 5);

    // 直す・アーカイブする。1つは前の版のyokeが入れた古い文のまま（版1）にする
    c.playbook_save(
        "pbk_default_bugfix",
        &json!({ "name": "直した型", "steps": [{ "text": "直した段" }] }),
        1,
    )
    .unwrap();
    c.playbook_archive("pbk_default_prototype", 1, true)
        .unwrap();
    c.db.with(|d| {
        Ok(d.execute(
            "UPDATE playbooks SET name='old' WHERE id='pbk_default_refactor'",
            [],
        )?)
    })
    .unwrap();
    c.shutdown();
    drop(c);

    let (c, _) = core(&root);
    assert_eq!(list(&c, false).len(), 5);
    assert_eq!(list(&c, true).len(), 6, "増えない");
    let b = c.playbook_get("pbk_default_bugfix").unwrap();
    assert_eq!(b["name"], "直した型");
    assert_eq!(b["steps"].as_array().unwrap().len(), 1);
    let r = c.playbook_get("pbk_default_refactor").unwrap();
    assert_ne!(r["name"], "old", "直していないものは今の文に合わせる");
    assert_eq!(r["revision"], 1);

    // 言語：直していないものだけ変わり、中身が同じなら書かない
    yoke_i18n::with_lang(yoke_i18n::Lang::En, || c.sync_default_playbooks()).unwrap();
    let name = |id: &str| c.playbook_get(id).unwrap()["name"].clone();
    assert_eq!(name("pbk_default_refactor"), "Refactoring");
    assert_eq!(name("pbk_default_bugfix"), "直した型");
    let before = c.playbook_get("pbk_default_refactor").unwrap()["updatedAt"].clone();
    yoke_i18n::with_lang(yoke_i18n::Lang::En, || c.sync_default_playbooks()).unwrap();
    assert_eq!(
        c.playbook_get("pbk_default_refactor").unwrap()["updatedAt"],
        before
    );
    c.shutdown();
}

/// チャットのブックマーク（DEC-20261218-chat-bookmarks）：発言に付け、会話・タスクで一覧し、外せる。発言以外・知らない項目には付けない
#[test]
fn chat_bookmarks_follow_the_session_and_task() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "印の確認", "依頼").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let sid = format!("fx-bkm-{}", std::process::id());
    std::fs::write(repo.join(".git/fx-sid"), &sid).unwrap();
    let plan = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let run = c
        .session_launch("bkm", plan["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let output = capture(&c, &run);
    assert!(wait_until(15, || text(&output).contains("TURN_DONE[1]")));
    assert!(wait_until(5, || run_row(&c, &run)["nativeSessionId"] == sid));
    let cwd = run_row(&c, &run)["cwd"].as_str().unwrap().to_string();
    let dir = crate::adapters::claude::config_dir()
        .join("projects")
        .join(crate::adapters::transcript::claude_project_dir_name(&cwd));
    std::fs::create_dir_all(&dir).unwrap();
    let logs = [
        json!({"type":"user","uuid":"u1","timestamp":"2026-12-18T01:00:00Z","message":{"role":"user","content":"最初の依頼"}}),
        json!({"type":"assistant","uuid":"a1","timestamp":"2026-12-18T01:00:05Z","message":{"role":"assistant","content":[{"type":"text","text":"## 設計の方針\n本文"},{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/x"}}]}}),
    ].iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n";
    std::fs::write(dir.join(format!("{sid}.jsonl")), &logs).unwrap();

    let b = c.bookmark_add(&run, "a1-0").unwrap();
    assert_eq!(
        (b["role"].clone(), b["excerpt"].clone()),
        (json!("assistant"), json!("設計の方針"))
    );
    assert_eq!(b["runId"], run);
    assert_eq!(b["taskId"], tid);
    // 同じ発言は1つ
    let again = c.bookmark_add(&run, "a1-0").unwrap();
    assert_eq!(again["id"], b["id"]);
    c.control_call(
        None,
        "bookmark_add",
        &json!({ "runId": run, "itemId": "u1" }),
    )
    .unwrap();
    assert!(c.bookmark_add(&run, "a1-1").is_err(), "ツールには付けない");
    assert!(c.bookmark_add(&run, "missing").is_err());
    let in_run = c.bookmark_list(&json!({ "runId": run })).unwrap();
    assert_eq!(
        in_run
            .iter()
            .map(|x| x["itemId"].clone())
            .collect::<Vec<_>>(),
        vec![json!("u1"), json!("a1-0")],
        "発言の順"
    );
    assert_eq!(c.bookmark_list(&json!({ "taskId": tid })).unwrap().len(), 2);
    assert!(c.bookmark_list(&json!({})).is_err());
    // yoke-cli の一覧・削除
    let (code, v) = cli(&c, None, &["bookmark", "list", "--task", &tid]);
    assert_eq!(code, 0, "{v}");
    c.bookmark_remove(b["id"].as_str().unwrap()).unwrap();
    assert!(c.bookmark_remove(b["id"].as_str().unwrap()).is_err());
    assert_eq!(c.bookmark_list(&json!({ "runId": run })).unwrap().len(), 1);
    // session tail は項目の ID を返す（yoke-cli から印を付けるため）
    let tail = c
        .control_call(None, "session_tail", &json!({ "runId": run }))
        .unwrap();
    assert!(
        tail["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == "a1-0")
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}
