use super::*;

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
