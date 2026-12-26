use super::*;

/// スキル（DEC-20261128-cli-skill-management）：フォルダの登録・作成・チェック・配置（plan→apply）・有効/無効・ファイル保存・配置の解除を
/// yoke-cli から通す。名前での指定と同名の曖昧さ、ファイルを消さない登録解除、監査記録、run からの確認の文面。
#[test]
fn cli_skill_source_deploy_toggle_and_file() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let pid = std::process::id();
    let ok = |args: &[&str]| {
        let (code, v) = cli(&c, None, args);
        assert_eq!(code, 0, "{args:?}: {v}");
        v["data"].clone()
    };

    // 候補：Claude Code の個人のフォルダ（テストでは隔離した CLAUDE_CONFIG_DIR）
    let cands = ok(&["skill", "source", "candidates"]);
    let personal = isolated_env().join("claude/skills");
    assert!(
        cands
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["adapter"] == "claude_code"
                && Path::new(x["path"].as_str().unwrap()) == personal),
        "{cands}"
    );

    // 候補にないフォルダは「ネイティブ」として登録。ファイルは変えない
    let src = tmp.path().join("my-skills");
    let native_name = format!("cli-native-{pid}");
    std::fs::create_dir_all(src.join(&native_name)).unwrap();
    let md = format!("---\nname: {native_name}\ndescription: 登録のテスト\n---\n本文\n");
    std::fs::write(src.join(&native_name).join("SKILL.md"), &md).unwrap();
    let added = ok(&["skill", "source", "add", src.to_str().unwrap()]);
    assert_eq!(added["skillCount"], 1, "{added}");
    let (code, r) = cli(&c, None, &["skill", "source", "add", "relative/dir"]);
    assert_eq!(code, 1, "存在しないフォルダは登録しない: {r}");
    let natives = ok(&["skill", "list", "--kind", "native"]);
    assert!(
        natives
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["name"] == native_name.as_str())
    );
    assert_eq!(
        ok(&["skill", "get", &native_name])["sourceKind"],
        "native_reference"
    );

    // 作成 → チェック → 配置（--yes なし・計画なしは拒否）
    let name = format!("cli-skill-{pid}");
    let created = ok(&[
        "skill",
        "create",
        "--name",
        &name,
        "--description",
        "CLIから作ったスキル",
        "--body",
        "手順",
    ]);
    let id = created["id"].as_str().unwrap().to_string();
    let (code, r) = cli(
        &c,
        None,
        &[
            "skill",
            "create",
            "--name",
            "Bad Name",
            "--description",
            "x",
        ],
    );
    assert_eq!(code, 1, "{r}");
    assert_eq!(
        ok(&["skill", "check", &name])["diagnostics"]
            .as_array()
            .map(|a| a.iter().filter(|d| d["severity"] == "error").count()),
        Some(0)
    );
    let (code, r) = cli(
        &c,
        None,
        &[
            "skill",
            "deploy",
            &name,
            "--cli",
            "claude_code",
            "--to",
            "personal",
        ],
    );
    assert_eq!(code, 1, "計画IDも --yes もなければ書き込まない: {r}");
    let (code, r) = cli(
        &c,
        None,
        &[
            "skill",
            "deploy-plan",
            &name,
            "--cli",
            "codex",
            "--to",
            "project",
        ],
    );
    assert_eq!(code, 1, "プロジェクトIDが要る: {r}");
    let plan = ok(&[
        "skill",
        "deploy-plan",
        &name,
        "--cli",
        "claude_code",
        "--to",
        "personal",
    ]);
    let dest = PathBuf::from(plan["dest"].as_str().unwrap());
    assert_eq!(dest, personal.join(&name));
    assert!(!dest.exists(), "プレビューでは書き込まない");
    let plan_id = plan["planId"].as_str().unwrap().to_string();
    let summary = c.describe_act("skill_deploy_apply", &json!({ "planId": plan_id }));
    assert!(
        summary.contains(&name) && summary.contains("Claude Code"),
        "{summary}"
    );
    let dep = ok(&["skill", "deploy", "--plan", &plan_id]);
    assert!(dest.join("SKILL.md").exists());
    let (code, _) = cli(&c, None, &["skill", "deploy", "--plan", &plan_id]);
    assert_ne!(code, 0, "計画は1回だけ");
    let got = ok(&["skill", "get", &id]);
    assert_eq!(got["availability"]["claudeCode"]["state"], "deployed");
    let dep_id = dep["deploymentId"].as_str().unwrap().to_string();

    // 有効/無効（Claude Code の個人設定の skillOverrides）
    let settings = isolated_env().join("claude/settings.json");
    let tp = ok(&[
        "skill",
        "toggle-plan",
        &name,
        "--cli",
        "claude_code",
        "--disable",
    ]);
    assert!(
        tp["diff"]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["tag"] == "+")
    );
    ok(&["skill", "toggle", "--plan", tp["planId"].as_str().unwrap()]);
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(v["skillOverrides"][&name], "off");
    ok(&[
        "skill",
        "toggle",
        &name,
        "--cli",
        "claude_code",
        "--enable",
        "--yes",
    ]);
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert!(v["skillOverrides"].get(&name).is_none(), "{v}");

    // ファイルの保存（読み込んだときの hash で。違えば競合）
    let f = ok(&["skill", "file", "get", &name]);
    let body = tmp.path().join("SKILL.md");
    std::fs::write(
        &body,
        format!("---\nname: {name}\ndescription: 更新した説明\n---\n新しい手順\n"),
    )
    .unwrap();
    let (code, r) = cli(
        &c,
        None,
        &[
            "skill",
            "file",
            "put",
            &name,
            "SKILL.md",
            "--from",
            body.to_str().unwrap(),
            "--expected-hash",
            "deadbeef",
        ],
    );
    assert_eq!(code, 2, "{r}");
    let saved = ok(&[
        "skill",
        "file",
        "put",
        &name,
        "SKILL.md",
        "--from",
        body.to_str().unwrap(),
        "--expected-hash",
        f["hash"].as_str().unwrap(),
    ]);
    assert_eq!(saved["revision"], 2, "{saved}");

    // 同名が2件になると名前では指せない（IDなら指せる）
    let dup = ok(&["skill", "duplicate", &id]);
    let (code, r) = cli(&c, None, &["skill", "get", &name]);
    assert_eq!(code, 1, "{r}");
    assert!(r["error"]["message"].as_str().unwrap().contains("IDで指定"));
    ok(&["skill", "get", dup["id"].as_str().unwrap()]);

    // 配置を外す（コピーは管理領域へ移す）・登録解除（ファイルは残す）
    ok(&["skill", "undeploy", &dep_id]);
    assert!(!dest.exists());
    ok(&["skill", "source", "remove", added["id"].as_str().unwrap()]);
    assert_eq!(
        std::fs::read_to_string(src.join(&native_name).join("SKILL.md")).unwrap(),
        md
    );
    let (code, _) = cli(&c, None, &["skill", "get", &native_name]);
    assert_eq!(code, 4);

    let audit = c.control_audit_list(100).unwrap();
    for m in [
        "skill_source_add",
        "skill_create",
        "skill_deploy_apply",
        "skill_toggle_apply",
        "skill_save_file",
        "skill_undeploy",
    ] {
        assert!(audit.iter().any(|a| a["method"] == m), "{m} の監査記録");
    }
    c.shutdown();
}

