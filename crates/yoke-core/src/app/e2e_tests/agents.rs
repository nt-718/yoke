use super::*;

/// エージェント定義の「役割の指示」（DEC-20261127-agent-role-instructions）：Claudeは --append-system-prompt、Codexは -c developer_instructions で、
/// そのセッションだけに渡す。リポジトリには書き込まない。起動プレビュー・保存する引数に本文を残さない。
/// 読み込む文脈（DEC-20261128-agent-only-knowledge）：項目のないエージェントは「選んだものだけ」（--setting-sources "" --strict-mcp-config、
/// auto memory なし）。project はリポジトリの設定だけ、all とエージェントなしの起動はCLIのまま。Codex は絞れない。
#[test]
fn agent_context_is_limited_to_selected_by_default() {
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
    let agent = |name: &str, adapter: &str, ctx: Option<&str>| {
        let mut v = json!({
            "adapter": adapter, "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
        });
        if let Some(x) = ctx {
            v["cliContext"] = json!(x);
        }
        let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(v).unwrap();
        c.profile_save(None, name, &cfg, None).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let launch_output = |req: Value, marker: &str| -> (Value, String) {
        let pv = c.session_plan_launch(&req).unwrap();
        let run = c
            .session_launch(&crate::util::new_id("req"), pv["planId"].as_str().unwrap())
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
        let text = || String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n");
        assert!(wait_until(15, || text().contains(marker)), "{}", text());
        c.session_stop(&run, crate::adapters::pty::StopMode::Force)
            .unwrap();
        assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
        (pv, text())
    };
    let item = |pv: &Value| {
        pv["resolved"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["key"] == "context")
            .unwrap()
            .clone()
    };

    // 既定（項目なし）＝選んだものだけ
    let a = agent("既定", "claude_code", None);
    let (pv, t) = launch_output(json!({ "taskId": tid, "profileId": a }), "CONTEXT[");
    assert!(t.contains("CONTEXT[sources= strict=1 automem=1]"), "{t}");
    assert_eq!(item(&pv)["applied"], true);
    assert!(
        pv["argvPublic"].to_string().contains("--strict-mcp-config"),
        "{}",
        pv["argvPublic"]
    );
    // リポジトリの設定だけ
    let p = agent("リポジトリ", "claude_code", Some("project"));
    let (_, t) = launch_output(json!({ "taskId": tid, "profileId": p }), "CONTEXT[");
    assert!(
        t.contains("CONTEXT[sources=project,local strict=1 automem=1]"),
        "{t}"
    );
    // CLIのまま
    let all = agent("すべて", "claude_code", Some("all"));
    let (pv, t) = launch_output(json!({ "taskId": tid, "profileId": all }), "CONTEXT[");
    assert!(
        t.contains("CONTEXT[sources=(unset) strict=0 automem=]"),
        "{t}"
    );
    assert_eq!(item(&pv)["requested"], false);
    // エージェントなしの起動は設定の文脈（DEC-20261212-agentless-repo-settings）。既定はリポジトリの設定まで
    let agentless = || {
        launch_output(
            json!({ "taskId": tid, "adapter": "claude_code" }),
            "CONTEXT[",
        )
    };
    let (pv, t) = agentless();
    assert!(
        t.contains("CONTEXT[sources=project,local strict=1 automem=1]"),
        "{t}"
    );
    assert_eq!(item(&pv)["applied"], true);
    assert_eq!(pv["context"]["cliContext"], "project");
    // 選んだものだけ
    c.update_settings(&json!({ "agentlessCliContext": "selected" }))
        .unwrap();
    let (_, t) = agentless();
    assert!(t.contains("CONTEXT[sources= strict=1 automem=1]"), "{t}");
    // CLIのまま
    c.update_settings(&json!({ "agentlessCliContext": "all" }))
        .unwrap();
    let (pv, t) = agentless();
    assert!(t.contains("CONTEXT[sources=(unset) strict=0"), "{t}");
    assert_eq!(pv["context"]["cliContext"], "all");
    assert!(
        c.update_settings(&json!({ "agentlessCliContext": "none" }))
            .is_err(),
        "知らない値は保存しない"
    );
    assert_eq!(c.agentless_cli_context(), "all");
    // 追加の引数との衝突は保存できない
    let bad: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "model": null, "extraArgv": ["--setting-sources", "user"],
        "workingDirectoryPolicy": "existing_cwd",
    }))
    .unwrap();
    assert!(c.profile_save(None, "衝突", &bad, None).is_err());
    // エージェントのファイルで読み書きできる
    let exported = c
        .control_call(None, "agent_export", &json!({ "name": "リポジトリ" }))
        .unwrap();
    assert!(
        exported["content"]
            .as_str()
            .unwrap()
            .contains("context: project"),
        "{exported}"
    );
    // 新しく取り込むファイルに context がなければ project、既にあるものは今の値のまま（DEC-20261219-agents-behavior-knowledge-project）
    let import = |content: &str| {
        c.control_call(None, "agent_import", &json!({ "content": content }))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let context_of = |id: &str| c.profile_get(id).unwrap()["config"]["cliContext"].clone();
    let fresh = import("---\nname: 職人\ncli: claude_code\n---\n短く答える\n");
    assert_eq!(context_of(&fresh), "project");
    let kept = import("---\nname: 既定\ncli: claude_code\n---\n短く答える\n");
    assert_eq!(kept, a);
    assert_eq!(context_of(&kept), "selected");
    assert_eq!(
        c.profile_template().unwrap()["config"]["cliContext"],
        "project"
    );
    c.shutdown();
}

