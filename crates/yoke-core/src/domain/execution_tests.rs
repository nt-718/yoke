use super::*;
use crate::domain::gate::{CHECK_REV, Source, Verdict, run_check};
use crate::domain::playbook::SnapStep;

fn columns() -> CheckSpec {
    CheckSpec::Columns {
        columns: vec!["項目".into(), "価格".into()],
    }
}
fn gate(id: &str, kind: GateKind, criteria: &[&str]) -> Gate {
    Gate {
        id: id.into(),
        kind,
        criteria: criteria.iter().map(|c| c.to_string()).collect(),
        check: (kind == GateKind::Check).then(columns),
        target: (kind != GateKind::Check).then(|| "S1".into()),
        on_fail: None,
        text: String::new(),
    }
}
fn step(id: &str, needs: &[&str], gates: Vec<Gate>) -> PlanStep {
    PlanStep {
        id: id.into(),
        title: id.into(),
        required: true,
        needs: needs.iter().map(|n| n.to_string()).collect(),
        gates,
        ..Default::default()
    }
}
/// 手順書の例：渡した資料から比較表を作る（C1＝列、C2＝出典）
fn example() -> (Spec, Plan) {
    let c = |id: &str, t: &str| Criterion {
        id: id.into(),
        text: t.into(),
    };
    (
        Spec {
            goal: "資料から比較表を作る".into(),
            criteria: vec![
                c("C1", "指定した比較項目が全てある"),
                c("C2", "各結論に出典が対応する"),
            ],
            ..Default::default()
        },
        Plan {
            omitted: BTreeMap::new(),
            steps: vec![
                step("S1", &[], vec![gate("cols", GateKind::Check, &["C1"])]),
                step(
                    "S2",
                    &["S1"],
                    vec![
                        gate("src", GateKind::Review, &["C2"]),
                        gate("ok", GateKind::Approval, &["C2"]),
                    ],
                ),
            ],
        },
    )
}
fn codes(p: &[Problem]) -> Vec<Fault> {
    let mut v: Vec<Fault> = p.iter().map(|x| x.code).collect();
    v.sort();
    v.dedup();
    v
}
fn check(spec: &Spec, plan: &Plan) -> Vec<Fault> {
    codes(&validate(spec, plan, &Base::default(), None))
}

fn work(a: &str) -> Work {
    Work {
        attempt_id: a.into(),
        run_id: Some(format!("run-{a}")),
    }
}
fn put(f: &mut Facts, step: &str, attempt: &str, state: StepState, version: i64) {
    f.steps.insert(
        step.into(),
        StepNow {
            state,
            attempt_id: Some(attempt.into()),
        },
    );
    f.artifacts.insert(
        step.into(),
        ArtifactNow {
            target: Target {
                artifact_id: step.into(),
                version,
                hash: format!("{step}-{version}"),
            },
            producer: work(attempt),
            readable: true,
        },
    );
}
fn evidence(f: &mut Facts, step: &str, g: &Gate, source: Source, verdict: Verdict) {
    let e = Evidence {
        id: format!("e{}", f.evidence.len()),
        step_id: step.into(),
        gate_id: g.id.clone(),
        plan_version: f.plan_version,
        attempt_id: f.steps[step].attempt_id.clone().unwrap(),
        target: f.artifacts[g.target_or(step)].target.clone(),
        source,
        check: g.check.clone(),
        check_rev: CHECK_REV,
        verdict,
    };
    f.evidence.push(e);
}

