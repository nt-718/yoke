use super::*;

#[test]
fn bundled_operator_template_and_cli_skill() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let t = c.profile_template().unwrap();
    assert_eq!(t["name"], "yoke 操作");
    assert_eq!(
        t["config"]["extraArgv"],
        json!(["--allowedTools", "Bash(yoke-cli:*)"])
    );
    assert!(c.profile_list().unwrap().is_empty(), "ひな形は保存しない");
    let cfg: crate::domain::profile::ProfileConfig =
        serde_json::from_value(t["config"].clone()).unwrap();
    c.profile_save(None, t["name"].as_str().unwrap(), &cfg, None)
        .unwrap();

    let first = c.skill_install_bundled().unwrap();
    assert_eq!(first["created"], true);
    let again = c.skill_install_bundled().unwrap();
    assert_eq!(
        (again["created"].clone(), again["id"].clone()),
        (json!(false), first["id"].clone())
    );
    let s = c.skill_get(first["id"].as_str().unwrap()).unwrap();
    assert_eq!(s["name"], "yoke-cli");
    c.shutdown();
}

/// アシスタント（DEC-20261128-assistant-and-proposals）：内部プロジェクト・エージェントの自動作成、モデルの上書き、PATH の yoke-cli、
/// 一覧に出ないこと、稼働中なら作り直さないこと。
#[test]
fn assistant_starts_in_hidden_project_with_model_and_cli_on_path() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    yoke_cli_bin();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_echo_cli(tmp.path()))
        .unwrap();
    let st = c.assistant_state().unwrap();
    assert_eq!(st["available"], true, "{st}");
    assert!(
        st["run"].is_null() && st["agent"].is_null(),
        "読むだけでは作らない: {st}"
    );
    assert!(
        c.assistant_start(&json!({ "model": "bad model!" }))
            .is_err(),
        "モデル名を検証する"
    );

    let r = c.assistant_start(&json!({ "model": "opus" })).unwrap();
    // スマホに渡すもの（DEC-20261226-phone-fewer-taps）にも、アシスタントは入れない
    assert!(c.live_plans().unwrap().is_empty());
    assert_eq!(r["existing"], false, "{r}");
    let run = r["runId"].as_str().unwrap().to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(10, || text(&out).contains("TURN_DONE[1]")),
        "{}",
        text(&out)
    );
    let t = text(&out);
    assert!(t.contains("--model opus"), "{t}");
    let path_line = t.lines().find(|l| l.starts_with("PATH[")).unwrap();
    let first = path_line
        .trim_start_matches("PATH[")
        .trim_end_matches(']')
        .split(':')
        .next()
        .unwrap()
        .to_string();
    let first = Path::new(&first);
    assert_eq!(
        std::fs::read_link(first.join("yoke-cli")).unwrap(),
        yoke_cli_bin(),
        "PATH の先頭は同梱の yoke-cli だけを指すフォルダ: {path_line}"
    );
    assert_eq!(
        std::fs::read_dir(first).unwrap().count(),
        1,
        "yoke-cli 以外は置かない"
    );

    let st = c.assistant_state().unwrap();
    assert_eq!(st["live"], true);
    assert_eq!(st["run"]["runId"], run.as_str());
    assert_eq!(st["run"]["projectKind"], "assistant");
    assert_eq!(
        st["agent"]["name"], "yoke 操作",
        "ひな形からエージェントを作る"
    );
    assert_eq!(st["model"], "opus");
    // 一覧・エクスプローラーには出さない（対象を指定すれば読める）
    assert!(c.project_list(false).unwrap().is_empty());
    assert!(c.task_list(&json!({})).unwrap().is_empty());
    assert!(c.session_list(&json!({})).unwrap().is_empty());
    assert_eq!(run_row(&c, &run)["agentName"], "yoke 操作");
    // 稼働中なら新しく起動しない
    let again = c.assistant_start(&json!({})).unwrap();
    assert_eq!(
        (again["existing"].as_bool(), again["runId"].as_str()),
        (Some(true), Some(run.as_str()))
    );
    // エージェントを消しても、次の起動で作り直す（同じ名前があればそれを使う）
    let agent_id = st["agent"]["id"].as_str().unwrap().to_string();
    assert_eq!(c.assistant_agent().unwrap(), agent_id);
    c.profile_archive(&agent_id).unwrap();
    let next = c.assistant_agent().unwrap();
    assert_ne!(next, agent_id);
    assert_eq!(c.assistant_agent().unwrap(), next);

    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || !c.supervisor.is_live(&run)));
    c.shutdown();
}

