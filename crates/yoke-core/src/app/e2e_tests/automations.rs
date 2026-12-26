use super::*;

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
