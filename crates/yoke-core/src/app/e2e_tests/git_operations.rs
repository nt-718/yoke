use super::*;

/// DEC-20261127-git-in-app：Git操作。ファイル・ハンクのステージ／解除／破棄、コミット、push（upstreamの設定）・fetch・pull、
/// ブランチの作成・切替、stash、mergeの競合と中止、履歴、入力の検証。
#[test]
fn git_operations_in_app_from_stage_to_push() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let origin = tmp.path().join("origin.git");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    git(
        &repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&repo, &["config", "user.email", "t@example.invalid"]);
    git(&repo, &["config", "user.name", "t"]);
    let body: String = (1..=20).map(|i| format!("line {i}\n")).collect();
    std::fs::write(repo.join("a.txt"), &body).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "a"]);
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let ws = format!("project:{pid}");
    let op = |name: &str, args: Value| c.git_op(&ws, None, name, &args);

    // 状態：upstreamなし・pushしていないコミット2件
    let st = c.git_repo_state(&ws, None).unwrap();
    assert_eq!(st["branch"], "main");
    assert!(st["upstream"].is_null());
    assert_eq!(st["ahead"], 2);
    assert_eq!(st["hasOrigin"], true);
    assert!(st["operation"].is_null());

    // 2か所を変えて、1つ目のハンクだけステージする
    let changed = body
        .replace("line 2\n", "line 2 changed\n")
        .replace("line 19\n", "line 19 changed\n");
    std::fs::write(repo.join("a.txt"), &changed).unwrap();
    std::fs::write(repo.join("new file.txt"), "n\n").unwrap();
    let d = c.git_diff(&ws, "a.txt", "unstaged", None).unwrap();
    let hunks = d["hunks"].as_array().unwrap().clone();
    assert_eq!(hunks.len(), 2, "{d}");
    assert!(
        op("stage_hunk", json!({ "path": "a.txt", "hunkId": "0000" })).is_err(),
        "古いIDは拒否"
    );
    op(
        "stage_hunk",
        json!({ "path": "a.txt", "hunkId": hunks[0]["id"] }),
    )
    .unwrap();
    let staged = git_out(&repo, &["diff", "--cached"]);
    assert!(
        staged.contains("+line 2 changed") && !staged.contains("line 19 changed"),
        "{staged}"
    );
    // ステージしたハンクを解除し、もう一度ステージ
    let sd = c.git_diff(&ws, "a.txt", "staged", None).unwrap();
    op(
        "unstage_hunk",
        json!({ "path": "a.txt", "hunkId": sd["hunks"][0]["id"] }),
    )
    .unwrap();
    assert_eq!(git_out(&repo, &["diff", "--cached"]), "");
    op("stage", json!({ "paths": ["a.txt"] })).unwrap();
    op("unstage", json!({ "paths": ["a.txt"] })).unwrap();
    // 2つ目のハンクだけ作業ツリーから戻す
    let d = c.git_diff(&ws, "a.txt", "unstaged", None).unwrap();
    op(
        "discard_hunk",
        json!({ "path": "a.txt", "hunkId": d["hunks"][1]["id"] }),
    )
    .unwrap();
    let now = std::fs::read_to_string(repo.join("a.txt")).unwrap();
    assert!(
        now.contains("line 2 changed") && now.contains("line 19\n"),
        "{now}"
    );
    // 変更の一覧にないパス・作業フォルダの外は扱わない
    assert!(op("stage", json!({ "paths": ["../x"] })).is_err());
    assert!(op("stage", json!({ "paths": ["README.md"] })).is_err());
    assert!(op("stage", json!({ "paths": [] })).is_err());
    assert!(op("rm -rf", json!({})).is_err());
    // 未追跡の破棄はゴミ箱へ（削除しない）
    let r = op("discard", json!({ "paths": ["new file.txt"] })).unwrap();
    assert!(!repo.join("new file.txt").exists());
    let trashed = r["trashed"][0]["trash"].as_str().unwrap().to_string();
    assert!(trashed.contains("new file.txt"), "{r}");

    // コミット：ステージしたものがなければ止める。メッセージは標準入力で渡す
    assert!(op("commit", json!({ "message": "x" })).is_err());
    op("stage_all", json!({})).unwrap();
    assert!(op("commit", json!({ "message": "  " })).is_err());
    op(
        "commit",
        json!({ "message": "fix: 2行目を変える\n\n本文 $HOME `id`" }),
    )
    .unwrap();
    assert_eq!(
        git_out(&repo, &["log", "-1", "--format=%B"]),
        "fix: 2行目を変える\n\n本文 $HOME `id`"
    );
    op("commit", json!({ "message": "", "amend": true })).unwrap();
    assert_eq!(
        git_out(&repo, &["log", "-1", "--format=%s"]),
        "fix: 2行目を変える"
    );

    // push：upstreamがなければ origin に同じ名前で作って設定する
    op("push", json!({})).unwrap();
    let st = c.git_repo_state(&ws, None).unwrap();
    assert_eq!(st["upstream"], "origin/main");
    assert_eq!(st["ahead"], 0);
    assert_eq!(st["behind"], 0);
    let log = c.git_log(&ws, None, 10).unwrap();
    assert_eq!(log["commits"][0]["subject"], "fix: 2行目を変える");
    assert_eq!(log["commits"][0]["unpushed"], false);

    // 別のクローンでpushされた変更を fetch → pull（fast-forward）
    let other = tmp.path().join("other");
    git(
        tmp.path(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    std::fs::write(other.join("b.txt"), "b\n").unwrap();
    git(&other, &["add", "."]);
    git(
        &other,
        &[
            "-c",
            "user.email=o@example.invalid",
            "-c",
            "user.name=o",
            "commit",
            "-q",
            "-m",
            "b",
        ],
    );
    git(&other, &["push", "-q", "origin", "main"]);
    op("fetch", json!({})).unwrap();
    assert_eq!(c.git_repo_state(&ws, None).unwrap()["behind"], 1);
    op("pull", json!({ "mode": "ff" })).unwrap();
    assert!(repo.join("b.txt").exists());

    // ブランチの作成・切替
    assert!(op("create_branch", json!({ "name": "-x" })).is_err());
    assert!(op("create_branch", json!({ "name": "main" })).is_err());
    op(
        "create_branch",
        json!({ "name": "feature/y", "switch": true }),
    )
    .unwrap();
    assert_eq!(git_out(&repo, &["branch", "--show-current"]), "feature/y");
    let br = c.git_branches(&ws, None).unwrap();
    assert_eq!(br["current"], "feature/y");
    // stash（未追跡も含む）→ 一覧 → pop
    std::fs::write(repo.join("wip.txt"), "wip\n").unwrap();
    op("stash_push", json!({ "message": "作業中" })).unwrap();
    assert!(!repo.join("wip.txt").exists());
    let st = c.git_repo_state(&ws, None).unwrap();
    assert!(
        st["stashes"][0]["message"]
            .as_str()
            .unwrap()
            .contains("作業中")
    );
    assert!(op("stash_pop", json!({ "index": 5 })).is_err());
    op("stash_pop", json!({ "index": 0 })).unwrap();
    assert!(repo.join("wip.txt").exists());
    std::fs::remove_file(repo.join("wip.txt")).unwrap();

    // mergeの競合 → 進行中として表示 → 中止で元に戻る
    std::fs::write(repo.join("a.txt"), "feature\n").unwrap();
    op("stage_all", json!({})).unwrap();
    op("commit", json!({ "message": "feature" })).unwrap();
    op("switch", json!({ "branch": "main" })).unwrap();
    std::fs::write(repo.join("a.txt"), "main\n").unwrap();
    op("stage_all", json!({})).unwrap();
    op("commit", json!({ "message": "main" })).unwrap();
    let e = op("merge", json!({ "ref": "feature/y" })).unwrap_err();
    assert!(e.message.contains("CONFLICT"), "{}", e.message);
    let st = c.git_repo_state(&ws, None).unwrap();
    assert_eq!(st["operation"], "merge");
    assert_eq!(st["conflicted"], 1);
    assert!(
        op("continue", json!({})).is_err(),
        "競合が残っていれば続けない"
    );
    assert!(op("commit", json!({ "message": "m" })).is_err());
    op("abort", json!({})).unwrap();
    assert!(c.git_repo_state(&ws, None).unwrap()["operation"].is_null());
    assert_eq!(
        std::fs::read_to_string(repo.join("a.txt")).unwrap(),
        "main\n"
    );
    assert!(op("abort", json!({})).is_err());
    assert!(op("merge", json!({ "ref": "--upload-pack=x" })).is_err());

    c.shutdown();
}
