use super::*;

/// DEC-20261127-second-task-same-branch：同じブランチで2つ目のタスクを作るときは、既存の作業フォルダを共有する。
#[test]
fn same_branch_shares_existing_workspace_unit() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let units_root = tmp.path().join("worktrees");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let (root, _, _) = repo_container(tmp.path());
    let pid = c.project_register(&root).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let pm = "careercloud/careercloudproductionmaster";
    let ut = "careercloud/careercloud-unittest";
    let batch = "careercloud/careercloud-batch";
    let req = |slug: &str, branch: &str, repos: &[&str], auto: bool| {
        json!({
            "slug": slug, "branch": branch, "fetch": false, "autoSlug": auto, "allowShare": true,
            "repos": repos.iter().map(|r| json!({ "repo": r })).collect::<Vec<_>>(),
        })
    };

    // 1つ目：2リポジトリで fix/share を新しく作る
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share", &[pm, ut], true))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert!(plan["sharedUnit"].is_null());
    let uid = c.unit_create(plan["planId"].as_str().unwrap()).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // 同じブランチ・同じリポジトリ → 既存の作業フォルダを使う（作業フォルダは作らない）
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share", &[pm, ut], true))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert!(plan["planId"].is_null());
    assert_eq!(plan["sharedUnit"]["id"], uid.as_str());
    assert_eq!(plan["sharedUnit"]["slug"], "fix-share");
    assert_eq!(plan["repos"][0]["mode"], "shared");
    assert_eq!(plan["warnings"], json!([]));
    // 共有を求めない要求（作業フォルダを作成するダイアログ）は、これまでどおり止める
    let mut no_share = req("fix-share", "fix/share", &[pm, ut], true);
    no_share["allowShare"] = json!(false);
    let plan = c.unit_plan(&pid, &no_share).unwrap();
    assert!(plan["sharedUnit"].is_null());
    assert_eq!(plan["ok"], false);
    // 作業フォルダにあるリポジトリの一部だけでも共有する。手で付けた作業フォルダ名は使わない
    let plan = c
        .unit_plan(&pid, &req("other-name", "fix/share", &[ut], false))
        .unwrap();
    assert_eq!(plan["sharedUnit"]["id"], uid.as_str());
    // 作業フォルダにないリポジトリを含む → 共有できない。どの作業フォルダで開いているかを示す
    let plan = c
        .unit_plan(&pid, &req("x-share", "fix/share", &[pm, batch], true))
        .unwrap();
    assert!(plan["sharedUnit"].is_null());
    assert_eq!(plan["ok"], false);
    let pm_row = plan["repos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["repo"] == pm)
        .unwrap();
    assert!(
        pm_row["problem"]
            .as_str()
            .unwrap()
            .contains("作業フォルダ「fix-share」"),
        "{plan}"
    );
    // detachedを含む要求は共有しない
    let plan = c
        .unit_plan(
            &pid,
            &json!({ "slug": "fix-share", "fetch": false, "autoSlug": true, "allowShare": true,
                "repos": [{ "repo": ut, "branch": "fix/share", "detached": true }] }),
        )
        .unwrap();
    assert!(plan["sharedUnit"].is_null());
    assert_eq!(plan["slug"], "fix-share-2");

    // 別のブランチで作業フォルダ名がぶつかる → 自動の名前なら連番、手で付けた名前なら止める
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share2", &[pm], true))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["slug"], "fix-share-2");
    assert_eq!(plan["slugChanged"], true);
    assert!(plan["sharedUnit"].is_null());
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share2", &[pm], false))
        .unwrap();
    assert_eq!(plan["ok"], false);
    assert!(
        plan["problems"][0]
            .as_str()
            .unwrap()
            .contains("既にあります"),
        "{plan}"
    );

    // 作業フォルダ側でブランチを切り替えていれば共有しない（そのブランチはどこでも開いていないので新しい作業フォルダに開く）
    let wt =
        std::fs::canonicalize(units_root.join("fix-share/careercloudproductionmaster")).unwrap();
    git(&wt, &["checkout", "-q", "-b", "fix/other"]);
    let plan = c
        .unit_plan(&pid, &req("fix-share", "fix/share", &[pm], true))
        .unwrap();
    assert!(plan["sharedUnit"].is_null());
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["repos"][0]["mode"], "existing");
    assert_eq!(plan["slug"], "fix-share-2");
}