#[test]
fn c1_passes_c2_fails_and_only_new_evidence_completes() {
    let (spec, plan) = example();
    assert!(check(&spec, &plan).is_empty());
    let (s1, s2) = (&plan.steps[0], &plan.steps[1]);
    let mut f = Facts {
        plan_version: 1,
        ..Default::default()
    };
    // 第1版：列はある。レビューが不合格 → S1 へ戻す
    put(&mut f, "S1", "a1", StepState::Checking, 1);
    let v = run_check(&columns(), Some("| 項目 | 価格 |\n|---|---|\n| A | 1 |"));
    evidence(&mut f, "S1", &s1.gates[0], Source::Checker, v.verdict);
    assert_eq!(evaluate_step(s1, &f).result, StepResult::Pass);
    f.steps.get_mut("S1").unwrap().state = StepState::Passed;
    put(&mut f, "S2", "a2", StepState::Checking, 1);
    evidence(
        &mut f,
        "S2",
        &s2.gates[0],
        Source::Reviewer(work("a2")),
        Verdict::Fail,
    );
    let e = evaluate_step(s2, &f);
    assert_eq!(e.result, StepResult::Return("S1".into()));
    assert_eq!(e.unmet[0].reason, Reason::ReviewFailed);
    assert_eq!(e.unmet[0].criteria, ["C2"]);

    // 第2版：第1版の合格は使えない
    f.steps.get_mut("S2").unwrap().state = StepState::Pending;
    put(&mut f, "S1", "a3", StepState::Checking, 2);
    assert_eq!(evaluate_step(s1, &f).unmet[0].reason, Reason::StaleEvidence);
    evidence(&mut f, "S1", &s1.gates[0], Source::Checker, Verdict::Pass);
    f.steps.get_mut("S1").unwrap().state = StepState::Passed;
    put(&mut f, "S2", "a4", StepState::Checking, 2);
    evidence(
        &mut f,
        "S2",
        &s2.gates[0],
        Source::Reviewer(work("a4")),
        Verdict::Pass,
    );
    // レビューが通っても、人の承認がなければ待つ
    assert_eq!(evaluate_step(s2, &f).result, StepResult::AwaitApproval);
    f.steps.get_mut("S2").unwrap().state = StepState::AwaitingApproval;
    assert_eq!(
        completion(&spec, &plan, &f, None)[0].reason,
        Reason::StepNotPassed
    );
    // 担当・親の「承認されました」は承認にならない
    let mut claimed = f.clone();
    evidence(
        &mut claimed,
        "S2",
        &s2.gates[1],
        Source::Claim,
        Verdict::Pass,
    );
    assert_eq!(evaluate_step(s2, &claimed).result, StepResult::Hold);
    evidence(&mut f, "S2", &s2.gates[1], Source::Human, Verdict::Pass);
    assert_eq!(evaluate_step(s2, &f).result, StepResult::Pass);
    f.steps.get_mut("S2").unwrap().state = StepState::Passed;
    assert!(completion(&spec, &plan, &f, None).is_empty());

    // 最終確認：成果物が変わる・検査の定義が変わる・計画の版が変わると、通っていた工程も不足になる
    let mut changed = f.clone();
    changed.artifacts.get_mut("S1").unwrap().readable = false;
    let u = completion(&spec, &plan, &changed, None);
    assert_eq!(u[0].reason, Reason::ArtifactChanged);
    assert_eq!(u[0].return_to.as_deref(), Some("S1"));
    // 前工程しか判定しない工程でも、過去の試行の成果物では完了できない。
    let mut stale = f.clone();
    stale.artifacts.get_mut("S2").unwrap().producer = work("a2");
    let u = completion(&spec, &plan, &stale, None);
    assert_eq!(u[0].reason, Reason::NoArtifact);
    assert_eq!(u[0].return_to.as_deref(), Some("S2"));
    let mut replanned = f.clone();
    replanned.plan_version = 2;
    assert!(!completion(&spec, &plan, &replanned, None).is_empty());
    // 最終の承認
    assert_eq!(
        completion(&spec, &plan, &f, Some(None))[0].reason,
        Reason::FinalApprovalMissing
    );
    assert_eq!(
        completion(&spec, &plan, &f, Some(Some(false)))[0].reason,
        Reason::FinalApprovalRejected
    );
    assert!(completion(&spec, &plan, &f, Some(Some(true))).is_empty());
}

