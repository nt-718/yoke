use super::*;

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
