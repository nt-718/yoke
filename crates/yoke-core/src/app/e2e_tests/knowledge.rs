use super::*;

#[test]
fn knowledge_conflict_history_and_managed_block_deploy() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let item = c
        .knowledge_save(&json!({ "title": "認証方式", "body": "セッション方式", "kind": "memory", "scopeKind": "project", "scopeId": pid, "tags": ["auth"] }))
        .unwrap();
    let id = item["id"].as_str().unwrap().to_string();
    let h1 = item["fileHash"].as_str().unwrap().to_string();
    let path = PathBuf::from(item["sourcePath"].as_str().unwrap());
    // 外部編集 → 古いhashでの保存はCONFLICT、原本は保たれる（AC-28）
    std::fs::write(&path, "外部で編集").unwrap();
    let err = c.knowledge_save(&json!({ "id": id, "title": "認証方式", "body": "アプリで編集", "scopeKind": "project", "scopeId": pid, "expectedHash": h1 })).unwrap_err();
    assert_eq!(err.code, crate::error::ErrorCode::Conflict);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "外部で編集");
    let conflict = c.knowledge_conflict(&id, 1).unwrap();
    assert_eq!(conflict["base"], "セッション方式");
    assert_eq!(conflict["current"], "外部で編集");
    // 外部変更の検知で索引を更新し、新しい版として記録
    // （mtimeが同一秒になる場合に備えて強制的に変える）
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(2))
        .unwrap();
    assert!(c.scan_external_changes().unwrap() >= 1);
    let hist = c.knowledge_history(&id).unwrap();
    assert_eq!(hist[0]["note"], "外部での変更を検出");
    // 検索（FTS5 trigram）
    assert_eq!(
        c.knowledge_list(&json!({ "q": "外部で編" })).unwrap().len(),
        1
    );

    // managed block：既存のCLAUDE.mdの他の内容とCRLFを保つ（AC-29）
    let claude_md = repo.join("CLAUDE.md");
    std::fs::write(&claude_md, "# 既存の指示\r\n\r\nこの行は残す\r\n").unwrap();
    let plan = c.deployment_plan(&json!({ "artifactIds": [id], "adapter": "claude_code", "target": "project", "projectId": pid })).unwrap();
    let dep = c
        .deployment_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    assert_eq!(dep["state"], "deployed");
    let text = std::fs::read_to_string(&claude_md).unwrap();
    assert!(text.starts_with("# 既存の指示\r\n\r\nこの行は残す\r\n"));
    assert!(text.contains(&format!("<!-- yoke:begin {id} -->\r\n")));
    assert!(!text.replace("\r\n", "").contains('\n'));
    let deps = c.deployment_list(Some(&id)).unwrap();
    assert_eq!(
        deps[0]["state"], "deployed",
        "配置だけでは読込確認済みにしない（AC-30）"
    );
    // planの後に反映先が変われば適用しない
    let plan2 = c.deployment_plan(&json!({ "artifactIds": [id], "adapter": "claude_code", "target": "project", "projectId": pid, "remove": true })).unwrap();
    std::fs::write(&claude_md, format!("{text}追記\r\n")).unwrap();
    assert!(
        c.deployment_apply(plan2["planId"].as_str().unwrap())
            .is_err()
    );
    // マーカーが壊れていれば計画自体を止める
    std::fs::write(&claude_md, format!("<!-- yoke:begin {id} -->\nno end\n")).unwrap();
    assert!(c.deployment_plan(&json!({ "artifactIds": [id], "adapter": "claude_code", "target": "project", "projectId": pid })).is_err());

    // native参照の解除で元ファイルを消さない（AC-31）
    let native = repo.join("AGENTS.md");
    std::fs::write(&native, "codex rules").unwrap();
    let reg = c
        .knowledge_register_native(
            &native,
            &json!({ "kind": "rule", "scopeKind": "project", "scopeId": pid }),
        )
        .unwrap();
    c.knowledge_archive(
        reg["id"].as_str().unwrap(),
        reg["revision"].as_i64().unwrap(),
        true,
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(&native).unwrap(), "codex rules");
    c.shutdown();
}

