use super::*;

/// タスクのアーカイブ（DEC-20261127-archive-instead-of-status）：確認待ちの判定、一覧・セッションからの除外、ステータス変更の拒否、起動で戻る。
#[test]
fn task_archive_hides_task_and_relaunch_restores() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "アーカイブ", "依頼").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let ids = |f: Value| -> Vec<String> {
        c.task_list(&f)
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_string())
            .collect()
    };
    // セッションがないうちは確認待ちではない
    assert!(ids(json!({ "projectId": pid, "awaiting": true })).is_empty());
    let launch = |req: &str| -> String {
        let p = c
            .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }))
            .unwrap();
        c.session_launch(req, p["planId"].as_str().unwrap())
            .unwrap()["runId"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let run = launch("req-archive-1");
    let out = capture(&c, &run);
    assert!(wait_until(15, || text(&out).contains("WAITING_FOR_APPROVAL")));
    c.session_input(&run, b"y\r").unwrap();
    assert!(wait_until(15, || text(&out).contains("RESPONSE_DONE")));
    c.session_input(&run, b"\r").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    // AIの作業が止まった（終了した）タスクは確認待ち
    assert_eq!(
        ids(json!({ "projectId": pid, "awaiting": true })),
        vec![tid.clone()]
    );
    assert_eq!(c.project_list(false).unwrap()[0]["reviewTasks"], 1);
    // CLI で絞ると、その CLI で起動したことのあるタスクだけ。件数カードも同じ（DEC-20261213-dashboard-filters）
    assert_eq!(
        ids(json!({ "projectId": pid, "awaiting": true, "adapter": "claude_code" })),
        vec![tid.clone()]
    );
    assert!(ids(json!({ "projectId": pid, "awaiting": true, "adapter": "codex" })).is_empty());
    let review_kpi = |adapter: &str| {
        c.dashboard_query(&json!({ "filters": { "projectId": pid, "adapter": adapter } }))
            .unwrap()["kpis"]["reviewTasks"]["value"]
            .clone()
    };
    assert_eq!(review_kpi("claude_code"), json!(1.0));
    assert_eq!(review_kpi("codex"), json!(0.0));

    let rev = c.task_get(&tid).unwrap()["revision"].as_i64().unwrap();
    // ステータスは廃止した
    assert_eq!(
        c.task_update(&tid, rev, &json!({ "status": "closed" }))
            .unwrap_err()
            .code,
        ErrorCode::Validation
    );
    let t = c
        .task_update(&tid, rev, &json!({ "archived": true }))
        .unwrap();
    assert!(t["archivedAt"].is_string());
    assert!(ids(json!({ "projectId": pid })).is_empty());
    assert_eq!(
        ids(json!({ "projectId": pid, "archived": true })),
        vec![tid.clone()]
    );
    assert_eq!(
        ids(json!({ "projectId": pid, "archived": "all" })),
        vec![tid.clone()]
    );
    assert!(ids(json!({ "projectId": pid, "awaiting": true })).is_empty());
    assert_eq!(c.project_list(false).unwrap()[0]["openTasks"], 0);
    let sessions = |hide: bool| {
        c.session_list(&json!({ "projectId": pid, "hideArchived": hide }))
            .unwrap()
            .len()
    };
    assert_eq!(sessions(false), 1);
    assert_eq!(sessions(true), 0);
    // 同じ状態への変更は日時を変えない
    let at = t["archivedAt"].clone();
    let t = c
        .task_update(
            &tid,
            t["revision"].as_i64().unwrap(),
            &json!({ "archived": true }),
        )
        .unwrap();
    assert_eq!(t["archivedAt"], at);

    // アーカイブしたタスクで起動すると戻る
    let run2 = launch("req-archive-2");
    assert!(c.task_get(&tid).unwrap()["archivedAt"].is_null());
    assert_eq!(sessions(true), 2);
    c.session_stop(&run2, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run2)["processState"] != "running"));
    c.shutdown();
}