/// エージェントのアーカイブと戻す操作（DEC-20261130-restore-archived-agents）：一覧・起動・名前の指定から外れ、戻すと設定と版がそのまま使える。
#[test]
fn archived_agents_are_listed_on_request_and_can_be_restored() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let md = tmp.path().join("a.md");
    std::fs::write(&md, "---\nname: コーディング\nicon: 🍙\n---\n指示\n").unwrap();
    let import = || cli(&c, None, &["agent", "import", md.to_str().unwrap()]);
    let id = import().1["data"]["id"].as_str().unwrap().to_string();
    let before = c.profile_get(&id).unwrap();
    let ids = |args: &[&str]| -> Vec<(String, bool)> {
        cli(&c, None, args).1["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                (
                    a["id"].as_str().unwrap().to_string(),
                    a["archivedAt"].is_string(),
                )
            })
            .collect()
    };
    assert_eq!(cli(&c, None, &["agent", "archive", "コーディング"]).0, 0);
    assert!(ids(&["agent", "list"]).is_empty());
    assert_eq!(ids(&["agent", "list", "--archived"]), [(id.clone(), true)]);
    assert!(c.load_profile(&id).is_err(), "起動には使えない");
    let at = c.profile_get(&id).unwrap()["archivedAt"].clone();
    c.profile_archive(&id).unwrap();
    assert_eq!(
        c.profile_get(&id).unwrap()["archivedAt"],
        at,
        "もう一度アーカイブしても時刻は変えない"
    );

    let (code, r) = cli(&c, None, &["agent", "restore", "コーディング"]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["data"]["sameName"], 0);
    let after = c.profile_get(&id).unwrap();
    assert!(after["archivedAt"].is_null());
    for k in ["name", "revision", "config"] {
        assert_eq!(after[k], before[k], "{k}");
    }
    assert!(c.load_profile(&id).is_ok());
    assert!(c.profile_restore(&id).is_err());
    assert!(c.profile_restore("prf_none").is_err());

    // 同じ名前のエージェントがあっても戻せる（名前では指定できなくなるので数を返す）
    c.profile_archive(&id).unwrap();
    let other = import().1["data"]["id"].as_str().unwrap().to_string();
    assert_ne!(
        other, id,
        "アーカイブしたものは取り込みの更新対象にならない"
    );
    assert_eq!(c.profile_restore(&id).unwrap()["sameName"], 1);
    assert_eq!(c.profile_list().unwrap().len(), 2);

    // アーカイブしたものに同じ名前が複数あれば、IDを求める
    c.profile_archive(&id).unwrap();
    c.profile_archive(&other).unwrap();
    assert_ne!(cli(&c, None, &["agent", "restore", "コーディング"]).0, 0);
    assert_eq!(cli(&c, None, &["agent", "restore", &other]).0, 0);
    assert_eq!(
        ids(&["agent", "list", "--archived"]),
        [(other, false), (id, true)],
        "アーカイブしたものは後ろ"
    );
    c.shutdown();
}