#[test]
fn skill_deploy_conflict_undeploy_and_symlink_escape() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let s = c
        .skill_create(
            &format!("e2e-skill-{}", std::process::id()),
            "テスト用のスキル。",
            "本文",
        )
        .unwrap();
    let id = s["id"].as_str().unwrap().to_string();
    // 作成直後のyoke管理スキルは、CLI設定が既定（有効）でもCLIからは使えない＝未配置（DEC-20261126-skill-usage-state）
    let avail = |c: &Core| c.skill_get(&id).unwrap()["availability"].clone();
    assert_eq!(avail(&c)["claudeCode"]["state"], "not_deployed");
    assert_eq!(avail(&c)["claudeCode"]["next"], "deploy");
    assert_eq!(avail(&c)["codex"]["state"], "not_deployed");
    let plan = c
        .skill_deploy_plan(&id, Adapter::ClaudeCode, "personal", None)
        .unwrap();
    let dest = PathBuf::from(plan["dest"].as_str().unwrap());
    assert!(dest.starts_with(isolated_env()));
    let dep = c
        .skill_deploy_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    assert!(dest.join("SKILL.md").exists());
    assert_eq!(avail(&c)["claudeCode"]["state"], "deployed");
    assert_eq!(avail(&c)["codex"]["state"], "not_deployed", "CLIごとに別");
    let listed = c.skill_list(&json!({ "q": s["name"] })).unwrap();
    assert_eq!(listed[0]["availability"]["claudeCode"]["state"], "deployed");
    // 配置コピーの外部変更 → 配置を外さない（AC-35）
    std::fs::write(dest.join("SKILL.md"), "外部で編集").unwrap();
    assert_eq!(avail(&c)["claudeCode"]["state"], "needs_attention");
    let dep_id = dep["deploymentId"].as_str().unwrap();
    assert!(c.skill_undeploy(dep_id).is_err());
    assert_eq!(
        std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
        "外部で編集"
    );
    // 同名の手つかずでない配置先へは上書き配置しない
    assert!(
        c.skill_deploy_plan(&id, Adapter::ClaudeCode, "personal", None)
            .is_err()
    );
    std::fs::remove_dir_all(&dest).unwrap();
    let plan = c
        .skill_deploy_plan(&id, Adapter::ClaudeCode, "personal", None)
        .unwrap();
    let dep = c
        .skill_deploy_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    let r = c
        .skill_undeploy(dep["deploymentId"].as_str().unwrap())
        .unwrap();
    assert_eq!(r["originalKept"], true);
    assert!(!dest.exists());
    assert_eq!(avail(&c)["claudeCode"]["state"], "not_deployed");
    assert!(
        c.skill_get(&id).unwrap()["bundleDir"]
            .as_str()
            .map(|p| Path::new(p).join("SKILL.md").exists())
            .unwrap(),
        "原本は残る"
    );

    // ルート外を指すsymlinkを含むnativeスキルは配置しない（AC-34）
    let src_dir = tmp.path().join("native-skills");
    let sk = src_dir.join("evil-skill");
    std::fs::create_dir_all(&sk).unwrap();
    std::fs::write(
        sk.join("SKILL.md"),
        "---\nname: evil-skill\ndescription: x\n---\n",
    )
    .unwrap();
    std::os::unix::fs::symlink("/etc/hosts", sk.join("hosts")).unwrap();
    std::fs::create_dir_all(sk.join("scripts")).unwrap();
    std::fs::write(
        sk.join("scripts/run.sh"),
        "#!/bin/sh\ntouch /tmp/yoke-should-not-run\n",
    )
    .unwrap();
    c.skill_source_add(
        &src_dir,
        Some(Adapter::ClaudeCode),
        "test",
        "native_reference",
        false,
    )
    .unwrap();
    let list = c.skill_list(&json!({ "q": "evil-skill" })).unwrap();
    let evil = list[0]["id"].as_str().unwrap().to_string();
    // CLIのスキルのフォルダとして登録した場所の原本は、配置しなくても「配置済み」
    assert_eq!(list[0]["availability"]["claudeCode"]["state"], "deployed");
    assert_eq!(list[0]["availability"]["codex"]["state"], "not_deployed");
    let v = c.skill_validate(&evil).unwrap();
    assert!(
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "bundle.symlink_escape")
    );
    assert!(
        c.skill_deploy_plan(&evil, Adapter::ClaudeCode, "personal", None)
            .is_err()
    );
    assert!(
        !Path::new("/tmp/yoke-should-not-run").exists(),
        "構造チェックでスクリプトを実行しない（AC-32）"
    );
    c.shutdown();
}

