use super::*;

/// プレイブック（DEC-20261216-playbooks）：作成・保存の版・アーカイブ、タスクへの写し、計画の雛形に段、段のスキルをセッションに足す
#[test]
fn playbooks_copy_into_tasks_seed_plans_and_add_skills() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let n = std::process::id();
    let skill_name = format!("pb-debug-{n}");
    let skill = c.skill_create(&skill_name, "原因を探す", "手順").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let value = |text: &str| {
        json!({
            "name": "自前の型", "useWhen": "再現できる不具合を直すとき", "request": "直す不具合：",
            "steps": [
                { "text": text, "doneWhen": "失敗するテストがある" },
                { "text": "根本原因を直す", "skillId": skill },
            ],
            "doneWhen": "テストが通る",
        })
    };
    // 検証：段なし・ないスキル・ないエージェントは保存しない
    assert!(
        c.playbook_create(&json!({ "name": "x", "steps": [] }))
            .is_err()
    );
    assert!(
        c.playbook_create(
            &json!({ "name": "x", "steps": [{ "text": "a", "skillId": "skl_none" }] })
        )
        .is_err()
    );
    assert!(
        c.playbook_create(
            &json!({ "name": "x", "steps": [{ "text": "a" }], "profileId": "prf_none" })
        )
        .is_err()
    );
    let b = c.playbook_create(&value("再現する")).unwrap();
    let bid = b["id"].as_str().unwrap().to_string();
    assert_eq!(b["revision"], 1);
    assert_eq!(b["stepCount"], 2);
    assert_eq!(b["steps"][1]["skill"], skill_name.as_str(), "{b}");
    assert_eq!(
        c.playbook_list(&json!({ "q": "再現できる" }))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(c.playbook_list(&json!({ "q": "無関係" })).unwrap().len(), 0);
    // 版が違えば CONFLICT
    let e = c
        .playbook_save(&bid, &value("再現手順を書く"), 9)
        .unwrap_err();
    assert_eq!(e.code, crate::error::ErrorCode::Conflict);
    assert_eq!(
        c.playbook_save(&bid, &value("再現手順を書く"), 1).unwrap()["revision"],
        2
    );
    assert_eq!(c.resolve_playbook("自前の型").unwrap(), bid);

    // タスクへ写す。後でプレイブックを直しても、写したものは変わらない
    let units_root = tmp.path().join("units");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let label = c.project_repos(&pid).unwrap()[0]["repo"]
        .as_str()
        .unwrap()
        .to_string();
    let plan = c
        .unit_plan(&pid, &json!({ "slug": "pb-work", "repos": [{ "repo": label }], "branch": "fix/pb", "goal": "直す", "focus": "直す", "fetch": false }))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    let uid = c.unit_create(plan["planId"].as_str().unwrap()).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = c
        .task_create(&pid, "ログインを直す", "ログインが切れる")
        .unwrap();
    let tid = t["id"].as_str().unwrap().to_string();
    let t = c
        .task_update(
            &tid,
            t["revision"].as_i64().unwrap(),
            &json!({ "playbookId": bid }),
        )
        .unwrap();
    assert_eq!(t["playbook"]["revision"], 2, "{t}");
    assert_eq!(t["playbook"]["steps"][0]["text"], "再現手順を書く");
    c.playbook_save(&bid, &value("別の段"), 2).unwrap();
    assert_eq!(
        c.task_get(&tid).unwrap()["playbook"]["steps"][0]["text"],
        "再現手順を書く"
    );
    assert_eq!(c.playbook_get(&bid).unwrap()["taskCount"], 1);

    // 起動：計画の雛形の Next に段、Done when に全体の終わりの条件。段のスキルはエージェントなしでも読み込む
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "unit", "id": uid } }))
        .unwrap();
    let run = c
        .session_launch("req-pb-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let (o2, c2, r2) = (out.clone(), c.clone(), run.clone());
    c.supervisor.attach(
        &run,
        Box::new(move |_, b| {
            o2.lock().extend_from_slice(b);
            c2.supervisor.ack(&r2, b.len());
            true
        }),
    );
    assert!(
        wait_until(15, || text(&out).contains("PLUGIN_SKILLS[")),
        "{}",
        text(&out)
    );
    assert!(text(&out).contains(&skill_name), "{}", text(&out));
    let plan_file = units_root
        .join("pb-work")
        .join(crate::domain::work_plan::file_rel(&tid));
    let md = std::fs::read_to_string(&plan_file).unwrap();
    assert!(md.contains("- [ ] 再現手順を書く"), "{md}");
    assert!(md.contains(&skill_name), "{md}");
    assert!(md.contains("## Done when\n\nテストが通る"), "{md}");
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(g["plan"]["next"].as_array().unwrap().len(), 2, "{g}");
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));

    // アーカイブしたものは写せない。null で外す
    c.playbook_archive(&bid, 3, true).unwrap();
    assert!(
        c.playbook_list(&json!({}))
            .unwrap()
            .iter()
            .all(|b| b["id"] != json!(bid))
    );
    let t = c.task_get(&tid).unwrap();
    assert!(
        c.task_update(
            &tid,
            t["revision"].as_i64().unwrap(),
            &json!({ "playbookId": bid })
        )
        .is_err()
    );
    let t = c
        .task_update(
            &tid,
            t["revision"].as_i64().unwrap(),
            &json!({ "playbookId": null }),
        )
        .unwrap();
    assert_eq!(t["playbook"], Value::Null);
}