/// DEC-20261129-prepare-diff-review：アシスタントを最初の依頼と一緒に起動する。依頼は起動時の引数で渡し、DBの計画・タスクには残さない。
#[test]
fn assistant_starts_with_the_first_request() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_loop_cli(tmp.path()))
        .unwrap();
    assert!(
        c.assistant_start(&json!({ "prompt": "あ".repeat(20_001) }))
            .is_err(),
        "長すぎる依頼では起動しない"
    );
    assert!(c.assistant_state().unwrap()["run"].is_null());
    let r = c
        .assistant_start(&json!({ "prompt": "[yokeの画面: x]\n秘密の依頼-42 をレビュー" }))
        .unwrap();
    assert_eq!(r["promptSent"], true, "{r}");
    let run = r["runId"].as_str().unwrap().to_string();
    let cap = capture(&c, &run);
    assert!(
        wait_until(10, || text(&cap).contains("秘密の依頼-42 をレビュー]")),
        "{}",
        text(&cap)
    );
    assert!(
        c.pending_prompts.lock().is_empty(),
        "渡したら手元に残さない"
    );
    let kept: i64 =
        c.db.with(|x| {
            Ok(x.query_row(
                "SELECT (SELECT count(*) FROM plans WHERE plan_json LIKE '%秘密の依頼-42%')
                      + (SELECT count(*) FROM tasks WHERE objective LIKE '%秘密の依頼-42%')",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(kept, 0, "本文はDBに残さない");
    // 稼働中なら送らない（呼び出し側が本文を持ったまま）
    let again = c.assistant_start(&json!({ "prompt": "次" })).unwrap();
    assert_eq!(
        (again["existing"].as_bool(), again["promptSent"].as_bool()),
        (Some(true), Some(false))
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || !c.supervisor.is_live(&run)));
    // 前回の会話の再開では、引数で渡さない（理由を返す）
    let r = c
        .assistant_start(&json!({ "prompt": "続き", "resume": true }))
        .unwrap();
    assert_eq!(r["promptSent"], false, "{r}");
    assert!(r["promptReason"].is_string());
    let run = r["runId"].as_str().unwrap().to_string();
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || !c.supervisor.is_live(&run)));
    c.shutdown();
}

/// 言語を切り替えても、操作エージェントと内部プロジェクトを二重に作らない（DEC-20261130-english-support）
#[test]
fn assistant_is_not_duplicated_when_the_language_changes() {
    use yoke_i18n::{Lang, with_lang};
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let names = || {
        c.db.with(|x| {
            Ok(x.query_row(
                "SELECT p.display_name, t.title, (SELECT count(*) FROM profiles), (SELECT count(*) FROM projects WHERE kind='assistant')
                 FROM projects p JOIN tasks t ON t.project_id=p.id WHERE p.kind='assistant'",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)),
            )?)
        })
        .unwrap()
    };
    let (ja, home) = with_lang(Lang::Ja, || {
        (c.assistant_agent().unwrap(), c.assistant_home().unwrap())
    });
    assert_eq!(names().0, "yoke アシスタント");
    // 設定の控えが消えていても、前の言語で作ったエージェントを使う
    c.update_settings(&json!({ "assistantAgentId": "" }))
        .unwrap();
    let (en, home2) = with_lang(Lang::En, || {
        (c.assistant_agent().unwrap(), c.assistant_home().unwrap())
    });
    assert_eq!((ja, home), (en, home2));
    assert_eq!(
        names(),
        ("yoke assistant".into(), "yoke assistant".into(), 1, 1)
    );
    c.shutdown();
}

/// 英語で最初に開いたときは、英語のひな形でエージェントとスキルを作る
#[test]
fn bundled_assets_are_installed_in_the_app_language() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let (name, skill) = yoke_i18n::with_lang(yoke_i18n::Lang::En, || {
        let id = c.assistant_agent().unwrap();
        let s = c.skill_install_bundled().unwrap();
        let again = c.skill_install_bundled().unwrap();
        assert_eq!((&s["id"], &again["created"]), (&again["id"], &json!(false)));
        (
            c.profile_get(&id).unwrap()["name"].clone(),
            c.skill_get(s["id"].as_str().unwrap()).unwrap()["description"].clone(),
        )
    });
    assert_eq!(name, "yoke operator");
    assert!(
        skill.as_str().unwrap().starts_with("Operate yoke"),
        "{skill}"
    );
    c.shutdown();
}
