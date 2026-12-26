//! 管理実行（DEC-20261226-task-orchestration）：架空の CLI で、親の起動から担当の委任・提出・差し戻し・完了・報告までを通す。
//! 実 CLI・モデルは使わない（fake-claude-managed.py が yoke-cli だけで親と担当を演じる）。

use super::*;

const PLAN: &str = r#"{"spec":{"goal":"渡した資料から比較表を作る","criteria":[{"id":"C1","text":"指定した列が全てある"},{"id":"C2","text":"各行に出典が対応する"}]},
"plan":{"steps":[
 {"id":"S1","title":"比較表を作る","instructions":"資料から表を作る","skillIds":[SKILLS],"gates":[{"id":"g1","kind":"check","criteria":["C1"],"check":{"type":"columns","columns":["項目","価格","出典"]}}]},
 {"id":"S2","title":"出典を確かめる","needs":["S1"],"gates":[{"id":"g2","kind":"review","criteria":["C2"],"target":"S1"}]}]}}"#;

struct Fix {
    c: Arc<Core>,
    dir: PathBuf,
    task: String,
    project: String,
}

fn fix(tmp: &Path) -> Fix {
    use std::os::unix::fs::PermissionsExt;
    let (c, _) = core(&tmp.join("data"));
    // Git のないふつうのフォルダ
    let dir = tmp.join("資料 (x)");
    std::fs::create_dir_all(dir.join(".fixture")).unwrap();
    let exe = tmp.join("bin/claude");
    std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude-managed.py"),
        &exe,
    )
    .unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::ClaudeCode, &exe).unwrap();
    let project = c.project_register(&dir).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let task = c
        .task_create(&project, "比較表", "資料から比較表を作って")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let f = Fix {
        c,
        dir,
        task,
        project,
    };
    f.plan("");
    f
}

impl Fix {
    fn plan(&self, skills: &str) {
        std::fs::write(
            self.dir.join(".fixture/plan.json"),
            PLAN.replace("SKILLS", skills),
        )
        .unwrap();
    }
    fn preview(&self, managed: Value) -> Value {
        self.c
            .session_plan_launch(&json!({ "taskId": self.task, "adapter": "claude_code", "workspace": { "kind": "project" }, "managed": managed }))
            .unwrap()
    }
    fn start(&self, managed: Value) -> (String, String) {
        let p = self.preview(managed);
        let v = self
            .c
            .execution_start(&crate::util::new_id("req"), p["planId"].as_str().unwrap())
            .unwrap();
        (
            v["executionId"].as_str().unwrap().into(),
            v["runId"].as_str().unwrap().into(),
        )
    }
    fn get(&self, e: &str) -> Value {
        self.c
            .execution_get(&crate::app::executions::Caller::Human, e)
            .unwrap()
    }
    fn reached(&self, e: &str, state: &str) -> Value {
        let ok = wait_until(60, || self.get(e)["state"] == state);
        let v = self.get(e);
        assert!(ok, "{state} にならない: {v:#}\n{}", self.logs().join("\n"));
        v
    }
    /// 架空の CLI の記録（run ごと）
    fn logs(&self) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(self.dir.join(".fixture"))
            .unwrap()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|x| x == "jsonl"))
            .collect();
        v.sort_by_key(|f| f.metadata().unwrap().created().unwrap());
        v.iter()
            .map(|f| std::fs::read_to_string(f.path()).unwrap())
            .collect()
    }
    fn act(&self, e: &str, p: Value) -> Value {
        let mut p = p;
        p["executionId"] = json!(e);
        p["expectedRevision"] = self.get(e)["revision"].clone();
        p["requestId"] = json!(crate::util::new_id("req"));
        p
    }
    fn confirm(&self, allow: bool) -> Value {
        assert!(wait_until(20, || !self.c.control_confirm_list().is_empty()));
        let v = self.c.control_confirm_list().remove(0);
        self.c
            .control_confirm_answer(v["id"].as_str().unwrap(), allow, false)
            .unwrap();
        v
    }
}