#[test]
fn workspace_unit_create_launch_diff_remove_and_import() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let units_root = tmp.path().join("worktrees");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    assert!(
        c.update_settings(&json!({ "workspaceUnitsRoot": "relative/path" }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "workspaceUnitsRoot": "/a/../b" }))
            .is_err()
    );
    c.update_settings(&json!({ "workspaceUnitsRoot": "~/wt" }))
        .unwrap();
    assert_eq!(c.units_root(), crate::adapters::probe::home().join("wt"));
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let (root, ccpm, ccut) = repo_container(tmp.path());
    let p = c.project_register(&root).unwrap();
    let pid = p["id"].as_str().unwrap().to_string();
    assert!(p["gitRoot"].is_null());
    let child: Vec<&str> = p["repos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["repo"].as_str())
        .collect();
    assert_eq!(
        child,
        vec![
            "careercloud/careercloud-batch",
            "careercloud/careercloud-unittest",
            "careercloud/careercloudproductionmaster"
        ]
    );
    let repos = c.project_repos(&pid).unwrap();
    let ut = repos
        .iter()
        .find(|r| r["folder"] == "careercloud-unittest")
        .unwrap();
    assert_eq!(ut["branch"], "feature/x");
    let br = c
        .project_repo_branches(&pid, "careercloud/careercloud-unittest")
        .unwrap();
    assert_eq!(br["defaultBase"], "origin/main");
    assert!(
        br["remote"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b == "origin/feature/remote-only")
    );
    assert!(
        c.project_repo_branches(&pid, "../etc").is_err(),
        "見つかったリポジトリ以外は受け付けない"
    );

    // 本線で開いているブランチは開けない（本線を勝手に切り替えない）
    let req = |ut_branch: &str, detached: bool| {
        json!({
            "slug": "e2e-theme", "fetch": true, "goal": "E2Eテストのレビュー", "focus": "", "issues": ["CC-21904"],
            "repos": [
                { "repo": "careercloud/careercloudproductionmaster" },
                { "repo": "careercloud/careercloud-unittest", "branch": ut_branch, "detached": detached },
            ],
        })
    };
    let plan = c.unit_plan(&pid, &req("feature/x", false)).unwrap();
    assert_eq!(plan["ok"], false);
    assert!(plan["planId"].is_null());
    let ut_plan = &plan["repos"][1];
    assert_eq!(ut_plan["mode"], "existing");
    assert!(
        ut_plan["problem"]
            .as_str()
            .unwrap()
            .contains("同じブランチは2か所で開けません")
    );
    // detachedなら開ける（読む・レビュー用）
    let plan = c.unit_plan(&pid, &req("feature/x", true)).unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["repos"][1]["mode"], "detached");
    // originにだけあるブランチは取ってきて開く。新規ブランチは既定ブランチから作る
    let plan = c
        .unit_plan(&pid, &req("feature/remote-only", false))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["repos"][0]["mode"], "new");
    assert_eq!(plan["repos"][0]["branch"], "work/e2e-theme");
    assert_eq!(plan["repos"][0]["base"], "origin/main");
    assert_eq!(plan["repos"][1]["mode"], "remote");
    assert!(c.unit_plan(&pid, &json!({ "slug": "Bad Name", "repos": [{ "repo": "careercloud/careercloud-unittest" }] })).is_err());
    assert!(
        c.unit_plan(
            &pid,
            &json!({ "slug": "x", "repos": [{ "repo": "../../etc" }] })
        )
        .is_err()
    );
    assert!(c.unit_plan(&pid, &json!({ "slug": "x", "issues": ["A\n- b"], "repos": [{ "repo": "careercloud/careercloud-unittest" }] })).is_err());

    let unit = c.unit_create(plan["planId"].as_str().unwrap()).unwrap();
    assert!(
        c.unit_create(plan["planId"].as_str().unwrap()).is_err(),
        "planは1回だけ"
    );
    let uid = unit["id"].as_str().unwrap().to_string();
    let dest = std::fs::canonicalize(units_root.join("e2e-theme")).unwrap();
    assert_eq!(unit["warnings"], json!([]));
    // secretaryと同じ構成
    let wt_pm = dest.join("careercloudproductionmaster");
    let wt_ut = dest.join("careercloud-unittest");
    assert_eq!(
        git_out(&wt_pm, &["branch", "--show-current"]),
        "work/e2e-theme"
    );
    assert_eq!(
        git_out(&wt_pm, &["rev-parse", "--abbrev-ref", "@{u}"]),
        "",
        "分岐元をupstreamにしない"
    );
    assert_eq!(
        git_out(&wt_ut, &["rev-parse", "--abbrev-ref", "@{u}"]),
        "origin/feature/remote-only"
    );
    assert_eq!(
        std::fs::read_link(dest.join("CLAUDE.md")).unwrap(),
        PathBuf::from("config/.cursor/rules/workspace/e2e-theme.mdc")
    );
    let rule = std::fs::read_to_string(dest.join("CLAUDE.md")).unwrap();
    assert!(
        rule.contains("| `careercloud-unittest/` | careercloud-unittest | `feature/remote-only` |"),
        "{rule}"
    );
    let task_md = std::fs::read_to_string(dest.join("config/TASK.md")).unwrap();
    assert!(task_md.contains("E2Eテストのレビュー") && task_md.contains("- CC-21904"));
    let meta = crate::domain::workspace_unit::parse_theme_json(
        &std::fs::read_to_string(dest.join("config/theme.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(meta.created_by.as_deref(), Some("yoke"));
    assert_eq!(meta.repos[1].mode, "remote");
    assert_eq!(
        meta.claude_settings,
        vec![
            ".claude/settings.json",
            ".claude/hooks/dispatch_repo_hooks.py"
        ]
    );
    assert!(dest.join(".claude/hooks/dispatch_repo_hooks.py").is_file());
    assert!(dest.join("config/docs").is_dir());
    let ws: Value = serde_json::from_str(
        &std::fs::read_to_string(dest.join("e2e-theme.code-workspace")).unwrap(),
    )
    .unwrap();
    assert_eq!(ws["folders"][1]["path"], "careercloudproductionmaster");
    // 本線のクローンのブランチは変わらない
    assert_eq!(git_out(&ccut, &["branch", "--show-current"]), "feature/x");
    assert_eq!(git_out(&ccpm, &["branch", "--show-current"]), "main");
    // テーマのworktreeはプロジェクト単体のworktree一覧に出さない
    assert!(c.worktree_list(&pid).unwrap().is_empty());
    let list = c.unit_list(&pid).unwrap();
    assert_eq!(list["units"].as_array().unwrap().len(), 1);
    assert_eq!(
        list["units"][0]["branchSummary"],
        "careercloudproductionmaster: work/e2e-theme・careercloud-unittest: feature/remote-only"
    );
    assert_eq!(list["importable"], json!([]));
    assert_eq!(
        std::fs::canonicalize(c.open_base(&format!("unit:{uid}")).unwrap()).unwrap(),
        dest
    );

    // テーマで起動：作業フォルダはテーマのルート
    let tid = c
        .task_create(&pid, "E2Eレビュー", "E2Eテストのレビュー")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let preview = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "unit", "id": uid } }))
        .unwrap();
    assert_eq!(
        std::fs::canonicalize(preview["cwd"].as_str().unwrap()).unwrap(),
        dest
    );
    assert_eq!(preview["unitRepos"].as_array().unwrap().len(), 2);
    let l = c
        .session_launch("req-unit-1", preview["planId"].as_str().unwrap())
        .unwrap();
    let run = l["runId"].as_str().unwrap().to_string();
    let row = run_row(&c, &run);
    assert_eq!(row["unitSlug"], "e2e-theme");
    // 今やる1件（DEC-20261212-show-effective-instructions）：作業フォルダの TASK.md の今の内容。記入例のコメントは空、書き換えたら次の読み出しで変わる
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(g["focus"]["text"], "", "{g}");
    assert_eq!(g["focus"]["exists"], true);
    let task_md = dest.join("config/TASK.md");
    let md = std::fs::read_to_string(&task_md).unwrap();
    std::fs::write(
        &task_md,
        md.replacen(
            "## Current focus\n",
            "## Current focus\n\nCC-1 E2Eテストをレビューする\n",
            1,
        ),
    )
    .unwrap();
    assert_eq!(
        c.run_guidance(&run).unwrap()["focus"]["text"],
        "CC-1 E2Eテストをレビューする"
    );
    // 作業の計画（DEC-20261212-live-work-plan）：起動でタスクごとの雛形を置き、従い方を渡す。中身は AI と人が書き、yoke は読むだけ
    let plan_rel = crate::domain::work_plan::file_rel(&tid);
    let plan_file = dest.join(&plan_rel);
    let skeleton = std::fs::read_to_string(&plan_file).unwrap();
    assert!(
        skeleton.contains("## Goal\n\nE2Eテストのレビュー\n"),
        "{skeleton}"
    );
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(g["plan"]["exists"], true, "{g}");
    assert_eq!(g["plan"]["now"], json!([]));
    assert_eq!(g["plan"]["next"], json!([]));
    {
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
        let text = || String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n");
        assert!(
            wait_until(15, || text().contains(&format!("`{plan_rel}`"))),
            "{}",
            text()
        );
    }
    std::fs::write(
        &plan_file,
        skeleton
            .replacen("## Now\n", "## Now\n\n- [ ] 指摘を読む\n", 1)
            .replacen(
                "## Next\n",
                "## Next\n\n- [ ] 直す\n- [ ] テストを通す\n",
                1,
            ),
    )
    .unwrap();
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(g["plan"]["now"], json!(["指摘を読む"]), "{g}");
    assert_eq!(g["plan"]["next"], json!(["直す", "テストを通す"]));
    // 2回目の起動では雛形で上書きしない
    let again = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "unit", "id": uid } }))
        .unwrap();
    let run2 = c
        .session_launch("req-unit-2", again["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        std::fs::read_to_string(&plan_file)
            .unwrap()
            .contains("指摘を読む")
    );
    c.session_stop(&run2, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run2)["processState"] == "exited"));
    assert_eq!(
        row["branch"],
        "careercloudproductionmaster: work/e2e-theme・careercloud-unittest: feature/remote-only"
    );
    assert_eq!(row["branchRecorded"], Value::Null);
    // 起動後にブランチを切り替えたら、今のブランチを出し、作成時の要約も返す（DEC-20261205-show-branch-and-folder）
    git(&wt_pm, &["switch", "-q", "-c", "feat/later"]);
    let row = run_row(&c, &run);
    assert_eq!(
        row["branch"],
        "careercloudproductionmaster: feat/later・careercloud-unittest: feature/remote-only"
    );
    assert_eq!(
        row["branchRecorded"],
        "careercloudproductionmaster: work/e2e-theme・careercloud-unittest: feature/remote-only"
    );
    git(&wt_pm, &["switch", "-q", "work/e2e-theme"]);
    assert_eq!(run_row(&c, &run)["branchRecorded"], Value::Null);

    // 差分はリポジトリごと（基準はテーマ作成時のコミット）
    std::fs::write(wt_pm.join("new file.txt"), "x\n").unwrap();
    std::fs::write(wt_ut.join("spec.ts"), "test\n").unwrap();
    git(&wt_ut, &["add", "spec.ts"]);
    git(
        &wt_ut,
        &[
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "user.name=t",
            "commit",
            "-q",
            "-m",
            "spec",
        ],
    );
    // チャットのファイル参照（DEC-20261127-open-chat-file-refs）：テーマの各リポジトリから探す。返すのはテーマ直下からの相対パス
    let target = format!("run:{run}");
    let cands = |r: &str| -> Vec<String> {
        c.file_ref_resolve(&target, r).unwrap()["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["path"].as_str().unwrap().to_string())
            .collect()
    };
    let spec = cands("spec.ts");
    assert_eq!(spec.len(), 1, "{spec:?}");
    assert!(
        dest.join(&spec[0]).is_file() && spec[0].ends_with("/spec.ts"),
        "{spec:?}"
    );
    // 未追跡のファイル（リポジトリ直下からのパス）、空白を含む名前
    let nf = cands("new file.txt");
    assert_eq!(nf.len(), 1, "{nf:?}");
    assert!(dest.join(&nf[0]).is_file());
    // 作業フォルダの外・存在しないものは候補にしない
    assert!(cands("../x").is_empty());
    assert!(cands("/etc/hosts").is_empty());
    assert!(cands("missing.ts").is_empty());
    // まとめての確認（DEC-20261128-link-only-existing-files）：見つかるものだけ true。まだ作られていないファイルは false
    assert_eq!(
        c.file_ref_exists(
            &target,
            &[
                "spec.ts".into(),
                "docs/adr/TEMPLATE.md".into(),
                "new file.txt".into(),
                "/etc/hosts".into()
            ]
        )
        .unwrap(),
        vec![true, false, true, false]
    );
    let ch = c.git_changes(&format!("run:{run}")).unwrap();
    assert_eq!(ch["multi"], true);
    let by = |k: &str| {
        ch["repos"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["repo"] == k)
            .unwrap()
            .clone()
    };
    assert_eq!(
        by("careercloudproductionmaster")["files"][0]["path"],
        "new file.txt"
    );
    assert_eq!(
        by("careercloud-unittest")["committedSinceBase"][0]["path"],
        "spec.ts"
    );
    assert_eq!(by("careercloud-unittest")["branch"], "feature/remote-only");
    let d = c
        .git_diff(
            &format!("run:{run}"),
            "new file.txt",
            "untracked",
            Some("careercloudproductionmaster"),
        )
        .unwrap();
    assert!(d["diff"]["text"].as_str().unwrap().contains("+x"));
    let d = c
        .git_diff(
            &format!("unit:{uid}"),
            "spec.ts",
            "base",
            Some("careercloud-unittest"),
        )
        .unwrap();
    assert!(d["diff"]["text"].as_str().unwrap().contains("+test"));
    assert!(
        c.git_diff(&format!("run:{run}"), "new file.txt", "untracked", None)
            .is_err(),
        "複数リポジトリではリポジトリの指定が必要"
    );
    assert!(
        c.git_diff(
            &format!("run:{run}"),
            "README.md",
            "unstaged",
            Some("careercloudproductionmaster")
        )
        .is_err(),
        "一覧にない変更は出さない"
    );
    // リポジトリ置き場のルート（Gitではない）は、配下の本線のクローンの差分を出す
    let pch = c.git_changes(&format!("project:{pid}")).unwrap();
    assert_eq!(pch["multi"], true);
    assert_eq!(pch["repos"].as_array().unwrap().len(), 3);
    assert_eq!(pch["repos"][0]["base"]["existingCwd"], true);

    // 片付け：稼働中・未コミット・未pushがあれば止める
    let chk = c.unit_check_remove(&uid).unwrap();
    assert_eq!(chk["canRemove"], false);
    let blockers = chk["blockers"].to_string();
    assert!(
        blockers.contains("稼働中のセッション")
            && blockers.contains("未コミット")
            && blockers.contains("push していない"),
        "{blockers}"
    );
    assert!(c.unit_remove(&uid).is_err());
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    std::fs::remove_file(wt_pm.join("new file.txt")).unwrap();
    git(&wt_ut, &["push", "-q", "origin", "feature/remote-only"]);
    let chk = c.unit_check_remove(&uid).unwrap();
    assert_eq!(chk["canRemove"], true, "{chk}");
    let rm = c.unit_remove(&uid).unwrap();
    assert!(!dest.exists());
    let archived = units_root.join(".archive");
    let arch = std::fs::read_dir(&archived)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(
        arch.join("config/TASK.md").is_file(),
        "config は .archive に残す"
    );
    assert!(rm["archivedTo"].as_str().unwrap().contains(".archive"));
    assert!(!git_out(&ccpm, &["worktree", "list"]).contains("e2e-theme"));
    assert_eq!(
        git_out(&ccpm, &["branch", "--list", "work/e2e-theme"]),
        "work/e2e-theme",
        "ブランチは消さない"
    );
    assert!(c.unit_get(&uid).is_err());
    let gone = c.git_changes(&format!("run:{run}")).unwrap_err();
    assert!(gone.message.contains("片付け済み"), "{}", gone.message);
    // 同じ名前で作り直せる（片付けたworktreeの記録と衝突しない）。残したブランチは手元のものを開く
    let plan = c
        .unit_plan(&pid, &req("feature/remote-only", false))
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(plan["repos"][0]["mode"], "existing");
    let again = c.unit_create(plan["planId"].as_str().unwrap()).unwrap();
    assert_ne!(again["id"], json!(uid));

    // secretaryで作ったテーマ（yokeの外で作成）を読み込む
    let sec = units_root.join("sec-theme");
    std::fs::create_dir_all(sec.join("config")).unwrap();
    git(
        &ccpm,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            sec.join("careercloudproductionmaster").to_str().unwrap(),
            "main",
        ],
    );
    std::fs::write(
        sec.join("config/theme.json"),
        json!({ "slug": "sec-theme", "name": "sec-theme", "created_at": "2026-11-20T10:00:00+09:00", "issues": [], "claude_settings": [],
                "repos": [{ "token": "ccpm", "slug": "hrcloud-inc/careercloudproductionmaster", "clone": ccpm.to_string_lossy(),
                            "folder": "careercloudproductionmaster", "branch": "main", "base": "", "mode": "existing" }] })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        sec.join("config/TASK.md"),
        "## Current focus\n\nAI-1 を直す\n",
    )
    .unwrap();
    let list = c.unit_list(&pid).unwrap();
    assert_eq!(list["importable"][0]["slug"], "sec-theme");
    assert_eq!(list["importable"][0]["focus"], "AI-1 を直す");
    let imp = c.unit_import(&pid, "sec-theme").unwrap();
    assert_eq!(imp["origin"], "imported");
    assert_eq!(imp["focus"], "AI-1 を直す");
    assert!(c.unit_import(&pid, "sec-theme").is_err(), "二重登録しない");
    assert_eq!(
        c.unit_list(&pid).unwrap()["units"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    c.shutdown();
}

/// DEC-20261203-try-on-main-clone：本線で試す。作業フォルダ（worktree）の未コミット・未追跡の変更まで本線のクローンへ持ち込み、
/// 置き換え、元のブランチへ戻す。本線が汚れていれば持ち込まず・戻さず、本線が別の所へ移っていれば触れずに記録だけ消す。
#[test]
fn main_test_brings_worktree_state_into_main_clone_and_restores_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let main = repo(tmp.path());
    let read = |p: &Path| std::fs::read_to_string(p).ok();
    let wt = tmp.path().join("wt feat");
    git(
        &main,
        &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()],
    );
    std::fs::write(wt.join("README.md"), "v2\n").unwrap();
    std::fs::write(wt.join("new.txt"), "untracked\n").unwrap();
    // worktree を単独のプロジェクトとして登録し、そこを対象にする
    let pid = c.project_register(&wt).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");
    let main_pid = c.project_register(&main).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let main_target = format!("project:{main_pid}");

    let s = c.main_test_status(&target, None).unwrap();
    assert_eq!(
        (s["isMain"].as_bool(), s["canStart"].as_bool()),
        (Some(false), Some(true)),
        "{s}"
    );
    assert!(s["active"].is_null());
    assert_eq!(
        c.main_test_status(&main_target, None).unwrap()["isMain"],
        true
    );
    assert!(
        c.main_test_start(&main_target, None).is_err(),
        "本線からは持ち込めない"
    );

    // 本線に未追跡のファイルがあれば持ち込まない
    std::fs::write(main.join("local.txt"), "x").unwrap();
    assert!(c.main_test_start(&target, None).is_err());
    assert_eq!(
        c.main_test_status(&target, None).unwrap()["canStart"],
        false
    );
    std::fs::remove_file(main.join("local.txt")).unwrap();

    let v = c.main_test_start(&target, None).unwrap();
    assert_eq!(v["uncommittedIncluded"], true, "{v}");
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("v2\n"));
    assert_eq!(read(&main.join("new.txt")).as_deref(), Some("untracked\n"));
    assert_eq!(v["main"]["branch"], Value::Null, "本線は detached");
    assert_eq!(v["active"]["returnBranch"], "main");
    assert_eq!(v["active"]["fromThis"], true);
    // 作業コピーは変わらない（未コミットのまま・index も触らない）
    let st = Command::new("/usr/bin/git")
        .current_dir(&wt)
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&st.stdout),
        " M README.md\n?? new.txt\n"
    );
    // 本線から見ても同じ記録
    assert_eq!(
        c.main_test_status(&main_target, None).unwrap()["active"]["sourceBranch"],
        "feat"
    );
    // DEC-20261212-shell-beside-chat：リポジトリごとの一覧と、本線のクローンで開くシェルの対象
    let repos = c.main_test_repos(&target).unwrap();
    let repos = repos.as_array().unwrap();
    assert_eq!(repos.len(), 1, "{repos:?}");
    assert_eq!(repos[0]["repo"], Value::Null);
    assert_eq!(repos[0]["active"]["fromThis"], true);
    let shell_target = repos[0]["shellTarget"].as_str().unwrap().to_string();
    assert_eq!(shell_target, format!("main:{target}"));
    assert_eq!(
        std::fs::canonicalize(c.open_base(&shell_target).unwrap()).unwrap(),
        std::fs::canonicalize(&main).unwrap()
    );
    let (label, label_pid) = c.shell_label(&shell_target, &c.open_base(&shell_target).unwrap());
    assert!(label.contains("main") || label.contains("本線"), "{label}");
    assert_eq!(label_pid.as_deref(), Some(pid.as_str()));
    let sh = c.shell_open(&shell_target, 24, 80).unwrap();
    assert_eq!(sh["target"], shell_target.as_str());
    let sid = sh["id"].as_str().unwrap().to_string();
    // 同じフォルダのシェルを探す（DEC-20261212-shell-beside-chat）。本線のクローンのシェルは作業フォルダからは見つけない
    assert_eq!(
        c.shell_find(&shell_target, std::slice::from_ref(&sid))
            .unwrap()
            .as_deref(),
        Some(sid.as_str())
    );
    assert_eq!(
        c.shell_find(&target, std::slice::from_ref(&sid)).unwrap(),
        None
    );
    assert_eq!(
        c.shell_find(&main_target, &["nope".into(), sid.clone()])
            .unwrap()
            .as_deref(),
        Some(sid.as_str())
    );
    c.shell_close(sh["id"].as_str().unwrap(), true).ok();
    assert!(c.open_base("main:project:nope").is_err());
    // 本線のシェルのペインから見ても、変更・本線で試すの状態を出せる（右パネル）
    assert!(c.has_changes_scope(&shell_target));
    assert_eq!(
        c.main_test_status(&shell_target, None).unwrap()["isMain"],
        true
    );

    // 作業フォルダで直して、もう一度持ち込む（戻す先は最初の記録のまま）
    std::fs::write(wt.join("README.md"), "v3\n").unwrap();
    let v = c.main_test_start(&target, None).unwrap();
    assert_eq!(v["refreshed"], true);
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("v3\n"));
    assert_eq!(v["active"]["returnBranch"], "main");

    // 本線で直されていれば戻さない
    std::fs::write(main.join("README.md"), "edited in main\n").unwrap();
    assert!(c.main_test_end(&target, None, false).is_err());
    assert!(c.main_test_start(&target, None).is_err());
    std::fs::write(main.join("README.md"), "v3\n").unwrap();

    let e = c.main_test_end(&main_target, None, false).unwrap();
    assert_eq!(
        (e["restored"].as_bool(), e["branch"].as_str()),
        (Some(true), Some("main")),
        "{e}"
    );
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("hello\n"));
    assert!(!main.join("new.txt").exists());
    assert!(c.main_test_status(&target, None).unwrap()["active"].is_null());
    assert!(c.main_test_end(&target, None, false).is_err(), "記録がない");

    // 人が本線を切り替えた：本線には触れず、記録だけ消せる
    c.main_test_start(&target, None).unwrap();
    git(&main, &["checkout", "-q", "main"]);
    let s = c.main_test_status(&target, None).unwrap();
    assert_eq!(
        (s["moved"].as_bool(), s["canStart"].as_bool()),
        (Some(true), Some(false)),
        "{s}"
    );
    assert!(c.main_test_end(&target, None, false).is_err());
    let e = c.main_test_end(&target, None, true).unwrap();
    assert_eq!(e["restored"], false);
    assert_eq!(c.main_test_list().unwrap().as_array().unwrap().len(), 0);

    // yoke-cli（人が端末から）でも同じ操作ができる
    let (code, v) = cli(&c, None, &["main-test", "start", &target]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("v3\n"));
    let (code, v) = cli(&c, None, &["main-test", "status", &main_target]);
    assert_eq!(
        (code, v["data"]["active"]["sourceBranch"].as_str()),
        (0, Some("feat")),
        "{v}"
    );
    let (code, v) = cli(&c, None, &["main-test", "end", &target]);
    assert_eq!(
        (code, v["data"]["restored"].as_bool()),
        (0, Some(true)),
        "{v}"
    );
    assert_eq!(read(&main.join("README.md")).as_deref(), Some("hello\n"));
    c.shutdown();
}

