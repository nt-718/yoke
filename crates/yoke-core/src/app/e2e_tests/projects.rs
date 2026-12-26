use super::*;

/// DEC-20261127-issues-in-app：課題をyoke内で読む。プロジェクトのGitHubリポジトリだけ、検索語は1つの引数、関連するタスク、
/// Backlogのプロジェクトキーの設定と検証。ghは偽物（引数を記録して決まったJSONを返す）。
#[test]
fn issues_are_listed_from_project_repos_with_related_tasks() {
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
    let bin = tmp.path().join("fakebin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = tmp.path().join("gh-args.txt");
    std::fs::write(
        bin.join("gh"),
        format!(
            r#"#!/bin/sh
for a in "$@"; do printf '%s\n' "$a"; done >> '{}'
printf -- '---\n' >> '{}'
case "$1 $2" in
  "issue list") echo '[{{"number":12,"title":"ログインできない","state":"OPEN","labels":[{{"name":"bug"}}],"assignees":[],"author":{{"login":"a"}},"updatedAt":"2026-11-27T00:00:00Z","url":"https://github.com/acme/web/issues/12"}}]';;
  "pr list") echo '[{{"number":13,"title":"直す","state":"OPEN","labels":[],"assignees":[],"author":{{"login":"b"}},"updatedAt":"2026-11-27T00:00:00Z","url":"https://github.com/acme/web/pull/13","isDraft":true,"headRefName":"fix/login"}}]';;
  "issue view") echo '{{"number":12,"title":"ログインできない","body":"<script>x</script> 手順","state":"OPEN","labels":[],"assignees":[],"author":{{"login":"a"}},"createdAt":"2026-11-26T00:00:00Z","url":"https://github.com/acme/web/issues/12","comments":[{{"author":{{"login":"c"}},"createdAt":"2026-11-27T00:00:00Z","body":"再現しました"}}]}}';;
  *) echo "unknown" >&2; exit 1;;