/// 最初から入っているプレイブック（DEC-20261219-default-playbooks）：選んで始められる。直した・アーカイブしたものは開き直しても戻らない
#[test]
fn default_playbooks_are_present_and_keep_user_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let list = |c: &Core, archived: bool| {
        c.playbook_list(&json!({ "includeArchived": archived }))
            .unwrap()
    };
    let first = list(&c, false);
    assert_eq!(first.len(), 6);
    assert!(first.iter().all(|b| b["revision"] == 1));

    // タスクに選べる
    let pid = c.project_register(&repo(tmp.path())).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = c.task_create(&pid, "t", "").unwrap();
    let t = c
        .task_update(
            t["id"].as_str().unwrap(),
            t["revision"].as_i64().unwrap(),
            &json!({ "playbookId": "pbk_default_bugfix" }),
        )
        .unwrap();
    assert_eq!(t["playbook"]["steps"].as_array().unwrap().len(), 5);

    // 直す・アーカイブする。1つは前の版のyokeが入れた古い文のまま（版1）にする
    c.playbook_save(
        "pbk_default_bugfix",
        &json!({ "name": "直した型", "steps": [{ "text": "直した段" }] }),
        1,
    )
    .unwrap();
    c.playbook_archive("pbk_default_prototype", 1, true)
        .unwrap();
    c.db.with(|d| {
        Ok(d.execute(
            "UPDATE playbooks SET name='old' WHERE id='pbk_default_refactor'",
            [],
        )?)
    })
    .unwrap();
    c.shutdown();
    drop(c);

    let (c, _) = core(&root);
    assert_eq!(list(&c, false).len(), 5);
    assert_eq!(list(&c, true).len(), 6, "増えない");
    let b = c.playbook_get("pbk_default_bugfix").unwrap();
    assert_eq!(b["name"], "直した型");
    assert_eq!(b["steps"].as_array().unwrap().len(), 1);
    let r = c.playbook_get("pbk_default_refactor").unwrap();
    assert_ne!(r["name"], "old", "直していないものは今の文に合わせる");
    assert_eq!(r["revision"], 1);

    // 言語：直していないものだけ変わり、中身が同じなら書かない
    yoke_i18n::with_lang(yoke_i18n::Lang::En, || c.sync_default_playbooks()).unwrap();
    let name = |id: &str| c.playbook_get(id).unwrap()["name"].clone();
    assert_eq!(name("pbk_default_refactor"), "Refactoring");
    assert_eq!(name("pbk_default_bugfix"), "直した型");
    let before = c.playbook_get("pbk_default_refactor").unwrap()["updatedAt"].clone();
    yoke_i18n::with_lang(yoke_i18n::Lang::En, || c.sync_default_playbooks()).unwrap();
    assert_eq!(
        c.playbook_get("pbk_default_refactor").unwrap()["updatedAt"],
        before
    );
    c.shutdown();
}
