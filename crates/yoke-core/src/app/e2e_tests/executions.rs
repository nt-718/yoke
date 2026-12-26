//! 管理実行（DEC-20261226-task-orchestration）：C1/C2 の例を DB 上で通す。CLI は起動せず、run の行だけを置く。

use super::*;
use crate::app::executions::{Caller, NewExecution};
use crate::domain::execution::Policy;
use crate::domain::gate::Reason;

/// 比較表を作る（C1：列の検査）→ 別の担当が出典を確かめる（C2：レビュー）
struct Fix {
    c: Arc<Core>,
    sink: Arc<RecSink>,
    root: PathBuf,
    exec: String,
    task: String,
}

const PARENT: &str = "run_parent";
const GOOD: &str = "| 項目 | 価格 | 出典 |\n|---|---|---|\n| A | 1 | 資料1 |\n";
const BAD: &str = "| 項目 | 価格 |\n|---|---|\n| A | 1 |\n";

fn add_run(c: &Core, task: &str, run: &str, cwd: &str) {
    c.db.with(|d| {
        d.execute("INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, created_at) VALUES('s_'||?1,?2,'claude_code','{}','t')", [run, task])?;
        d.execute(
            "INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json) VALUES(?1,'s_'||?1,'claude_code','x',?2,'running','t','{}')",
            [run, cwd],
        )?;
        Ok(())
    })
    .unwrap();
}

fn plan_body() -> (Value, Value) {
    (
        json!({
            "goal": "渡した資料から比較表を作る",
            "criteria": [{ "id": "C1", "text": "指定した列が全てある" }, { "id": "C2", "text": "各行に出典が対応する" }]
        }),
        json!({ "steps": [
            { "id": "S1", "title": "比較表を作る", "output": "比較表",
              "gates": [{ "id": "g1", "kind": "check", "criteria": ["C1"], "check": { "type": "columns", "columns": ["項目", "価格", "出典"] } }] },
            { "id": "S2", "title": "出典を確かめる", "needs": ["S1"],
              "gates": [{ "id": "g2", "kind": "review", "criteria": ["C2"], "target": "S1", "text": "各行の出典" }] }
        ] }),
    )
}

fn fix(policy: Policy) -> Fix {
    let dir = tempfile::tempdir().unwrap().keep();
    let (c, sink) = core(&dir.join("data"));
    let root = dir.join("work");
    std::fs::create_dir_all(&root).unwrap();
    let p = c.project_register(&root).unwrap();
    let task = c
        .task_create(p["id"].as_str().unwrap(), "比較表", "")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    add_run(&c, &task, PARENT, root.to_str().unwrap());
    let exec =
        c.db.tx(|tx| {
            c.execution_insert(
                tx,
                NewExecution {
                    task_id: &task,
                    request: "資料から比較表を作って",
                    policy,
                    parent_session_id: Some("s_run_parent"),
                    parent_run_id: Some(PARENT),
                },
            )
        })
        .unwrap();
    Fix {
        c,
        sink,
        root,
        exec,
        task,
    }
}

fn parent() -> Caller {
    Caller::Run(PARENT.into())
}

