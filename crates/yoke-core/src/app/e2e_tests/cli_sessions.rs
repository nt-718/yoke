use super::*;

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