#[test]
fn backup_restore_keeps_external_originals() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let item = c
        .knowledge_save(
            &json!({ "title": "A", "body": "v1", "kind": "rule", "scopeKind": "personal" }),
        )
        .unwrap();
    let id = item["id"].as_str().unwrap().to_string();
    let external = tmp.path().join("external.md");
    std::fs::write(&external, "external v1").unwrap();
    c.knowledge_register_native(
        &external,
        &json!({ "kind": "rule", "scopeKind": "personal" }),
    )
    .unwrap();
    let b = c.backup_create("test").unwrap();
    c.knowledge_save(&json!({ "id": id, "title": "A", "body": "v2", "scopeKind": "personal", "expectedHash": item["fileHash"] })).unwrap();
    std::fs::write(&external, "external v2").unwrap();
    c.backup_restore(b["id"].as_str().unwrap()).unwrap();
    assert_eq!(c.knowledge_get(&id).unwrap()["body"], "v1");
    assert_eq!(
        std::fs::read_to_string(&external).unwrap(),
        "external v2",
        "外部原本は復元で上書きしない（AC-40）"
    );
    c.shutdown();
}

#[test]
fn archive_keeps_files_restores_and_profile_snapshot_is_immutable() {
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
    let exe = fixture_cli(tmp.path());
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let cfg: crate::domain::profile::ProfileConfig = serde_json::from_value(json!({
        "adapter": "claude_code", "model": "model-a", "extraArgv": [], "knowledgeIds": [], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": true, "telemetry": false, "statuslineMode": "wrap" }
    }))
    .unwrap();
    let prof = c.profile_save(None, "実装用", &cfg, None).unwrap();
    let prof_id = prof["id"].as_str().unwrap().to_string();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": prof_id, "sessionName": " 実装担当 " }),
        )
        .unwrap();
    assert_eq!(pv["sessionName"], "実装担当");
    assert!(
        c.session_plan_launch(
            &json!({ "taskId": tid, "profileId": prof_id, "sessionName": "x".repeat(41) })
        )
        .is_err()
    );
    assert!(
        pv["argvPublic"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "model-a")
    );
    let l = c
        .session_launch("req-snap", pv["planId"].as_str().unwrap())
        .unwrap();
    let run = l["runId"].as_str().unwrap().to_string();
    assert_eq!(
        run_row(&c, &run)["sessionTitle"],
        "実装担当",
        "起動時に付けた名前"
    );
    // プロファイルを編集しても、起動時のsnapshotは変わらない（AC-36）
    let mut cfg2 = cfg.clone();
    cfg2.model = Some("model-b".into());
    c.profile_save(Some(&prof_id), "実装用", &cfg2, Some(1))
        .unwrap();
    let s = c.session_get(l["sessionId"].as_str().unwrap()).unwrap();
    assert_eq!(s["profileSnapshot"]["config"]["model"], "model-a");
    assert_eq!(s["profileSnapshot"]["profileRevision"], 1);
    // 稼働中はアーカイブできない。停止後のアーカイブで作業ファイルは残る（AC-03・DEC-20261213-archive-projects）
    assert!(c.project_archive(&pid).is_err());
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();
    assert!(wait_until(10, || run_row(&c, &run)["processState"] == "exited"));
    c.project_archive(&pid).unwrap();
    assert!(repo.join("README.md").exists() && repo.join(".git").exists());
    assert!(c.project_list(false).unwrap().is_empty());
    let all = c.project_list(true).unwrap();
    assert_eq!(all.len(), 1);
    assert!(
        all[0]["archivedAt"].is_string(),
        "アーカイブ済みは archivedAt を持つ"
    );
    // アーカイブしたプロジェクトでは起動できない
    assert!(
        c.session_plan_launch(&json!({ "taskId": tid, "profileId": prof_id }))
            .is_err()
    );
    // 画面の「戻す」で戻る。タスクの履歴も残っている
    let back = c.project_restore(&pid).unwrap();
    assert!(back["archivedAt"].is_null());
    assert_eq!(c.project_list(false).unwrap().len(), 1);
    assert_eq!(c.task_list(&json!({ "projectId": pid })).unwrap().len(), 1);
    // 戻したものをもう一度戻しても変わらない
    assert_eq!(
        c.project_restore(&pid).unwrap()["revision"],
        back["revision"]
    );
    // 同じフォルダの再登録でも戻る
    c.project_archive(&pid).unwrap();
    assert_eq!(c.project_register(&repo).unwrap()["id"], pid.as_str());
    c.shutdown();
}