impl Fix {
    fn get(&self) -> Value {
        self.c.execution_get(&Caller::Human, &self.exec).unwrap()
    }
    fn rev(&self) -> i64 {
        self.get()["revision"].as_i64().unwrap()
    }
    fn state(&self) -> String {
        self.get()["state"].as_str().unwrap().into()
    }
    fn step(&self, id: &str) -> Value {
        self.get()["steps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .unwrap()
            .clone()
    }
    /// 今の版と新しい requestId を付ける
    fn req(&self, mut p: Value) -> Value {
        p["executionId"] = json!(self.exec);
        p["expectedRevision"] = json!(self.rev());
        p["requestId"] = json!(crate::util::new_id("req"));
        p["planVersion"] = match p["planVersion"].clone() {
            Value::Null => self.get()["planVersion"].clone(),
            v => v,
        };
        p
    }
    fn propose(&self, spec: &Value, plan: &Value) -> Value {
        self.c
            .execution_propose(&parent(), &self.req(json!({ "spec": spec, "plan": plan })))
            .unwrap()
    }
    /// 予約して、起動した run を結び付ける
    fn delegate(&self, step: &str, run: &str) -> String {
        self.delegate_then(step, run, &[])
    }
    fn delegate_then(&self, step: &str, run: &str, then: &[&str]) -> String {
        let p = self.req(json!({"then":then}));
        let r = Req::parse("delegate", &p).unwrap();
        let res = self
            .c
            .execution_reserve(
                &r,
                &parent(),
                step,
                p["planVersion"].as_i64().unwrap(),
                &json!([]),
            )
            .unwrap()
            .unwrap();
        add_run(&self.c, &self.task, run, self.root.to_str().unwrap());
        self.c
            .db
            .tx(|tx| self.c.execution_attach(tx, &self.exec, &res, run))
            .unwrap();
        res
    }
    fn refuse(&self, step: &str) -> Value {
        let p = self.req(json!({}));
        self.c
            .execution_reserve(
                &Req::parse("delegate", &p).unwrap(),
                &parent(),
                step,
                p["planVersion"].as_i64().unwrap(),
                &json!([]),
            )
            .unwrap()
            .unwrap_err()
    }
    fn submit(&self, run: &str, step: &str, attempt: &str, extra: Value) -> Result<Value> {
        let mut p = self.req(json!({ "stepId": step, "attemptId": attempt }));
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        self.c.execution_submit(&Caller::Run(run.into()), &p)
    }
    fn table(&self, run: &str, attempt: &str, text: &str) -> Value {
        self.submit(
            run,
            "S1",
            attempt,
            json!({ "artifact": { "content": text } }),
        )
        .unwrap()
    }
    fn review(&self, run: &str, attempt: &str, version: i64, verdict: &str) -> Result<Value> {
        self.submit(
            run,
            "S2",
            attempt,
            json!({
                "reviews": [{ "gateId": "g2", "artifactId": "S1", "version": version, "verdict": verdict, "reason": "1行目の出典を確かめた" }],
                "ask": { "title": "この表でよいですか" }
            }),
        )
    }
    fn complete(&self) -> Value {
        self.c
            .execution_request_completion(
                &parent(),
                &self.req(json!({ "summary": "できました", "limitations": ["資料は1件"] })),
            )
            .unwrap()
    }
    fn events(&self) -> Vec<Value> {
        self.c
            .execution_events(&Caller::Human, &self.exec, 0)
            .unwrap()
    }
}

use crate::app::executions::Req;

fn grouped() -> Fix {
    let f = fix(Policy::default());
    let (spec, mut plan) = plan_body();
    plan["steps"][1]["needs"] = json!(["B"]);
    plan["steps"].as_array_mut().unwrap().insert(1,json!({
        "id":"B","title":"整える","needs":["S1"],"gates":[{"id":"c","kind":"check","check":{"type":"exists"}}]
    }));
    let base = json!({"steps":plan["steps"],"criteria":spec["criteria"]});
    f.c.db
        .with(|c| {
            c.execute(
                "UPDATE task_executions SET base_json=?1 WHERE id=?2",
                rusqlite::params![base.to_string(), f.exec],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(f.propose(&spec, &plan)["confirmed"], true);
    assert_eq!(f.get()["nextActions"][0]["canContinueWith"], json!(["B"]));
    f
}

#[test]
fn execution_group_preserves_gates_and_retries_only_current_attempt() {
    let f = grouped();
    let p = f.req(json!({"stepId":"S1","then":["B","S2"]}));
    assert!(f.c.delegate_prepare(PARENT, &p).is_err());
    assert!(
        f.c.execution_reserve(
            &Req::parse("delegate", &p).unwrap(),
            &parent(),
            "S1",
            1,
            &json!([])
        )
        .is_err()
    );
    let a = f.delegate_then("S1", "w", &["B"]);
    let who = Caller::Run("w".into());
    let p = f.req(json!({"stepId":"S1","attemptId":a,"artifact":{"content":GOOD}}));
    for _ in 0..2 {
        let v = f.c.execution_submit(&who, &p).unwrap();
        assert_eq!(v["continueWith"], "B");
    }
    assert_eq!(f.step("B")["attemptsUsed"], 1);
    assert!(
        f.submit("w", "S1", &a, json!({"artifact":{"content":GOOD}}))
            .is_err()
    );
    assert_eq!(
        f.c.executions_active().unwrap()[0]["workerRunIds"],
        json!(["w"])
    );
    f.c.execution_run_ended("w").unwrap();
    assert_eq!(f.step("S1")["state"], "passed");
    assert_eq!(f.step("B")["state"], "held");
    assert_eq!(f.step("S2")["state"], "pending");
}

#[test]
fn execution_group_stops_on_failure_or_high_load_or_worker_request() {
    for mode in ["failed", "tokens", "percent", "compact", "handoff"] {
        let f = grouped();
        let a = f.delegate_then("S1", "w", &["B"]);
        f.c.db.with(|c| {
            match mode {
                "tokens" => {c.execute("UPDATE runs SET ctx_peak_tokens=200000 WHERE id='w'", [])?;}
                "percent" => {c.execute("INSERT INTO run_gauges(run_id,kind,value_json,source,observed_at) VALUES('w','context',?1,'statusline','t')",[json!({"usedPercentage":70}).to_string()])?;}
                "compact" => {c.execute("UPDATE runs SET ctx_compactions=1 WHERE id='w'", [])?;}
                _ => {}
            }
            Ok(())
        }).unwrap();
        let body = if mode == "failed" { BAD } else { GOOD };
        let v = f
            .submit(
                "w",
                "S1",
                &a,
                json!({"artifact":{"content":body},"handoff":mode=="handoff"}),
            )
            .unwrap();
        assert!(v["continueWith"].is_null(), "{mode}");
        assert_eq!(f.step("B")["attemptsUsed"], 0);
        if mode == "failed" {
            assert_eq!(f.step("S1")["state"], "rework");
        } else {
            assert_eq!(f.step("S1")["state"], "passed");
            let v = f.get();
            assert_eq!(v["nextActions"][0]["stepId"], "B");
            let reason = if mode == "handoff" {
                "WORKER_HANDOFF"
            } else {
                "CONTEXT_LIMIT"
            };
            assert_eq!(v["nextActions"][0]["handoffReason"], reason);
            assert!(f.events().iter().any(|ev| ev["kind"] == "handoff"));
            f.delegate("B", "new");
        }
    }
}

#[test]
fn execution_reworks_with_new_evidence_and_only_then_completes() {
    let f = fix(Policy::default());
    let (spec, plan) = plan_body();
    // 確定の前は委任も完了もできない
    assert!(
        f.c.execution_request_completion(&parent(), &f.req(json!({})))
            .is_err()
    );
    let v = f.propose(&spec, &plan);
    assert_eq!(
        (v["accepted"].clone(), f.state()),
        (json!(true), "ready".into())
    );
    assert_eq!(
        f.get()["nextActions"],
        json!([{ "action": "delegate", "stepId": "S1" }])
    );
    assert_eq!(f.refuse("S2")["problems"][0]["code"], "NEEDS_NOT_PASSED");

    // C1 の列が足りない → S1 へ戻る。何が足りないかが残る
    let a1 = f.delegate("S1", "r1");
    assert_eq!(
        f.refuse("S1")["problems"][0]["code"],
        "ANOTHER_ATTEMPT_ACTIVE"
    );
    f.table("r1", &a1, BAD);
    let s1 = f.step("S1");
    assert_eq!(s1["state"], "rework");
    assert_eq!(s1["reason"]["unmet"][0]["reason"], "CHECK_FAILED");
    assert!(
        s1["reason"]["unmet"][0]["detail"]
            .to_string()
            .contains("出典")
    );

    // 直して C1 は通る。C2 のレビューで不合格 → S1 へ戻り、S2 は最初から
    let a2 = f.delegate("S1", "r2");
    f.table("r2", &a2, GOOD);
    assert_eq!(f.step("S1")["state"], "passed");
    let v = f.complete();
    assert_eq!(
        (v["completed"].clone(), v["unmet"][0]["stepId"].clone()),
        (json!(false), json!("S2"))
    );
    let b1 = f.delegate("S2", "r3");
    let inputs =
        f.c.execution_get(&Caller::Run("r3".into()), &f.exec)
            .unwrap();
    assert_eq!(inputs["inputs"][0]["passed"], true);
    // 古い版を見た判定は受け付けない
    assert_eq!(
        f.review("r3", &b1, 1, "pass").unwrap()["problems"][0]["code"],
        "STALE_TARGET"
    );
    f.review("r3", &b1, 2, "fail").unwrap();
    assert_eq!(
        (f.step("S1")["state"].clone(), f.step("S2")["state"].clone()),
        (json!("rework"), json!("pending"))
    );
    assert!(
        f.step("S1")["reason"]
            .to_string()
            .contains("1行目の出典を確かめた")
    );
    // 担当には、戻した理由と前の版が渡る
    let a3 = f.delegate("S1", "r4");
    let w =
        f.c.execution_get(&Caller::Run("r4".into()), &f.exec)
            .unwrap();
    assert_eq!(w["returned"]["unmet"][0]["reason"], "REVIEW_FAILED");
    assert_eq!(w["inputs"][0]["version"], 2);
    assert_eq!(w["inputs"][0]["passed"], false);
    assert!(
        w.get("steps").is_none() && w.get("request").is_none(),
        "担当には全体を見せない"
    );

    // 第3版：前の版の合格は使わない。両方を判定し直してから完了
    f.table("r4", &a3, GOOD);
    assert_eq!(f.complete()["completed"], false);
    let b2 = f.delegate("S2", "r5");
    f.review("r5", &b2, 3, "pass").unwrap();
    assert_eq!(
        f.get()["nextActions"],
        json!([{ "action": "request_completion" }])
    );
    assert_eq!(f.complete()["completed"], true);
    let v = f.get();
    assert_eq!(v["state"], "completed");
    assert_eq!(v["report"]["claim"]["summary"], "できました");
    assert_eq!(v["report"]["artifacts"][0]["version"], 3);
    assert_eq!(v["report"]["criteria"][1]["by"][0]["kind"], "review");
    // 終わった後は、だれも変えられない
    assert!(f.c.execution_pause(&f.req(json!({}))).is_err());
    assert!(
        f.c.execution_propose(&parent(), &f.req(json!({ "spec": spec, "plan": plan })))
            .is_err()
    );
    // 履歴の連番は飛ばず、本文は入らない
    let ev = f.events();
    assert!(ev.iter().enumerate().all(|(i, e)| e["seq"] == i as i64 + 1));
    let text = serde_json::to_string(&ev).unwrap();
    assert!(!text.contains("資料1") && !text.contains("できました"));
}

#[test]
fn execution_checks_who_calls_and_which_attempt() {
    let f = fix(Policy::default());
    let (spec, plan) = plan_body();
    f.propose(&spec, &plan);
    let a1 = f.delegate("S1", "r1");
    add_run(&f.c, &f.task, "stranger", "/");
    let body = json!({ "artifact": { "content": GOOD } });
    let code = |r: Result<Value>| r.unwrap_err().code;
    // 紐づいていない run・親・人は、担当として提出できない
    assert_eq!(
        code(f.submit("stranger", "S1", &a1, body.clone())),
        ErrorCode::Denied
    );
    assert_eq!(
        code(f.submit(PARENT, "S1", &a1, body.clone())),
        ErrorCode::Denied
    );
    assert_eq!(
        code(f.c.execution_submit(
            &Caller::Human,
            &f.req(json!({ "stepId": "S1", "attemptId": a1, "artifact": { "content": GOOD } }))
        )),
        ErrorCode::Denied
    );
    assert!(
        f.c.execution_get(&Caller::Run("stranger".into()), &f.exec)
            .is_err()
    );
    // 担当は、計画・委任・完了・省略を行えない
    let w = Caller::Run("r1".into());
    assert_eq!(
        code(f.c.execution_propose(&w, &f.req(json!({ "spec": spec, "plan": plan })))),
        ErrorCode::Denied
    );
    assert_eq!(
        code(f.c.execution_request_completion(&w, &f.req(json!({})))),
        ErrorCode::Denied
    );
    assert_eq!(
        code(f.c.execution_skip(&w, &f.req(json!({ "stepId": "S2", "reason": "x" })))),
        ErrorCode::Denied
    );
    let p = f.req(json!({}));
    assert!(
        f.c.execution_reserve(
            &Req::parse("delegate", &p).unwrap(),
            &w,
            "S2",
            1,
            &json!([])
        )
        .is_err()
    );
    // 提出の形
    assert!(f.submit("r1", "S1", &a1, json!({})).is_err(), "成果物なし");
    assert!(
        f.submit(
            "r1",
            "S1",
            &a1,
            json!({ "artifact": { "path": "../data/yoke.sqlite" } })
        )
        .is_err()
    );
    assert!(
        f.submit(
            "r1",
            "S1",
            &a1,
            json!({ "artifact": { "path": "/etc/hosts" } })
        )
        .is_err()
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/etc/hosts", f.root.join("link")).unwrap();
        assert!(
            f.submit("r1", "S1", &a1, json!({ "artifact": { "path": "link" } }))
                .is_err()
        );
    }
    assert!(
        f.submit(
            "r1",
            "S1",
            &a1,
            json!({ "planVersion": 9, "artifact": { "content": GOOD } })
        )
        .is_err()
    );
    // 「できました」だけの提出は、検査に落ちる
    f.submit(
        "r1",
        "S1",
        &a1,
        json!({ "summary": "全部できました", "artifact": { "content": "完了しました" } }),
    )
    .unwrap();
    assert_eq!(f.step("S1")["state"], "rework");
    // 終わった試行への遅れた提出は、受け付けない
    assert_eq!(code(f.submit("r1", "S1", &a1, body)), ErrorCode::Conflict);
}

#[test]
fn execution_requests_are_idempotent_and_reject_stale_revisions() {
    let f = fix(Policy::default());
    let (spec, plan) = plan_body();
    let p = f.req(json!({ "spec": spec, "plan": plan }));
    let first = f.c.execution_propose(&parent(), &p).unwrap();
    let n = f.events().len();
    assert_eq!(
        f.c.execution_propose(&parent(), &p).unwrap(),
        first,
        "再送は同じ結果"
    );
    assert_eq!(f.events().len(), n);
    let mut other = p.clone();
    other["reason"] = json!("別の内容");
    assert_eq!(
        f.c.execution_propose(&parent(), &other).unwrap_err().code,
        ErrorCode::Conflict
    );
    // 古い版
    other["requestId"] = json!("new");
    assert_eq!(
        f.c.execution_propose(&parent(), &other).unwrap_err().code,
        ErrorCode::Conflict
    );

    // 同じ版からの同時の委任は、1つだけ通る
    let rev = f.rev();
    let ok: usize = std::thread::scope(|s| {
        let hs: Vec<_> = (0..8)
            .map(|i| {
                let f = &f;
                s.spawn(move || {
                    let p = json!({ "executionId": f.exec, "expectedRevision": rev, "requestId": format!("d{i}") });
                    matches!(
                        f.c.execution_reserve(&Req::parse("delegate", &p).unwrap(), &parent(), "S1", 1, &json!([])),
                        Ok(Ok(_))
                    )
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap() as usize).sum()
    });
    assert_eq!(ok, 1);
    assert_eq!(f.step("S1")["attemptsUsed"], 1);
}

#[test]
fn execution_plan_needs_verification_and_questions_wait_for_answers() {
    let f = fix(Policy {
        confirm_plan: true,
        ..Default::default()
    });
    let (spec, plan) = plan_body();
    // 確かめ方のない条件は確定できず、何も残らない
    let mut weak = plan.clone();
    weak["steps"][1]["gates"][0]["criteria"] = json!([]);
    let v = f.propose(&spec, &weak);
    assert_eq!(v["accepted"], false);
    assert!(v["problems"].to_string().contains("CRITERION_UNCOVERED"));
    let mut ghost = plan.clone();
    ghost["steps"][0]["skillIds"] = json!(["skill_none"]);
    assert!(
        f.propose(&spec, &ghost)["problems"]
            .to_string()
            .contains("UNKNOWN_SKILL")
    );
    assert_eq!(f.state(), "drafting");

    // 質問が残っていれば待つ。回答なしに消せない
    let mut asking = spec.clone();
    asking["openQuestions"] = json!(["通貨は？"]);
    let v =
        f.c.execution_propose(&parent(), &f.req(json!({ "spec": asking })))
            .unwrap();
    assert_eq!(
        (v["state"].clone(), f.get()["waiting"][0]["kind"].clone()),
        (json!("awaiting_input"), json!("questions"))
    );
    assert!(
        f.propose(&spec, &plan)["problems"]
            .to_string()
            .contains("QUESTION_DROPPED")
    );
    // 返事を送って、まとめ役が読んでいる間は数えない。直さずに応答を終えたら、また数える
    let doing = |a: crate::domain::types::ActivityState| {
        f.c.activity.lock().insert(
            PARENT.into(),
            crate::domain::activity::RunActivity {
                process: crate::domain::types::ProcessState::Running,
                activity: a,
                ..Default::default()
            },
        );
        f.c.executions_waiting().unwrap().len()
    };
    use crate::domain::types::ActivityState as A;
    assert_eq!(doing(A::Working), 1, "返事の前は、作業中でも待つ");
    f.c.execution_answered(PARENT);
    assert_eq!(doing(A::Working), 0);
    assert_eq!(f.get()["waiting"], json!([]));
    assert_eq!(doing(A::ResponseFinished), 1);
    let mut answered = spec.clone();
    answered["answers"] = json!([{ "question": "通貨は？", "answer": "円" }]);
    let v = f.propose(&answered, &plan);
    assert_eq!(v["confirmed"], false);

    // 人が案を見て決める。違う版への合意は受け付けない
    let w = f.get()["waiting"][0].clone();
    assert_eq!(w["kind"], "plan");
    let decide = |d: &str, pv: i64| {
        f.c.execution_decide(&f.req(json!({ "target": "plan", "decision": d, "specVersion": w["specVersion"], "planVersion": pv, "reason": "S2 を先に" })))
    };
    assert_eq!(decide("approve", 99).unwrap_err().code, ErrorCode::Conflict);
    decide("reject", 1).unwrap();
    let v = f.get();
    assert_eq!(
        (v["state"].clone(), v["rejected"]["reason"].clone()),
        (json!("drafting"), json!("S2 を先に"))
    );
    f.propose(&answered, &plan);
    let w = f.get()["waiting"][0].clone();
    f.c.execution_decide(&f.req(json!({ "target": "plan", "decision": "approve", "specVersion": w["specVersion"], "planVersion": w["planVersion"], "reason": " 表は短く " }))).unwrap();
    assert_eq!(f.state(), "ready");
    // 承認に添えた一言は、まとめ役にも担当にも届く
    let said = json!([{ "stepId": null, "title": "進め方", "said": ["表は短く"] }]);
    assert_eq!(f.get()["decisions"], said);
    f.delegate("S1", "r1");
    let v =
        f.c.execution_get(&Caller::Run("r1".into()), &f.exec)
            .unwrap();
    assert_eq!(v["decisions"], said);
}

#[test]
fn execution_replans_without_weakening_and_restarts_judgement() {
    let f = fix(Policy::default());
    let (spec, plan) = plan_body();
    f.propose(&spec, &plan);
    let a = f.delegate("S1", "r1");
    assert_eq!(
        f.propose(&spec, &plan)["problems"][0]["code"],
        "ACTIVE_ATTEMPT"
    );
    f.table("r1", &a, GOOD);
    // 条件・ゲートを減らす計画は通らない
    let mut less = spec.clone();
    less["criteria"] = json!([{ "id": "C1", "text": "指定した列が全てある" }]);
    let mut fewer = plan.clone();
    fewer["steps"].as_array_mut().unwrap().pop();
    let v = f.propose(&less, &fewer);
    assert!(
        v["problems"].to_string().contains("CRITERION_REMOVED")
            && v["problems"].to_string().contains("STEP_REMOVED")
    );
    // 条件を足すと意味が変わるので、人の合意が要る。確定したら S1 も判定し直す
    let mut more = spec.clone();
    more["criteria"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "C3", "text": "人が確かめる" }));
    let mut p = plan.clone();
    p["steps"][1]["gates"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "g3", "kind": "approval", "criteria": ["C3"], "target": "S1" }));
    assert_eq!(f.propose(&more, &p)["state"], "awaiting_input");
    let v = f.get();
    assert_eq!(
        v["proposal"]["previousSpec"]["criteria"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let w = &v["waiting"][0];
    f.c.execution_decide(&f.req(json!({ "target": "plan", "decision": "approve", "specVersion": w["specVersion"], "planVersion": w["planVersion"] }))).unwrap();
    assert_eq!(
        (
            f.step("S1")["state"].clone(),
            f.step("S1")["artifact"]["current"].clone()
        ),
        (json!("pending"), json!(false))
    );

    // 承認待ち → 却下 → 作り直し → 承認
    let gate = |d: &str, v: i64| {
        let w = f.get()["waiting"][0].clone();
        f.c.execution_decide(&f.req(json!({ "target": "gate", "decision": d, "stepId": "S2", "gateId": "g3", "artifactVersion": v, "artifactHash": w["artifactHash"], "reason": "単位がない" })))
    };
    let a = f.delegate("S1", "r2");
    f.table("r2", &a, GOOD);
    let b = f.delegate("S2", "r3");
    f.review("r3", &b, 2, "pass").unwrap();
    assert_eq!(f.step("S2")["state"], "awaiting_approval");
    assert_eq!(f.c.executions_waiting().unwrap()[0]["waitingFor"], "gate");
    assert_eq!(f.complete()["completed"], false);
    assert_eq!(
        gate("approve", 1).unwrap_err().code,
        ErrorCode::Conflict,
        "古い版への承認"
    );
    gate("reject", 2).unwrap();
    assert!(f.step("S1")["reason"].to_string().contains("単位がない"));
    let a = f.delegate("S1", "r4");
    f.table("r4", &a, GOOD);
    let b = f.delegate("S2", "r5");
    f.review("r5", &b, 3, "pass").unwrap();
    gate("approve", 3).unwrap();
    assert_eq!(f.complete()["completed"], true);
}

/// 決めてもらうことは、そろえて出させ、画面・通知・一覧に同じものを出し、返事を次の担当へ言葉のまま渡す（DEC-20261226-hand-off）
#[test]
fn execution_ask_reaches_the_person_and_the_reply_reaches_the_next_worker() {
    let f = fix(Policy::default());
    f.c.update_settings(&json!({ "notificationsEnabled": true }))
        .unwrap();
    let (spec, mut plan) = plan_body();
    plan["steps"].as_array_mut().unwrap().extend([
        json!({ "id": "S3", "title": "案を選んでもらう", "needs": ["S2"], "gates": [{ "id": "g3", "kind": "approval", "text": "この見た目でよいか" }] }),
        json!({ "id": "S4", "title": "選ばれた案で作る", "needs": ["S3"], "gates": [{ "id": "g4", "kind": "check", "check": { "type": "exists" } }] }),
    ]);
    let v = f.propose(&spec, &plan);
    assert_eq!(v["confirmed"], true, "{v}");
    let active = || f.c.executions_active().unwrap()[0].clone();
    assert_eq!(
        (
            active()["waitingFor"].clone(),
            active()["nextAsk"]["index"].clone()
        ),
        (Value::Null, json!(3)),
        "次に決めてもらう工程が先に分かる"
    );
    let a = f.delegate("S1", "r1");
    f.table("r1", &a, GOOD);
    let b = f.delegate("S2", "r2");
    f.review("r2", &b, 1, "pass").unwrap();

    let d = f.delegate("S3", "r3");
    std::fs::write(f.root.join("demo.html"), "<p>案A</p>").unwrap();
    let ask = json!({
        "title": "案Aで作ってよいですか", "recommend": "案A", "tradeoff": "1クリック増えます",
        "questions": [{ "text": "2クリックでもよいですか", "options": ["よい", "1クリックのまま"], "recommended": "よい" }],
        "open": [{ "label": "デモ", "path": "demo.html" }]
    });
    let give = |ask: Value| {
        f.submit(
            "r3",
            "S3",
            &d,
            json!({ "artifact": { "content": "デモを作った" }, "ask": ask }),
        )
    };
    // そろっていなければ受け付けず、同じ担当が出し直せる
    assert_eq!(
        give(Value::Null).unwrap()["problems"][0]["code"],
        "ASK_MISSING"
    );
    let mut outside = ask.clone();
    outside["open"][0]["path"] = json!("../data/yoke.sqlite");
    assert!(give(outside).unwrap_err().message.contains("yoke.sqlite"));
    let mut typo = ask.clone();
    typo["recommendation"] = json!("案A");
    assert!(give(typo).unwrap_err().message.contains("recommendation"));
    assert_eq!(give(ask.clone()).unwrap()["accepted"], true);

    // 一覧・画面・通知・アシスタントに、同じ問いが出る
    let row = active();
    assert_eq!(
        (
            &row["waitingFor"],
            &row["ask"]["title"],
            &row["stepsDone"],
            &row["step"]["index"]
        ),
        (&json!("gate"), &ask["title"], &json!(2), &json!(3))
    );
    let w = f.get()["waiting"][0].clone();
    assert_eq!(
        (&w["ask"]["runId"], &w["ask"]["open"][0]["path"]),
        (&json!("r3"), &json!("demo.html"))
    );
    let notes = f.sink.notes.lock().clone();
    assert!(
        notes
            .iter()
            .any(|(_, body, _)| body == "比較表：案Aで作ってよいですか"),
        "{notes:?}"
    );

    // 答えを選ばずには進めない
    let decide = |answers: Value| {
        f.c.execution_decide(&f.req(json!({
            "target": "gate", "decision": "approve", "stepId": "S3", "gateId": "g3", "artifactVersion": 1,
            "artifactHash": w["artifactHash"], "answers": answers, "reason": "余白を広く"
        })))
    };
    assert!(
        decide(json!([]))
            .unwrap_err()
            .message
            .contains("2クリックでもよいですか")
    );
    decide(json!([1])).unwrap();
    assert_eq!(active()["waitingFor"], Value::Null);

    f.delegate("S4", "r4");
    let v =
        f.c.execution_get(&Caller::Run("r4".into()), &f.exec)
            .unwrap();
    assert_eq!(
        v["decisions"],
        json!([{ "stepId": "S3", "title": "案を選んでもらう", "said": ["2クリックでもよいですか → 1クリックのまま", "余白を広く"] }])
    );
}

/// 自分で止めたものは「対応待ち」に数えない。結果を出さずに止まった担当は数える
#[test]
fn execution_waiting_counts_only_what_the_person_must_answer() {
    let f = fix(Policy::default());
    let (spec, plan) = plan_body();
    f.propose(&spec, &plan);
    f.delegate("S1", "r1");
    assert!(f.c.executions_waiting().unwrap().is_empty());
    f.c.db
        .with(|c| {
            Ok(c.execute(
                "UPDATE runs SET activity_state='response_finished' WHERE id='r1'",
                [],
            )?)
        })
        .unwrap();
    assert_eq!(f.c.executions_waiting().unwrap()[0]["waitingFor"], "worker");
    f.c.execution_pause(&f.req(json!({}))).unwrap();
    assert!(f.c.executions_waiting().unwrap().is_empty());
    assert_eq!(f.c.executions_active().unwrap()[0]["state"], "paused");
}

#[test]
fn execution_final_approval_binds_to_the_exact_set() {
    let f = fix(Policy {
        final_approval: true,
        ..Default::default()
    });
    let (spec, mut plan) = plan_body();
    plan["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "S3", "title": "図にする", "required": false, "needs": ["S2"] }));
    f.propose(&spec, &plan);
    std::fs::write(f.root.join("table.md"), GOOD).unwrap();
    let a = f.delegate("S1", "r1");
    f.submit(
        "r1",
        "S1",
        &a,
        json!({ "artifact": { "path": "table.md" } }),
    )
    .unwrap();
    let b = f.delegate("S2", "r2");
    f.review("r2", &b, 1, "pass").unwrap();
    // 任意の工程は、行うか、理由を書いて省くまで完了できない
    let v = f.complete();
    assert_eq!(v["unmet"][0]["reason"], "STEP_UNDECIDED");
    assert_eq!(
        f.c.execution_skip(
            &parent(),
            &f.req(json!({ "stepId": "S2", "reason": "急ぐ" }))
        )
        .unwrap()["problems"][0]["code"],
        "REQUIRED_STEP"
    );
    f.c.execution_skip(
        &parent(),
        &f.req(json!({ "stepId": "S3", "reason": "表で足りる" })),
    )
    .unwrap();
    let v = f.complete();
    assert_eq!(
        (v["completed"].clone(), v["state"].clone()),
        (json!(false), json!("final_review"))
    );

    // 待っている間に原本が変わったら、承認しても完了にならず、その工程からやり直す
    std::fs::write(f.root.join("table.md"), BAD).unwrap();
    let digest = f.get()["waiting"][0]["digest"].clone();
    f.c.execution_decide(
        &f.req(json!({ "target": "final", "decision": "approve", "digest": digest })),
    )
    .unwrap();
    assert_eq!(
        (f.state(), f.step("S1")["state"].clone()),
        ("running".into(), json!("rework"))
    );
    std::fs::write(f.root.join("table.md"), GOOD).unwrap();
    let a = f.delegate("S1", "r3");
    f.submit(
        "r3",
        "S1",
        &a,
        json!({ "artifact": { "path": "table.md" } }),
    )
    .unwrap();
    let b = f.delegate("S2", "r4");
    f.review("r4", &b, 2, "pass").unwrap();
    f.complete();
    // 却下は、戻す工程と理由を付ける
    let digest2 = f.get()["waiting"][0]["digest"].clone();
    assert_ne!(digest, digest2);
    let fin = |d: Value| f.c.execution_decide(&f.req(d));
    assert_eq!(
        fin(json!({ "target": "final", "decision": "approve", "digest": digest }))
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    fin(json!({ "target": "final", "decision": "reject", "digest": digest2, "stepId": "S1", "reason": "項目を足す" })).unwrap();
    assert!(f.step("S1")["reason"].to_string().contains("項目を足す"));
    let a = f.delegate("S1", "r5");
    f.submit(
        "r5",
        "S1",
        &a,
        json!({ "artifact": { "path": "table.md" } }),
    )
    .unwrap();
    let b = f.delegate("S2", "r6");
    f.review("r6", &b, 3, "pass").unwrap();
    f.complete();
    let d = f.get()["waiting"][0]["digest"].clone();
    fin(json!({ "target": "final", "decision": "approve", "digest": d })).unwrap();
    let v = f.get();
    assert_eq!(v["state"], "completed");
    assert_eq!(v["report"]["skipped"][0]["reason"], "表で足りる");
}

#[test]
fn execution_stops_on_failures_and_people_resume() {
    let f = fix(Policy::default());
    let (spec, plan) = plan_body();
    f.propose(&spec, &plan);
    // 担当が提出の前に止まる：合格にも、自動のやり直しにもならない
    f.delegate("S1", "r1");
    f.c.execution_run_ended("r1").unwrap();
    let v = f.get();
    assert_eq!(
        (v["state"].clone(), v["stopReason"]["code"].clone()),
        (json!("paused"), json!("WORKER_STOPPED"))
    );
    assert_eq!(f.step("S1")["state"], "held");
    let p = f.req(json!({}));
    assert!(
        f.c.execution_reserve(
            &Req::parse("delegate", &p).unwrap(),
            &parent(),
            "S1",
            1,
            &json!([])
        )
        .is_err()
    );
    let resume = || {
        f.c.execution_unpause(&Req::parse("resume", &f.req(json!({}))).unwrap())
            .unwrap()
    };
    assert_eq!(resume()["state"], "running");

    // 上限まで落ち続けたら止まる。人が再開すると続けられる
    for i in 2..=5 {
        let run = format!("r{i}");
        let a = f.delegate("S1", &run);
        f.table(&run, &a, BAD);
    }
    let v = f.get();
    assert_eq!(
        (v["state"].clone(), v["stopReason"]["code"].clone()),
        (json!("paused"), json!(Reason::AttemptLimit))
    );
    resume();
    let a = f.delegate("S1", "r6");
    // 親が止まっても、担当の提出は受け取れる
    f.c.execution_run_ended(PARENT).unwrap();
    assert_eq!(f.get()["stopReason"]["code"], "PARENT_STOPPED");
    f.table("r6", &a, GOOD);
    assert_eq!(
        (f.step("S1")["state"].clone(), f.state()),
        (json!("passed"), "paused".into())
    );

    // 取消：動いている担当を返し、同じタスクで新しく始められる
    resume();
    f.delegate("S2", "r7");
    let (v, stop) =
        f.c.execution_cancel_state(&Req::parse("cancel", &f.req(json!({}))).unwrap())
            .unwrap();
    assert_eq!(
        (v["state"].clone(), stop.contains(&"r7".to_string())),
        (json!("cancelled"), true)
    );
    assert!(
        f.review(
            "r7",
            f.step("S2")["attempts"][0]["id"].as_str().unwrap(),
            6,
            "pass"
        )
        .is_err()
    );
    let n = NewExecution {
        task_id: &f.task,
        request: "もう一度",
        policy: Policy::default(),
        parent_session_id: None,
        parent_run_id: None,
    };
    f.c.db.tx(|tx| f.c.execution_insert(tx, n)).unwrap();
}

#[test]
fn execution_survives_restart_and_reconciles() {
    let f = fix(Policy::default());
    let (spec, plan) = plan_body();
    f.propose(&spec, &plan);
    let a = f.delegate("S1", "r1");
    // 提出の直後（検査の前）に落ちた状態を作る
    f.table("r1", &a, GOOD);
    f.c.db
        .with(|d| {
            d.execute("DELETE FROM gate_decisions", [])?;
            d.execute("DELETE FROM gate_evidence", [])?;
            d.execute(
                "UPDATE execution_steps SET state='checking' WHERE step_id='S1'",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    f.c.recover_executions().unwrap();
    assert_eq!(f.step("S1")["state"], "passed", "検査し直す");
    // 予約だけで落ちた
    let p = f.req(json!({}));
    f.c.execution_reserve(
        &Req::parse("delegate", &p).unwrap(),
        &parent(),
        "S2",
        1,
        &json!([]),
    )
    .unwrap()
    .unwrap();
    f.c.recover_executions().unwrap();
    let v = f.get();
    assert_eq!(
        (
            v["stopReason"]["code"].clone(),
            f.step("S2")["state"].clone()
        ),
        (json!("LAUNCH_FAILED"), json!("held"))
    );
}

/// 復元した後も、どの証拠で通したかを照合でき、復元の後に古い版の承認や証拠が混ざらない
#[test]
fn execution_history_survives_backup_restore() {
    let f = fix(Policy::default());
    let (spec, plan) = plan_body();
    f.propose(&spec, &plan);
    let a = f.delegate("S1", "r1");
    f.table("r1", &a, GOOD);
    let before = (f.get(), f.events());
    let b = f.c.backup_create("test").unwrap();
    f.delegate("S2", "r2");
    f.c.exec_seen.lock().insert(f.exec.clone(), 1_000_000);
    // 試験の run は行だけなので、復元を妨げる稼働中のプロセスはない
    f.c.backup_restore(b["id"].as_str().unwrap()).unwrap();
    assert!(f.c.exec_seen.lock().is_empty());
    let now = f.get();
    assert_eq!(now["steps"][0]["gates"], before.0["steps"][0]["gates"]);
    assert_eq!(
        now["steps"][0]["artifact"],
        before.0["steps"][0]["artifact"]
    );
    assert_eq!(f.step("S1")["state"], "passed");
    assert_eq!(f.step("S2")["state"], "pending", "復元の後の委任は残らない");
    assert_eq!(f.events()[..before.1.len()], before.1[..]);
    // 復元した時点で親のプロセスはないので、止まったところから人が再開する
    assert_eq!(f.state(), "paused");
    assert_eq!(now["stopReason"]["code"], "PARENT_STOPPED");
}

#[test]
fn execution_replan_cannot_collapse_required_reviews() {
    let f = fix(Policy::default());
    let (spec, mut plan) = plan_body();
    let gates = &mut plan["steps"][1]["gates"];
    gates.as_array_mut().unwrap().push(json!({
        "id":"g3", "kind":"review", "criteria":["C2"], "target":"S1",
        "text":"別の資料とも照合"
    }));
    assert_eq!(f.propose(&spec, &plan)["confirmed"], true);
    // 仕様は同じでも、必須のレビューを減らして観点を変えた案は通さない。
    plan["steps"][1]["gates"].as_array_mut().unwrap().pop();
    plan["steps"][1]["gates"][0]["text"] = json!("目次だけでよい");
    let v = f.propose(&spec, &plan);
    assert_eq!(v["accepted"], false, "weaker replan accepted {v}");
}

#[test]
fn execution_cannot_skip_a_required_review_target() {
    let f = fix(Policy::default());
    let (spec, mut plan) = plan_body();
    plan["steps"][0]["required"] = json!(false);
    plan["steps"][1]["gates"][0]["criteria"] = json!(["C1", "C2"]);
    assert_eq!(f.propose(&spec, &plan)["confirmed"], true);
    let v =
        f.c.execution_skip(
            &parent(),
            &f.req(json!({"stepId":"S1","reason":"省けるか確認"})),
        )
        .unwrap();
    assert_eq!(v["problems"][0]["code"], "STEP_IN_USE");
    assert_eq!(f.step("S1")["state"], "pending");
    let a = f.delegate("S1", "r1");
    f.table("r1", &a, GOOD);
    let b = f.delegate("S2", "r2");
    f.review("r2", &b, 1, "pass").unwrap();
    assert_eq!(f.complete()["completed"], true);
}

#[test]
fn execution_skip_protects_return_steps_until_dependent_is_skipped() {
    let f = fix(Policy::default());
    let (spec, mut plan) = plan_body();
    plan["steps"].as_array_mut().unwrap().extend([
        json!({"id":"S3","title":"整える","required":false,"needs":["S2"]}),
        json!({"id":"S4","title":"再確認","required":false,"needs":["S3"],
               "gates":[{"id":"g4","kind":"approval","onFail":"S3"}]}),
    ]);
    assert_eq!(f.propose(&spec, &plan)["confirmed"], true);
    assert_eq!(
        f.get()["nextActions"],
        json!([{"action":"delegate","stepId":"S1"},{"action":"skip","stepId":"S4"}])
    );
    let skip = |id: &str| {
        f.c.execution_skip(&parent(), &f.req(json!({"stepId":id,"reason":"不要"})))
            .unwrap()
    };
    assert_eq!(skip("S3")["problems"][0]["code"], "STEP_IN_USE");
    assert_eq!(skip("S4")["accepted"], true);
    assert_eq!(skip("S3")["accepted"], true);
}

#[test]
fn execution_scope_requires_consent_even_for_automatic_plans() {
    let f = fix(Policy::default());
    let (spec, mut plan) = plan_body();
    let base = json!({
        "criteria":[{"id":"PB-fix","text":"修正した"}],
        "steps":[{"id":"fix","title":"修正する","gates":[{"id":"check","kind":"check","check":{"type":"exists"}}]},
            {"id":"verify","title":"修正版を確認","needs":["fix"],"gates":[{"id":"review","kind":"review","target":"fix"}]}]
    });
    f.c.db
        .with(|c| {
            c.execute(
                "UPDATE task_executions SET base_json=?1 WHERE id=?2",
                rusqlite::params![base.to_string(), f.exec],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(f.propose(&spec, &plan)["accepted"], false);
    plan["omitted"] = json!({"fix":"レビューのみ","verify":"修正版なし"});
    let v = f.propose(&spec, &plan);
    assert_eq!(v["state"], "awaiting_input", "{v}");
    assert_eq!(f.get()["proposal"]["plan"]["omitted"], plan["omitted"]);
    assert!(f.get()["steps"].as_array().unwrap().is_empty());
    f.c.execution_decide(&f.req(json!({"target":"plan","decision":"approve","specVersion":v["specVersion"],"planVersion":v["planVersion"]}))).unwrap();
    assert_eq!(f.get()["omitted"], plan["omitted"]);
    let mut changed = plan.clone();
    changed["omitted"]["verify"] = json!("理由を変更");
    assert_eq!(f.propose(&spec, &changed)["accepted"], false);
    let a = f.delegate("S1", "r1");
    f.table("r1", &a, GOOD);
    let b = f.delegate("S2", "r2");
    f.review("r2", &b, 1, "pass").unwrap();
    assert_eq!(f.complete()["completed"], true);
    assert_eq!(f.get()["report"]["omitted"], plan["omitted"]);
}

#[test]
fn execution_reuse_tracks_passed_versions_and_resets_on_return() {
    let f = fix(Policy::default());
    let (spec, mut plan) = plan_body();
    plan["steps"][1]["needs"] = json!(["extra"]);
    plan["steps"].as_array_mut().unwrap().insert(
        1,
        json!({"id":"extra","title":"追加検証","needs":["S1"],"required":false}),
    );
    assert_eq!(f.propose(&spec, &plan)["confirmed"], true);
    let skip = |v| {
        f.c.execution_skip(
            &parent(),
            &f.req(json!({"stepId":"extra","reason":"確認済み","reuse":"S1","version":v})),
        )
        .unwrap()
    };
    assert_eq!(skip(1)["accepted"], false);
    let a = f.delegate("S1", "r1");
    let file = f.root.join("table.md");
    std::fs::write(&file, GOOD).unwrap();
    f.submit("r1", "S1", &a, json!({"artifact":{"path":"table.md"}}))
        .unwrap();
    std::fs::write(&file, BAD).unwrap();
    assert_eq!(skip(1)["problems"][0]["code"], "STALE_TARGET");
    std::fs::write(&file, GOOD).unwrap();
    assert_eq!(skip(1)["accepted"], true);
    let b = f.delegate("S2", "r2");
    f.review("r2", &b, 1, "fail").unwrap();
    assert_eq!(f.step("extra")["state"], "pending");
    let a = f.delegate("S1", "r3");
    f.table("r3", &a, GOOD);
    assert_eq!(skip(1)["accepted"], false);
    assert_eq!(skip(2)["accepted"], true);
    let b = f.delegate("S2", "r4");
    f.review("r4", &b, 2, "pass").unwrap();
    assert_eq!(f.complete()["completed"], true);
    assert_eq!(
        f.get()["report"]["skipped"][0]["reused"],
        json!({"artifactId":"S1","version":2,"hash":f.step("S1")["artifact"]["hash"]})
    );
}

#[test]
fn execution_changed_review_file_blocks_completion() {
    let f = fix(Policy::default());
    let (spec, plan) = plan_body();
    assert_eq!(f.propose(&spec, &plan)["confirmed"], true);
    let a = f.delegate("S1", "r1");
    f.table("r1", &a, GOOD);
    let b = f.delegate("S2", "r2");
    std::fs::write(f.root.join("output.txt"), "review report").unwrap();
    // S2 のゲートは S1 を検査する。S2 自身もファイルを提出する。
    let body = json!({
        "artifact":{"path":"output.txt"},
        "reviews":[{"gateId":"g2","artifactId":"S1","version":1,"verdict":"pass","reason":"checked"}]
    });
    let v = f.submit("r2", "S2", &b, body).unwrap();
    assert_eq!(v["accepted"], true);
    assert_eq!(f.step("S2")["state"], "passed");
    std::fs::write(f.root.join("output.txt"), "different content").unwrap();
    assert_eq!(f.step("S2")["artifact"]["readable"], false);
    let result = f.complete();
    assert_eq!(result["completed"], false, "changed file accepted {result}");
    assert_eq!(result["unmet"][0]["returnTo"], "S2");
    assert_eq!(f.step("S1")["state"], "passed");
    assert_eq!(f.step("S2")["state"], "rework");
    let next = f.delegate("S2", "r3");
    f.review("r3", &next, 1, "pass").unwrap();
    assert_eq!(f.complete()["completed"], true);
}