#[test]
fn step_state_alone_never_completes() {
    // 状態だけが passed でも、証拠がなければ完了できない
    let (spec, plan) = example();
    let mut f = Facts {
        plan_version: 1,
        ..Default::default()
    };
    put(&mut f, "S1", "a1", StepState::Passed, 1);
    put(&mut f, "S2", "a2", StepState::Passed, 1);
    let u = completion(&spec, &plan, &f, None);
    assert_eq!(u.len(), 3);
    // 作業中の担当がいれば完了できない
    f.steps.get_mut("S2").unwrap().state = StepState::Running;
    assert!(
        completion(&spec, &plan, &f, None)
            .iter()
            .any(|x| x.reason == Reason::ActiveAttempt)
    );
}

#[test]
fn unavailable_checks_hold_instead_of_passing() {
    let (_, plan) = example();
    let s1 = &plan.steps[0];
    let mut f = Facts {
        plan_version: 1,
        ..Default::default()
    };
    put(&mut f, "S1", "a1", StepState::Checking, 1);
    evidence(
        &mut f,
        "S1",
        &s1.gates[0],
        Source::Checker,
        run_check(&columns(), None).verdict,
    );
    let e = evaluate_step(s1, &f);
    assert_eq!(e.result, StepResult::Hold);
    assert_eq!(e.unmet[0].reason, Reason::CheckUnavailable);
}

#[test]
fn bad_plans_are_refused_with_reasons() {
    let (spec, plan) = example();
    let mut s = spec.clone();
    s.criteria.clear();
    assert!(check(&s, &plan).contains(&Fault::EmptyCriteria));
    s = spec.clone();
    s.goal = " ".into();
    assert_eq!(check(&s, &plan), [Fault::EmptyGoal]);
    assert!(check(&spec, &Plan::default()).contains(&Fault::NoRequiredStep));

    let edit = |f: &dyn Fn(&mut Plan)| {
        let mut p = plan.clone();
        f(&mut p);
        check(&spec, &p)
    };
    // 循環・ない工程・判定なし
    assert!(edit(&|p| p.steps[0].needs = vec!["S2".into()]).contains(&Fault::Cycle));
    assert!(edit(&|p| p.steps[0].needs = vec!["S1".into()]).contains(&Fault::Cycle));
    assert!(edit(&|p| p.steps[1].needs.push("S9".into())).contains(&Fault::UnknownStep));
    assert!(edit(&|p| p.steps[0].gates.clear()).contains(&Fault::StepWithoutGate));
    assert!(edit(&|p| p.steps[1].id = "S1".into()).contains(&Fault::DuplicateId));
    // 確かめ方のない条件。空でないことの検査・任意の工程の判定では足りない
    assert_eq!(
        edit(&|p| p.steps[0].gates[0].criteria.clear()),
        [Fault::CriterionUncovered]
    );
    assert_eq!(
        edit(&|p| p.steps[0].gates[0].check = Some(CheckSpec::Exists)),
        [Fault::CriterionUncovered]
    );
    assert_eq!(
        edit(&|p| p.steps[1].required = false),
        [Fault::CriterionUncovered]
    );
    // 自分の成果物のレビュー・後の工程を対象にした判定
    assert!(edit(&|p| p.steps[1].gates[0].target = None).contains(&Fault::ReviewsOwnWork));
    assert!(
        edit(&|p| p.steps[0].gates[0].target = Some("S2".into())).contains(&Fault::TargetNotBefore)
    );
    assert!(
        edit(&|p| p.steps[0].gates[0].on_fail = Some("S2".into()))
            .contains(&Fault::TargetNotBefore)
    );
    assert!(edit(&|p| p.steps[0].gates[0].check = None).contains(&Fault::CheckMissing));
    assert!(
        edit(&|p| p.steps[0].instructions = "--key=sk-0123456789abcdef".into())
            .contains(&Fault::Secret)
    );
}