#[test]
fn managed_execution_groups_steps_in_one_live_worker_with_separate_checks() {
    let tmp = tempfile::tempdir().unwrap();
    let f = fix(tmp.path());
    let skill =
        f.c.skill_create("second-step", "後の工程だけで使う", "表の列を確かめる")
            .unwrap()["id"]
            .clone();
    let plan = json!({
        "spec":{"goal":"比較表を作る","criteria":[{"id":"columns","text":"項目列がある"}]},
        "plan":{"steps":[
            {"id":"A","title":"比較表","gates":[{"id":"a","kind":"check","check":{"type":"exists"}}]},
            {"id":"B","title":"単位をそろえる","needs":["A"],"skillIds":[skill],"gates":[{"id":"b","kind":"check","check":{"type":"exists"}}]},
            {"id":"C","title":"最終の表","needs":["B"],"gates":[{"id":"c","kind":"check","criteria":["columns"],"check":{"type":"columns","columns":["項目"]}}]}
        ]}
    });
    std::fs::write(f.dir.join(".fixture/plan.json"), plan.to_string()).unwrap();
    std::fs::write(f.dir.join(".fixture/group"), "").unwrap();
    let (exec, parent) = f.start(json!({"autoDelegate":false}));
    let preview = f.confirm(true).to_string();
    assert!(
        preview.contains("単位をそろえる") && preview.contains("最終の表"),
        "{preview}"
    );
    let v = f.reached(&exec, "completed");
    let run = v["steps"][0]["attempts"][0]["runId"].as_str().unwrap();
    for s in v["steps"].as_array().unwrap() {
        assert_eq!(s["attempts"][0]["runId"], run);
        assert_eq!(s["state"], "passed");
        assert_eq!(s["gates"][0]["outcome"], "passed");
    }
    assert_eq!(v["report"]["artifacts"].as_array().unwrap().len(), 3);
    assert_eq!(v["runs"].as_array().unwrap().len(), 1);
    assert_eq!(v["runs"][0]["stepId"], "C");
    assert_eq!(f.c.execution_for_run(run).unwrap()["stepId"], "C");
    assert!(f.logs().iter().any(|l| l.contains("second-step")));
    assert!(wait_until(20, || f.c.supervisor.live_runs() == vec![parent.clone()]));
    f.c.session_stop(&parent, crate::adapters::pty::StopMode::Graceful)
        .unwrap();
}