/// DEC-20261205-layered-knowledge：「常に渡す」知識の層（yoke共通 → プロジェクト → タスク → エージェント）と、
/// 「必要なときだけ」の知識をセッション専用のスキルにする
#[test]
fn knowledge_layers_and_on_demand_delivery() {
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
    let other = c.task_create(&pid, "other", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let save = |v: Value| {
        c.knowledge_save(&v).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let common = save(
        json!({ "title": "共通の約束", "body": "COMMON_BODY", "kind": "rule", "scopeKind": "personal", "autoApply": true }),
    );
    let auth = save(
        json!({ "title": "Auth rules", "body": "AUTH_BODY", "kind": "rule", "scopeKind": "project", "scopeId": pid, "autoApply": true, "delivery": "on_demand", "useWhen": "ログインを変えるとき" }),
    );
    let _other_task = save(
        json!({ "title": "別タスク", "body": "OTHER_BODY", "kind": "memory", "scopeKind": "task", "scopeId": other, "autoApply": true }),
    );
    let _not_auto = save(
        json!({ "title": "選んだときだけ", "body": "MANUAL_BODY", "kind": "rule", "scopeKind": "project", "scopeId": pid }),
    );
    let archived = save(
        json!({ "title": "古い", "body": "OLD_BODY", "kind": "rule", "scopeKind": "personal", "autoApply": true }),
    );
    c.knowledge_archive(&archived, 1, true).unwrap();
    let k = c.knowledge_get(&auth).unwrap();
    assert_eq!(
        (
            k["autoApply"].clone(),
            k["delivery"].clone(),
            k["useWhen"].clone()
        ),
        (
            json!(true),
            json!("on_demand"),
            json!("ログインを変えるとき")
        )
    );
    assert!(c.knowledge_save(&json!({ "title": "x", "body": "", "kind": "rule", "scopeKind": "personal", "delivery": "sometimes" })).is_err());
    // 更新でキーがなければ今の値のまま
    let k2 = c.knowledge_save(&json!({ "id": auth, "title": "Auth rules", "kind": "rule", "scopeKind": "project", "scopeId": pid, "expectedRevision": k["revision"] })).unwrap();
    assert_eq!(k2["delivery"], "on_demand");
    assert_eq!(k2["autoApply"], true);

    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    // エージェントなしの起動にも層が効く
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let ks: Vec<(String, String, String)> = pv["knowledge"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| {
            (
                k["id"].as_str().unwrap().to_string(),
                k["layer"].as_str().unwrap().to_string(),
                k["delivery"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        ks,
        vec![
            (common.clone(), "common".into(), "always".into()),
            (auth.clone(), "project".into(), "on_demand".into())
        ]
    );
    let knowledge_item = pv["resolved"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "knowledge")
        .unwrap()
        .clone();
    assert_eq!(knowledge_item["applied"], true);
    let labels: Vec<&str> = pv["context"]["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "yoke")
        .map(|s| s["label"].as_str().unwrap())
        .collect();
    assert!(
        labels
            .iter()
            .any(|l| l.starts_with("知識（1件）") || l.starts_with("Knowledge (1)")),
        "{labels:?}"
    );
    assert!(
        labels
            .iter()
            .any(|l| l.starts_with("知識の目次") || l.starts_with("Knowledge index")),
        "{labels:?}"
    );
    let skill = pv["knowledge"][1]["skill"].as_str().unwrap().to_string();
    assert!(skill.starts_with("auth-rules-"), "{skill}");

    let run = c
        .session_launch("kl-1", pv["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let out = capture(&c, &run);
    assert!(
        wait_until(15, || text(&out).contains("PLUGIN_SKILLS[")),
        "{}",
        text(&out)
    );
    let t = text(&out);
    assert!(t.contains("COMMON_BODY"), "{t}");
    for no in ["AUTH_BODY", "OTHER_BODY", "MANUAL_BODY", "OLD_BODY"] {
        assert!(!t.contains(no), "{no}: {t}");
    }
    assert!(t.contains(&format!("PLUGIN_SKILLS[{skill} ]")), "{t}");
    let snap: Value = c.db.with(|x| Ok(x.query_row("SELECT s.profile_snapshot_json FROM sessions s JOIN runs r ON r.session_id=s.id WHERE r.id=?1", [&run], |r| r.get::<_, String>(0))?)).map(|s| serde_json::from_str(&s).unwrap()).unwrap();
    assert_eq!(snap["knowledgeLayers"].as_array().unwrap().len(), 2);
    // 従っているもの（DEC-20261212-show-effective-instructions）：起動時の知識を名前・層・渡し方で、読み込んだスキルを名前で返す。
    // 作業フォルダで起動していないので、今やる1件は null（空とは分ける）
    let g = c.run_guidance(&run).unwrap();
    assert_eq!(
        g["knowledge"],
        json!([
            { "id": common, "title": "共通の約束", "layer": "common", "delivery": "always" },
            { "id": auth, "title": "Auth rules", "layer": "project", "delivery": "on_demand" },
        ])
    );
    assert_eq!(g["skills"], json!([skill]));
    assert_eq!(g["focus"], Value::Null);
    assert_eq!(
        g["plan"],
        Value::Null,
        "作業フォルダでなければ計画もない（DEC-20261212-live-work-plan）"
    );
    assert!(g["instructions"].is_array(), "{g}");
    // 書き出したスキルは説明つきの SKILL.md
    let md = std::fs::read_to_string(
        c.paths
            .runtime
            .join(&run)
            .join("skills-plugin/skills")
            .join(&skill)
            .join("SKILL.md"),
    )
    .unwrap();
    assert!(
        md.contains("description: \"ログインを変えるとき") && md.contains("AUTH_BODY"),
        "{md}"
    );
    c.session_stop(&run, crate::adapters::pty::StopMode::Force)
        .unwrap();

    // エージェントの知識は層の後ろ。同じ知識は先の層に1回だけ
    let prof = c.profile_save(None, "k", &serde_json::from_value(json!({
        "adapter": "claude_code", "model": null, "extraArgv": [], "knowledgeIds": [_not_auto, common], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": false, "statusline": false, "telemetry": false, "statuslineMode": "wrap" }
    })).unwrap(), None).unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": prof["id"], "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let layers: Vec<&str> = pv["knowledge"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["layer"].as_str().unwrap())
        .collect();
    assert_eq!(layers, vec!["common", "project", "agent"]);

    // Codex はセッション専用のスキルを読めないので、全文で渡して理由を出す
    let codex = tmp.path().join("bin").join("codex");
    std::fs::write(&codex, "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo '  -c, --config <key=value>'; exit 0;; esac\nread x\n").unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "codex", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert!(
        pv["knowledge"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| k["delivery"] == "always")
    );
    assert!(
        pv["profileIssues"].to_string().contains("1"),
        "{}",
        pv["profileIssues"]
    );
}

/// DEC-20261205-instruction-file-diagnosis：指示ファイルの診断と直し方（重複・見つからない取り込み・大きな節をライブラリへ）。
/// 画面からは指摘の ID だけを渡し、中身は yoke が作る。原本の hash が変わっていれば書かない
#[test]
fn instruction_files_are_checked_and_fixed_with_history() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _) = core(&tmp.path().join("data"));
    let repo = repo(tmp.path());
    let big = "デプロイの手順は長い。".repeat(600);
    let text = format!(
        "# ルール\n- 変更したら必ず npm test を実行すること\n@docs/gone.md\n## デプロイ\n{big}\n## その他\n- 変更したら必ず npm test を実行すること\n"
    );
    std::fs::write(repo.join("CLAUDE.md"), &text).unwrap();
    let pid = c.project_register(&repo).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let chk = c.context_check(&json!({ "projectId": pid })).unwrap();
    let kinds: Vec<&str> = chk["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["kind"].as_str().unwrap())
        .collect();
    for k in ["large", "bigSection", "duplicate", "missingImport"] {
        assert!(kinds.contains(&k), "{k}: {kinds:?}");
    }
    let file = chk["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"].as_str().unwrap().ends_with("CLAUDE.md"))
        .unwrap();
    assert_eq!(file["tracked"], false, "未コミット");
    assert!(
        !chk.to_string().contains("デプロイの手順は長い。デプロイ"),
        "中身は返さない"
    );
    let find = |kind: &str| -> String {
        let chk = c.context_check(&json!({ "projectId": pid })).unwrap();
        chk["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["kind"] == kind)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };

    // 見つからない取り込みを消す
    let plan = c
        .context_fix_plan(&json!({ "projectId": pid, "findingId": find("missingImport") }))
        .unwrap();
    assert_eq!(plan["diff"]["deletions"], 1);
    assert_eq!(plan["diff"]["additions"], 0);
    let done = c
        .context_fix_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    let now = std::fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
    assert!(!now.contains("@docs/gone.md"));
    // 元の中身を残す
    let hist = c.paths.root.join("instruction-history");
    let saved: Vec<_> = std::fs::read_dir(&hist).unwrap().collect();
    assert_eq!(saved.len(), 1);
    assert_eq!(
        std::fs::read_to_string(saved[0].as_ref().unwrap().path()).unwrap(),
        text
    );
    assert!(
        done["backup"]
            .as_str()
            .unwrap()
            .contains("instruction-history")
    );

    // 計画の後に原本が変わったら書かない
    let plan = c
        .context_fix_plan(&json!({ "projectId": pid, "findingId": find("duplicate") }))
        .unwrap();
    std::fs::write(repo.join("CLAUDE.md"), format!("{now}\n追記\n")).unwrap();
    assert!(
        c.context_fix_apply(plan["planId"].as_str().unwrap())
            .is_err()
    );
    assert!(
        std::fs::read_to_string(repo.join("CLAUDE.md"))
            .unwrap()
            .ends_with("追記\n")
    );
    // 重複を消す（最初の行は残す）
    let plan = c
        .context_fix_plan(&json!({ "projectId": pid, "findingId": find("duplicate") }))
        .unwrap();
    c.context_fix_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    let now = std::fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
    assert_eq!(now.matches("npm test を実行すること").count(), 1);

    // 大きな節をライブラリへ（常に渡す・必要なときだけ・このプロジェクト）
    let plan = c
        .context_fix_plan(&json!({ "projectId": pid, "findingId": find("bigSection") }))
        .unwrap();
    assert_eq!(plan["knowledge"]["title"], "デプロイ");
    assert!(plan["warnings"].to_string().contains("yoke"));
    let done = c
        .context_fix_apply(plan["planId"].as_str().unwrap())
        .unwrap();
    let k = c
        .knowledge_get(done["knowledgeId"].as_str().unwrap())
        .unwrap();
    assert_eq!(
        (
            k["scopeKind"].as_str(),
            k["autoApply"].as_bool(),
            k["delivery"].as_str()
        ),
        (Some("project"), Some(true), Some("on_demand"))
    );
    assert!(
        k["body"]
            .as_str()
            .unwrap()
            .starts_with("デプロイの手順は長い。")
    );
    let now = std::fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
    assert!(
        !now.contains("## デプロイ") && now.contains("## その他"),
        "{now}"
    );
    // 次の起動では、移した節がスキルとして渡る
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let tid = c.task_create(&pid, "t", "").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(pv["knowledge"][0]["delivery"], "on_demand");
    // 消えた指摘は直せない
    assert!(
        c.context_fix_plan(&json!({ "projectId": pid, "findingId": "000000000000" }))
            .is_err()
    );

    // yoke-cli：check と、--yes なしの fix は差分だけ
    std::fs::write(repo.join("CLAUDE.md"), "x\n@nothing/here.md\n").unwrap();
    let (code, v) = cli(&c, None, &["context", "check", "--project", &pid]);
    assert_eq!(code, 0, "{v}");
    let id = v["data"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "missingImport")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, v) = cli(&c, None, &["context", "fix", &id, "--project", &pid]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["diff"]["deletions"], 1);
    assert!(
        std::fs::read_to_string(repo.join("CLAUDE.md"))
            .unwrap()
            .contains("@nothing"),
        "--yes なしでは変えない"
    );
    let (code, v) = cli(
        &c,
        None,
        &["context", "fix", &id, "--project", &pid, "--yes"],
    );
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        std::fs::read_to_string(repo.join("CLAUDE.md")).unwrap(),
        "x\n"
    );
    c.shutdown();
}

/// 最初から入っているルール（DEC-20261226-default-doc-rules）：エージェントで選ぶと、必要なときだけのスキルとして渡る。
/// 直した・アーカイブしたものは開き直しても戻らず、ほかのルールは yoke の更新に追従する
#[test]
fn default_doc_rules_are_present_and_keep_user_changes() {
    use crate::domain::knowledge_presets::presets;
    const PR: &str = "kn_default_doc_openpr";
    const README: &str = "kn_default_doc_readme";
    const DESIGN: &str = "kn_default_doc_design";
    const STATUS: &str = "kn_default_doc_status";
    const COMMIT: &str = "kn_default_doc_commit";
    const REVIEW: &str = "kn_default_doc_review";
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let file = |id: &str| root.join("knowledge").join(format!("{id}.md"));
    let reopen = |c: Arc<Core>| {
        c.shutdown();
        drop(c);
        core(&root).0
    };
    let get = |c: &Core, id: &str| c.knowledge_get(id).unwrap();
    let shipped = |id: &str| presets().into_iter().find(|p| p.id == id).unwrap();
    // 画面の保存と同じ形（全項目を送る）
    let save = |c: &Core, id: &str, change: Value| {
        let k = get(c, id);
        let mut v = json!({ "id": id, "title": k["title"], "body": k["body"], "tags": k["tags"], "verificationStatus": k["verificationStatus"],
            "scopeKind": "personal", "autoApply": k["autoApply"], "delivery": k["delivery"], "useWhen": k["useWhen"],
            "expectedHash": k["fileHash"], "expectedRevision": k["revision"] });
        for (key, x) in change.as_object().unwrap() {
            v[key] = x.clone();
        }
        c.knowledge_save(&v).unwrap()
    };

    let (c, _) = core(&root);
    let rules = c.knowledge_list(&json!({ "kind": "rule" })).unwrap();
    assert_eq!(rules.len(), 10);
    for k in &rules {
        assert_eq!(k["scopeKind"], "personal");
        assert_eq!(k["autoApply"], false, "選ぶまで渡さない");
        assert_eq!(k["delivery"], "on_demand");
        assert_eq!(k["readOnly"], false);
        assert_eq!(k["revision"], 1);
        assert_eq!(get(&c, k["id"].as_str().unwrap())["inSync"], true);
    }
    assert_eq!(get(&c, PR)["title"], "PR の書き方");
    assert_eq!(get(&c, PR)["body"], shipped(PR).body);

    // エージェントで選ぶと、名前と使う場面だけを渡すスキルになる。ほかの9件は渡らない
    let repo = repo(tmp.path());
    let pid = c.project_register(&repo).unwrap()["id"].clone();
    let tid = c.task_create(pid.as_str().unwrap(), "t", "").unwrap()["id"].clone();
    c.agent_register_manual(Adapter::ClaudeCode, &fixture_cli(tmp.path()))
        .unwrap();
    let prof = c.profile_save(None, "w", &serde_json::from_value(json!({
        "adapter": "claude_code", "model": null, "extraArgv": [], "knowledgeIds": [REVIEW], "skillIds": [],
        "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": false, "telemetry": false, "statuslineMode": "wrap" }
    })).unwrap(), None).unwrap();
    let pv = c
        .session_plan_launch(
            &json!({ "taskId": tid, "profileId": prof["id"], "workspace": { "kind": "project" } }),
        )
        .unwrap();
    assert_eq!(pv["knowledge"].as_array().unwrap().len(), 1);
    assert_eq!(pv["knowledge"][0]["delivery"], "on_demand");
    assert_eq!(pv["knowledge"][0]["skill"], "knowledge-review");

    // 前の yoke が入れた中身にしておく（題名・本文・使う場面が今と違う）
    let old = |c: &Core, id: &str| {
        let h = crate::util::sha256_hex("古い型\n".as_bytes());
        std::fs::write(file(id), "古い型\n").unwrap();
        c.db.with(|d| {
            d.execute("UPDATE knowledge_items SET title='古い題名', content_hash=?2, use_when='古い場面' WHERE id=?1", [id, h.as_str()])?;
            d.execute("UPDATE knowledge_revisions SET title='古い題名', body='古い型' || char(10), content_hash=?2 WHERE item_id=?1", [id, h.as_str()])?;
            Ok(())
        })
        .unwrap();
    };
    for id in [PR, README, DESIGN, STATUS, COMMIT, REVIEW] {
        old(&c, id);
    }
    // 設定だけ・本文・題名を変えたもの、アーカイブしたもの、yoke の外で直したもの
    save(&c, PR, json!({ "autoApply": true }));
    save(&c, README, json!({ "body": "自分の型\n" }));
    save(&c, DESIGN, json!({ "title": "自分の題名" }));
    c.knowledge_archive(STATUS, 1, true).unwrap();
    std::fs::write(file(COMMIT), "外で直した\n").unwrap();
    let untouched_at = get(&c, "kn_default_doc_adr")["updatedAt"].clone();
    // ファイルがなくなったものは、次の起動で戻る
    std::fs::remove_file(file("kn_default_doc_issues")).unwrap();

    let c = reopen(c);
    // 触っていないものは、版を増やさずに今の中身になる
    let review = get(&c, REVIEW);
    assert_eq!(review["title"], shipped(REVIEW).title);
    assert_eq!(review["body"], shipped(REVIEW).body);
    assert_eq!(review["useWhen"], shipped(REVIEW).use_when);
    assert_eq!(review["revision"], 1);
    assert_eq!(review["inSync"], true);
    assert_eq!(
        c.knowledge_revision(REVIEW, 1).unwrap()["body"],
        review["body"]
    );
    // 設定だけを変えたものは、設定を残して題名と本文が新しくなる
    let pr = get(&c, PR);
    assert_eq!(pr["autoApply"], true);
    assert_eq!(pr["useWhen"], "古い場面");
    assert_eq!(pr["title"], shipped(PR).title);
    assert_eq!(pr["body"], shipped(PR).body);
    assert_eq!(get(&c, README)["body"], "自分の型\n");
    assert_eq!(get(&c, DESIGN)["title"], "自分の題名");
    assert_eq!(get(&c, DESIGN)["body"], "古い型\n");
    assert!(get(&c, STATUS)["archivedAt"].is_string());
    assert_eq!(get(&c, STATUS)["body"], "古い型\n");
    assert_eq!(get(&c, COMMIT)["body"], "外で直した\n");
    let issues = "kn_default_doc_issues";
    assert_eq!(get(&c, issues)["body"], shipped(issues).body);
    assert!(get(&c, issues)["externalChange"].is_null());
    // 中身が同じなら書かない。増えもしない
    let c = reopen(c);
    assert_eq!(get(&c, REVIEW)["title"], review["title"]);
    assert_eq!(get(&c, "kn_default_doc_adr")["updatedAt"], untouched_at);
    assert_eq!(
        c.knowledge_list(&json!({ "kind": "rule", "includeArchived": true }))
            .unwrap()
            .len(),
        10
    );
    c.shutdown();
}

/// 前の版が入れたスキル `doc-writing`（DEC-20261226-default-doc-skill）：使っていなければ、ルールを初めて入れるときに一度だけ片付ける
#[test]
fn untouched_default_doc_skill_is_archived_once() {
    const ID: &str = "skl_default_doc_writing";
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let reopen = |c: Arc<Core>| {
        c.shutdown();
        drop(c);
        core(&root).0
    };
    // 前の版で起動した状態にする
    let before = |c: &Core| {
        c.db.with(|d| {
            d.execute_batch(
                "DELETE FROM knowledge_revisions WHERE item_id LIKE 'kn_default_doc_%'; DELETE FROM knowledge_items WHERE id LIKE 'kn_default_doc_%';",
            )?;
            Ok(())
        })
        .unwrap();
    };
    let archived = |c: &Core| c.skill_get(ID).unwrap()["archivedAt"].is_string();

    let (c, _) = core(&root);
    let made = c.skill_create("doc-writing", "d", "b").unwrap();
    c.db.with(|d| {
        d.execute_batch(&format!(
            "PRAGMA foreign_keys=OFF; UPDATE skills SET id='{ID}' WHERE id='{0}'; UPDATE skill_revisions SET skill_id='{ID}' WHERE skill_id='{0}'; PRAGMA foreign_keys=ON;",
            made["id"].as_str().unwrap()
        ))?;
        Ok(())
    })
    .unwrap();

    // エージェントで使っていれば残す
    let p = c
        .profile_save(None, "w", &serde_json::from_value(json!({
            "adapter": "claude_code", "model": null, "extraArgv": [], "knowledgeIds": [], "skillIds": [ID],
            "workingDirectoryPolicy": "existing_cwd", "integrationSettings": { "activityEvents": true, "statusline": false, "telemetry": false, "statuslineMode": "wrap" }
        })).unwrap(), None)
        .unwrap();
    before(&c);
    let c = reopen(c);
    assert!(!archived(&c));

    // 使っていなければ外す。戻したものを、次の起動でまた外さない
    c.db.with(|d| {
        d.execute(
            "UPDATE profiles SET config_json=replace(config_json, ?1, 'x') WHERE id=?2",
            rusqlite::params![ID, p["id"].as_str().unwrap()],
        )?;
        Ok(())
    })
    .unwrap();
    before(&c);
    let c = reopen(c);
    assert!(archived(&c));
    c.skill_archive(ID, false).unwrap();
    let c = reopen(c);
    assert!(!archived(&c));
    c.shutdown();
}