#[test]
fn confirmed_requirements_cannot_be_weakened() {
    let (spec, plan) = example();
    let again = |s: &Spec, p: &Plan| codes(&validate(s, p, &Base::default(), Some((&spec, &plan))));
    assert!(again(&spec, &plan).is_empty());
    // 条件・工程・判定を減らす、必須を任意にする、検査を弱める
    let mut s = spec.clone();
    s.criteria.remove(1);
    let mut p = plan.clone();
    p.steps.remove(1);
    assert_eq!(again(&s, &p), [Fault::CriterionRemoved, Fault::StepRemoved]);
    let mut s = spec.clone();
    s.criteria[1].text = "だいたい出典がある".into();
    assert_eq!(again(&s, &plan), [Fault::CriterionRemoved]);
    let mut p = plan.clone();
    p.steps[1].gates.remove(1);
    assert_eq!(again(&spec, &p), [Fault::GateRemoved]);
    let mut p = plan.clone();
    p.steps[0].gates[0].check = Some(CheckSpec::Columns {
        columns: vec!["項目".into()],
    });
    assert_eq!(again(&spec, &p), [Fault::GateRemoved]);
    let mut p = plan.clone();
    p.steps[1].required = false;
    assert!(again(&spec, &p).contains(&Fault::StepWeakened));
    // 観点・ID・差し戻し先の変更も弱体化として扱う。
    for field in ["text", "id", "onFail"] {
        let mut p = plan.clone();
        let g = &mut p.steps[1].gates[0];
        match field {
            "text" => g.text = "目次だけ".into(),
            "id" => g.id = "another".into(),
            _ => g.on_fail = Some("S2".into()),
        }
        assert_eq!(again(&spec, &p), [Fault::GateRemoved]);
    }
    // 足すのはよい
    let mut p = plan.clone();
    p.steps[0]
        .gates
        .push(gate("more", GateKind::Check, &["C1"]));
    p.steps
        .push(step("S3", &["S2"], vec![gate("g", GateKind::Check, &[])]));
    assert!(again(&spec, &p).is_empty());
    assert!(!meaning_changed(
        &spec,
        &Spec {
            assumptions: vec!["x".into()],
            ..spec.clone()
        }
    ));
    assert!(meaning_changed(
        &spec,
        &Spec {
            goal: "別".into(),
            ..spec.clone()
        }
    ));
}

#[test]
fn playbook_steps_conditions_and_gates_are_mandatory() {
    let snap = Snapshot {
        id: "pb".into(),
        name: "比較".into(),
        revision: 1,
        steps: vec![
            SnapStep {
                text: "作る".into(),
                done_when: "列がそろう".into(),
                skill_id: Some("skl_1".into()),
                gates: vec![gate("g1", GateKind::Check, &[])],
                ..Default::default()
            },
            SnapStep {
                text: "見る".into(),
                done_when: "出典がある".into(),
                gates: vec![Gate {
                    target: None,
                    ..gate("g1", GateKind::Review, &[])
                }],
                ..Default::default()
            },
            SnapStep {
                text: "整える".into(),
                optional: true,
                ..Default::default()
            },
        ],
        done_when: "渡せる".into(),
    }
    .with_ids();
    let base = base_of(&snap);
    assert_eq!(
        base.criteria
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ["PB-s1", "PB-s2", "PB-done"]
    );
    assert_eq!(base.steps[1].gates[0].target.as_deref(), Some("s1"));
    assert_eq!(base.steps[1].gates[0].criteria, ["PB-s2"]);
    let spec = Spec {
        goal: "g".into(),
        criteria: base.criteria.clone(),
        ..Default::default()
    };
    let mut plan = Plan {
        steps: base.steps.clone(),
        ..Default::default()
    };
    // 自由文の「終わり」は、確かめ方を決めるまで確定できない
    let p = validate(&spec, &plan, &base, None);
    assert_eq!(
        p.iter()
            .map(|x| (x.code, x.id.as_str()))
            .collect::<Vec<_>>(),
        [(Fault::CriterionUncovered, "PB-done")]
    );
    plan.steps[1].gates.push(Gate {
        id: "done".into(),
        target: Some("s1".into()),
        ..gate("done", GateKind::Approval, &["PB-done"])
    });
    assert!(validate(&spec, &plan, &base, None).is_empty());
    // 段を消す（任意でも）・順序を変える・スキルの書き漏らし
    let mut q = plan.clone();
    q.steps.pop();
    assert_eq!(
        codes(&validate(&spec, &q, &base, None)),
        [Fault::StepRemoved]
    );
    let mut q = plan.clone();
    q.steps[2].needs = vec!["s1".into()];
    assert_eq!(
        codes(&validate(&spec, &q, &base, None)),
        [Fault::StepOrderChanged]
    );
    let mut q = plan.clone();
    q.steps[0].skill_ids.clear();
    assert_eq!(with_base_skills(q, &base).steps[0].skill_ids, ["skl_1"]);
}

