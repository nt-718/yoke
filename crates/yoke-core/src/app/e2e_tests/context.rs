use super::*;

/// DEC-20261205-context-estimate-and-measure：起動前に CLI が読む指示ファイルを見積もり、起動後は status line の current_usage・
/// InstructionsLoaded・圧縮の SessionStart から実際の量を残す
#[test]
fn context_is_estimated_before_launch_and_measured_after() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    std::fs::write(
        repo.join("CLAUDE.md"),
        "# ルール\n日本語の指示\n@docs/x.md\n@nothing.md\n",
    )
    .unwrap();
    std::fs::create_dir_all(repo.join("docs")).unwrap();
    std::fs::write(repo.join("docs/x.md"), "imported rules").unwrap();
    std::fs::create_dir_all(repo.join(".claude/rules")).unwrap();
    std::fs::write(
        repo.join(".claude/rules/scoped.md"),
        "---\npaths:\n  - src/**\n---\nscoped",
    )
    .unwrap();
    std::fs::write(repo.join("AGENTS.md"), "codex only").unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "t", "直して").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();

    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" }, "initialPrompt": true }))
        .unwrap();
    let ctx = &pv["context"];
    // エージェントなしの既定はリポジトリの設定まで（DEC-20261212-agentless-repo-settings）。CLAUDE.md は読む
    assert_eq!(ctx["cliContext"], "project", "エージェントなしは設定の文脈");
    let src = |name: &str| -> Value {
        ctx["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["path"].as_str().is_some_and(|p| p.ends_with(name)))
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(src("/CLAUDE.md")["load"], "start");
    assert_eq!(src("docs/x.md")["load"], "start");
    assert_eq!(src("docs/x.md")["kind"], "import");
    assert_eq!(src("scoped.md")["load"], "conditional");
    assert!(
        src("AGENTS.md").is_null(),
        "Claude Code は AGENTS.md を起動時に読まない"
    );
    assert_eq!(ctx["missingImports"][0]["target"], "nothing.md");
    let first_msg = ctx["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["kind"] == "prompt")
        .unwrap();
    assert_eq!(first_msg["tokens"], 3, "依頼文（3文字）");
    assert!(ctx["startTokens"].as_u64().unwrap() > 10);
    assert!(ctx["measured"].is_null(), "まだ測っていない");
    assert!(!pv.to_string().contains("imported rules"), "中身は返さない");

    let run = c
        .session_launch("ctx-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || run_row(&c, &run)["ctxFirstTokens"].as_i64()
            == Some(25000)),
        "{}",
        text(&out)
    );
    let row = run_row(&c, &run);
    assert_eq!(row["context"]["usedTokens"], 25000);
    assert_eq!(row["ctxEstimate"]["startTokens"], ctx["startTokens"]);
    let loads: Vec<(String, String)> =
        c.db.with(|x| {
            let mut st =
                x.prepare("SELECT path, load_reason FROM run_instruction_loads WHERE run_id=?1")?;
            let v = st
                .query_map([&run], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })
        .unwrap();
    assert_eq!(loads.len(), 1);
    assert!(loads[0].0.ends_with("CLAUDE.md") && loads[0].1 == "session_start");
    c.session_input(&run, b"yes\n").unwrap();
    assert!(
        wait_until(15, || run_row(&c, &run)["ctxCompactions"] == 1
            && run_row(&c, &run)["ctxPeakTokens"] == 60000),
        "{:?}",
        run_row(&c, &run)
    );
    assert_eq!(
        run_row(&c, &run)["ctxFirstTokens"],
        25000,
        "最初の量は変えない"
    );
    // 圧縮の後に最初の依頼を戻す（DEC-20261205-reinject-first-request）
    assert_eq!(pv["integration"]["recallAfterCompact"], true);
    assert!(
        wait_until(5, || text(&out).contains("RECALL[# yoke")
            && text(&out).contains("直して ]")),
        "{}",
        text(&out)
    );
    c.session_input(&run, b"bye\n").unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));

    // 振り返り（DEC-20261205-context-review）：セッション1つの文脈と、最近の会話の量
    let rc = c.run_context(&run).unwrap();
    assert_eq!(
        (
            rc["firstTokens"].clone(),
            rc["peakTokens"].clone(),
            rc["compactions"].clone(),
            rc["resumed"].clone()
        ),
        (json!(25000), json!(60000), json!(1), json!(false))
    );
    assert_eq!(rc["loads"].as_array().unwrap().len(), 1);
    assert_eq!(rc["loads"][0]["loadReason"], "session_start");
    let recent = c.context_recent(&json!({})).unwrap();
    assert_eq!(recent["runs"][0]["runId"], run.as_str());
    // ダッシュボードの絞り込み（プロジェクト・CLI）に合わせる（DEC-20261213-dashboard-filters）
    let n = |f: Value| {
        c.context_recent(&f).unwrap()["runs"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(n(json!({ "adapter": "claude_code" })), 1);
    assert_eq!(n(json!({ "adapter": "codex" })), 0);
    assert_eq!(n(json!({ "projectId": "no-such-project" })), 0);
    let (code, v) = cli(&c, None, &["session", "context", &run]);
    assert_eq!(
        (code, v["data"]["peakTokens"].clone()),
        (0, json!(60000)),
        "{v}"
    );
    let (code, v) = cli(&c, None, &["context", "recent", "--days", "7"]);
    assert_eq!(
        (code, v["data"]["runs"][0]["runId"].clone()),
        (0, json!(run)),
        "{v}"
    );
    // 次の起動計画には、同じ設定で前回測れた量を添える
    let pv2 = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(pv2["context"]["measured"]["tokens"], 25000);
    assert_eq!(pv2["context"]["measured"]["runId"], run.as_str());

    // 選んだものだけ（DEC-20261128-agent-only-knowledge）：CLI の指示ファイルは読まないので、数えるのは yoke が足す分だけ
    let prof = c
        .profile_save(None, "絞る", &serde_json::from_value(json!({
            "adapter": "claude_code", "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" },
            "instructions": "レビューだけ", "cliContext": "selected"
        })).unwrap(), None)
        .unwrap();
    let pv3 = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": prof["id"], "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let c3 = &pv3["context"];
    assert_eq!(c3["cliContext"], "selected");
    assert!(
        c3["sources"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["path"].is_string())
            .all(|s| s["load"] == "skipped")
    );
    assert!(c3["skippedTokens"].as_u64().unwrap() > 0);
    assert!(c3["measured"].is_null(), "設定が違う実測は使わない");
    let yoke_rows: Vec<&Value> = c3["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "yoke")
        .collect();
    assert!(
        yoke_rows
            .iter()
            .any(|s| s["label"] == "役割の指示" || s["label"] == "Role instructions")
    );

    // 会話の量の目安（DEC-20261205-context-gauge-warning）：0 か 1万〜200万
    assert_eq!(c.settings().unwrap()["contextWarnTokens"], 200_000);
    assert!(
        c.update_settings(&json!({ "contextWarnTokens": 5 }))
            .is_err()
    );
    assert!(
        c.update_settings(&json!({ "contextWarnTokens": 0 }))
            .is_ok()
    );
    assert!(
        c.update_settings(&json!({ "contextWarnTokens": 300_000 }))
            .is_ok()
    );
    assert_eq!(c.settings().unwrap()["contextWarnTokens"], 300_000);
}

/// DEC-20261205-auto-compact-threshold：自動で圧縮する量。設定の既定 → エージェントの値（0 は CLI の既定）。Claude Code は
/// --autocompact、Codex は -c model_auto_compact_token_limit
#[test]
fn autocompact_size_is_passed_from_setting_or_agent() {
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

    // 既定（0）では渡さない
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(pv["autocompact"]["tokens"], 0);
    assert_eq!(pv["autocompact"]["applied"], false);
    assert!(!pv["argvPublic"].to_string().contains("--autocompact"));

    assert!(
        c.update_settings(&json!({ "autocompactTokens": 50_000 }))
            .is_err()
    );
    c.update_settings(&json!({ "autocompactTokens": 200_000 }))
        .unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(
        pv["autocompact"],
        json!({ "tokens": 200_000, "source": "setting", "applied": true })
    );
    assert!(
        pv["argvPublic"]
            .to_string()
            .contains("\"--autocompact\",\"200000\""),
        "{}",
        pv["argvPublic"]
    );
    let run = c
        .session_launch("ac-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("AUTOCOMPACT[200000]")),
        "{}",
        text(&out)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();

    // エージェントの 0 は CLI の既定（設定より優先）
    let cfg = |adapter: &str, ac: Value| -> crate::domain::profile::ProfileConfig {
        serde_json::from_value(json!({
            "adapter": adapter, "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": false, "statusline": false, "telemetry": false, "statuslineMode": "wrap" },
            "autocompactTokens": ac
        }))
        .unwrap()
    };
    let p0 = c
        .profile_save(None, "既定", &cfg("claude_code", json!(0)), None)
        .unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": p0["id"], "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(
        pv["autocompact"],
        json!({ "tokens": 0, "source": "agent", "applied": false })
    );
    assert!(
        c.profile_save(None, "小さい", &cfg("claude_code", json!(5_000)), None)
            .is_err()
    );

    // Codex
    let codex = tmp.path().join("bin").join("codex");
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; exit 0;; esac\nfor a in \"$@\"; do printf 'ARG[%s]\\n' \"$a\"; done\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let pc = c
        .profile_save(None, "codex", &cfg("codex", json!(300_000)), None)
        .unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": pc["id"], "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(pv["autocompact"]["applied"], true);
    let run = c
        .session_launch("ac-2", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out)
            .contains("ARG[model_auto_compact_token_limit=300000]")),
        "{}",
        text(&out)
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
}
