use super::*;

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