/// モデルの既定（DEC-20261128-default-model）：起動時の指定 > エージェント > 設定の既定 > CLIの既定。yoke-cli からの取得・変更。
#[test]
fn default_model_applies_when_agent_has_none() {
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
    let plan = |extra: Value| {
        let mut req = json!({ "taskId": tid, "adapter": "claude_code" });
        for (k, v) in extra.as_object().unwrap() {
            req[k] = v.clone();
        }
        let p = c.session_plan_launch(&req).unwrap();
        (
            p["model"].clone(),
            p["modelSource"].clone(),
            p["argvPublic"].clone(),
        )
    };
    // 既定は sonnet（設定の初期値）
    let (m, src, argv) = plan(json!({}));
    assert_eq!((m, src), (json!("sonnet"), json!("default")));
    assert!(
        argv.to_string().contains("\"--model\",\"sonnet\""),
        "{argv}"
    );
    // 起動時の指定が先。"" はCLIの既定
    assert_eq!(plan(json!({ "model": "opus" })).1, json!("request"));
    let (m, src, argv) = plan(json!({ "model": "" }));
    assert_eq!((m, src), (Value::Null, json!("cli")));
    assert!(!argv.to_string().contains("--model"));
    // エージェントのモデルが先
    let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "model": "fable", "extraArgv": [], "knowledgeIds": [], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
    }))
    .unwrap();
    let prof = c.profile_save(None, "モデル付き", &cfg, None).unwrap();
    let (m, src, _) = plan(json!({ "profileId": prof["id"], "adapter": null }));
    assert_eq!((m, src), (json!("fable"), json!("agent")));

    // yoke-cli：取得・変更・検証
    let (code, v) = cli(&c, None, &["settings", "default-model"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"], json!({ "claudeCode": "sonnet", "codex": null }));
    let (code, v) = cli(
        &c,
        None,
        &["settings", "default-model", "--cli", "claude_code", ""],
    );
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["claudeCode"].is_null());
    let (m, src, _) = plan(json!({}));
    assert_eq!((m, src), (Value::Null, json!("cli")), "空ならCLIの既定");
    let (code, _) = cli(&c, None, &["settings", "default-model", "bad model!"]);
    assert_eq!(code, 1);
    let (code, v) = cli(
        &c,
        None,
        &["settings", "default-model", "--cli", "codex", "gpt-5-codex"],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["codex"], "gpt-5-codex");
    assert_eq!(c.settings().unwrap()["defaultModelCodex"], "gpt-5-codex");
    c.shutdown();
}