#[test]
fn managed_execution_runs_from_request_to_report_without_switching_tabs() {
    let tmp = tempfile::tempdir().unwrap();
    let f = fix(tmp.path());
    let c = &f.c;
    // 知識：必要なときだけ（このスキルが指すもの・指さないもの）と、必ず渡すもの
    let know = |title: &str, body: &str, extra: Value| {
        let mut k = json!({ "kind": "rule", "title": title, "body": body, "tags": [], "scopeKind": "personal" });
        for (a, b) in extra.as_object().unwrap() {
            k[a] = b.clone();
        }
        c.knowledge_save(&k).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let on = json!({ "autoApply": true, "delivery": "on_demand", "useWhen": "通貨を書く前" });
    let ondemand = know("通貨の書き方", "本文マーク甲", on);
    let memory = know(
        "地図の縮尺",
        "本文マーク丁",
        json!({
            "kind":"memory", "autoApply":true,"delivery":"on_demand","useWhen":"地図を描くとき"
        }),
    );
    let refd = know("表記ルール", "本文マーク乙", json!({}));
    know("必ず守ること", "本文マーク丙", json!({ "autoApply": true }));
    let skill = c
        .skill_create(
            "table-writing",
            "表を書くとき",
            &format!("表を出力する直前に `yoke-ref:{refd}` を読む。"),
        )
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.plan(&format!("\"{skill}\""));

    let pv = f.preview(json!({ "autoDelegate": true }));
    assert_eq!(pv["managed"]["role"], "parent");
    assert!(
        pv["context"]["sources"]
            .to_string()
            .contains("任された作業の進め方")
    );
    // 管理実行の計画は、ふつうの起動の口からは始められない
    let e = c
        .session_launch("x1", pv["planId"].as_str().unwrap())
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Conflict);

    let (exec, parent) = f.start(json!({ "autoDelegate": true }));
    let out = capture(c, &parent);
    let v = f.reached(&exec, "completed");
    assert_eq!(v["request"], "資料から比較表を作って");
    assert_eq!(v["report"]["claim"]["limitations"][0], "資料は1件");
    let s1 = &v["steps"][0];
    // 列の不足で1回、レビューの不合格で1回戻り、第3版で通った
    assert_eq!(
        (
            s1["attemptsUsed"].clone(),
            s1["artifact"]["version"].clone()
        ),
        (json!(3), json!(3))
    );
    assert!(wait_until(10, || text(&out).contains("REPORT[S13,S21]")
        || text(&out).contains("REPORT[S13,S22]")));

    // 担当はすべて親の子として記録され、提出の後に止まる
    assert!(wait_until(30, || c.supervisor.live_runs() == vec![parent.clone()]));
    let kids: i64 = c
        .db
        .with(|d| {
            Ok(d.query_row(
                "SELECT count(*) FROM runs r JOIN step_attempts a ON a.run_id=r.id WHERE r.parent_run_id=?1",
                [&parent],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(kids, 5);

    // 本文は、渡した担当が読んだときだけ出る。親と、関係のない担当には出ない
    let logs = f.logs();
    let system = |l: &str| serde_json::from_str::<Value>(l.lines().next().unwrap()).unwrap();
    for l in &logs {
        let s = system(l);
        let sys = s["system"].as_str().unwrap();
        assert!(
            !sys.contains("本文マーク甲") && !sys.contains("本文マーク乙"),
            "{sys}"
        );
        assert!(sys.contains(&memory));
        assert!(!l.contains("本文マーク甲") && !l.contains("本文マーク丁"));
        assert!(sys.contains("本文マーク丙"), "必ず渡す知識は全文");
        assert!(sys.contains(&ondemand) && s["allowed"] == "Bash(yoke-cli execution:*)");
    }
    let p0 = system(&logs[0]);
    assert!(
        p0["system"]
            .as_str()
            .unwrap()
            .contains("execution delegate")
    );
    assert!(!p0["system"].as_str().unwrap().contains(&refd));
    assert_eq!(p0["skills"], json!([]), "親には工程のスキルを渡さない");
    let s1log = logs
        .iter()
        .find(|l| l.contains("工程 S1"))
        .expect("S1 の担当の記録");
    assert_eq!(system(s1log)["skills"], json!(["table-writing"]));
    assert!(s1log.contains("本文マーク乙"), "必要になったら読める");
    let s2log = logs.iter().find(|l| l.contains("工程 S2")).unwrap();
    assert!(!s2log.contains("本文マーク乙") && system(s2log)["skills"] == json!([]));
    // 読んだ記録は ID と版だけ
    let ev = c
        .execution_events(&crate::app::executions::Caller::Human, &exec, 0)
        .unwrap();
    assert!(ev.iter().any(|x| x["kind"] == "read"
        && x["detail"]["assetId"] == json!(refd)
        && x["detail"]["source"] == "current"));
    let reads: Vec<_> = ev.iter().filter(|x| x["kind"] == "read").collect();
    assert_eq!(reads.len(), 3, "表を作る3回だけ読む");
    assert!(
        reads
            .iter()
            .all(|x| x["stepId"] == "S1" && x["detail"]["assetId"] == refd)
    );
    assert!(!json!(ev).to_string().contains("本文マーク"));
    let _ = &f.project;
}

#[test]
fn managed_runs_cannot_bypass_the_gates_from_the_socket() {
    let tmp = tempfile::tempdir().unwrap();
    let f = fix(tmp.path());
    let c = &f.c;
    let (exec, parent) = f.start(json!({}));
    // 毎回確認する設定：工程・場所を見せて、断れば何も始まらない
    let shown = f.confirm(false);
    assert_eq!(shown["method"], "execution_delegate");
    assert!(shown["summary"].as_str().unwrap().contains("S1"));
    assert!(shown["details"].to_string().contains("資料から表を作る"));
    assert_eq!(f.get(&exec)["steps"][0]["attemptsUsed"], 0);
    let pt = c.control_token_for_test(&parent).unwrap();
    let denied = |t: Option<&str>, a: &[&str]| {
        let (code, v) = cli(c, t, a);
        assert_eq!(code, 5, "{a:?}: {v}");
    };
    // 人の口はソケットにない。トークンのない呼び出しは、読むこともできない
    denied(None, &["execution", "get", &exec]);
    for m in [
        "execution_start",
        "execution_decide",
        "execution_resume",
        "execution_cancel",
        "execution_pause",
    ] {
        assert!(c.control_call(Some(&pt), m, &json!({})).is_err());
        assert!(c.control_call(None, m, &json!({})).is_err());
    }
    assert!(
        c.control_call(
            None,
            "session_plan",
            &json!({ "taskId": f.task, "managed": {} })
        )
        .is_err()
    );
    // 親は、判定を通らない起動・送信・停止・設定の変更を使えない
    denied(Some(&pt), &["session", "stop", &parent]);
    denied(Some(&pt), &["session", "send", &parent, "x"]);
    denied(
        Some(&pt),
        &["session", "launch", "--plan", "pln_x", "--yes"],
    );
    denied(Some(&pt), &["task", "archive", &f.task]);
    // メモリは候補を出すだけで、保存は人が決める
    let project = f.get(&exec)["projectId"].as_str().unwrap().to_string();
    let saved = c.knowledge_list(&json!({})).unwrap().len();
    let (code, v) = cli(
        c,
        Some(&pt),
        &[
            "propose",
            "memory",
            "--project",
            &project,
            "--title",
            "表の作り方",
            "--body",
            "出典を付ける",
        ],
    );
    assert_eq!((code, &v["data"]["status"]), (0, &json!("pending")), "{v}");
    assert_eq!(c.knowledge_list(&json!({})).unwrap().len(), saved);
    // 親は、自分で担当として提出できない
    let rev = f.get(&exec)["revision"].to_string();
    denied(
        Some(&pt),
        &[
            "execution",
            "submit",
            "--revision",
            &rev,
            "--plan",
            "1",
            "--step",
            "S1",
            "--attempt",
            "att_x",
            "--body",
            r#"{"artifact":{"content":"x"}}"#,
        ],
    );
    // 別の会話からは、中身を読めない
    let t2 = c.task_create(&f.project, "別", "x").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let p = c
        .session_plan_launch(
            &json!({ "taskId": t2, "adapter": "claude_code", "workspace": { "kind": "project" } }),
        )
        .unwrap();
    let other = c
        .session_launch("o1", p["planId"].as_str().unwrap())
        .unwrap()["runId"]
        .as_str()
        .unwrap()
        .to_string();
    let ot = c.control_token_for_test(&other).unwrap();
    denied(Some(&ot), &["execution", "get", &exec]);
    assert_eq!(cli(c, Some(&ot), &["execution", "get"]).0, 4);
    let audit = c.control_audit_list(50).unwrap();
    assert!(
        audit.iter().any(|a| a["method"] == "execution_get"
            && a["outcome"] == "denied"
            && a["callerRunId"] == json!(other)),
        "{audit:#?}"
    );

    // 確認して始めた担当は、親の操作も、ほかの起動もできない
    let h = {
        let (sock, pt, rev) = (c.control_socket_path().unwrap(), pt.clone(), rev.clone());
        std::fs::write(f.dir.join(".fixture/crash-S1"), "").unwrap();
        std::thread::spawn(move || {
            cli_at(
                &sock,
                Some(&pt),
                &[
                    "execution",
                    "delegate",
                    "--revision",
                    &rev,
                    "--plan",
                    "1",
                    "--step",
                    "S1",
                ],
            )
        })
    };
    f.confirm(true);
    let (code, v) = h.join().unwrap();
    assert_eq!(
        (code, v["data"]["launched"].clone()),
        (0, json!(true)),
        "{v}"
    );
    let worker = v["data"]["runId"].as_str().unwrap();
    if let Some(wt) = c.control_token_for_test(worker) {
        denied(
            Some(&wt),
            &[
                "execution",
                "delegate",
                "--revision",
                &rev,
                "--plan",
                "1",
                "--step",
                "S2",
            ],
        );
        denied(Some(&wt), &["session", "list"]);
    }
    // 同じ要求の再送は、確認も起動も増やさない（担当は提出の前に止まる）
    let v = f.reached(&exec, "paused");
    assert_eq!(v["stopReason"]["code"], "WORKER_STOPPED");
    let (code, again) = cli(
        c,
        Some(&pt),
        &[
            "execution",
            "delegate",
            "--revision",
            &rev,
            "--plan",
            "1",
            "--step",
            "S1",
        ],
    );
    assert_eq!(
        (code, again["data"]["attemptId"].clone()),
        (0, v["steps"][0]["attempts"][0]["id"].clone())
    );
    assert!(c.control_confirm_list().is_empty());
    assert_eq!(f.get(&exec)["steps"][0]["attemptsUsed"], 1);
}

#[test]
fn managed_execution_recovers_from_worker_and_parent_stops() {
    let tmp = tempfile::tempdir().unwrap();
    let f = fix(tmp.path());
    let c = &f.c;
    std::fs::write(f.dir.join(".fixture/crash-S1"), "").unwrap();
    let (exec, parent) = f.start(json!({ "autoDelegate": true, "finalApproval": true }));
    let v = f.reached(&exec, "paused");
    assert_eq!(
        (
            v["stopReason"]["code"].clone(),
            v["steps"][0]["state"].clone()
        ),
        (json!("WORKER_STOPPED"), json!("held"))
    );
    assert_eq!(c.executions_waiting().unwrap()[0]["waitingFor"], "paused");
    // 終わるまでは、アーカイブ・会話だけの再開・自動の依頼を混ぜない
    let task = c.task_get(&f.task).unwrap();
    let e = c
        .task_update(
            &f.task,
            task["revision"].as_i64().unwrap(),
            &json!({ "archived": true }),
        )
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Conflict);
    let sid = run_row(c, &parent)["sessionId"].clone();
    let e = c.session_plan_launch(&json!({ "taskId": f.task, "adapter": "claude_code", "resumeSessionId": sid, "workspace": { "kind": "project" } })).unwrap_err();
    assert_eq!(e.code, ErrorCode::Conflict);
    // 親は応答を終えて待っている。人が再開すると、親に続きを頼む
    assert!(wait_until(20, || run_row(c, &parent)["activityState"]
        == "response_finished"));
    let r = c.execution_resume(&f.act(&exec, json!({}))).unwrap();
    assert_eq!(r["launched"], false);
    f.reached(&exec, "final_review");

    // 最終の承認を待つ間に親が止まる → 同じ会話で開き直す
    assert!(wait_until(20, || run_row(c, &parent)["activityState"]
        == "response_finished"));
    c.session_stop(&parent, crate::adapters::pty::StopMode::Graceful)
        .unwrap();
    let v = f.reached(&exec, "paused");
    assert_eq!(v["stopReason"]["code"], "PARENT_STOPPED");
    c.db.with(|d| {
        d.execute("INSERT OR REPLACE INTO run_gauges(run_id, kind, value_json, source, observed_at) SELECT id, 'interrupted', '{}', 'test', 't' FROM runs", [])?;
        Ok(())
    }).unwrap();
    assert!(
        c.interrupted_list().unwrap().is_empty(),
        "まとめて再開には出さない"
    );
    let r = c.execution_resume(&f.act(&exec, json!({}))).unwrap();
    let parent2 = r["runId"].as_str().unwrap().to_string();
    assert!(r["launched"] == true && parent2 != parent);
    let v = f.get(&exec);
    assert_eq!(
        (v["state"].clone(), v["parentRunId"].clone()),
        (json!("final_review"), json!(parent2))
    );
    assert_eq!(v["waiting"][0]["kind"], "final");
    assert!(wait_until(20, || f
        .logs()
        .iter()
        .any(|l| l.contains("続きを進めてください"))));
    let ok = wait_until(20, || {
        run_row(c, &parent2)["activityState"] == "response_finished"
    });
    assert!(
        ok,
        "{:#}\n{}",
        run_row(c, &parent2),
        f.logs().last().unwrap()
    );
    // 承認すると完了し、待っている親に報告を頼む
    let digest = v["waiting"][0]["digest"].clone();
    let out = capture(c, &parent2);
    c.execution_decide(&f.act(
        &exec,
        json!({ "target": "final", "decision": "approve", "digest": digest }),
    ))
    .unwrap();
    assert_eq!(f.get(&exec)["state"], "completed");
    assert!(wait_until(20, || text(&out).contains("REPORT[")));
    // 完了のあと、報告だけをもう一度頼める。状態は変わらない
    c.session_stop(&parent2, crate::adapters::pty::StopMode::Graceful)
        .unwrap();
    assert!(wait_until(20, || !c.supervisor.is_live(&parent2)));
    let r = c.execution_resume(&f.act(&exec, json!({}))).unwrap();
    assert_eq!(
        (r["launched"].clone(), f.get(&exec)["state"].clone()),
        (json!(true), json!("completed"))
    );
}

#[test]
fn managed_execution_refuses_missing_or_changed_references() {
    let tmp = tempfile::tempdir().unwrap();
    let f = fix(tmp.path());
    let c = &f.c;
    let k = c
        .knowledge_save(&json!({ "kind": "rule", "title": "表記", "body": "初版の本文", "tags": [], "scopeKind": "personal" }))
        .unwrap();
    let kid = k["id"].as_str().unwrap().to_string();
    let skill = c
        .skill_create("tables", "表", &format!("yoke-ref:{kid}"))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.plan(&format!("\"{skill}\""));
    c.knowledge_archive(&kid, k["revision"].as_i64().unwrap(), true)
        .unwrap();
    // 使えない資料を指すスキルの工程は、始めずに理由を返す
    let (exec, parent) = f.start(json!({ "autoDelegate": true }));
    assert!(wait_until(20, || run_row(c, &parent)["activityState"]
        == "response_finished"));
    let v = f.get(&exec);
    assert_eq!(
        (v["state"].clone(), v["steps"][0]["attemptsUsed"].clone()),
        (json!("ready"), json!(0))
    );
    let log = f.logs().join("\n");
    assert!(log.contains("使えません") && log.contains(&kid), "{log}");

    // 委任の後に知識が変わったら、固定した版を渡す
    let now = c.knowledge_get(&kid).unwrap();
    c.knowledge_archive(&kid, now["revision"].as_i64().unwrap(), false)
        .unwrap();
    let exec_step = f.get(&exec);
    let pt = c.control_token_for_test(&parent).unwrap();
    // 担当が読む前に変えられるように、担当の代わりに試行だけを作る
    let p = json!({ "executionId": exec, "expectedRevision": exec_step["revision"], "requestId": "r-fix", "planVersion": 1, "stepId": "S1" });
    let pre = c.delegate_prepare(&parent, &p).unwrap();
    let req = crate::app::executions::Req::parse("delegate", &p).unwrap();
    let who = crate::app::executions::Caller::Run(parent.clone());
    let att = c
        .execution_reserve(&req, &who, "S1", 1, &pre.preview["managed"]["assets"])
        .unwrap()
        .unwrap();
    c.db.with(|d| { d.execute("UPDATE step_attempts SET state='running', run_id=(SELECT id FROM runs WHERE id<>?2 LIMIT 1) WHERE id=?1", [&att, &parent])?; Ok(()) }).unwrap();
    c.db.with(|d| {
        d.execute("INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json) SELECT 'run_w', session_id, adapter, 'x', cwd, 'running', 't', '{}' FROM runs WHERE id=?1", [&parent])?;
        d.execute("UPDATE step_attempts SET run_id='run_w' WHERE id=?1", [&att])?;
        Ok(())
    }).unwrap();
    let w = crate::app::executions::Caller::Run("run_w".into());
    let read = || c.execution_read(&w, &json!({ "executionId": exec, "assetId": kid }));
    assert_eq!(read().unwrap()["content"], "初版の本文");
    let now = c.knowledge_get(&kid).unwrap();
    c.knowledge_save(&json!({ "id": kid, "kind": "rule", "title": "表記", "body": "二版の本文", "tags": [], "scopeKind": "personal", "expectedHash": now["fileHash"] })).unwrap();
    let v = read().unwrap();
    assert_eq!(
        (v["content"].clone(), v["source"].clone()),
        (json!("初版の本文"), json!("fixed_revision"))
    );
    // 渡していない資料・アーカイブした資料は読めない
    assert_eq!(
        c.execution_read(&w, &json!({ "executionId": exec, "assetId": "kn_none" }))
            .unwrap_err()
            .code,
        ErrorCode::Denied
    );
    let now = c.knowledge_get(&kid).unwrap();
    c.knowledge_archive(&kid, now["revision"].as_i64().unwrap(), true)
        .unwrap();
    assert_eq!(read().unwrap_err().code, ErrorCode::Conflict);
    let _ = pt;
}

#[test]
fn managed_codex_needs_an_explicit_choice_and_gets_skills_as_an_index() {
    let tmp = tempfile::tempdir().unwrap();
    let f = fix(tmp.path());
    let c = &f.c;
    let codex = tmp.path().join("bin/codex");
    std::fs::write(
        &codex,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'codex-cli 9.9.9'; exit 0;; --help) echo 'Usage: codex [OPTIONS] [PROMPT]'; echo '  -c, --config <key=value>'; exit 0;; esac\nread x\n",
    )
    .unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    c.agent_register_manual(Adapter::Codex, &codex).unwrap();
    let name = format!("codex-index-{}", std::process::id());
    let skill = c.skill_create(&name, "表の作り方", "本文マーク丙").unwrap()["id"].clone();
    let agent = |argv: Value| {
        let cfg = serde_json::from_value(
            json!({ "adapter": "codex", "extraArgv": argv, "skillIds": [skill] }),
        )
        .unwrap();
        c.profile_save(None, &crate::util::new_id("a"), &cfg, None)
            .unwrap()["id"]
            .clone()
    };
    let plan = |id: &Value, managed: Value| {
        c.session_plan_launch(&json!({ "taskId": f.task, "profileId": id, "workspace": { "kind": "project" }, "initialPrompt": true, "managed": managed }))
    };
    let plain = agent(json!([]));
    let e = plan(&plain, json!({})).unwrap_err();
    assert_eq!(e.code, ErrorCode::Unsupported);
    assert!(e.message.contains("通常の起動は使えます"), "{}", e.message);
    assert!(plan(&plain, Value::Null).is_ok(), "通常の起動はそのまま");
    let net = agent(json!(["-c", "sandbox_workspace_write.network_access=true"]));
    let p = plan(&net, json!({})).unwrap();
    assert_eq!(p["managed"]["role"], "parent");
    // セッション専用のスキルを使えない CLI では、本文ではなく目次に入れる
    assert_eq!(p["managed"]["assets"][0]["id"], skill);
    assert_eq!(p["managed"]["assets"][0]["kind"], "skill");
    assert!(!p.to_string().contains("本文マーク丙"));
}

/// 依頼者が決める工程（DEC-20261226-hand-off）：担当が yoke-cli で出した問いが画面に届き、返事が次の担当に言葉のまま渡る
#[test]
fn worker_ask_travels_through_yoke_cli_and_the_reply_reaches_the_next_worker() {
    let tmp = tempfile::tempdir().unwrap();
    let f = fix(tmp.path());
    let plan = json!({
        "spec": { "goal": "表の形を決める", "criteria": [{ "id": "C1", "text": "選んだ形になっている" }] },
        "plan": { "steps": [
            { "id": "S1", "title": "形を選ぶ", "gates": [{ "id": "a", "kind": "approval", "criteria": ["C1"], "text": "形" }] },
            { "id": "S2", "title": "清書する", "needs": ["S1"], "gates": [{ "id": "x", "kind": "check", "check": { "type": "exists" } }] }
        ] }
    });
    let ask = json!({
        "title": "この形でよいですか", "recommend": "縦に並べる", "questions": [{ "text": "色は", "options": ["青", "緑"], "recommended": "青" }],
        "open": [{ "label": "見本", "path": "見本.md" }]
    });
    // 作業場所は、リポジトリの下のフォルダ。画面はリポジトリの直下からのパスで開く
    git(tmp.path(), &["init", "-q"]);
    std::fs::write(f.dir.join("見本.md"), "見本").unwrap();
    std::fs::write(f.dir.join(".fixture/plan.json"), plan.to_string()).unwrap();
    std::fs::write(f.dir.join(".fixture/ask.json"), ask.to_string()).unwrap();
    let (e, _) =
        f.start(json!({ "confirmPlan": false, "finalApproval": false, "autoDelegate": true }));
    let gate = || {
        f.get(&e)["waiting"]
            .as_array()
            .and_then(|l| l.iter().find(|w| w["kind"] == "gate").cloned())
    };
    assert!(
        wait_until(40, || gate().is_some()),
        "{}",
        f.logs().join("\n")
    );
    let g = gate().unwrap();
    assert_eq!(g["ask"]["title"], "この形でよいですか");
    let target = format!("run:{}", g["ask"]["runId"].as_str().unwrap());
    let path = g["ask"]["open"][0]["path"].as_str().unwrap();
    let file = f.c.file_view(&target, path, None).unwrap();
    assert_eq!(file["kind"], "markdown", "{path}: {file}");
    let mut p =
        json!({ "target": "gate", "decision": "approve", "answers": [1], "reason": "太字はなし" });
    for k in [
        "stepId",
        "gateId",
        "planVersion",
        "artifactVersion",
        "artifactHash",
    ] {
        p[k] = g[k].clone();
    }
    f.c.execution_decide(&f.act(&e, p)).unwrap();
    // 人が決めるまで止まっていたまとめ役に、yoke が続きを頼む
    f.reached(&e, "completed");
    let said: String =
        f.c.db
            .with(|c| {
                Ok(c.query_row(
            "SELECT detail_json FROM gate_evidence WHERE execution_id=?1 AND source='human'",
            [&e],
            |r| r.get(0),
        )?)
            })
            .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&said).unwrap(),
        json!(["色は → 緑", "太字はなし"])
    );
}

