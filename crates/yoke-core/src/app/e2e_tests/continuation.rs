use super::*;

/// DEC-20261205-continue-in-new-session：新しいセッションで続ける。引き継ぎメモ（依頼・途中の指示・最後の返答・変更したファイル）を
/// 最初のメッセージにして、同じ作業フォルダで起動する
#[test]
fn handoff_continues_in_a_new_session_in_the_same_folder() {
    use std::io::Write;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c
        .task_create(&pid, "ログイン", "セッション切れを直す")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    // 会話ログはほかのテストと分ける（fixture のセッションIDを変える）
    let sid = format!("fx-handoff-{}", std::process::id());
    std::fs::write(repo.join(".git/fx-sid"), &sid).unwrap();
    let pv = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" }, "initialPrompt": true, "sessionName": "実装" }))
        .unwrap();
    let run = c
        .session_launch("ho-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("TURN_DONE[1]")),
        "{}",
        text(&out)
    );
    assert!(wait_until(5, || run_row(&c, &run)["nativeSessionId"] == sid.as_str()));
    // 会話ログと、作業フォルダの変更
    let cwd = run_row(&c, &run)["cwd"].as_str().unwrap().to_string();
    let dir = crate::adapters::claude::config_dir()
        .join("projects")
        .join(crate::adapters::transcript::claude_project_dir_name(&cwd));
    std::fs::create_dir_all(&dir).unwrap();
    let mut f = std::fs::File::create(dir.join(format!("{sid}.jsonl"))).unwrap();
    let usage = |n: u64| json!({ "input_tokens": 0, "cache_creation_input_tokens": 0, "cache_read_input_tokens": n, "output_tokens": 10 });
    for l in [
        json!({ "type": "user", "uuid": "u1", "timestamp": crate::util::now_str(), "message": { "role": "user", "content": "セッション切れを直す" } }),
        json!({ "type": "assistant", "uuid": "a1", "timestamp": crate::util::now_str(), "message": { "id": "m1", "role": "assistant", "usage": usage(20_000), "content": [{ "type": "text", "text": "原因を調べます" }] } }),
        json!({ "type": "user", "uuid": "u2", "timestamp": crate::util::now_str(), "message": { "role": "user", "content": "テストも足して" } }),
        json!({ "type": "assistant", "uuid": "a2", "timestamp": crate::util::now_str(), "message": { "id": "m2", "role": "assistant", "usage": usage(20_100), "content": [{ "type": "text", "text": "直してテストを足しました" }] } }),
        json!({ "type": "assistant", "uuid": "a3", "timestamp": crate::util::now_str(), "message": { "id": "m3", "role": "assistant", "usage": usage(20_200), "content": [{ "type": "tool_use", "id": "tu1", "name": "Bash", "input": { "command": "cargo test" } }] } }),
        json!({ "type": "user", "uuid": "u3", "timestamp": crate::util::now_str(), "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "tu1", "content": "x".repeat(4000) }] } }),
        json!({ "type": "assistant", "uuid": "a4", "timestamp": crate::util::now_str(), "message": { "id": "m4", "role": "assistant", "usage": usage(21_300), "content": [] } }),
    ] {
        writeln!(f, "{l}").unwrap();
    }
    std::fs::write(repo.join("login.rs"), "fn main() {}\n").unwrap();

    // 振り返り（DEC-20261205-context-review）：大きかったツールの出力
    let rc = c.run_context(&run).unwrap();
    assert_eq!(rc["heavyOutputs"][0]["tool"], "Bash");
    assert_eq!(rc["heavyOutputs"][0]["summary"], "cargo test");
    assert_eq!(rc["heavyOutputs"][0]["tokens"], 1000);
    // 分析（DEC-20261212-context-trend-analysis）：応答ごとの増え方と、その間に入ったもの・依頼ごと・内訳
    let an = c.context_analysis(&run).unwrap();
    assert_eq!(an["available"], true);
    assert_eq!(an["resumed"], false);
    assert_eq!(an["steps"].as_array().unwrap().len(), 4);
    assert_eq!(an["steps"][3]["delta"], 1100);
    assert_eq!(an["steps"][3]["adds"][0]["tool"], "Bash");
    assert_eq!(an["steps"][3]["adds"][0]["label"], "cargo test");
    assert_eq!(an["steps"][3]["adds"][0]["tokens"], 1000);
    assert_eq!(an["requests"][0]["text"], "セッション切れを直す");
    assert_eq!(an["requests"][1]["text"], "テストも足して");
    assert_eq!(an["requests"][1]["delta"], 1300, "前の依頼の最後の量から");
    assert_eq!(an["requests"][1]["tools"], 1);
    assert_eq!(an["requests"][1]["top"][0]["tool"], "Bash");
    assert_eq!(an["firstTokens"], 20_000);
    assert_eq!(an["current"], 21_300);
    let sum: u64 = an["breakdown"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["tokens"].as_u64().unwrap())
        .sum();
    assert_eq!(sum, 21_300);
    // yoke-cli と同じ入口（読むだけ）
    let via = c.control_call(None, "session_context_analysis", &json!({ "runId": run }));
    assert_eq!(via.unwrap()["current"], 21_300);
    let d = c.session_handoff_draft(&run).unwrap();
    assert_eq!(d["live"], true);
    assert_eq!(d["workspace"]["kind"], "project");
    assert_eq!(d["changedFiles"], 1);
    let t = d["text"].as_str().unwrap();
    for part in [
        "ログイン",
        "実装",
        "セッション切れを直す",
        "- テストも足して",
        "直してテストを足しました",
        "- login.rs",
    ] {
        assert!(t.contains(part), "{part} がない: {t}");
    }
    assert!(
        !t.contains("- セッション切れを直す"),
        "最初の依頼は途中の指示に入れない"
    );

    // 引き継ぎメモを最初のメッセージにして、同じ作業フォルダで起動する
    let msg = format!("{t}\n追記");
    let pv2 = c
        .session_plan_launch(&json!({ "taskId": tid, "adapter": "claude_code", "workspace": d["workspace"], "firstMessage": msg }))
        .unwrap();
    assert_eq!(pv2["initialPrompt"]["send"], true);
    assert_eq!(pv2["cwd"], cwd.as_str());
    assert!(
        !pv2.to_string().contains("直してテストを足しました"),
        "本文は計画に入れない"
    );
    let run2 = c
        .session_launch("ho-2", pv2["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out2 = capture(&c, &run2);
    assert!(
        wait_until(15, || text(&out2).contains("INITIAL_PROMPT[# ")
            && text(&out2).contains("追記]")),
        "{}",
        text(&out2)
    );
    assert!(
        c.session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "firstMessage": "あ".repeat(20_001) })
        )
        .is_err()
    );
    // yoke-cli（DEC-20261205-continue-in-new-session）：--yes がなければメモと計画だけ。--yes で起動して元を止める
    let (code, v) = cli(&c, None, &["session", "continue", &run2]);
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["handoff"].as_str().unwrap().contains("# "), "{v}");
    assert!(v["data"]["plan"]["planId"].is_string());
    let (code, v) = cli(
        &c,
        None,
        &[
            "session",
            "continue",
            &run2,
            "--message",
            "続きをお願いします",
            "--yes",
        ],
    );
    assert_eq!(code, 0, "{v}");
    let run3 = v["data"]["runId"].as_str().unwrap().to_string();
    assert_eq!(v["data"]["stoppedRunId"], run2.as_str());
    let out3 = capture(&c, &run3);
    assert!(
        wait_until(15, || text(&out3)
            .contains("INITIAL_PROMPT[続きをお願いします]")),
        "{}",
        text(&out3)
    );
    assert!(wait_until(15, || run_row(&c, &run2)["processState"] == "exited"));
    for r in [&run, &run3] {
        c.session_stop(r, crate::adapters::pty::StopMode::Force)
            .unwrap();
    }
    c.shutdown();
}