/// 課題の写し（DEC-20261127-start-from-issue/DEC-20261129-ai-entry-and-library）：作業フォルダの config/docs/ に書き、毎回渡るルールに載せる。
/// 同じ課題は増やさない。読めない課題は注意にして止めない（通信はしない）。
#[test]
fn issue_docs_are_written_to_unit_once_and_unreadable_issues_only_warn() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let p = c.project_register(&repo).unwrap();
    let pid = p["id"].as_str().unwrap().to_string();
    let src = c.ai_work_sources().unwrap();
    assert_eq!(src["demo"], false);
    assert!(src.get("claude").is_none(), "AIの下書きは持たない");
    let label = c.project_repos(&pid).unwrap()[0]["repo"]
        .as_str()
        .unwrap()
        .to_string();
    let units_root = tmp.path().join("units");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let plan = c
        .unit_plan(&pid, &json!({ "slug": "ai-login", "repos": [{ "repo": label }], "branch": "fix/login-session", "goal": "ログインを直す", "focus": "ログイン修正", "fetch": false }))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    let unit = c.unit_create(plan["planId"].as_str().unwrap()).unwrap();
    let uid = unit["id"].as_str().unwrap().to_string();
    let files = vec![(
        "issue-WEB-12.md".to_string(),
        "# WEB-12 ログイン\n".to_string(),
    )];
    let att = c.write_issue_docs(&uid, &files).unwrap();
    assert_eq!(
        att["copied"],
        json!(["config/docs/issue-WEB-12.md"]),
        "{att}"
    );
    let root = units_root.join("ai-login");
    assert_eq!(
        std::fs::read_to_string(root.join("config/docs/issue-WEB-12.md")).unwrap(),
        "# WEB-12 ログイン\n"
    );
    let rule =
        std::fs::read_to_string(root.join("config/.cursor/rules/workspace/ai-login.mdc")).unwrap();
    assert!(rule.contains("config/docs/issue-WEB-12.md"), "{rule}");
    // 共有する作業フォルダに2つ目の写しを作らない
    let again = c.write_issue_docs(&uid, &files).unwrap();
    assert_eq!(again["copied"], json!([]));
    assert!(!root.join("config/docs/issue-WEB-12-2.md").exists());
    // 特定できない #番号・読めない参照は注意だけ
    let r = c
        .unit_attach_issues(&pid, &uid, &["#3".into(), "hello".into()])
        .unwrap();
    let w = r["warnings"].as_array().unwrap();
    assert_eq!(w.len(), 2, "{r}");
    assert!(
        w[0].as_str()
            .unwrap()
            .contains("#3 のリポジトリを特定できません"),
        "{r}"
    );
    assert!(w[1].as_str().unwrap().contains("課題 hello の写し"), "{r}");
    c.shutdown();
}

/// 配色・透過・タイトルバーの設定（DEC-20261127-light-and-system-theme・DEC-20261128-color-themes-and-transparency・DEC-20261128-hide-window-buttons）。使わなくなった設定が残っていても保存できる（DEC-20261129-ai-entry-and-library）
#[test]
fn appearance_settings_are_validated() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    // 配色（DEC-20261127-light-and-system-theme）：既定はシステムに合わせる。決まった値だけ
    assert_eq!(c.settings().unwrap()["theme"], "system");
    assert!(c.update_settings(&json!({ "theme": "blue" })).is_err());
    c.update_settings(&json!({ "theme": "light" })).unwrap();
    assert_eq!(c.settings().unwrap()["theme"], "light");
    // デザインと背景透過（DEC-20261128-color-themes-and-transparency）：既定はIcebergで透過なし。配色は palettes.json にあるものだけ、不透明度は0.3〜1
    let s = c.settings().unwrap();
    assert_eq!(s["palette"], "iceberg");
    assert_eq!(s["windowTransparent"], false);
    assert_eq!(s["windowBlur"], true);
    // タイトルバー（DEC-20261128-hide-window-buttons）：既定で隠す。真偽値だけ受け付ける
    assert_eq!(s["windowTitleBarHidden"], true);
    assert!(
        c.update_settings(&json!({ "windowTitleBarHidden": "no" }))
            .is_err()
    );
    c.update_settings(&json!({ "windowTitleBarHidden": false }))
        .unwrap();
    assert_eq!(c.settings().unwrap()["windowTitleBarHidden"], false);
    assert!(c.update_settings(&json!({ "palette": "nope" })).is_err());
    assert!(c.update_settings(&json!({ "palette": 1 })).is_err());
    assert!(c.update_settings(&json!({ "windowOpacity": 0.1 })).is_err());
    assert!(
        c.update_settings(&json!({ "windowTransparent": "yes" }))
            .is_err()
    );
    c.update_settings(
        &json!({ "palette": "gruvbox", "windowTransparent": true, "windowOpacity": 0.6 }),
    )
    .unwrap();
    let s = c.settings().unwrap();
    assert_eq!(s["palette"], "gruvbox");
    assert_eq!(s["windowOpacity"], 0.6);
    let look = crate::domain::appearance::window_look(&s, true);
    assert_eq!(look.background, (0xfb, 0xf1, 0xc7, 0));
    assert!(look.blur);
    c.update_settings(&json!({ "aiDraftModel": "haiku" }))
        .unwrap();
    assert!(
        c.update_settings(&json!({ "aiDraftModel": "a b" }))
            .is_err()
    );
    c.shutdown();
}

