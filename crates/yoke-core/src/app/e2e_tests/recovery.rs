use super::*;

#[test]
fn worktree_is_not_force_removed_and_restart_marks_runs_lost() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let plan = c.worktree_plan(&pid, "wt-1", "feat/e2e", None).unwrap();
    assert!(plan["path"].as_str().unwrap().contains("worktrees"));
    let wt = c.worktree_create(plan["planId"].as_str().unwrap()).unwrap();
    let wt_id = wt["id"].as_str().unwrap().to_string();
    let wt_path = PathBuf::from(wt["path"].as_str().unwrap());
    std::fs::write(wt_path.join("untracked.txt"), "x").unwrap();
    assert!(
        c.worktree_remove(&wt_id).is_err(),
        "未追跡ファイルがあるworktreeを削除しない（AC-13）"
    );
    assert!(wt_path.join("untracked.txt").exists());
    std::fs::remove_file(wt_path.join("untracked.txt")).unwrap();
    c.worktree_remove(&wt_id).unwrap();
    assert!(!wt_path.exists());

    // 再起動復旧：稼働中だったrunはlostへ。PIDが生きていてもkillしない（AC-11）
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let me = std::process::id() as i32;
    let ident = crate::adapters::procinfo::identity(me, me);
    c.db.with(|x| {
        x.execute("INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, created_at) VALUES('s1',?1,'claude_code','{}','t')", [&tid])?;
        x.execute(
            "INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json, process_identity_json, pid)
             VALUES('r1','s1','claude_code','/x','/x','running','t','{}',?1,?2)",
            rusqlite::params![serde_json::to_string(&ident).unwrap(), me],
        )?;
        Ok(())
    })
    .unwrap();
    c.shutdown();
    drop(c);
    let (c2, _) = core(&root);
    let row = run_row(&c2, "r1");
    assert_eq!(row["processState"], "lost");
    assert!(
        c2.attention_list(false)
            .unwrap()
            .iter()
            .any(|a| a["nativeRequestId"] == "process:orphan")
    );
    assert!(crate::adapters::procinfo::is_alive(me));
    // 生きている間は警告を消さない
    c2.sweep_gone_leftovers().unwrap();
    assert!(orphan_warned(&c2, "r1"));
    c2.shutdown();
}

/// 2つ目のyokeは開けず、先に起動したyokeのセッションに触らない（DEC-20261129-single-instance-per-data）。
#[test]
fn second_yoke_is_refused_and_leaves_live_runs_alone() {
    use crate::adapters::instance::with_wait;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let me = std::process::id() as i32;
    let ident = crate::adapters::procinfo::identity(me, me);
    insert_running(&c, "r1", &ident);
    let open = || {
        Core::init(
            InitOptions {
                mode: Mode::Real,
                root: root.clone(),
                bridge_path: None,
                app_version: "test".into(),
                start_ingest: false,
                start_control: false,
            },
            Arc::new(RecSink::default()),
        )
    };
    // 断られる2回は、前のyokeの終了を待つ時間を短くする
    let short = Duration::from_millis(200);
    let e = with_wait(short, open).err().expect("2つ目は開けない");
    assert_eq!(e.code, crate::error::ErrorCode::Conflict);
    assert!(e.message.contains(&format!("PID {me}")), "{}", e.message);
    assert_eq!(run_row(&c, "r1")["processState"], "running");
    assert!(!orphan_warned(&c, "r1"));

    // 終了処理（shutdown）だけでは手放さない。切替で手放した後は開ける
    c.shutdown();
    assert!(with_wait(short, open).is_err());
    c.release_instance();
    let c2 = open().unwrap();
    assert_eq!(run_row(&c2, "r1")["processState"], "lost");
    c2.shutdown();
}