esac
"#,
            log.display(),
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(bin.join("gh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    c.update_settings(&json!({ "extraPathDirs": [bin.to_string_lossy()] }))
        .unwrap();

    let src = c.issue_sources(&pid).unwrap();
    assert_eq!(src["github"]["available"], true);
    assert_eq!(src["github"]["repos"], json!(["acme/web"]));
    // 関連するタスク（タイトルにキーを含む）
    c.task_create(&pid, "acme/web#12 を直す", "").unwrap();
    let r = c
        .issue_list(
            &pid,
            &json!({ "source": "github", "repo": "acme/web", "state": "open", "mine": true, "query": "label:bug is:open; rm -rf ~" }),
        )
        .unwrap();
    assert_eq!(r["items"][0]["key"], "acme/web#12");
    assert_eq!(r["items"][0]["labels"], json!(["bug"]));
    assert_eq!(
        r["related"]["acme/web#12"]["tasks"][0]["title"],
        "acme/web#12 を直す"
    );
    let args = std::fs::read_to_string(&log).unwrap();
    assert!(
        args.contains("--search\nlabel:bug is:open; rm -rf ~\n"),
        "検索語は1つの引数: {args}"
    );
    assert!(args.contains("--assignee\n@me\n"));
    assert!(args.contains("--repo\nacme/web\n"));
    let r = c
        .issue_list(
            &pid,
            &json!({ "source": "github", "repo": "acme/web", "pr": true }),
        )
        .unwrap();
    assert_eq!(r["items"][0]["branch"], "fix/login");
    assert_eq!(r["items"][0]["draft"], true);
    // プロジェクトにないリポジトリ・不正な取得元・複数行の検索語は拒否
    assert!(
        c.issue_list(&pid, &json!({ "source": "github", "repo": "other/x" }))
            .is_err()
    );
    assert!(c.issue_list(&pid, &json!({ "source": "jira" })).is_err());
    assert!(
        c.issue_list(
            &pid,
            &json!({ "source": "github", "repo": "acme/web", "query": "a\nb" })
        )
        .is_err()
    );
    // 詳細：本文はそのまま（表示側でHTMLとして実行しない）、関連のタスク
    let d = c.issue_get(&pid, "acme/web#12").unwrap();
    assert_eq!(d["issue"]["comments"][0]["body"], "再現しました");
    assert!(d["issue"]["body"].as_str().unwrap().contains("<script>"));
    assert_eq!(d["related"]["tasks"][0]["title"], "acme/web#12 を直す");
    assert!(c.issue_get(&pid, "acme/web#12 extra").is_err());

    // Backlog：プロジェクトキーの設定と検証。設定していないプロジェクトは読まない
    assert!(
        c.issue_set_backlog_projects(&pid, &["cc-1".into()])
            .is_err()
    );
    let s = c
        .issue_set_backlog_projects(&pid, &["cc".into(), "WEB_2".into()])
        .unwrap();
    assert_eq!(s["backlog"]["projects"], json!(["CC", "WEB_2"]));
    assert!(
        c.issue_list(&pid, &json!({ "source": "backlog", "project": "OTHER" }))
            .is_err()
    );
    c.shutdown();
}

/// 「ファイル」タブ（DEC-20261129-project-files-tab）：設定されている場所、フォルダの一覧、基準フォルダの外のリポジトリ。
#[test]
fn project_files_show_places_and_list_folders_including_repos_outside_base() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let (root, ccpm, _) = repo_container(tmp.path());
    let outside = repo(tmp.path());
    std::fs::write(root.join("CLAUDE.md"), "# base\n").unwrap();
    std::fs::create_dir_all(outside.join(".claude/skills")).unwrap();
    std::fs::write(outside.join("AGENTS.md"), "# out\n").unwrap();
    std::fs::create_dir_all(outside.join("build")).unwrap();
    std::fs::write(outside.join("build/x.md"), "x").unwrap();
    std::fs::write(outside.join(".gitignore"), "build/\n").unwrap();
    std::fs::write(outside.join("-dash.md"), "x").unwrap();
    std::fs::write(ccpm.join("資料.md"), "x").unwrap();
    std::fs::create_dir_all(tmp.path().join("secret")).unwrap();
    std::os::unix::fs::symlink(tmp.path().join("secret"), outside.join("escape")).unwrap();
    let pr = c.folder_pick(&root).unwrap()["pickId"].clone();
    let po = c.folder_pick(&outside).unwrap()["pickId"].clone();
    let picks = json!([
        { "pickId": pr, "repos": ["careercloud/careercloudproductionmaster"] },
        { "pickId": po, "repos": ["リポ (x)"] },
    ]);
    let pid = c.project_create("P", &picks, pr.as_str()).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let repo_t = format!("repo:{pid}/リポ (x)");
    let in_t = format!("repo:{pid}/careercloud/careercloudproductionmaster");

    // 設定されている場所
    let places = c.project_places(&pid).unwrap();
    let roots = places["roots"].as_array().unwrap();
    let targets: Vec<&str> = roots
        .iter()
        .map(|r| r["target"].as_str().unwrap())
        .collect();
    assert_eq!(targets, vec![&format!("project:{pid}"), &in_t, &repo_t]);
    assert_eq!(roots[0]["base"], true);
    assert_eq!(roots[0]["files"][0]["path"], "CLAUDE.md");
    assert_eq!(roots[0]["missing"], json!(["AGENTS.md"]));
    let names: Vec<&str> = roots[2]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec![".claude/skills", "AGENTS.md"]);
    assert_eq!(roots[2]["files"][0]["dir"], true);

    // フォルダの一覧：.git は出さない、無視の対象に印、外へのsymlinkに印
    let names = |t: &str, d: Option<&str>| -> Vec<String> {
        c.file_tree(t, d).unwrap()["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["path"].as_str().unwrap().to_string())
            .collect()
    };
    let top = c.file_tree(&repo_t, None).unwrap();
    let entry = |n: &str| {
        top["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == n)
            .cloned()
    };
    assert!(entry(".git").is_none());
    assert_eq!(entry("build").unwrap()["ignored"], true);
    assert_eq!(entry("-dash.md").unwrap()["ignored"], false);
    assert_eq!(entry("AGENTS.md").unwrap()["ignored"], false);
    assert_eq!(entry("escape").unwrap()["inside"], false);
    assert_eq!(names(&repo_t, Some("build")), vec!["build/x.md"]);
    assert_eq!(names(&repo_t, Some(".claude")), vec![".claude/skills"]);
    // 基準フォルダ（Gitではない）からリポジトリの中へたどれる
    assert!(
        names(
            &format!("project:{pid}"),
            Some("careercloud/careercloudproductionmaster")
        )
        .contains(&"careercloud/careercloudproductionmaster/資料.md".to_string())
    );
    for bad in [".git", "..", "escape", "AGENTS.md", "nope", "/etc"] {
        assert!(c.file_tree(&repo_t, Some(bad)).is_err(), "{bad}");
    }
    for bad in ["repo:nope/リポ (x)", &format!("repo:{pid}/nope"), "repo:x"] {
        assert!(c.file_tree(bad, None).is_err(), "{bad}");
        assert!(c.file_view(bad, "AGENTS.md", None).is_err(), "{bad}");
    }

    // 外のリポジトリのファイルを表示・参照できる
    assert_eq!(
        c.file_view(&repo_t, "AGENTS.md", None).unwrap()["kind"],
        "markdown"
    );
    assert_eq!(
        c.file_ref_resolve(&repo_t, "AGENTS.md").unwrap()["candidates"][0]["path"],
        "AGENTS.md"
    );
    // 「ファイルを見る」：基準フォルダの中と、外のリポジトリの両方（重複なし）
    let listed = |pid: &str| -> Vec<(String, String)> {
        c.file_view_list(&format!("project:{pid}")).unwrap()["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f["target"].as_str().unwrap().to_string(),
                    f["path"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    };
    let all = listed(&pid);
    assert!(
        all.contains(&(repo_t.clone(), "AGENTS.md".into())),
        "{all:?}"
    );
    assert!(all.contains(&(
        format!("project:{pid}"),
        "careercloud/careercloudproductionmaster/資料.md".into()
    )));
    assert!(all.iter().all(|(t, _)| *t != in_t), "{all:?}");
    // 基準フォルダのないプロジェクトでも、リポジトリのファイルを出せる
    c.project_set_base(&pid, None).unwrap();
    let all = listed(&pid);
    assert!(all.contains(&(repo_t.clone(), "AGENTS.md".into())));
    assert!(all.contains(&(in_t.clone(), "資料.md".into())), "{all:?}");
    assert_eq!(
        c.project_places(&pid).unwrap()["roots"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // アーカイブしたら開けない
    c.project_archive(&pid).unwrap();
    assert!(c.file_tree(&repo_t, None).is_err());
}

#[test]
fn project_with_selected_repos_shared_repos_base_folder_and_backfill() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let (root, ccpm, ccut) = repo_container(tmp.path());
    let outside = repo(tmp.path()); // <tmp>/my proj/リポ (x)
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap();

    // フォルダを選ぶと候補のリポジトリが返る（rendererには選択IDと名前だけ）
    let pick_root = c.folder_pick(&root).unwrap();
    assert_eq!(pick_root["isRepo"], false);
    assert_eq!(pick_root["repos"].as_array().unwrap().len(), 3);
    let pick_out = c.folder_pick(&outside.join(".")).unwrap();
    assert_eq!(pick_out["isRepo"], true);
    assert_eq!(pick_out["repos"][0]["repo"], "リポ (x)");
    let (pr, po) = (
        pick_root["pickId"].as_str().unwrap(),
        pick_out["pickId"].as_str().unwrap(),
    );

    // 複数のフォルダからリポジトリを選んで作る。基準フォルダは選んだフォルダ
    let kanri = c
        .project_create(
            "プロジェクト名",
            &json!([
                { "pickId": pr, "repos": ["careercloud/careercloudproductionmaster", "careercloud/careercloud-unittest"] },
                { "pickId": po, "repos": ["リポ (x)"] },
            ]),
            Some(pr),
        )
        .unwrap();
    let kid = kanri["id"].as_str().unwrap().to_string();
    assert_eq!(
        labels(&kanri),
        vec![
            "careercloud/careercloudproductionmaster",
            "careercloud/careercloud-unittest",
            "リポ (x)"
        ]
    );
    assert!(kanri["gitRoot"].is_null());
    assert_eq!(canon(&c.project_folder(&kid).unwrap()), canon(&root));
    // 選んだフォルダに無い名前・期限切れの選択は受け付けない
    assert!(
        c.project_create("x", &json!([{ "pickId": pr, "repos": ["../etc"] }]), None)
            .is_err()
    );
    assert!(
        c.project_create("x", &json!([{ "pickId": "pick_nope", "repos": [] }]), None)
            .is_err()
    );
    assert!(
        c.project_create(
            " ",
            &json!([{ "pickId": pr, "repos": ["careercloud/careercloud-batch"] }]),
            None
        )
        .is_err()
    );
    assert!(
        c.project_create("x", &json!([]), None).is_err(),
        "リポジトリも基準フォルダも無いプロジェクトは作らない"
    );

    // 同じフォルダを基準にした別のプロジェクト・同じリポジトリを複数のプロジェクトに入れられる
    let ai = c
        .project_create("AI", &json!([{ "pickId": pr, "repos": ["careercloud/careercloud-unittest", "careercloud/careercloud-batch"] }]), Some(pr))
        .unwrap();
    let aid = ai["id"].as_str().unwrap().to_string();
    assert_eq!(labels(&ai).len(), 2);
    assert_eq!(
        c.folder_pick(&root).unwrap()["sameBase"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // 1つのプロジェクトには同じ実体を1回だけ（symlink経由でも。AC-03）
    let link = tmp.path().join("link-to-ccpm");
    std::os::unix::fs::symlink(&ccpm, &link).unwrap();
    let pick_link = c.folder_pick(&link).unwrap();
    let r = c
        .project_add_repos(
            &kid,
            pick_link["pickId"].as_str().unwrap(),
            &[pick_link["repos"][0]["repo"].as_str().unwrap().to_string()],
        )
        .unwrap();
    assert_eq!(r["changed"]["added"], json!([]));
    assert_eq!(
        r["changed"]["skipped"],
        json!(["careercloud/careercloudproductionmaster"])
    );
    assert_eq!(labels(&r).len(), 3);

    // 基準フォルダに新しくcloneしたものは「未追加」として知らせる（別のプロジェクトに入っているものは出さない）
    assert_eq!(c.project_get(&kid).unwrap()["unaddedRepos"], json!([]));
    let fresh = root.join("rnd").join("new-repo");
    std::fs::create_dir_all(&fresh).unwrap();
    git(&fresh, &["init", "-q", "-b", "main"]);
    assert_eq!(
        c.project_get(&kid).unwrap()["unaddedRepos"][0]["repo"],
        "rnd/new-repo"
    );
    let r = c
        .project_add_detected(&kid, &["rnd/new-repo".into()])
        .unwrap();
    assert_eq!(r["changed"]["added"], json!(["rnd/new-repo"]));
    assert_eq!(c.project_get(&aid).unwrap()["unaddedRepos"], json!([]));
    assert!(c.project_add_detected(&kid, &["../x".into()]).is_err());
    // 外してもファイルは残る
    c.project_remove_repo(&kid, "リポ (x)").unwrap();
    assert!(outside.join("README.md").exists());
    assert!(c.project_remove_repo(&kid, "リポ (x)").is_err());

    // 差分：プロジェクトのリポジトリだけ（同じ基準フォルダの別プロジェクトのリポジトリは出さない）
    let ch = c.git_changes(&format!("project:{kid}")).unwrap();
    let keys: Vec<&str> = ch["repos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["repo"].as_str())
        .collect();
    assert_eq!(keys.len(), 3);
    assert!(!keys.contains(&"careercloud/careercloud-batch"));

    // 起動：基準フォルダでそのまま／リポジトリ1つの本線のクローン
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let tid = c.task_create(&kid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(canon(Path::new(pv["cwd"].as_str().unwrap())), canon(&root));
    let run = c
        .session_launch("req-prj-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let rch = c.git_changes(&format!("run:{run}")).unwrap();
    assert_eq!(rch["multi"], true);
    assert_eq!(
        rch["repos"].as_array().unwrap().len(),
        3,
        "基準フォルダで起動したrunの差分はプロジェクトのリポジトリ"
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "repo", "repo": "careercloud/careercloud-unittest" } }))
        .unwrap();
    assert_eq!(canon(Path::new(pv["cwd"].as_str().unwrap())), canon(&ccut));
    assert!(c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "repo", "repo": "careercloud/careercloud-batch" } }))
        .is_err(), "プロジェクトに無いリポジトリでは起動しない");
    // テーマもプロジェクトのリポジトリだけ
    assert!(c
        .unit_plan(&aid, &json!({ "slug": "x", "fetch": false, "repos": [{ "repo": "careercloud/careercloudproductionmaster" }] }))
        .is_err());

    // 単一リポジトリのプロジェクト：git_rootが付き、worktreeが使える。リポジトリを増やしてもworktreeを辿れる
    let solo = c
        .project_create(
            "solo",
            &json!([{ "pickId": pr, "repos": ["careercloud/careercloudproductionmaster"] }]),
            None,
        )
        .unwrap();
    let sid = solo["id"].as_str().unwrap().to_string();
    assert_eq!(
        canon(Path::new(solo["gitRoot"].as_str().unwrap())),
        canon(&ccpm)
    );
    assert!(solo["displayPath"].is_null());
    assert_eq!(canon(&c.project_launch_dir(&sid).unwrap()), canon(&ccpm));
    let wp = c.worktree_plan(&sid, "wt-solo", "feat/solo", None).unwrap();
    let wt = c.worktree_create(wp["planId"].as_str().unwrap()).unwrap();
    c.project_add_repos(&sid, pr, &["careercloud/careercloud-unittest".into()])
        .unwrap();
    assert!(c.project_get(&sid).unwrap()["gitRoot"].is_null());
    assert_eq!(c.project_get(&sid).unwrap()["worktreeCount"], 1);
    let chk = c.worktree_check_remove(wt["id"].as_str().unwrap()).unwrap();
    assert_eq!(
        canon(Path::new(chk["root"].as_str().unwrap())),
        canon(&ccpm)
    );
    c.worktree_remove(wt["id"].as_str().unwrap()).unwrap();
    assert!(
        c.project_launch_dir(&sid).is_err(),
        "基準フォルダの無い複数リポジトリのプロジェクトは、そのまま起動できない"
    );
    c.project_remove_repo(&sid, "careercloud/careercloud-unittest")
        .unwrap();
    assert!(c.project_get(&sid).unwrap()["gitRoot"].is_string());
    assert!(
        c.project_remove_repo(&sid, "careercloud/careercloudproductionmaster")
            .is_err(),
        "基準フォルダが無ければ最後のリポジトリは外せない"
    );
    c.project_set_base(&sid, Some(pr)).unwrap();
    c.project_remove_repo(&sid, "careercloud/careercloudproductionmaster")
        .unwrap();
    assert!(
        c.project_set_base(&sid, None).is_err(),
        "リポジトリが無ければ基準フォルダは外せない"
    );

    // v2以前のプロジェクト：起動時に登録フォルダからリポジトリを補う
    c.db.with(|x| {
        x.execute(
            "INSERT INTO projects(id, canonical_path, display_name, created_at, updated_at) VALUES('legacy-main',?1,'main','t','t')",
            [root.to_string_lossy()],
        )?;
        x.execute(
            "INSERT INTO projects(id, canonical_path, git_root, display_name, created_at, updated_at) VALUES('legacy-one',?1,?1,'one','t','t')",
            [canon(&ccut).to_string_lossy()],
        )?;
        Ok(())
    })
    .unwrap();
    c.backfill_project_repos().unwrap();
    assert_eq!(
        labels(&c.project_get("legacy-main").unwrap()).len(),
        4,
        "リポジトリ置き場はすべて（新しいcloneを含む）"
    );
    let one = c.project_get("legacy-one").unwrap();
    assert_eq!(labels(&one), vec!["careercloud-unittest"]);
    assert!(one["gitRoot"].is_string());
    // フォルダを選んでそのまま登録すると、同じ基準フォルダのプロジェクトを返す（AC-03）
    let again = c.project_register(&root).unwrap();
    assert_eq!(again["alreadyRegistered"], true);
    c.shutdown();
}

/// DEC-20261203-read-only-main-clone：本線の置き場からリポジトリを選び、プロジェクトと既定の作業フォルダをまとめて作る。
/// 起動の既定・片付け・別のプロジェクトへ移す・スキーマ v13 の付け替えも確かめる。
#[test]
fn project_created_with_its_working_folder_from_source_roots() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let units_root = tmp.path().join("worktrees");
    c.update_settings(&json!({ "workspaceUnitsRoot": units_root.to_string_lossy() }))
        .unwrap();
    let (root, ccpm, _) = repo_container(tmp.path());
    // 本線の置き場：相対パス・.. は拒否。読めない置き場は理由だけ返す
    assert!(
        c.update_settings(&json!({ "sourceRoots": ["relative"] }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "sourceRoots": ["/a/../b"] }))
            .is_err()
    );
    c.update_settings(&json!({ "sourceRoots": [root.to_string_lossy(), tmp.path().join("missing").to_string_lossy()] }))
        .unwrap();
    let src = c.project_sources().unwrap();
    let roots = src["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 2, "{src}");
    assert!(roots[1]["problem"].is_string());
    let main = &roots[0];
    assert_eq!(main["baseCandidate"], true);
    assert_eq!(main["hasClaude"], true);
    let pick = main["pickId"].as_str().unwrap().to_string();
    let pm = "careercloud/careercloudproductionmaster";
    let ut = "careercloud/careercloud-unittest";
    let repos: Vec<&str> = main["repos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["repo"].as_str())
        .collect();
    assert!(repos.contains(&pm) && repos.contains(&ut), "{main}");

    // 計画だけではプロジェクトを作らない
    let picks = json!([{ "pickId": pick, "repos": [pm, ut] }]);
    let req = json!({ "slug": "chart-ai", "branch": "feature/chart-ai", "fetch": false });
    let plan = c
        .project_plan("分析チャートAI", &picks, Some(&pick), &req)
        .unwrap();
    assert_eq!(plan["ok"], true, "{plan}");
    assert!(c.project_list(false).unwrap().is_empty());
    // 名前が空・リポジトリなしは計画しない
    assert!(c.project_plan(" ", &picks, Some(&pick), &req).is_err());
    assert!(
        c.project_plan("x", &json!([{ "pickId": pick, "repos": [] }]), None, &req)
            .is_err()
    );

    let unit = c.unit_create(plan["planId"].as_str().unwrap()).unwrap();
    let pid = unit["projectId"].as_str().unwrap().to_string();
    let uid = unit["id"].as_str().unwrap().to_string();
    let p = c.project_get(&pid).unwrap();
    assert_eq!(p["displayName"], "分析チャートAI");
    assert_eq!(p["homeUnitId"], uid.as_str());
    assert_eq!(p["homeUnit"]["slug"], "chart-ai");
    assert_eq!(p["repos"].as_array().unwrap().len(), 2);
    // 基準フォルダは置き場。.claude/ を作業フォルダへコピーする
    assert_eq!(
        p["canonicalPath"].as_str().unwrap(),
        std::fs::canonicalize(&root).unwrap().to_string_lossy()
    );
    assert!(units_root.join("chart-ai/.claude/settings.json").is_file());
    // 本線のクローンのブランチは変えない
    assert_eq!(git_out(&ccpm, &["branch", "--show-current"]), "main");
    let wt = units_root.join("chart-ai/careercloudproductionmaster");
    assert_eq!(
        git_out(&wt, &["branch", "--show-current"]),
        "feature/chart-ai"
    );
    assert_eq!(c.unit_list(&pid).unwrap()["homeUnitId"], uid.as_str());

    // 作業場所を指定しない起動・前回のないタスクは、既定の作業フォルダで起動する
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let tid = c.task_create(&pid, "既定", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let lp = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code" }))
        .unwrap();
    assert_eq!(lp["unitId"], uid.as_str(), "{lp}");
    assert_eq!(
        c.last_workspace_of_task(&tid).unwrap(),
        json!({ "kind": "unit", "id": uid })
    );
    // 本線のクローンを選べば、そこで起動できる（調べるだけの作業など）
    let lp = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert!(lp["unitId"].is_null());

    // 同じリポジトリの別のプロジェクトへ移す。移した先に既定がなければ既定にし、元のプロジェクトでは外す
    let other = c
        .project_create(
            "候補者向けチャットボット",
            &json!([{ "pickId": pick, "repos": [pm, ut] }]),
            Some(&pick),
        )
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let single = c
        .project_create("PMだけ", &json!([{ "pickId": pick, "repos": [pm] }]), None)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let targets = c.unit_move_targets(&uid).unwrap();
    let ids: Vec<&str> = targets["projects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        vec![other.as_str()],
        "リポジトリが足りないプロジェクトは出さない"
    );
    assert!(c.unit_move(&uid, &single).is_err());
    assert!(c.unit_move(&uid, &pid).is_err());
    c.unit_move(&uid, &other).unwrap();
    assert!(c.project_get(&pid).unwrap()["homeUnitId"].is_null());
    assert_eq!(c.project_get(&other).unwrap()["homeUnitId"], uid.as_str());
    assert!(
        c.unit_list(&pid).unwrap()["units"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(c.unit_list(&other).unwrap()["units"][0]["id"], uid.as_str());
    // ファイルとworktreeは変えない
    assert!(wt.is_dir());
    // 移した先では、外した既定を戻せる・ほかのプロジェクトの作業フォルダは既定にできない
    c.project_set_home(&other, None).unwrap();
    assert!(c.project_get(&other).unwrap()["homeUnitId"].is_null());
    assert!(c.project_set_home(&pid, Some(&uid)).is_err());
    c.project_set_home(&other, Some(&uid)).unwrap();

    // 片付けると既定も外れる
    c.unit_remove(&uid).unwrap();
    let o = c.project_get(&other).unwrap();
    assert!(o["homeUnitId"].is_null());
    assert!(o["homeUnit"].is_null());
    c.shutdown();
}