/// エージェントに紐づけたスキル（DEC-20261128-agent-skills-per-session）：Claude Code は起動時に --plugin-dir でそのセッションだけに読み込む。
/// リポジトリ・CLIのスキルのフォルダには書かない。Codex は未対応と表示する。
#[test]
fn agent_skills_are_loaded_per_session_via_plugin_dir() {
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
    let n = std::process::id();
    let managed = c
        .skill_create(&format!("agent-managed-{n}"), "yoke管理", "手順")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let src = tmp.path().join("agent-skills");
    let native_name = format!("agent-native-{n}");
    std::fs::create_dir_all(src.join(&native_name)).unwrap();
    std::fs::write(
        src.join(&native_name).join("SKILL.md"),
        format!("---\nname: {native_name}\ndescription: x\n---\n本文\n"),
    )
    .unwrap();
    std::os::unix::fs::symlink("/etc/hosts", src.join(&native_name).join("hosts")).unwrap();
    c.skill_source_add(&src, None, "t", "native_reference", false)
        .unwrap();
    let native = c.resolve_skill(&native_name).unwrap();
    let cfg = |adapter: &str| -> crate::domain::profile::ProfileConfig {
        serde_json::from_value(json!({
            "adapter": adapter, "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [managed, native],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
        }))
        .unwrap()
    };
    let personal = isolated_env().join("claude/skills");
    let before_personal: Vec<_> = std::fs::read_dir(&personal)
        .map(|d| d.map(|e| e.unwrap().file_name()).collect())
        .unwrap_or_default();
    let before_repo: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();

    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let prof = c
        .profile_save(None, "スキル付き", &cfg("claude_code"), None)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"] }))
        .unwrap();
    let item = |pv: &Value| {
        pv["resolved"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["key"] == "skills")
            .unwrap()
            .clone()
    };
    assert_eq!(item(&pv)["applied"], true, "{}", item(&pv));
    assert!(
        pv["argvPublic"]
            .to_string()
            .contains("<エージェントのスキル 2件>"),
        "{}",
        pv["argvPublic"]
    );
    let run = c
        .session_launch("req-sk-1", pv["planId"].as_str().unwrap())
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
    let text = || String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n");
    assert!(
        wait_until(15, || text().contains("PLUGIN_SKILLS[")),
        "{}",
        text()
    );
    let t = text();
    assert!(
        t.contains(&format!("agent-managed-{n}")) && t.contains(&native_name),
        "{t}"
    );
    let plugin = c.paths.runtime.join(&run).join("skills-plugin");
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(plugin.join(".claude-plugin/plugin.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["name"], "yoke-agent");
    assert!(
        !plugin
            .join("skills")
            .join(&native_name)
            .join("hosts")
            .exists(),
        "symlinkはコピーしない"
    );
    assert_eq!(
        run_row(&c, &run)["integration"]["sessionSkills"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    // 一時フォルダは run の一時ファイル（hooks の設定と同じ場所）。受信トークンの失効時にまとめて消す
    assert!(plugin.starts_with(c.paths.runtime.join(&run)));
    let after_personal: Vec<_> = std::fs::read_dir(&personal)
        .map(|d| d.map(|e| e.unwrap().file_name()).collect())
        .unwrap_or_default();
    assert!(
        !after_personal
            .iter()
            .any(|f| !before_personal.contains(f) && f.to_string_lossy().starts_with("agent-")),
        "CLIのスキルのフォルダに書かない"
    );
    let after_repo: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(before_repo, after_repo, "リポジトリに書かない");

    // Codex：セッション単位では読み込めない（理由を表示し、引数にも付けない）
    let codex = tmp.path().join("bin").join("codex");
    std::fs::create_dir_all(codex.parent().unwrap()).unwrap();
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; exit 0;; esac\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let prof = c
        .profile_save(None, "Codexスキル付き", &cfg("codex"), None)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"] }))
        .unwrap();
    assert_eq!(item(&pv)["applied"], false);
    assert!(item(&pv)["reason"].as_str().unwrap().contains("配置"));
    assert!(!pv["argvPublic"].to_string().contains("plugin-dir"));
    c.shutdown();
}

#[test]
fn agent_instructions_are_passed_at_launch_without_writing_to_repo() {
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
    let k = c
        .knowledge_save(&json!({ "title": "レビュー観点", "body": "セキュリティを先に見る", "kind": "rule", "scopeKind": "project", "scopeId": pid }))
        .unwrap();
    let kid = k["id"].as_str().unwrap().to_string();
    let instructions =
        "あなたはレビュー専用AIです。\n- 差分だけを見る\n- コードは書き換えない \"引用\" $HOME";
    let cfg = |adapter: &str| -> crate::domain::profile::ProfileConfig {
        serde_json::from_value(json!({
            "adapter": adapter, "model": null, "extraArgv": [], "knowledgeIds": [kid], "skillIds": [],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
            "instructions": instructions, "icon": "🔍", "summary": "差分のレビュー用"
        }))
        .unwrap()
    };
    let before: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();

    // Claude Code
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let prof = c
        .profile_save(None, "レビュー専用", &cfg("claude_code"), None)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"] }))
        .unwrap();
    assert_eq!(
        pv["sessionName"], "レビュー専用",
        "名前の指定がなければエージェント名を初期名にする"
    );
    let none = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"], "sessionName": "" }))
        .unwrap();
    assert!(none["sessionName"].is_null(), "空を指定したら名前なし");
    assert_eq!(pv["instructionsChars"], instructions.chars().count());
    assert!(
        pv["argvPublic"].to_string().contains("役割の指示"),
        "{}",
        pv["argvPublic"]
    );
    assert!(
        !pv.to_string().contains("差分だけを見る"),
        "プレビューに本文を出さない"
    );
    let ins = pv["resolved"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "instructions")
        .unwrap()
        .clone();
    assert_eq!(ins["applied"], true);
    let run = c
        .session_launch("req-ag-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let o2 = out.clone();
    let c2 = c.clone();
    let r2 = run.clone();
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
        wait_until(15, || text()
            .contains("コードは書き換えない \"引用\" $HOME")
            && text().contains("セキュリティを先に見る")),
        "{}",
        text()
    );
    let t = text();
    assert!(
        t.contains("SYSTEM_PROMPT[# あなたの役割（yokeのエージェント「レビュー専用」）"),
        "{t}"
    );
    assert!(t.contains("# yokeで選択されたプロジェクト知識"), "{t}");
    assert!(
        !run_row(&c, &run)["argvPublic"]
            .to_string()
            .contains("差分だけ"),
        "保存する引数に本文を残さない"
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    // 経歴（DEC-20261127-agent-icon-and-bio）：エージェントで起動したrunだけを一覧でき、行にエージェントのアイコン・名前が付く
    let claude_agent = prof["id"].as_str().unwrap().to_string();
    let row = run_row(&c, &run);
    assert_eq!(row["agentId"], claude_agent.as_str());
    assert_eq!(row["agentName"], "レビュー専用");
    assert_eq!(row["agentIcon"], "🔍");

    // Codex（引数をそのまま表示する偽のCLI）
    let codex = tmp.path().join("bin").join("codex");
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; echo '  -m, --model <MODEL>'; exit 0;; esac\nfor a in \"$@\"; do printf 'ARG[%s]\\n' \"$a\"; done\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let prof = c
        .profile_save(None, "Codexレビュー", &cfg("codex"), None)
        .unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "profileId": prof["id"] }))
        .unwrap();
    assert!(
        pv["argvPublic"]
            .to_string()
            .contains("developer_instructions=<役割の指示"),
        "{}",
        pv["argvPublic"]
    );
    let run = c
        .session_launch("req-ag-2", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = Arc::new(PMutex::new(Vec::<u8>::new()));
    let o2 = out.clone();
    let c2 = c.clone();
    let r2 = run.clone();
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
        wait_until(15, || text().contains("ARG[developer_instructions=")),
        "{}",
        text()
    );
    let t = text();
    let start =
        t.find("ARG[developer_instructions=").unwrap() + "ARG[developer_instructions=".len();
    // 次の ARG[ までが値（値の中の改行はTOMLの文字列で表す）
    let rest = &t[start..];
    let end = rest.find("]\nARG[").or_else(|| rest.rfind(']')).unwrap();
    let v = &rest[..end];
    let doc: toml_edit::DocumentMut = format!("x = {v}")
        .parse()
        .expect("TOMLの文字列として読める");
    let s = doc["x"].as_str().unwrap();
    assert!(
        s.contains(instructions) && s.contains("セキュリティを先に見る"),
        "{s}"
    );
    assert!(t.contains("ARG[-c]"), "{t}");
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));

    let hist = c
        .session_list(&json!({ "profileId": claude_agent }))
        .unwrap();
    assert_eq!(hist.len(), 1, "別のエージェントのrunを含めない");
    assert_eq!(hist[0]["agentName"], "レビュー専用");
    let st = c.profile_get(&claude_agent).unwrap()["stats"].clone();
    assert_eq!(
        (
            st["runs"].as_i64(),
            st["sessions"].as_i64(),
            st["tasks"].as_i64(),
            st["live"].as_i64()
        ),
        (Some(1), Some(1), Some(1), Some(0))
    );
    assert!(st["lastStartedAt"].is_string());
    let list = c.profile_list().unwrap();
    let li = list
        .iter()
        .find(|p| p["id"] == claude_agent.as_str())
        .unwrap();
    assert_eq!(li["runCount"], 1);
    // エージェントなしの起動は経歴に入らず、agentIdはnull
    let plain = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let prun = c
        .session_launch("req-ag-3", plain["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(run_row(&c, &prun)["agentId"].is_null());
    c.session_stop(&prun, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &prun)["processState"] == "exited"));
    assert_eq!(
        c.session_list(&json!({ "profileId": claude_agent }))
            .unwrap()
            .len(),
        1
    );

    let after: Vec<_> = std::fs::read_dir(&repo)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(before, after, "リポジトリにAGENT.md等を書き込まない");
}