/// DEC-20261203-try-on-main-clone：起動時の作業場所の案内。本線のクローンでは作業フォルダを作る案（propose work）を、
/// worktree では本線で試す手順（main-test と自分の run）を渡す。設定でオフにすると渡さない。
#[test]
fn launch_tells_sessions_whether_they_run_in_the_main_clone_or_a_worktree() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let main = repo(tmp.path());
    let wt = tmp.path().join("wt");
    git(
        &main,
        &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()],
    );
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let launch = |dir: &Path| -> (String, String, Value) {
        let pid = c.project_register(dir).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let tid = c.task_create(&pid, "案内", "").unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let plan = c
            .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }))
            .unwrap();
        let run = c
            .session_launch(
                &format!("req-guide-{pid}"),
                plan["planId"].as_str().unwrap(),
            )
            .unwrap()["runId"]
            .as_str()
            .unwrap()
            .to_string();
        (pid, run, plan)
    };

    let (pid, run, plan) = launch(&main);
    assert!(
        plan["argvPublic"].to_string().contains("作業場所の案内"),
        "{}",
        plan["argvPublic"]
    );
    let out = capture(&c, &run);
    let want = format!("yoke-cli propose work --project {pid} --repo");
    assert!(
        wait_until(15, || text(&out).contains(&want)),
        "{}",
        text(&out)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();

    let (_, run, _) = launch(&wt);
    let out = capture(&c, &run);
    let want = format!("yoke-cli main-test start run:{run}`");
    assert!(
        wait_until(15, || text(&out).contains(&want)),
        "{}",
        text(&out)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();

    c.update_settings(&json!({ "workspaceGuide": false }))
        .unwrap();
    let pid = c.project_list(false).unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "案内なし", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let plan = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert!(!plan["argvPublic"].to_string().contains("作業場所の案内"));
    c.shutdown();
}
