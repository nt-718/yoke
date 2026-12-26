use super::*;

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
    assert_eq!(dash.as_object().unwrap().len(), 3);
    assert!(dash["attention"].is_array() && dash["sessions"].is_array());
    assert_eq!(dash["kpis"].as_object().unwrap().len(), 3);
    let usage = c.usage_query(&json!({})).unwrap();
    assert_eq!(usage["total"]["tokens"]["derived"]["total"], 1060.0);
    assert_eq!(usage["coverage"]["measured"], 1);
    let (code, response) = cli(&c, None, &["usage", "summary"]);
    assert_eq!(code, 0, "{response}");
    let summary = &response["data"];
    assert_eq!(summary["kpis"]["tokens"]["value"], 1060.0);
    assert_eq!(summary["coverage"], usage["coverage"]);
    assert!(summary["range"]["startUtc"].is_string());
    assert!(summary["quotas"].is_array());
    assert!(summary["filtersNotApplied"]["quotas"].is_string());
    assert!(summary["kpis"]["cost"].is_object());
    for key in ["attention", "reviewTasks", "liveRuns"] {
        assert_eq!(summary["kpis"][key]["value"], dash["kpis"][key]["value"]);
    }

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

/// 同じ文で2件の起動が重なっても、それぞれに最初のメッセージを渡す（同じプレイブックの作業を2件任せると、担当への依頼が同じ文になる）
#[test]
fn launches_with_the_same_first_message_do_not_take_each_others() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let pid = c.project_register(&repo(tmp.path())).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let plans: Vec<String> = (0..2)
        .map(|i| {
            let t = c.task_create(&pid, &format!("作業{i}"), "").unwrap();
            c.session_plan_launch(&json!({ "taskId": t["id"], "adapter": "claude_code", "workspace": { "kind": "project" }, "firstMessage": "同じ依頼" }))
                .unwrap()["planId"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    for (i, p) in plans.iter().enumerate() {
        let r = c.session_launch(&format!("same-{i}"), p).unwrap();
        let out = capture(&c, r["runId"].as_str().unwrap());
        assert!(
            wait_until(15, || text(&out).contains("INITIAL_PROMPT[同じ依頼]")),
            "{i}: {}",
            text(&out)
        );
    }
    assert!(c.pending_prompts.lock().is_empty());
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
