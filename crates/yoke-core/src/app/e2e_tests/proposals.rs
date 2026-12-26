use super::*;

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