/// DEC-20261205-unused-skill-notice：エージェントのスキルと「必要なときだけ」の知識が、直近の起動で呼ばれた回数。
/// セッション専用のプラグインのスキルは `yoke-agent:<名前>` で呼ばれる
#[test]
fn agent_usage_counts_skill_calls_per_launch_that_had_them() {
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
    let used = c
        .skill_create(&format!("used-{}", std::process::id()), "使う", "手順")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let idle = c
        .skill_create(&format!("idle-{}", std::process::id()), "使わない", "手順")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let k = c.knowledge_save(&json!({ "title": "Deploy notes", "body": "B", "kind": "rule", "scopeKind": "project", "scopeId": pid, "delivery": "on_demand" })).unwrap()["id"].as_str().unwrap().to_string();
    let prof = c.profile_save(None, "u", &serde_json::from_value(json!({
        "adapter": "claude_code", "model": null, "extraArgv": [], "knowledgeIds": [k], "skillIds": [used, idle],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": false, "telemetry": false, "statuslineMode": "wrap" }
    })).unwrap(), None).unwrap();
    let pid_agent = prof["id"].as_str().unwrap().to_string();
    let used_name = c.skill_row(&used).unwrap()["name"]
        .as_str()
        .unwrap()
        .to_string();
    let k_skill = crate::domain::knowledge_layers::skill_name(&k, "Deploy notes");
    for i in 0..3 {
        let pv = c.session_plan_launch(&json!({ "taskId": tid, "profileId": pid_agent, "workspace": { "kind": "project" } })).unwrap();
        let run = c
            .session_launch(&format!("au-{i}"), pv["planId"].as_str().unwrap())
            .unwrap()["runId"]
            .as_str()
            .unwrap()
            .to_string();
        if i == 0 {
            for name in [
                format!("yoke-agent:{used_name}"),
                format!("yoke-agent:{k_skill}"),
            ] {
                c.ingest_hook(&run, Some(10), &json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Skill", "tool_input": { "skill": name }, "tool_use_id": format!("tu-{name}") })).unwrap();
            }
        }
        c.session_stop(&run, crate::adapters::pty::StopMode::Force)
            .unwrap();
    }
    let u = c.agent_usage(&pid_agent).unwrap();
    assert_eq!(u["runs"], 3);
    let skill = |id: &str| {
        u["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        (
            skill(&used)["invocations"].clone(),
            skill(&used)["unused"].clone()
        ),
        (json!(1), json!(false))
    );
    assert_eq!(
        (
            skill(&idle)["launches"].clone(),
            skill(&idle)["unused"].clone()
        ),
        (json!(3), json!(true))
    );
    assert_eq!(u["knowledge"][0]["invocations"], 1, "{u}");
    // 呼び出しは名前から本体のスキルに結び付く
    let linked: i64 =
        c.db.with(|x| {
            Ok(x.query_row(
                "SELECT count(*) FROM skill_invocations WHERE skill_id=?1",
                [&used],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(linked, 1);
    let (code, v) = cli(&c, None, &["agent", "usage", "u"]);
    assert_eq!((code, v["data"]["runs"].clone()), (0, json!(3)), "{v}");
    c.shutdown();
}

/// スキルのアーカイブ（DEC-20261208-archive-skills）：ファイルは消さず、読み直しでも戻らず、配置中は外せず、戻せる。
#[test]
fn skill_archive_keeps_files_survives_rescan_and_restores() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let pid = std::process::id();
    let ids = |c: &Core, all: bool| -> Vec<String> {
        c.skill_list(&json!({ "includeArchived": all }))
            .unwrap()
            .iter()
            .map(|k| k["id"].as_str().unwrap().to_string())
            .collect()
    };

    // フォルダのスキル：アーカイブしても原本は残り、読み直しで戻らない（内容が変わっても）
    let src = tmp.path().join("arch-skills");
    let name = format!("arch-native-{pid}");
    std::fs::create_dir_all(src.join(&name)).unwrap();
    let md = src.join(&name).join("SKILL.md");
    std::fs::write(
        &md,
        format!("---\nname: {name}\ndescription: x\n---\n本文\n"),
    )
    .unwrap();
    c.skill_source_add(&src, None, "t", "native_reference", false)
        .unwrap();
    let nid = c.skill_list(&json!({ "q": name })).unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = c.skill_archive(&nid, true).unwrap();
    assert_eq!(r["fileDeleted"], false);
    assert!(md.is_file(), "原本は消さない");
    assert!(!ids(&c, false).contains(&nid));
    assert!(ids(&c, true).contains(&nid), "アーカイブ済みも含めれば出る");
    assert!(c.skill_archive(&nid, true).is_err(), "二重に外さない");
    c.skill_scan().unwrap();
    assert!(!ids(&c, false).contains(&nid), "読み直しで戻らない");
    std::fs::write(
        &md,
        format!("---\nname: {name}\ndescription: y\n---\n変更\n"),
    )
    .unwrap();
    c.skill_scan().unwrap();
    assert!(!ids(&c, false).contains(&nid), "原本が変わっても戻らない");
    assert!(
        c.skill_deploy_plan(&nid, Adapter::ClaudeCode, "personal", None)
            .is_err(),
        "アーカイブしたものは配置しない"
    );
    c.skill_archive(&nid, false).unwrap();
    assert!(ids(&c, false).contains(&nid));
    assert!(c.skill_archive(&nid, false).is_err());

    // 原本が消えたことによるアーカイブは「戻す」では戻さない（原本を戻せば読み直しで戻る）
    std::fs::rename(src.join(&name), tmp.path().join("moved")).unwrap();
    c.skill_scan().unwrap();
    assert!(!ids(&c, false).contains(&nid));
    assert!(c.skill_archive(&nid, false).is_err());
    std::fs::rename(tmp.path().join("moved"), src.join(&name)).unwrap();
    c.skill_scan().unwrap();
    assert!(ids(&c, false).contains(&nid));

    // yoke管理のスキル：配置中は外さない。配置を外せばアーカイブできる
    let mid = c
        .skill_create(&format!("arch-managed-{pid}"), "x", "手順")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let plan = c
        .skill_deploy_plan(&mid, Adapter::ClaudeCode, "personal", None)
        .unwrap();
    let dep = c
        .skill_deploy_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    assert_eq!(
        c.skill_archive(&mid, true).unwrap_err().code,
        ErrorCode::Conflict
    );
    c.skill_undeploy(dep["deploymentId"].as_str().unwrap())
        .unwrap();
    c.skill_archive(&mid, true).unwrap();
    assert!(!ids(&c, false).contains(&mid));
    assert!(c.skill_get(&mid).is_ok(), "詳細は開ける（戻すため）");

    // CLI：名前で外す・戻す。list --archived でアーカイブ済みも出す
    let ok = |args: &[&str]| {
        let (code, v) = cli(&c, None, args);
        assert_eq!(code, 0, "{args:?}: {v}");
        v["data"].clone()
    };
    ok(&["skill", "archive", &name]);
    let (code, _) = cli(&c, None, &["skill", "get", &name]);
    assert_ne!(code, 0, "アーカイブしたものは名前で引けない");
    assert!(
        ok(&["skill", "list", "--archived"])
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["id"] == nid.as_str() && !k["archivedAt"].is_null())
    );
    ok(&["skill", "restore", &name]);
    assert_eq!(ok(&["skill", "get", &name])["id"], nid.as_str());
    c.shutdown();
}
