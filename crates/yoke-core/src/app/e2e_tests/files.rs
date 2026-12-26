use super::*;

#[test]
fn open_in_app_validates_paths_and_session_list_filters_run_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let repo = repo(tmp.path());
    let canon = std::fs::canonicalize(&repo).unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");

    // フォルダはDBの登録パスから解決する（Finderは常に利用可能）
    let (cmd, app, path) = c
        .plan_open_in_app(&target, Some("finder"), None, None)
        .unwrap();
    assert_eq!(app.id, "finder");
    assert_eq!(cmd.program, PathBuf::from("/usr/bin/open"));
    assert_eq!(std::fs::canonicalize(&path).unwrap(), canon);
    // 変更ファイルはリポジトリ直下からの相対パス
    let (cmd, _, p) = c
        .plan_open_in_app(&target, Some("finder"), None, Some("README.md"))
        .unwrap();
    assert_eq!(cmd.args[0], std::ffi::OsString::from("-R"));
    assert!(p.ends_with("README.md"));
    // 外へ出るパス・絶対パス・symlinkでの脱出は拒否
    std::os::unix::fs::symlink("/etc/hosts", repo.join("link")).unwrap();
    for bad in ["../x", "/etc/hosts", "a/../../x", "link"] {
        let e = c
            .plan_open_in_app(&target, Some("finder"), None, Some(bad))
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Validation, "{bad}: {}", e.message);
    }
    // 既定のアプリで開けるのはHTMLファイルだけ（フォルダ・ほかの種類・HTMLに見せかけたsymlinkは断る）
    std::fs::write(repo.join("page.html"), "<p>x</p>").unwrap();
    std::fs::write(repo.join("run.command"), "#!/bin/sh\n").unwrap();
    std::os::unix::fs::symlink(repo.join("run.command"), repo.join("fake.html")).unwrap();
    let (cmd, app, _) = c
        .plan_open_in_app(&target, Some("default"), None, Some("page.html"))
        .unwrap();
    assert_eq!(app.id, "default");
    assert_eq!(cmd.args.len(), 1);
    assert!(PathBuf::from(&cmd.args[0]).ends_with("page.html"));
    for bad in [
        None,
        Some("run.command"),
        Some("fake.html"),
        Some("README.md"),
    ] {
        let e = c
            .plan_open_in_app(&target, Some("default"), None, bad)
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Validation, "{bad:?}: {}", e.message);
    }
    // 存在しないファイル・未知のアプリ・未知の対象・形式違い
    assert_eq!(
        c.plan_open_in_app(&target, Some("finder"), None, Some("nope.txt"))
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert!(
        c.plan_open_in_app(&target, Some("bash"), None, None)
            .is_err()
    );
    assert!(
        c.plan_open_in_app("project:missing", Some("finder"), None, None)
            .is_err()
    );
    assert!(
        c.plan_open_in_app("/etc", Some("finder"), None, None)
            .is_err()
    );
    // 既定アプリの設定は種類が合う許可リストのIDだけ
    assert!(
        c.update_settings(&json!({ "defaultEditor": "warp" }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "defaultEditor": "finder" }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "defaultTerminalApp": "/bin/sh" }))
            .is_err()
    );
    c.update_settings(&json!({ "defaultEditor": "vscode", "defaultTerminalApp": "" }))
        .unwrap();
    let apps = c.external_apps().unwrap();
    assert!(
        apps["apps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == "finder" && a["available"] == true)
    );

    // session_list: 表示中ペインのrunをまとめて取得する
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.db.with(|x| {
        x.execute("INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, created_at) VALUES('s1',?1,'claude_code','{}','t')", [&tid])?;
        for r in ["r1", "r2", "r3"] {
            x.execute(
                "INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json)
                 VALUES(?1,'s1','claude_code','/x',?2,'exited','t','{}')",
                rusqlite::params![r, canon.to_string_lossy()],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let ids = |v: Vec<Value>| {
        let mut s: Vec<String> = v
            .iter()
            .map(|r| r["runId"].as_str().unwrap().to_string())
            .collect();
        s.sort();
        s
    };
    assert_eq!(
        ids(c
            .session_list(&json!({ "runIds": ["r1", "r3", "missing"] }))
            .unwrap()),
        vec!["r1", "r3"]
    );
    assert_eq!(c.session_list(&json!({ "limit": 1 })).unwrap().len(), 1);
    // runの作業フォルダでも開ける
    let (_, _, p) = c
        .plan_open_in_app("run:r2", Some("finder"), None, None)
        .unwrap();
    assert_eq!(std::fs::canonicalize(p).unwrap(), canon);
    c.shutdown();
}

/// DEC-20261127-editor-pane：エディタペイン。実行ファイルの設定・作業フォルダ外のファイルの拒否・vim形式（ファイルごと）の起動、
/// nvimがあれば：ソケットでのファイルを開く操作・未保存の確認・閉じる前の確認・自分での終了。
/// ファイル表示（DEC-20261129-file-viewers）：作業フォルダの中の対象の種類だけを読む。外・別の種類・中身の違うものは断る。
#[test]
fn file_view_reads_only_supported_files_inside_the_workspace() {
    use base64::Engine;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    std::fs::create_dir_all(repo.join("docs")).unwrap();
    std::fs::create_dir_all(repo.join("out")).unwrap();
    std::fs::write(repo.join("docs/設計 書.md"), "# 設計\n").unwrap();
    std::fs::write(repo.join("data.csv"), "a,b\n1,2\n").unwrap();
    std::fs::write(repo.join("ok.pdf"), b"%PDF-1.4\n").unwrap();
    std::fs::write(repo.join("fake.pdf"), "not a pdf").unwrap();
    std::fs::write(repo.join("report.html"), "<h1>r</h1>").unwrap();
    std::fs::write(repo.join("main.rs"), "fn main() {}\n").unwrap();
    std::os::unix::fs::symlink(repo.join("main.rs"), repo.join("alias.html")).unwrap();
    std::fs::write(repo.join("out/ignored.md"), "x").unwrap();
    std::fs::write(repo.join(".gitignore"), "out/\n").unwrap();
    std::fs::create_dir_all(repo.join("dir.md")).unwrap();
    let secret = tmp.path().join("secret.md");
    std::fs::write(&secret, "secret").unwrap();
    std::os::unix::fs::symlink(&secret, repo.join("escape.md")).unwrap();
    std::os::unix::fs::symlink(repo.join("main.rs"), repo.join("alias.md")).unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");

    let v = c.file_view(&target, "docs/設計 書.md", None).unwrap();
    assert_eq!(v["kind"], "markdown");
    let body = base64::engine::general_purpose::STANDARD
        .decode(v["base64"].as_str().unwrap())
        .unwrap();
    assert_eq!(String::from_utf8(body).unwrap(), "# 設計\n");
    // 変わっていなければ中身を返さない。書き換えたら返す
    let rev = v["rev"].as_str().unwrap().to_string();
    let same = c.file_view(&target, "docs/設計 書.md", Some(&rev)).unwrap();
    assert_eq!(same["unchanged"], true);
    assert!(same.get("base64").is_none());
    std::fs::write(repo.join("docs/設計 書.md"), "# 設計2（更新）\n").unwrap();
    let next = c.file_view(&target, "docs/設計 書.md", Some(&rev)).unwrap();
    assert_eq!(next["unchanged"], false);
    assert_eq!(
        c.file_view(&target, "data.csv", None).unwrap()["kind"],
        "csv"
    );
    assert_eq!(
        c.file_view(&target, "ok.pdf", None).unwrap()["mime"],
        "application/pdf"
    );
    let h = c.file_view(&target, "report.html", None).unwrap();
    assert_eq!(
        (h["kind"].as_str(), h["mime"].as_str()),
        (Some("html"), Some("text/html"))
    );

    // 対象外の種類・外・symlinkでの脱出・別の種類への別名・フォルダ・中身の違い・無いもの
    std::fs::write(repo.join("app.bin"), b"\x7fELF\0\0").unwrap();
    std::os::unix::fs::symlink(repo.join(".git/config"), repo.join("cfg")).unwrap();
    std::fs::write(tmp.path().join("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(tmp.path().join("secret.txt"), repo.join("escape.txt")).unwrap();
    // そのほかは文字のまま（DEC-20261129-view-text-files）
    for p in ["main.rs", ".gitignore"] {
        let v = c.file_view(&target, p, None).unwrap();
        assert_eq!(
            (v["kind"].as_str(), v["mime"].as_str()),
            (Some("text"), Some("text/plain")),
            "{p}"
        );
    }
    for bad in [
        "docs",
        "app.bin",
        "cfg",
        "escape.txt",
        "../secret.txt",
        ".git/config",
        "../secret.md",
        "escape.md",
        "alias.md",
        "alias.html",
        "dir.md",
        "fake.pdf",
        "missing.md",
    ] {
        assert!(c.file_view(&target, bad, None).is_err(), "{bad}");
    }
    let abs = secret.to_string_lossy().to_string();
    assert!(c.file_view(&target, &abs, None).is_err());
    // 大きすぎるもの（Markdownは2MBまで）
    std::fs::write(repo.join("big.md"), vec![b'a'; 2 * 1024 * 1024 + 1]).unwrap();
    assert!(c.file_view(&target, "big.md", None).is_err());

    // 一覧：コード・設定も出す（DEC-20261221-quick-open-files）。無視されたもの・フォルダ・文字でない拡張子・開けないsymlinkは出さない
    let list = c.file_view_list(&target).unwrap();
    let paths: Vec<&str> = list["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    for p in [
        "docs/設計 書.md",
        "data.csv",
        "ok.pdf",
        "report.html",
        "main.rs",
        ".gitignore",
    ] {
        assert!(paths.contains(&p), "{p}: {paths:?}");
    }
    let kind = |p: &str| {
        list["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == p)
            .unwrap()["kind"]
            .clone()
    };
    assert_eq!(kind("main.rs"), "text");
    for p in [
        "out/ignored.md",
        "dir.md",
        "app.bin",
        "cfg",
        "escape.txt",
        "escape.md",
        "alias.md",
        "alias.html",
    ] {
        assert!(!paths.contains(&p), "{p}: {paths:?}");
    }
    assert!(c.file_view_list("project:nope").is_err());
}

#[test]
fn editor_pane_runs_user_editor_and_opens_files_in_running_nvim() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    std::fs::create_dir_all(repo.join("src dir")).unwrap();
    std::fs::write(repo.join("src dir/a b.rs"), "fn main() {}\n").unwrap();
    std::fs::write(repo.join("other.txt"), "x\n").unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");

    // 設定：nvim・vim・実行できるファイルの絶対パスだけ
    assert!(
        c.update_settings(&json!({ "paneEditor": "nvim -u NONE" }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "paneEditor": "/etc/hosts" }))
            .is_err()
    );
    // vim形式のfixture（引数を書き出して待つ）。ファイルは `--` の後ろに絶対パスで渡る
    let bin = tmp.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let fake = bin.join("vim");
    let args_out = tmp.path().join("args.txt");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{}'\nexec sleep 30\n",
            args_out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    c.update_settings(&json!({ "paneEditor": fake.to_string_lossy() }))
        .unwrap();
    assert_eq!(c.editor_status().unwrap()["flavor"], "vim");
    assert!(
        c.editor_open(&target, 24, 80, Some("../outside.txt"), None)
            .is_err()
    );
    assert!(
        c.editor_open(&target, 24, 80, Some("src dir"), None)
            .is_err()
    );
    assert!(
        c.editor_open(&target, 24, 80, Some("missing.rs"), None)
            .is_err()
    );
    let v = c
        .editor_open(&target, 24, 80, Some("src dir/a b.rs"), Some(3))
        .unwrap();
    let vid = v["id"].as_str().unwrap().to_string();
    assert_eq!(v["tool"], "editor");
    assert_eq!(v["editor"], "vim");
    assert!(wait_until(10, || std::fs::read_to_string(&args_out)
        .map(|s| s.lines().count() == 3)
        .unwrap_or(false)));
    let a = std::fs::read_to_string(&args_out).unwrap();
    let lines: Vec<&str> = a.lines().collect();
    assert_eq!(lines[0], "+3");
    assert_eq!(lines[1], "--");
    assert!(lines[2].ends_with("/src dir/a b.rs"), "{a}");
    // vimは未保存か分からないので、閉じる前に確認する
    let row = &c.shell_list(Some(std::slice::from_ref(&vid)))[0];
    assert_eq!(row["busy"], true);
    assert!(
        c.quit_blockers()
            .iter()
            .any(|b| b["kind"] == "editor" && b["id"] == vid.as_str() && b["unsaved"].is_null()),
        "未保存か分からないエディタは終了前に確認する"
    );
    assert!(c.shell_close(&vid, false).is_err());
    // nvimではないので、開いているエディタへは送らない（新しいペインで開く）
    assert_eq!(
        c.editor_open_file(&target, "other.txt", None).unwrap()["opened"],
        false
    );
    c.shell_close(&vid, true).unwrap();
    assert!(wait_until(10, || !c.is_shell(&vid)));

    // 実際のnvim（あれば。ユーザーの設定は読まない）
    let Some(nvim) = [
        "/opt/homebrew/bin/nvim",
        "/usr/local/bin/nvim",
        "/usr/bin/nvim",
    ]
    .iter()
    .find(|p| Path::new(p).is_file()) else {
        eprintln!("nvim がないため省略");
        c.shutdown();
        return;
    };
    c.update_settings(&json!({ "paneEditor": nvim })).unwrap();
    assert_eq!(c.editor_status().unwrap()["flavor"], "nvim");
    let v = c.editor_open(&target, 30, 100, None, None).unwrap();
    let nid = v["id"].as_str().unwrap().to_string();
    let sock = c.shells.lock()[&nid]
        .editor
        .as_ref()
        .unwrap()
        .socket
        .clone()
        .unwrap();
    assert!(wait_until(15, || c
        .shell_list(Some(std::slice::from_ref(&nid)))[0]["unsaved"]
        == json!(0)));
    let row = &c.shell_list(Some(std::slice::from_ref(&nid)))[0];
    assert_eq!(row["busy"], false);
    assert_eq!(row["shell"], "nvim");
    assert!(
        c.quit_blockers().is_empty(),
        "未保存のないnvimだけなら終了を確認しない"
    );
    // nvimの :terminal：待機中のシェルは数えず、実行中のコマンドは終了前に確認する
    let lua = |code: &str| {
        crate::adapters::nvim_rpc::exec_lua(&sock, code, &[], Duration::from_secs(3)).unwrap()
    };
    lua("vim.o.shell = '/bin/sh' vim.cmd('terminal') vim.g.tj = vim.b.terminal_job_id");
    assert!(wait_until(10, || c.quit_blockers().is_empty()));
    lua("vim.fn.chansend(vim.g.tj, 'sleep 30\\n')");
    assert!(wait_until(10, || c
        .quit_blockers()
        .iter()
        .any(|b| b["foreground"] == "端末で実行中のコマンド 1件")));
    lua("vim.fn.jobstop(vim.g.tj) vim.cmd('bwipeout!')");
    assert!(wait_until(10, || c.quit_blockers().is_empty()));
    // 保存を自前で扱うバッファ（acwrite）の未保存も数える
    lua(
        "vim.cmd('enew') vim.bo.buftype = 'acwrite' vim.api.nvim_buf_set_name(0, 'x://y') vim.api.nvim_buf_set_lines(0, 0, 0, false, {'a'})",
    );
    assert_eq!(c.quit_blockers()[0]["unsaved"], 1);
    lua("vim.cmd('bwipeout!')");
    assert!(c.quit_blockers().is_empty());
    // 変更レビュー等から：同じ作業フォルダのnvimで開く（空白を含むパス、行の指定）
    let r = c
        .editor_open_file(&target, "src dir/a b.rs", Some(1))
        .unwrap();
    assert_eq!(r["opened"], true);
    assert_eq!(r["shellId"], nid.as_str());
    let name = crate::adapters::nvim_rpc::exec_lua(
        &sock,
        "return vim.api.nvim_buf_get_name(0)",
        &[],
        Duration::from_secs(3),
    )
    .unwrap();
    assert!(
        name.as_str().unwrap().ends_with("/src dir/a b.rs"),
        "{name}"
    );
    assert!(c.editor_open_file(&target, "../x", None).is_err());
    // 編集して未保存にすると、閉じる前に確認する
    crate::adapters::nvim_rpc::exec_lua(
        &sock,
        "vim.api.nvim_buf_set_lines(0, 0, 0, false, {'// edited'})",
        &[],
        Duration::from_secs(3),
    )
    .unwrap();
    let row = &c.shell_list(Some(std::slice::from_ref(&nid)))[0];
    assert_eq!(row["unsaved"], 1);
    assert_eq!(row["busy"], true);
    let b = c.quit_blockers();
    assert_eq!((b.len(), &b[0]["unsaved"]), (1, &json!(1)));
    let e = c.shell_close(&nid, false).unwrap_err();
    assert!(e.message.contains("未保存のファイル 1件"), "{}", e.message);
    // 確認後はnvim自身に終了させる（スワップを残さない）。ソケットも消える
    c.shell_close(&nid, true).unwrap();
    assert!(wait_until(10, || !c.is_shell(&nid)));
    assert!(!sock.exists());
    assert_eq!(
        std::fs::read_to_string(repo.join("src dir/a b.rs")).unwrap(),
        "fn main() {}\n",
        "保存していない編集はファイルに書かない"
    );
    c.shutdown();
}

#[test]
fn shell_pane_opens_in_registered_folder_and_confirms_before_closing_busy_shell() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let (c, _) = core(&root);
    let repo = repo(tmp.path());
    let canon = std::fs::canonicalize(&repo).unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    // 登録済みの作業フォルダ以外では開かない（パスは受け取らない）
    assert!(c.shell_open("project:missing", 24, 80).is_err());
    assert!(c.shell_open("/etc", 24, 80).is_err());
    let v = c.shell_open(&format!("project:{pid}"), 24, 80).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("sh_"));
    assert_eq!(v["label"], "リポ (x) · main");
    assert_eq!(v["live"], true);
    assert!(c.is_shell(&id));

    let buf = Arc::new(PMutex::new(Vec::<u8>::new()));
    let b2 = buf.clone();
    c.supervisor
        .attach(
            &id,
            Box::new(move |_, bytes| {
                b2.lock().extend_from_slice(bytes);
                true
            }),
        )
        .unwrap();
    let out = || String::from_utf8_lossy(&buf.lock()).to_string();
    // 作業フォルダで起動し、親セッション・yokeの変数は渡さない
    c.session_input(
        &id,
        b"pwd; echo CC=${CLAUDECODE:-none} TP=$TERM_PROGRAM R=$((40+2))\n",
    )
    .unwrap();
    assert!(wait_until(10, || out().contains("R=42")), "{}", out());
    assert!(
        out().contains(&canon.to_string_lossy().to_string()),
        "{}",
        out()
    );
    assert!(out().contains("CC=none TP=yoke"), "{}", out());
    assert_eq!(c.shell_list(None).len(), 1);

    // 待機中は「実行中」ではない
    assert!(wait_until(5, || c
        .shell_list(Some(std::slice::from_ref(&id)))[0]["busy"]
        == false));
    // 前面でプロセスが動いているときは、閉じる前に確認を求める
    c.session_input(&id, b"sleep 30\n").unwrap();
    assert!(wait_until(5, || c
        .shell_list(Some(std::slice::from_ref(&id)))[0]["busy"]
        == true));
    assert_eq!(
        c.shell_list(Some(std::slice::from_ref(&id)))[0]["foreground"],
        "sleep"
    );
    let e = c.shell_close(&id, false).unwrap_err();
    assert_eq!(e.code, ErrorCode::Conflict);
    assert!(e.message.contains("sleep"), "{}", e.message);
    assert!(c.supervisor.is_live(&id));
    // 確認後に閉じる：シェル（SIGINT/SIGTERMを無視する対話シェル）とsleepが止まり、記録が消える
    let started = Instant::now();
    c.shell_close(&id, true).unwrap();
    assert!(wait_until(10, || !c.is_shell(&id)));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    assert!(!c.supervisor.is_live(&id));
    assert!(c.shell_list(None).is_empty());

    // シェルが自分で終了した場合は記録を残し、閉じる操作で消す
    let id2 = c.shell_open(&format!("project:{pid}"), 24, 80).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.session_input(&id2, b"exit 3\n").unwrap();
    // 止まったことと終了コードの記録には、わずかな差がある
    assert!(wait_until(10, || {
        let sh = &c.shell_list(Some(std::slice::from_ref(&id2)))[0];
        sh["live"] == false && !sh["exit"].is_null()
    }));
    assert_eq!(
        c.shell_list(Some(std::slice::from_ref(&id2)))[0]["exit"]["exitCode"],
        3
    );
    c.shell_close(&id2, false).unwrap();
    assert!(!c.is_shell(&id2));

    // 終了確認（DEC-20261129-quit-confirmation）：待機中のシェルは含めず、コマンドの実行中なら含める。AIのセッションには数えない
    let id3 = c.shell_open(&format!("project:{pid}"), 24, 80).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(wait_until(10, || c.quit_blockers().is_empty()));
    c.session_input(&id3, b"sleep 30\n").unwrap();
    assert!(wait_until(10, || c.quit_blockers().iter().any(
        |b| b["kind"] == "shell" && b["id"] == id3.as_str() && b["foreground"] == "sleep"
    )));
    assert!(c.live_run_summaries().is_empty());
    c.shell_close(&id3, true).unwrap();
    assert!(wait_until(10, || !c.is_shell(&id3)));

    // 終了時は、確認に出さない待機中のシェルも止める
    let id4 = c.shell_open(&format!("project:{pid}"), 24, 80).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(wait_until(10, || c.quit_blockers().is_empty()));
    c.stop_all_for_quit(Duration::from_secs(6));
    assert!(wait_until(10, || !c.supervisor.is_live(&id4)));

    // 設定で無効にできる
    c.update_settings(&json!({ "shellPanesEnabled": false }))
        .unwrap();
    assert_eq!(
        c.shell_open(&format!("project:{pid}"), 24, 80)
            .unwrap_err()
            .code,
        ErrorCode::Unsupported
    );
    c.shutdown();
}

/// DEC-20261203-open-outside-files：チャットに出た作業フォルダの外の絶対パス。一時フォルダの普通のファイルは解決して表示・エディタで開ける。
/// 隠しファイル・鍵の名前・yokeのデータ・ホームと一時フォルダの外は候補にせず、直接渡しても断る。
#[test]
fn outside_files_named_by_absolute_path_open_only_in_safe_places() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let target = format!("project:{pid}");
    // tempdir の既定の名前（.tmpXXXX）は隠しフォルダなので、見える名前にする
    let elsewhere = tempfile::Builder::new()
        .prefix("yoke-outside")
        .tempdir()
        .unwrap();
    let doc = elsewhere.path().join("review round3.md");
    std::fs::write(&doc, "# 外の資料\n").unwrap();
    std::fs::write(elsewhere.path().join(".env.md"), "SECRET=1").unwrap();
    std::fs::write(elsewhere.path().join("server.pem"), "-----BEGIN").unwrap();
    std::fs::write(tmp.path().join("data").join("note.md"), "yoke").unwrap();

    let real = std::fs::canonicalize(&doc).unwrap();
    let abs = doc.to_string_lossy().to_string();
    let r = c.file_ref_resolve(&target, &abs).unwrap();
    let cands = r["candidates"].as_array().unwrap();
    assert_eq!(cands.len(), 1, "{r}");
    assert_eq!(cands[0]["outside"], true);
    assert_eq!(cands[0]["path"], real.to_string_lossy().as_ref());
    assert_eq!(
        c.file_ref_exists(&target, std::slice::from_ref(&abs))
            .unwrap(),
        vec![true]
    );
    // 返したパスで表示できる
    let v = c
        .file_view(&target, cands[0]["path"].as_str().unwrap(), None)
        .unwrap();
    assert_eq!(v["kind"], "markdown");

    let bad: Vec<String> = [
        elsewhere.path().join(".env.md"),
        elsewhere.path().join("server.pem"),
        tmp.path().join("data").join("note.md"),
        PathBuf::from("/etc/hosts"),
    ]
    .iter()
    .map(|p| p.to_string_lossy().to_string())
    .collect();
    assert_eq!(
        c.file_ref_exists(&target, &bad).unwrap(),
        vec![false, false, false, false]
    );
    for p in &bad {
        assert!(c.file_view(&target, p, None).is_err(), "{p}");
        assert!(c.editor_open_file(&target, p, None).is_err(), "{p}");
    }
    // 相対パスの `..` での脱出は今までどおり断る
    assert!(
        c.file_view(&target, "../../review round3.md", None)
            .is_err()
    );
    c.shutdown();
}