/// エージェントの取り込み・書き出し：新規・更新・競合・検証エラー・対象なしの終了コード。監査記録。
#[test]
fn cli_agent_import_export_exit_codes_and_audit() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let sock = c.control_socket_path().unwrap();
    assert_eq!(
        std::fs::metadata(&sock).unwrap().permissions().mode() & 0o777,
        0o600
    );

    let (code, st) = cli(&c, None, &["status"]);
    assert_eq!(code, 0, "{st}");
    assert_eq!(st["data"]["caller"]["kind"], "human");
    assert_eq!(st["data"]["mode"], "real");

    let k = c
        .knowledge_save(
            &json!({ "title": "規約", "body": "12観点", "kind": "rule", "scopeKind": "personal" }),
        )
        .unwrap();
    let f = tmp.path().join("reviewer.md");
    std::fs::write(
        &f,
        "---\nname: かんりくんAIレビュー\nicon: 🔍\ndescription: 差分を規約でレビューする\ntools: Read, Grep\nknowledge: [規約]\n---\n# 役割\n12観点で見る\n",
    )
    .unwrap();
    let path = f.to_str().unwrap();
    let (code, r) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(code, 0, "{r}");
    let d = &r["data"];
    assert_eq!(d["created"], true);
    assert_eq!(d["revision"], 1);
    assert_eq!(d["ignored"], json!(["tools"]));
    let id = d["id"].as_str().unwrap().to_string();
    let p = c.profile_get(&id).unwrap();
    assert_eq!(p["config"]["summary"], "差分を規約でレビューする");
    assert_eq!(p["config"]["knowledgeIds"], json!([k["id"]]));
    assert_eq!(p["config"]["instructions"], "# 役割\n12観点で見る");

    // 同じ名前は更新（版が1つ増える）。書いていない項目（knowledge）は残す
    std::fs::write(
        &f,
        "---\nname: かんりくんAIレビュー\nmodel: opus\n---\n新しい指示\n",
    )
    .unwrap();
    let (code, r) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(
        (r["data"]["created"].clone(), r["data"]["revision"].clone()),
        (json!(false), json!(2))
    );
    let p = c.profile_get(&id).unwrap();
    assert_eq!(p["config"]["model"], "opus");
    assert_eq!(p["config"]["knowledgeIds"], json!([k["id"]]));
    assert_eq!(p["config"]["icon"], "🔍");

    // --new で同名 → 競合(2)、名前なし → 検証(1)、知らない知識 → 検証(1)、対象なし → 4
    let (code, r) = cli(&c, None, &["agent", "import", path, "--new"]);
    assert_eq!(
        (code, r["error"]["code"].as_str()),
        (2, Some("CONFLICT")),
        "{r}"
    );
    std::fs::write(&f, "---\nicon: x\n---\n").unwrap();
    let (code, r) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(
        (code, r["error"]["code"].as_str()),
        (1, Some("VALIDATION")),
        "{r}"
    );
    std::fs::write(&f, "---\nname: 別\nknowledge: [ない知識]\n---\n").unwrap();
    let (code, r) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(code, 1, "{r}");
    assert!(r["error"]["message"].as_str().unwrap().contains("ない知識"));
    std::fs::write(&f, "---\nname: 秘密\nargs: [\"--api-key=sk-abc\"]\n---\n").unwrap();
    let (code, _) = cli(&c, None, &["agent", "import", path]);
    assert_eq!(code, 1, "秘密値らしい引数は画面からの保存と同じく拒否");
    let (code, r) = cli(&c, None, &["agent", "get", "いない"]);
    assert_eq!((code, r["error"]["code"].as_str()), (4, Some("NOT_FOUND")));
    let (code, _) = cli(&c, None, &["agent", "import", "/nonexistent/x.md"]);
    assert_eq!(code, 1);

    // 書き出し → 取り込み直すと同じ内容（版は増える）
    let out = tmp.path().join("out.md");
    let (code, r) = cli(
        &c,
        None,
        &[
            "agent",
            "export",
            "かんりくんAIレビュー",
            "-o",
            out.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{r}");
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(
        text.contains("knowledge: [\"規約\"]") && text.contains("新しい指示"),
        "{text}"
    );
    let (code, _) = cli(
        &c,
        None,
        &["agent", "export", &id, "-o", out.to_str().unwrap()],
    );
    assert_eq!(code, 1, "既存のファイルは --force なしで上書きしない");
    let (code, r) = cli(&c, None, &["agent", "import", out.to_str().unwrap()]);
    assert_eq!((code, r["data"]["revision"].clone()), (0, json!(3)));
    let p = c.profile_get(&id).unwrap();
    assert_eq!(p["config"]["model"], "opus");
    assert_eq!(p["config"]["knowledgeIds"], json!([k["id"]]));

    // 監査記録：write の成功・失敗を残す。本文は残さない
    let audit = c.control_audit_list(50).unwrap();
    assert!(audit.iter().any(|a| a["method"] == "agent_import"
        && a["outcome"] == "ok"
        && a["callerKind"] == "human"));
    assert!(
        audit
            .iter()
            .any(|a| a["method"] == "agent_import" && a["outcome"] == "error")
    );
    assert!(!audit.iter().any(|a| a.to_string().contains("12観点")));
    assert!(
        !audit.iter().any(|a| a["method"] == "agent_get"),
        "read は記録しない"
    );

    // 未知のメソッド・本体の終了後は接続できない(3)
    c.shutdown();
    assert!(!sock.exists());
    let (code, r) = cli_at(&sock, None, &["status"]);
    assert_eq!(
        (code, r["error"]["code"].as_str()),
        (3, Some("UNAVAILABLE"))
    );
}
