use super::*;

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
