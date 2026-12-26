use super::*;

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