/// 残ったプロセスが消えたら警告も消える。終了を見届けたrunの警告も消える（DEC-20261129-single-instance-per-data）。
#[test]
fn leftover_warning_clears_when_the_process_is_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let spawn = || {
        let ch = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let pid = ch.id() as i32;
        (ch, crate::adapters::procinfo::identity(pid, pid))
    };
    let (mut ch1, id1) = spawn();
    let (mut ch2, id2) = spawn();
    insert_running(&c, "r1", &id1);
    insert_running(&c, "r2", &id2);
    c.shutdown();
    drop(c);

    let (c, _) = core(&root);
    assert!(orphan_warned(&c, "r1") && orphan_warned(&c, "r2"));
    // 片方だけ終わった：そちらの警告だけ消える
    ch1.kill().unwrap();
    ch1.wait().unwrap();
    c.sweep_gone_leftovers().unwrap();
    assert!(!orphan_warned(&c, "r1"));
    assert!(orphan_warned(&c, "r2"));
    // 終了通知を受けたrunは、プロセスの確認を待たずに消える
    c.handle_run_exit(
        "r2",
        crate::adapters::pty::ExitInfo {
            exit_code: Some(0),
            signal: None,
            stop_requested: false,
            leftover: vec![],
        },
    );
    assert!(!orphan_warned(&c, "r2"));
    let left: i64 =
        c.db.with(|x| {
            Ok(x.query_row(
                "SELECT COUNT(*) FROM run_gauges WHERE kind='orphan'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(left, 0);
    ch2.kill().unwrap();
    ch2.wait().unwrap();
    c.shutdown();
}

/// 端末の ⌥ をメタキーにする（DEC-20261201-terminal-option-as-meta）：既定はオフ。真偽値だけを受ける。
#[test]
fn terminal_option_as_meta_is_off_by_default() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    assert_eq!(c.settings().unwrap()["terminalOptionAsMeta"], false);
    assert!(
        c.update_settings(&json!({ "terminalOptionAsMeta": "yes" }))
            .is_err()
    );
    c.update_settings(&json!({ "terminalOptionAsMeta": true }))
        .unwrap();
    assert_eq!(c.settings().unwrap()["terminalOptionAsMeta"], true);
    c.shutdown();
}

/// どこからでも yoke を呼ぶキー（DEC-20261201-global-hotkey）：既定は使わない。普段のキーを奪うものは保存しない。
#[test]
fn global_hotkey_is_off_by_default_and_everyday_keys_are_not_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    assert_eq!(c.settings().unwrap()["globalHotkey"], "");
    assert!(
        c.update_settings(&json!({ "globalHotkey": "Cmd+KeyC" }))
            .is_err()
    );
    assert_eq!(c.settings().unwrap()["globalHotkey"], "");
    c.update_settings(&json!({ "globalHotkey": "Alt+Space" }))
        .unwrap();
    assert_eq!(c.settings().unwrap()["globalHotkey"], "Alt+Space");
    c.update_settings(&json!({ "globalHotkey": "" })).unwrap();
    assert_eq!(c.settings().unwrap()["globalHotkey"], "");
    c.shutdown();
}

/// 途切れたセッションの一括再開（DEC-20261201-resume-interrupted-sessions）：終了・クラッシュで止まったものだけを、前回と同じ作業フォルダで再開する。
#[test]
fn interrupted_sessions_are_listed_after_quit_or_crash_and_resumed_together() {
    use crate::adapters::pty::StopMode;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let task = |c: &Core, title: &str| {
        c.task_create(&pid, title, "").unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let launch = |c: &Core, tid: &str, extra: Value| {
        let mut req = json!({ "taskId": tid, "adapter": "claude_code" });
        for (k, v) in extra.as_object().unwrap() {
            req[k] = v.clone();
        }
        let pv = c.session_plan_launch(&req).unwrap();
        c.session_launch(&crate::util::new_id("t"), pv["planId"].as_str().unwrap())
            .unwrap()["runId"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let ready = |c: &Core, run: &str| {
        assert!(wait_until(15, || run_row(c, run)["activityState"]
            == "response_finished"));
    };
    // worktree で動いていたもの／ユーザーが停止したもの／会話のIDがまだないもの／権限を緩める引数があるもの
    let wt = c.worktree_plan(&pid, "wt-a", "feat/a", None).unwrap();
    let wt = c.worktree_create(wt["planId"].as_str().unwrap()).unwrap();
    let a = launch(
        &c,
        &task(&c, "A"),
        json!({ "workspace": { "kind": "worktree", "id": wt["id"] } }),
    );
    let b = launch(&c, &task(&c, "B"), json!({}));
    let no_id = launch(&c, &task(&c, "IDなし"), json!({}));
    let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "extraArgv": ["--dangerously-skip-permissions"], "knowledgeIds": [], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" }
    }))
    .unwrap();
    let prof = c.profile_save(None, "緩い", &cfg, None).unwrap();
    let loose = launch(
        &c,
        &task(&c, "緩い"),
        json!({ "profileId": prof["id"], "adapter": null }),
    );
    for r in [&a, &b, &no_id, &loose] {
        ready(&c, r);
    }
    c.db.with(|x| {
        x.execute(
            "UPDATE sessions SET native_session_id=NULL WHERE id=(SELECT session_id FROM runs WHERE id=?1)",
            [&no_id],
        )?;
        Ok(())
    })
    .unwrap();
    c.session_stop(&b, StopMode::Graceful).unwrap();
    assert!(wait_until(15, || run_row(&c, &b)["processState"] == "exited"));
    assert!(
        c.interrupted_list().unwrap().is_empty(),
        "動いている間は出さない"
    );

    // ⌘Q
    c.stop_all_for_quit(Duration::from_secs(10));
    assert!(wait_until(15, || run_row(&c, &a)["processState"] == "exited"));
    c.shutdown();
    drop(c);
    let (c, _) = core(&root);
    let list = c.interrupted_list().unwrap();
    let by_label = |l: &str| list.iter().find(|r| r["label"] == l).cloned();
    assert_eq!(list.len(), 3, "{list:?}");
    assert!(by_label("B").is_none(), "ユーザーが停止したものは出さない");
    let ra = by_label("A").unwrap();
    assert_eq!(
        (ra["by"].as_str(), ra["resumable"].as_bool()),
        (Some("quit"), Some(true))
    );
    assert!(ra.get("processIdentity").is_none(), "内部の値は返さない");
    assert_eq!(by_label("IDなし").unwrap()["resumable"], false);

    // まとめて再開：同じセッション・同じ作業フォルダ。確認が要るものは起動しない
    let (code, shown) = cli(&c, None, &["session", "interrupted"]);
    assert_eq!((code, shown["data"].as_array().unwrap().len()), (0, 3));
    let (code, r) = cli(&c, None, &["session", "resume", "--interrupted"]);
    assert_eq!(code, 0, "{r}");
    let resumed = r["data"]["resumed"].as_array().unwrap().clone();
    let skipped = r["data"]["skipped"].as_array().unwrap().clone();
    assert_eq!(resumed.len(), 1, "{r}");
    assert_eq!(resumed[0]["oldRunId"], a.as_str());
    assert_eq!(skipped.len(), 2, "{r}");
    assert!(
        skipped
            .iter()
            .all(|s| s["reason"].as_str().is_some_and(|x| !x.is_empty()))
    );
    let a2 = resumed[0]["runId"].as_str().unwrap().to_string();
    assert_eq!(run_row(&c, &a2)["cwd"], run_row(&c, &a)["cwd"]);
    assert_eq!(run_row(&c, &a2)["sessionId"], run_row(&c, &a)["sessionId"]);
    assert_eq!(run_row(&c, &a2)["worktreeId"], wt["id"]);
    assert!(
        c.session_list(&json!({ "runId": loose })).unwrap()[0]["processState"] == "exited",
        "権限の注意があるものは起動しない"
    );
    assert!(
        c.interrupted_list()
            .unwrap()
            .iter()
            .all(|r| r["label"] != "A"),
        "再開したものは一覧から外れる"
    );
    // 指定したものだけ。もう一度押しても増えない
    let again = c
        .interrupted_resume(Some(std::slice::from_ref(&a)))
        .unwrap();
    assert_eq!(again, json!({ "resumed": [], "skipped": [] }));

    // クラッシュ：プロセスが残っている間は、同じ会話を二重に開かない
    ready(&c, &a2);
    let old = c.clone();
    c.shutdown();
    // クラッシュでは OS がロックを外す（DEC-20261129-single-instance-per-data）
    old.release_instance();
    let (c, _) = core(&root);
    let lost = c
        .interrupted_list()
        .unwrap()
        .into_iter()
        .find(|r| r["runId"] == a2.as_str())
        .unwrap();
    assert_eq!(
        (lost["by"].as_str(), lost["resumable"].as_bool()),
        (Some("lost"), Some(false))
    );
    old.supervisor.stop(&a2, StopMode::Force).unwrap();
    assert!(wait_until(15, || c
        .interrupted_list()
        .unwrap()
        .iter()
        .any(|r| r["runId"] == a2.as_str() && r["resumable"] == true)));

    // 消す：一覧から外れるだけで、セッションは残る
    c.interrupted_dismiss().unwrap();
    assert!(c.interrupted_list().unwrap().is_empty());
    let sid = run_row(&c, &a2)["sessionId"].as_str().unwrap().to_string();
    let (code, r) = cli(&c, None, &["session", "resume", &sid]);
    assert_eq!(code, 0, "{r}");
    let a3 = r["data"]["runId"].as_str().unwrap();
    assert_eq!(
        run_row(&c, a3)["cwd"],
        run_row(&c, &a)["cwd"],
        "1つずつの再開も前回の作業フォルダで"
    );
    c.session_stop(a3, StopMode::Force).unwrap();
    c.shutdown();
}

/// 次の指示の候補（DEC-20261202-next-prompt-suggestion）：既定はオフで生成しない。出ている候補は新しい指示の送信で捨てる
#[test]
fn prompt_suggestions_are_off_by_default_and_cleared_on_new_prompt() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let s = c.settings().unwrap();
    assert_eq!(s["promptSuggestEnabled"], false);
    assert_eq!(s["promptSuggestModel"], "haiku");
    // オフのときは生成しない（生成中の印も残さない）
    c.suggest_after_response("run1", "t1");
    assert_eq!(
        c.prompt_suggestion_get("run1").unwrap()["text"],
        Value::Null
    );
    assert!(c.suggestions.lock().is_empty());
    // 候補があれば返し、同じrunの送信で消える
    c.suggestions.lock().insert(
        "run1".into(),
        super::suggest::Suggestion {
            turn_key: "t1".into(),
            text: Some("テストを実行して".into()),
        },
    );
    let g = c.prompt_suggestion_get("run1").unwrap();
    assert_eq!(g["text"], "テストを実行して");
    assert_eq!(g["turnKey"], "t1");
    // 生成中（text=None）は見せない
    c.suggestions.lock().insert(
        "run2".into(),
        super::suggest::Suggestion {
            turn_key: "t2".into(),
            text: None,
        },
    );
    assert_eq!(
        c.prompt_suggestion_get("run2").unwrap()["text"],
        Value::Null
    );
    c.suggestion_clear("run1");
    assert_eq!(
        c.prompt_suggestion_get("run1").unwrap()["text"],
        Value::Null
    );
}