#[test]
fn follow_ups_stop_at_workload_and_role_boundaries() {
    let check = || vec![gate("check", GateKind::Check, &[])];
    let mut plan = Plan {
        steps: vec![
            step("A", &[], check()),
            step("B", &["A"], check()),
            step("C", &["B"], check()),
            step("D", &["C"], check()),
        ],
        ..Default::default()
    };
    let candidates = |p: &Plan| follow_ups(p, "A", &BTreeMap::new());
    assert_eq!(candidates(&plan), ["B", "C"]);
    plan.steps[2].profile_id = Some("qa".into());
    assert_eq!(candidates(&plan), ["B"]);
    plan.steps[1].required = false;
    assert!(candidates(&plan).is_empty());
    plan.steps[1].required = true;
    plan.steps[1].needs.clear();
    assert!(candidates(&plan).is_empty());
    plan.steps[1].needs.push("A".into());
    for kind in [GateKind::Review, GateKind::Approval] {
        plan.steps[1].gates[0].kind = kind;
        assert!(candidates(&plan).is_empty());
    }
    plan.steps[1].gates = check();
    let steps = BTreeMap::from([(
        "A".into(),
        StepNow {
            state: StepState::Rework,
            attempt_id: None,
        },
    )]);
    assert!(follow_ups(&plan, "A", &steps).is_empty());
}

#[test]
fn scope_keeps_overall_criteria_approvals_and_reviews_of_retained_work() {
    let (mut spec, mut plan) = example();
    let mut base = Base {
        steps: plan.steps.clone(),
        criteria: vec![],
    };
    plan.steps.pop();
    spec.criteria.pop();
    plan.omitted.insert("S2".into(), "範囲外".into());
    let errors = |base: &Base, plan: &Plan| codes(&validate(&spec, plan, base, None));
    base.steps[1].gates.remove(0);
    base.steps[1].gates[0].target = None;
    assert_eq!(errors(&base, &plan), [Fault::InvalidOmission]);
    base.steps[1].gates = vec![gate("review", GateKind::Review, &[])];
    assert_eq!(errors(&base, &plan), [Fault::InvalidOmission]);
    base.steps[1].gates.clear();
    assert!(errors(&base, &plan).is_empty());
    base.criteria.push(Criterion {
        id: "PB-done".into(),
        text: "全体条件".into(),
    });
    assert_eq!(errors(&base, &plan), [Fault::CriterionRemoved]);
    base.criteria.clear();
    for (id, reason) in [("S2", " "), ("unknown", "理由"), ("S1", "重複")] {
        let mut bad = plan.clone();
        bad.omitted.insert(id.into(), reason.into());
        assert!(errors(&base, &bad).contains(&Fault::InvalidOmission));
    }
}