/// タスクの起動の設定（DEC-20261205-task-agent-model-mode）：保存したエージェント・モデル・権限モードを、そのタスクの起動に使う。
/// 起動時の指定が先、null で既定に戻る、確認を省くモードは保存できない。
#[test]
fn task_launch_settings_apply_to_launches() {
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
        "adapter": "claude_code", "model": "fable", "extraArgv": [], "knowledgeIds": [], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
    }))
    .unwrap();
    let prof = c.profile_save(None, "レビュー係", &cfg, None).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let set = |launch: Value| {
        let rev = c.task_get(&tid).unwrap()["revision"].as_i64().unwrap();
        c.task_update(&tid, rev, &json!({ "launch": launch }))
    };
    let t = set(json!({ "profileId": prof, "model": "opus", "permissionMode": "plan" })).unwrap();
    assert_eq!(
        t["launch"],
        json!({ "profileId": prof, "model": "opus", "permissionMode": "plan" })
    );
    let listed = c.task_list(&json!({ "projectId": pid })).unwrap();
    assert_eq!(listed[0]["launch"]["model"], "opus");
    let plan = |req: Value| c.session_plan_launch(&req).unwrap();
    // 指定がなければタスクのエージェント・モデル・モード
    let p = plan(json!({ "taskId": tid }));
    assert_eq!(p["profileName"], "レビュー係");
    assert_eq!(
        (p["model"].clone(), p["modelSource"].clone()),
        (json!("opus"), json!("task"))
    );
    assert_eq!(p["permissionMode"], "plan");
    let argv = p["argvPublic"].to_string();
    assert!(argv.contains("\"--permission-mode\",\"plan\""), "{argv}");
    assert!(
        p["profileIssues"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["severity"] != "warning"),
        "plan は注意なし（CLIのヘルプにあるフラグ）: {}",
        p["profileIssues"]
    );
    // 起動時の指定が先。エージェントを外しても、タスクのモデルは使う
    let p = plan(json!({ "taskId": tid, "model": "sonnet", "permissionMode": "acceptEdits" }));
    assert_eq!(
        (
            p["model"].clone(),
            p["modelSource"].clone(),
            p["permissionMode"].clone()
        ),
        (json!("sonnet"), json!("request"), json!("acceptEdits"))
    );
    let p = plan(json!({ "taskId": tid, "profileId": null }));
    assert!(p["profileName"].is_null());
    assert_eq!(p["modelSource"], "task");
    // effort（DEC-20261218-reasoning-effort）：タスクの値を --effort で渡す。起動時の指定が先。不正な値は保存できない
    set(json!({ "effort": "high" })).unwrap();
    let p = plan(json!({ "taskId": tid }));
    assert_eq!(p["effort"], "high");
    assert!(
        p["argvPublic"]
            .to_string()
            .contains("\"--effort\",\"high\""),
        "{}",
        p["argvPublic"]
    );
    let p = plan(json!({ "taskId": tid, "effort": "max" }));
    assert_eq!(p["effort"], "max");
    assert!(set(json!({ "effort": "huge" })).is_err());
    // auto は権限を緩める注意（DEC-20261129-confirm-agent-rule-changes）。タスクで選んだものは出どころ task（「開始」は確認を挟まない。DEC-20261218-auto-mode-without-confirm）
    set(json!({ "permissionMode": "auto" })).unwrap();
    let p = plan(json!({ "taskId": tid }));
    assert!(
        p["profileIssues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["severity"] == "warning"
                && i["category"] == "permission"
                && i["origin"] == "task"),
        "{}",
        p["profileIssues"]
    );
    // 起動時の指定（yoke-cli の --mode など）は出どころを付けない（確認を挟む）
    let p = plan(json!({ "taskId": tid, "permissionMode": "auto" }));
    assert!(
        p["profileIssues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["severity"] == "warning"
                && i["category"] == "permission"
                && i.get("origin").is_none()),
        "{}",
        p["profileIssues"]
    );
    // 確認を省くモード・不正な値は保存できない。null で既定に戻る
    assert!(set(json!({ "permissionMode": "bypassPermissions" })).is_err());
    assert!(set(json!({ "model": "bad model!" })).is_err());
    assert!(set(json!({ "profileId": "prf_none" })).is_err());
    assert_eq!(set(Value::Null).unwrap()["launch"], json!({}));
    let p = plan(json!({ "taskId": tid }));
    assert_eq!(
        (p["modelSource"].clone(), p["permissionMode"].clone()),
        (json!("default"), Value::Null)
    );
    assert!(!p["argvPublic"].to_string().contains("--permission-mode"));
    // yoke-cli：指定した項目だけ変える（エージェントは名前で）。起動の計画でも指定できる
    let rev = c.task_get(&tid).unwrap()["revision"].to_string();
    let (code, v) = cli(
        &c,
        None,
        &[
            "task",
            "update",
            &tid,
            "--expected-revision",
            &rev,
            "--agent",
            "レビュー係",
            "--mode",
            "plan",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let rev = c.task_get(&tid).unwrap()["revision"].to_string();
    let (code, v) = cli(
        &c,
        None,
        &[
            "task",
            "update",
            &tid,
            "--expected-revision",
            &rev,
            "--model",
            "opus",
        ],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        c.task_get(&tid).unwrap()["launch"],
        json!({ "profileId": prof, "model": "opus", "permissionMode": "plan" })
    );
    let (code, v) = cli(
        &c,
        None,
        &["session", "plan", "--task", &tid, "--mode", "acceptEdits"],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        (
            v["data"]["permissionMode"].clone(),
            v["data"]["modelSource"].clone()
        ),
        (json!("acceptEdits"), json!("task")),
        "{v}"
    );
    let rev = c.task_get(&tid).unwrap()["revision"].to_string();
    let (code, _) = cli(
        &c,
        None,
        &[
            "task",
            "update",
            &tid,
            "--expected-revision",
            &rev,
            "--agent",
            "",
            "--model",
            "",
            "--mode",
            "",
        ],
    );
    assert_eq!(code, 0);
    assert_eq!(c.task_get(&tid).unwrap()["launch"], json!({}));
    c.shutdown();
}

/// タスクのお気に入り（DEC-20261205-favorite-tasks）：版を上げずに付け外しでき、サイドメニュー用にお気に入りのタスクのセッションだけを取れる。
/// アーカイブしたタスクは出さない。yoke-cli からも付け外しできる。
#[test]
fn task_favorites_filter_sessions_without_bumping_revision() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let mut runs = vec![];
    let mut tids = vec![];
    for title in ["star", "plain"] {
        let tid = c.task_create(&pid, title, "").unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let p = c
            .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code" }))
            .unwrap();
        let l = c
            .session_launch(&format!("req-fav-{title}"), p["planId"].as_str().unwrap())
            .unwrap();
        runs.push(l["runId"].as_str().unwrap().to_string());
        tids.push(tid);
    }
    let rev = c.task_get(&tids[0]).unwrap()["revision"].clone();
    let t = c.task_set_favorite(&tids[0], true).unwrap();
    assert!(t["favoriteAt"].is_string());
    assert_eq!(t["revision"], rev, "版は上げない");
    let fav = |c: &Core| {
        c.session_list(&json!({ "favoriteOnly": true, "hideArchived": true }))
            .unwrap()
            .iter()
            .map(|r| r["taskTitle"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(fav(&c), ["star"]);
    assert!(run_row(&c, &runs[0])["taskFavoriteAt"].is_string());
    assert!(run_row(&c, &runs[1])["taskFavoriteAt"].is_null());
    // アーカイブしたタスクは出さない
    let rev = c.task_get(&tids[0]).unwrap()["revision"].as_i64().unwrap();
    c.task_update(&tids[0], rev, &json!({ "archived": true }))
        .unwrap();
    assert!(fav(&c).is_empty());
    // yoke-cli で外す・付ける
    let (code, v) = cli(&c, None, &["task", "favorite", &tids[1]]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(fav(&c), ["plain"]);
    let (code, v) = cli(&c, None, &["task", "favorite", &tids[1], "--off"]);
    assert_eq!(code, 0, "{v}");
    assert!(fav(&c).is_empty());
    assert!(c.task_set_favorite("tsk_none", true).is_err());
    for r in &runs {
        let _ = c.session_stop(r, crate::adapters::pty::StopMode::Force);
    }
    c.shutdown();
}

/// ダッシュボードの「対応待ち」は、件数と一覧を同じ対象（開いている承認・入力）・同じ絞り込みで出す（DEC-20261212-dashboard-waiting-consistency）。
#[test]
fn dashboard_attention_count_matches_list() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let mut tasks = vec![];
    for name in ["p1", "p2"] {
        let dir = tmp.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let pid = c.project_register(&dir).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let tid = c.task_create(&pid, "t", "").unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        tasks.push((pid, tid));
    }
    c.db.with(|x| {
        for (i, (adapter, (_, tid))) in [("claude_code", &tasks[0]), ("codex", &tasks[1])]
            .into_iter()
            .enumerate()
        {
            x.execute("INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, created_at) VALUES(?1,?2,?3,'{}','t')", rusqlite::params![format!("s{i}"), tid, adapter])?;
            x.execute(
                "INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json)
                 VALUES(?1,?2,?3,'/x','/x','running','t','{}')",
                rusqlite::params![format!("r{i}"), format!("s{i}"), adapter],
            )?;
        }
        // r0（p1・Claude Code）：承認・エラー・消した承認。r1（p2・Codex）：入力・レビュー
        for (id, run, kind, state) in [
            ("a1", "r0", "approval", "open"),
            ("a2", "r0", "error", "open"),
            ("a3", "r0", "approval", "dismissed"),
            ("a4", "r1", "input", "open"),
            ("a5", "r1", "review", "open"),
        ] {
            x.execute(
                "INSERT INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,?1,?3,?4,'',?5)",
                rusqlite::params![id, run, kind, state, crate::util::now_str()],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let check = |filters: Value, want: &[&str]| {
        let d = c.dashboard_query(&json!({ "filters": filters })).unwrap();
        let mut ids: Vec<&str> = d["attention"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["id"].as_str().unwrap())
            .collect();
        ids.sort();
        assert_eq!(ids, want, "{filters}");
        assert_eq!(
            d["kpis"]["attention"]["value"],
            want.len() as f64,
            "{filters}"
        );
    };
    check(json!({}), &["a1", "a4"]);
    check(json!({ "projectId": tasks[0].0 }), &["a1"]);
    check(json!({ "projectId": tasks[1].0 }), &["a4"]);
    check(json!({ "adapter": "codex" }), &["a4"]);
    check(json!({ "projectId": tasks[0].0, "adapter": "codex" }), &[]);
    // ダッシュボードが除外するエラー・レビューも、セッションの対応一覧には残る。
    let all = c.attention_list(false).unwrap();
    for id in ["a2", "a5"] {
        assert!(all.iter().any(|a| a["id"] == id));
    }
    c.shutdown();
}