/// 選んだ発言（同じCLIレコード内の1ブロック）までを渡し、後続の発言や後から届いたツール結果を混ぜない。
#[test]
fn fork_chat_at_a_message_keeps_the_source_and_can_switch_cli() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let tid = c.task_create(&pid, "分岐の確認", "最初の依頼").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let other_task = c.task_create(&pid, "別のタスク", "別の依頼").unwrap()["id"].clone();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let sid = format!("fx-fork-{}", std::process::id());
    std::fs::write(repo.join(".git/fx-sid"), &sid).unwrap();
    let plan = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let source = c
        .session_launch("fork-source", plan["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let output = capture(&c, &source);
    assert!(wait_until(15, || text(&output).contains("TURN_DONE[1]")));
    assert!(wait_until(5, || run_row(&c, &source)["nativeSessionId"] == sid));
    let row = run_row(&c, &source);
    let cwd = row["cwd"].as_str().unwrap();
    let dir = crate::adapters::claude::config_dir()
        .join("projects")
        .join(crate::adapters::transcript::claude_project_dir_name(cwd));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{sid}.jsonl"));
    let logs = [
        json!({"type":"user","uuid":"u1","message":{"role":"user","content":[{"type":"text","text":"最初の依頼"},{"type":"image","source":{"type":"base64","media_type":"image/png","data":"AQID"}}]}}),
        json!({"type":"assistant","uuid":"a1","message":{"role":"assistant","content":[{"type":"tool_use","id":"fork-tool","name":"Bash","input":{"command":"tool-input-secret"}}]}}),
        json!({"type":"user","uuid":"u2","message":{"role":"user","content":"別案も調べて"}}),
        json!({"type":"assistant","uuid":"a2","message":{"role":"assistant","content":[{"type":"text","text":"選んだ返答"},{"type":"text","text":"同じレコードの後続-secret"}]}}),
        json!({"type":"user","uuid":"u3","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"fork-tool","content":"未来のツール結果-secret"}]}}),
        json!({"type":"user","uuid":"u4","message":{"role":"user","content":"後続の依頼-secret"}}),
    ].iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n";
    std::fs::write(&file, &logs).unwrap();
    let user = c.session_fork_draft(&source, "u2").unwrap();
    assert!(user["text"].as_str().unwrap().contains("別案も調べて"));
    assert!(!user["text"].as_str().unwrap().contains("選んだ返答"));
    let draft = c
        .control_call(
            None,
            "session_fork_draft",
            &json!({ "runId": source, "itemId": "a2-0" }),
        )
        .unwrap();
    let prompt = draft["text"].as_str().unwrap();
    assert!(
        prompt.contains("最初の依頼")
            && prompt.contains("別案も調べて")
            && prompt.contains("選んだ返答")
    );
    assert!(!prompt.contains("secret"), "{prompt}");
    assert_eq!(draft["located"], "exact");
    assert_eq!(draft["imagesOmitted"], 1);
    assert!(!prompt.contains("AQID"));
    assert!(c.session_fork_draft(&source, "missing").is_err());
    let conv = c.conversation_read(&source, None).unwrap();
    let tool = conv["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "tool")
        .unwrap();
    assert!(
        c.session_fork_draft(&source, tool["id"].as_str().unwrap())
            .is_err()
    );

    let mut request = json!({
        "taskId": tid, "adapter": "claude_code", "profileId": draft["profileId"], "workspace": draft["workspace"],
        "sessionName": draft["sessionName"], "firstMessage": format!("{prompt}\n別の方針で進めて"),
        "forkSource": { "runId": source, "itemId": "a2-0" }
    });
    let mut invalid = request.clone();
    invalid["taskId"] = other_task;
    assert!(c.session_plan_launch(&invalid).is_err());
    invalid = request.clone();
    invalid.as_object_mut().unwrap().remove("firstMessage");
    assert!(c.session_plan_launch(&invalid).is_err());
    invalid = request.clone();
    invalid["resumeSessionId"] = row["sessionId"].clone();
    assert!(c.session_plan_launch(&invalid).is_err());
    let plan = c.session_plan_launch(&request).unwrap();
    assert_eq!(plan["cwd"], cwd);
    assert_eq!(plan["resume"], false);
    assert!(plan["initialPrompt"]["send"].as_bool().unwrap());
    assert!(
        !plan.to_string().contains("選んだ返答"),
        "計画に会話の本文を保存しない"
    );
    // 下書き作成後に元の会話が続いても、確認した本文を送る。
    let appended = format!(
        "{logs}{}\n",
        json!({"type":"user","uuid":"u5","message":{"role":"user","content":"計画後の発言-secret"}})
    );
    std::fs::write(&file, &appended).unwrap();
    let child = c
        .session_launch("fork-child", plan["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let child_out = capture(&c, &child);
    assert!(
        wait_until(15, || text(&child_out).contains("別の方針で進めて")),
        "{}",
        text(&child_out)
    );
    assert!(!text(&child_out).contains("secret"));
    let child_row = run_row(&c, &child);
    assert_ne!(child_row["sessionId"], row["sessionId"]);
    assert_eq!(child_row["forkedFromRunId"], source.as_str());
    assert_eq!(child_row["forkedFromItemId"], "a2-0");
    assert_eq!(
        child_row["parentRunId"],
        Value::Null,
        "CLIプロセスの親子関係と混ぜない"
    );
    assert_eq!(run_row(&c, &source)["processState"], "running");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        appended,
        "元の履歴を書き換えない"
    );

    let codex = tmp.path().join("codex");
    std::fs::write(
        &codex,
        r##"#!/bin/sh
case "$1" in
  --version) echo 'codex-cli 9.9.9'; exit 0;;
  --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; exit 0;;
esac
for a in "$@"; do printf 'ARG[%s]\n' "$a"; done
read x
"##,
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    request["adapter"] = json!("codex");
    request["profileId"] = Value::Null;
    let plan = c.session_plan_launch(&request).unwrap();
    let codex_child = c
        .session_launch("fork-codex", plan["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let codex_out = capture(&c, &codex_child);
    assert!(wait_until(10, || text(&codex_out).contains("選んだ返答")));
    assert!(!text(&codex_out).contains("secret"));
    assert_eq!(
        run_row(&c, &codex_child)["forkedFromRunId"],
        source.as_str()
    );
    assert_eq!(run_row(&c, &source)["processState"], "running");
    // Codexを分岐元にする場合も、選択位置までを抽出する（CLIのID未取得なので推定を明示）。
    let codex_row = run_row(&c, &codex_child);
    let start = chrono::DateTime::parse_from_rfc3339(codex_row["startedAt"].as_str().unwrap())
        .unwrap()
        .with_timezone(&chrono::Local);
    let codex_dir = crate::adapters::codex::codex_home()
        .join("sessions")
        .join(start.format("%Y/%m/%d").to_string());
    std::fs::create_dir_all(&codex_dir).unwrap();
    let codex_log = [
        json!({ "type": "session_meta", "timestamp": codex_row["startedAt"], "payload": { "cwd": cwd } }),
        json!({ "type": "response_item", "payload": { "type": "message", "id": "codex-u1", "role": "user", "content": [{ "type": "input_text", "text": "Codexでの依頼" }] } }),
        json!({ "type": "response_item", "payload": { "type": "message", "id": "codex-a1", "role": "assistant", "content": [{ "type": "output_text", "text": "Codexで選んだ返答" }] } }),
        json!({ "type": "response_item", "payload": { "type": "message", "id": "codex-u2", "role": "user", "content": [{ "type": "input_text", "text": "Codexの後続-secret" }] } }),
    ].iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n";
    std::fs::write(codex_dir.join("rollout-fork-test.jsonl"), codex_log).unwrap();
    let from_codex = c.session_fork_draft(&codex_child, "codex-a1").unwrap();
    assert_eq!(from_codex["adapter"], "codex");
    assert_eq!(from_codex["located"], "estimated");
    assert!(
        from_codex["text"]
            .as_str()
            .unwrap()
            .contains("Codexで選んだ返答")
    );
    assert!(!from_codex["text"].as_str().unwrap().contains("secret"));
    for r in [&source, &child, &codex_child] {
        c.session_stop(r, crate::adapters::pty::StopMode::Force)
            .unwrap();
    }
    c.shutdown();
}

/// CLIを切り替えても、同じタスク・worktree・未コミットの変更を保ち、引き継ぎメモを送る。
#[test]
fn handoff_switches_to_codex_without_carrying_claude_launch_settings() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let task = c
        .task_create(&pid, "切り替え", "セッション切れを直す")
        .unwrap();
    let tid = task["id"].as_str().unwrap().to_string();
    let profile = c
        .profile_save(
            None,
            "Claude専用",
            &c.default_profile_config(Adapter::ClaudeCode),
            None,
        )
        .unwrap();
    let launch = json!({ "profileId": profile["id"], "model": "opus", "permissionMode": "plan" });
    c.task_update(
        &tid,
        task["revision"].as_i64().unwrap(),
        &json!({ "launch": launch }),
    )
    .unwrap();
    c.update_settings(&json!({ "defaultModelCodex": "codex-test-model" }))
        .unwrap();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    let wt_plan = c
        .worktree_plan(&pid, "handoff", "work/handoff", None)
        .unwrap();
    let wt = c
        .worktree_create(wt_plan["planId"].as_str().unwrap())
        .unwrap();
    let pv = c.session_plan_launch(&json!({ "taskId": tid, "workspace": { "kind": "worktree", "id": wt["id"] }, "sessionName": "実装" })).unwrap();
    assert_eq!(pv["profileName"], "Claude専用");
    assert_eq!(pv["model"], "opus");
    let run = c
        .session_launch("switch-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("TURN_DONE[1]")),
        "{}",
        text(&out)
    );
    let cwd = run_row(&c, &run)["cwd"].as_str().unwrap().to_string();
    let changed = Path::new(&cwd).join("login.rs");
    std::fs::write(&changed, "// 未コミットの修正\n").unwrap();

    // 切り替え先が使えなければ起動も停止もしない。
    let (code, _) = cli(
        &c,
        None,
        &["session", "continue", &run, "--cli", "codex", "--yes"],
    );
    assert_ne!(code, 0);
    assert_eq!(run_row(&c, &run)["processState"], "running");
    assert_eq!(c.session_list(&json!({ "taskId": tid })).unwrap().len(), 1);

    let codex = tmp.path().join("codex");
    std::fs::write(
        &codex,
        r##"#!/bin/sh
case "$1" in
  --version) echo 'codex-cli 9.9.9'; exit 0;;
  --help)
    echo 'Usage: codex [OPTIONS] [PROMPT]'
    echo '  -c, --config <key=value>'
    echo '  -m, --model <MODEL>'
    exit 0;;
esac
for a in "$@"; do printf 'ARG[%s]\n' "$a"; done
read x
"##,
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let (code, preview) = cli(&c, None, &["session", "continue", &run, "--cli", "codex"]);
    assert_eq!(code, 0, "{preview}");
    let plan = &preview["data"]["plan"];
    assert_eq!(plan["adapter"], "codex");
    assert_eq!(plan["cwd"], cwd.as_str());
    assert_eq!(plan["worktreeId"], wt["id"]);
    assert_eq!(plan["profileName"], Value::Null);
    assert_eq!(plan["model"], "codex-test-model");
    assert_eq!(plan["modelSource"], "default");
    assert_eq!(plan["permissionMode"], Value::Null);
    assert_eq!(plan["initialPrompt"]["send"], true);
    assert!(
        preview["data"]["handoff"]
            .as_str()
            .unwrap()
            .contains("login.rs")
    );
    assert_eq!(run_row(&c, &run)["processState"], "running");
    assert_eq!(c.session_list(&json!({ "taskId": tid })).unwrap().len(), 1);

    let (code, result) = cli(
        &c,
        None,
        &["session", "continue", &run, "--cli", "codex", "--yes"],
    );
    assert_eq!(code, 0, "{result}");
    let next = result["data"]["runId"].as_str().unwrap();
    let next_row = run_row(&c, next);
    assert_eq!(next_row["adapter"], "codex");
    assert_eq!(next_row["taskId"], tid.as_str());
    assert_eq!(next_row["cwd"], cwd.as_str());
    assert_eq!(next_row["sessionTitle"], "実装");
    assert_ne!(next_row["sessionId"], run_row(&c, &run)["sessionId"]);
    let out = capture(&c, next);
    assert!(
        wait_until(15, || text(&out).contains("セッション切れを直す")
            && text(&out).contains("login.rs")),
        "{}",
        text(&out)
    );
    assert!(!text(&out).contains("ARG[opus]") && !text(&out).contains("--permission-mode"));
    assert_eq!(result["data"]["stoppedRunId"], run.as_str());
    assert!(wait_until(15, || run_row(&c, &run)["processState"] == "exited"));
    assert_eq!(
        std::fs::read_to_string(changed).unwrap(),
        "// 未コミットの修正\n"
    );
    assert_eq!(c.task_get(&tid).unwrap()["launch"], launch);
    c.session_stop(next, crate::adapters::pty::StopMode::Force)
        .unwrap();
    c.shutdown();
}