#[test]
fn questions_need_answers() {
    let q = vec!["対象の年度は？".to_string()];
    let mut s = Spec::default();
    assert_eq!(codes(&dropped_questions(&q, &s)), [Fault::QuestionDropped]);
    s.answers = vec![Answer {
        question: q[0].clone(),
        answer: " ".into(),
    }];
    assert_eq!(dropped_questions(&q, &s).len(), 1);
    s.answers[0].answer = "2026年".into();
    assert!(dropped_questions(&q, &s).is_empty());
    s.answers.clear();
    s.open_questions = q.clone();
    assert!(dropped_questions(&q, &s).is_empty());
}

#[test]
fn only_the_final_review_by_yoke_reaches_completed() {
    let events = [
        ExecEvent::InputNeeded,
        ExecEvent::BackToDraft,
        ExecEvent::PlanConfirmed,
        ExecEvent::WorkStarted,
        ExecEvent::CompletionRequested,
        ExecEvent::GatesUnmet,
        ExecEvent::GatesMet,
        ExecEvent::Pause,
        ExecEvent::Resume(ExecState::Running),
        ExecEvent::Resume(ExecState::Completed),
        ExecEvent::Cancel,
        ExecEvent::Fail,
    ];
    let actors = [
        Actor::Yoke,
        Actor::Human,
        Actor::Orchestrator,
        Actor::Worker,
    ];
    for s in ExecState::ALL {
        assert_eq!(ExecState::parse(s.as_str()), Some(s));
        for e in events {
            for a in actors {
                let n = next_exec(s, e, a);
                if n == Some(ExecState::Completed) {
                    assert_eq!(
                        (s, e, a),
                        (ExecState::FinalReview, ExecEvent::GatesMet, Actor::Yoke)
                    );
                }
                if s.is_terminal() {
                    assert_eq!(n, None, "終わった実行は動かない");
                }
                if a == Actor::Worker {
                    assert_eq!(n, None);
                }
            }
        }
    }
    for s in StepState::ALL {
        assert_eq!(StepState::parse(s.as_str()), Some(s));
        // 合格は、検査中から Yoke が決めたときだけ
        for a in actors {
            let n = next_step(s, StepEvent::Pass, a);
            assert_eq!(n.is_some(), s == StepState::Checking && a == Actor::Yoke);
        }
    }
}

#[test]
fn delegation_is_serial_and_ordered() {
    let (_, plan) = example();
    let mut st: BTreeMap<String, StepNow> = BTreeMap::new();
    let set = |st: &mut BTreeMap<String, StepNow>, id: &str, s: StepState| {
        st.insert(
            id.into(),
            StepNow {
                state: s,
                attempt_id: None,
            },
        );
    };
    let can = |st: &BTreeMap<String, StepNow>, id: &str| can_delegate(&plan, id, st, 0, 5);
    assert_eq!(can(&st, "S1"), Ok(()));
    assert_eq!(can(&st, "S2"), Err(Refusal::NeedsNotPassed));
    assert_eq!(can(&st, "S9"), Err(Refusal::UnknownStep));
    set(&mut st, "S1", StepState::Running);
    assert_eq!(can(&st, "S1"), Err(Refusal::AnotherAttemptActive));
    assert_eq!(
        next_actions(ExecState::Running, Some(&plan), &st),
        [json!({ "action": "wait" })]
    );
    set(&mut st, "S1", StepState::Passed);
    assert_eq!(can(&st, "S1"), Err(Refusal::NotDelegable));
    assert_eq!(can(&st, "S2"), Ok(()));
    assert_eq!(
        next_actions(ExecState::Running, Some(&plan), &st),
        [json!({ "action": "delegate", "stepId": "S2" })]
    );
    assert_eq!(
        can_delegate(&plan, "S2", &st, 5, 5),
        Err(Refusal::AttemptLimit)
    );
    set(&mut st, "S2", StepState::Passed);
    assert_eq!(
        next_actions(ExecState::Running, Some(&plan), &st),
        [json!({ "action": "request_completion" })]
    );
}
