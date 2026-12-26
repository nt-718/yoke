use super::*;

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