/// まとめ役が、頼めるのに頼まずに応答を終えたら、少し待って人の番にする。続けてもらうと進む
#[test]
fn stalled_lead_becomes_a_wait_and_continues_when_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let f = fix(tmp.path());
    let stall = f.dir.join(".fixture/stall");
    std::fs::write(&stall, "").unwrap();
    let (e, run) = f.start(json!({ "autoDelegate": true }));
    f.reached(&e, "ready");
    let row = || f.c.executions_active().unwrap().remove(0);
    assert!(
        wait_until(20, || row()["waitingFor"] == "lead"),
        "{:#}",
        row()
    );
    let v = f.get(&e);
    assert_eq!(
        v["waiting"],
        json!([{ "kind": "lead", "runId": run, "limit": null }])
    );
    assert_eq!(f.c.executions_waiting().unwrap().len(), 1);
    // まとめ役自身が見る状態には出さない
    let own =
        f.c.execution_get(&crate::app::executions::Caller::Run(run), &e)
            .unwrap();
    assert_eq!(own["waiting"], json!([]));
    std::fs::remove_file(&stall).unwrap();
    f.c.execution_resume(&f.act(&e, json!({}))).unwrap();
    f.reached(&e, "completed");
    assert!(f.c.executions_active().unwrap().is_empty());
}
