//! 管理実行（依頼から完了までを Yoke が進める1件。DEC-20261226-task-orchestration）。純粋関数。
//!
//! 状態と遷移、タスク仕様・実行計画の検証、工程と全体の判定。時刻・DB・CLI は扱わず、観測した値を引数で受ける。
//! 進めるのは判定（`gate`）だけで、AI の申告・応答の終了・プロセスの終了コードは状態を変える入力に持たない。

use super::gate::{
    self, CheckSpec, Current, Evidence, Gate, GateKind, Judgement, Outcome, Reason, Target, Work,
};
use super::playbook::Snapshot;
use super::tool::has_secret;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use yoke_i18n::tr;

pub const TEXT_MAX: usize = 4000;
pub const LIST_MAX: usize = 50;
pub const STEPS_MAX: usize = 40;
/// 1つの会話に任せる工程の上限。途中で担当を替えることもできる。
pub const WORKER_STEPS_MAX: usize = 3;
/// 1つの工程のやり直しの上限。達したら保留にし、人が再開すると同じ数だけ足す
pub const ATTEMPTS_MAX: i64 = 5;
/// 計画の版の上限
pub const PLANS_MAX: i64 = 20;

// ---- 状態 ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecState {
    Drafting,
    AwaitingInput,
    Ready,
    Running,
    FinalReview,
    Paused,
    Completed,
    Cancelled,
    Failed,
}

impl ExecState {
    pub const ALL: [ExecState; 9] = [
        ExecState::Drafting,
        ExecState::AwaitingInput,
        ExecState::Ready,
        ExecState::Running,
        ExecState::FinalReview,
        ExecState::Paused,
        ExecState::Completed,
        ExecState::Cancelled,
        ExecState::Failed,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            ExecState::Drafting => "drafting",
            ExecState::AwaitingInput => "awaiting_input",
            ExecState::Ready => "ready",
            ExecState::Running => "running",
            ExecState::FinalReview => "final_review",
            ExecState::Paused => "paused",
            ExecState::Completed => "completed",
            ExecState::Cancelled => "cancelled",
            ExecState::Failed => "failed",
        }
    }
    pub fn parse(s: &str) -> Option<ExecState> {
        Self::ALL.into_iter().find(|x| x.as_str() == s)
    }
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            ExecState::Completed | ExecState::Cancelled | ExecState::Failed
        )
    }
}

/// 状態を変えられる主体
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    /// Yoke の判定処理
    Yoke,
    /// 画面の人
    Human,
    /// 紐づいた親の run
    Orchestrator,
    /// 試行に紐づいた担当の run
    Worker,
}

impl Actor {
    pub fn as_str(self) -> &'static str {
        match self {
            Actor::Yoke => "yoke",
            Actor::Human => "human",
            Actor::Orchestrator => "orchestrator",
            Actor::Worker => "worker",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecEvent {
    /// 質問か、人の合意が要る案が出た
    InputNeeded,
    /// 回答を反映した案を出し直した・合意待ちの案を却下した
    BackToDraft,
    PlanConfirmed,
    /// 最初の委任
    WorkStarted,
    CompletionRequested,
    /// 最終確認で不足があった
    GatesUnmet,
    /// 全条件を満たした
    GatesMet,
    Pause,
    /// 止める前の状態へ戻す
    Resume(ExecState),
    Cancel,
    Fail,
}

/// 管理実行の状態を進める。許されない組合せは None（呼び出し側は状態を変えない）。
pub fn next_exec(s: ExecState, e: ExecEvent, by: Actor) -> Option<ExecState> {
    use Actor::*;
    use ExecEvent as E;
    use ExecState::*;
    Some(match (s, e, by) {
        (Drafting | AwaitingInput | Ready | Running, E::InputNeeded, Yoke) => AwaitingInput,
        (AwaitingInput, E::BackToDraft, Yoke | Human) => Drafting,
        (Drafting | AwaitingInput | Ready | Running, E::PlanConfirmed, Yoke | Human) => Ready,
        (Ready | Running, E::WorkStarted, Yoke) => Running,
        (Ready | Running, E::CompletionRequested, Orchestrator) => FinalReview,
        (FinalReview, E::GatesUnmet, Yoke) => Running,
        // 完了にできるのは、最終確認からの Yoke の判定だけ
        (FinalReview, E::GatesMet, Yoke) => Completed,
        (Drafting | AwaitingInput | Ready | Running | FinalReview, E::Pause, Yoke | Human) => {
            Paused
        }
        (Paused, E::Resume(to), Human) if !to.is_terminal() && to != Paused => to,
        (s, E::Cancel, Human) if !s.is_terminal() => Cancelled,
        (s, E::Fail, Yoke) if !s.is_terminal() => Failed,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Pending,
    /// 起動を予約した（まだ run がない）
    Assigned,
    Running,
    Submitted,
    Checking,
    AwaitingApproval,
    Rework,
    /// 検査できない・担当が止まったなどで止めている
    Held,
    Passed,
    Skipped,
}

impl StepState {
    pub const ALL: [StepState; 10] = [
        StepState::Pending,
        StepState::Assigned,
        StepState::Running,
        StepState::Submitted,
        StepState::Checking,
        StepState::AwaitingApproval,
        StepState::Rework,
        StepState::Held,
        StepState::Passed,
        StepState::Skipped,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            StepState::Pending => "pending",
            StepState::Assigned => "assigned",
            StepState::Running => "running",
            StepState::Submitted => "submitted",
            StepState::Checking => "checking",
            StepState::AwaitingApproval => "awaiting_approval",
            StepState::Rework => "rework",
            StepState::Held => "held",
            StepState::Passed => "passed",
            StepState::Skipped => "skipped",
        }
    }
    pub fn parse(s: &str) -> Option<StepState> {
        Self::ALL.into_iter().find(|x| x.as_str() == s)
    }
    /// 委任できる
    pub fn delegable(self) -> bool {
        matches!(
            self,
            StepState::Pending | StepState::Rework | StepState::Held
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepEvent {
    Reserve,
    Launched,
    Submit,
    Check,
    Pass,
    NeedApproval,
    Return,
    Hold,
    Skip,
    /// 前の工程が作り直しになった・計画が変わった
    Reset,
}

pub fn next_step(s: StepState, e: StepEvent, by: Actor) -> Option<StepState> {
    use StepEvent as E;
    use StepState::*;
    Some(match (s, e, by) {
        (s, E::Reserve, Actor::Yoke) if s.delegable() => Assigned,
        (Assigned, E::Launched, Actor::Yoke) => Running,
        (Running, E::Submit, Actor::Worker) => Submitted,
        (Submitted | AwaitingApproval, E::Check, Actor::Yoke) => Checking,
        (Checking, E::Pass, Actor::Yoke) => Passed,
        (Checking, E::NeedApproval, Actor::Yoke) => AwaitingApproval,
        (Checking, E::Hold, Actor::Yoke) => Held,
        (Assigned | Running, E::Hold, Actor::Yoke) => Held,
        (Checking | Passed, E::Return, Actor::Yoke) => Rework,
        (Pending, E::Skip, Actor::Yoke) => Skipped,
        (_, E::Reset, Actor::Yoke) => Pending,
        _ => return None,
    })
}

// ---- 仕様と計画 ----

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Criterion {
    pub id: String,
    pub text: String,
}

/// 質問と回答（親が会話でユーザーに尋ねたもの）
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Spec {
    pub goal: String,
    pub background: String,
    pub in_scope: Vec<String>,
    pub out_of_scope: Vec<String>,
    pub constraints: Vec<String>,
    pub assumptions: Vec<String>,
    pub open_questions: Vec<String>,
    pub answers: Vec<Answer>,
    pub criteria: Vec<Criterion>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanStep {
    pub id: String,
    pub title: String,
    /// 担当に渡す作業の内容
    #[serde(default)]
    pub instructions: String,
    #[serde(default = "yes")]
    pub required: bool,
    /// 先に通す工程
    #[serde(default)]
    pub needs: Vec<String>,
    /// 出す成果物の説明
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub skill_ids: Vec<String>,
    /// 担当のエージェント（省略時はプロジェクトの既定）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub gates: Vec<Gate>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub steps: Vec<PlanStep>,
    /// 初回に人が合意した対象外のプレイブック工程と理由。実行中の skip とは区別する。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub omitted: BTreeMap<String, String>,
}

impl Plan {
    pub fn step(&self, id: &str) -> Option<&PlanStep> {
        self.steps.iter().find(|s| s.id == id)
    }
    /// id より前に通っている必要のある工程（直接・間接）
    pub fn ancestors(&self, id: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut todo: Vec<&str> = vec![id];
        while let Some(x) = todo.pop() {
            for n in self.step(x).map(|s| s.needs.as_slice()).unwrap_or_default() {
                if out.insert(n.clone()) {
                    todo.push(n);
                }
            }
        }
        out
    }
    /// id の結果に頼る工程（直接・間接）
    pub fn descendants(&self, id: &str) -> Vec<String> {
        self.steps
            .iter()
            .filter(|s| s.id != id && self.ancestors(&s.id).contains(id))
            .map(|s| s.id.clone())
            .collect()
    }
}

/// ユーザーが開始時に選ぶこと
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Policy {
    /// 仕様と計画を、始める前に人が確かめる
    pub confirm_plan: bool,
    /// 完了の前に人が承認する
    pub final_approval: bool,
    /// 確定した計画の工程を始めるとき、毎回は確認しない（権限を緩めるエージェントは除く）
    pub auto_delegate: bool,
}

/// プレイブックから来る、AI が外せない条件・工程・ゲート
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Base {
    pub criteria: Vec<Criterion>,
    pub steps: Vec<PlanStep>,
}

/// プレイブックの写し → 外せないもの。自由文の「終わり」は受け入れ条件にし、確かめ方は計画で決める。
pub fn base_of(p: &Snapshot) -> Base {
    let mut criteria = vec![];
    let mut steps = vec![];
    let mut prev: Option<String> = None;
    for s in &p.steps {
        if !s.done_when.trim().is_empty() {
            criteria.push(Criterion {
                id: format!("PB-{}", s.id),
                text: s.done_when.trim().into(),
            });
        }
        steps.push(PlanStep {
            id: s.id.clone(),
            title: if s.text.is_empty() {
                s.skill.clone().unwrap_or_default()
            } else {
                s.text.clone()
            },
            required: !s.optional,
            needs: prev.iter().cloned().collect(),
            output: s.output.clone(),
            skill_ids: s.skill_id.iter().cloned().collect(),
            profile_id: s.profile_id.clone(),
            gates: s.gates.clone(),
            ..Default::default()
        });
        prev = Some(s.id.clone());
    }
    // 判定の対象と条件を補う：レビューは直前の工程の成果物を、確かめる条件はその工程の「終わり」を見る
    let conditions: BTreeSet<String> = criteria.iter().map(|c: &Criterion| c.id.clone()).collect();
    for s in steps.iter_mut() {
        let own = format!("PB-{}", s.id);
        for g in s.gates.iter_mut() {
            if g.kind == GateKind::Review && g.target.is_none() {
                g.target = s.needs.first().cloned();
            }
            if g.criteria.is_empty() && verifies(g) && conditions.contains(&own) {
                g.criteria.push(own.clone());
            }
        }
    }
    if !p.done_when.trim().is_empty() {
        criteria.push(Criterion {
            id: "PB-done".into(),
            text: p.done_when.trim().into(),
        });
    }
    Base { criteria, steps }
}

/// 計画を確定できない理由
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Fault {
    EmptyGoal,
    EmptyCriteria,
    NoRequiredStep,
    BadId,
    DuplicateId,
    TooLarge,
    Secret,
    UnknownStep,
    UnknownCriterion,
    Cycle,
    StepWithoutGate,
    CheckMissing,
    BadCheck,
    TargetNotBefore,
    ReviewsOwnWork,
    CriterionUncovered,
    CriterionRemoved,
    StepRemoved,
    InvalidOmission,
    StepWeakened,
    StepOrderChanged,
    GateRemoved,
    QuestionDropped,
}

impl Fault {
    pub fn text(self) -> &'static str {
        match self {
            Fault::EmptyGoal => tr!("目的を書いてください", "Write the goal"),
            Fault::EmptyCriteria => tr!(
                "受け入れ条件を1つ以上書いてください",
                "Write at least one acceptance criterion"
            ),
            Fault::NoRequiredStep => tr!(
                "必須の工程が1つ以上要ります",
                "At least one required step is needed"
            ),
            Fault::BadId => tr!(
                "ID は英数字と - _ で40文字までです",
                "IDs are up to 40 letters, digits, - or _"
            ),
            Fault::DuplicateId => tr!("ID が重なっています", "The ID is used twice"),
            Fault::TooLarge => tr!("長すぎるか、数が多すぎます", "Too long or too many"),
            Fault::Secret => tr!(
                "APIキーなどの秘密の値が含まれています",
                "It contains a secret such as an API key"
            ),
            Fault::UnknownStep => tr!(
                "ない工程を指しています",
                "It refers to a step that doesn't exist"
            ),
            Fault::UnknownCriterion => tr!(
                "ない受け入れ条件を指しています",
                "It refers to a criterion that doesn't exist"
            ),
            Fault::Cycle => tr!("工程の順序が循環しています", "The step order has a cycle"),
            Fault::StepWithoutGate => tr!(
                "必須の工程に判定がありません",
                "A required step has no gate"
            ),
            Fault::CheckMissing => tr!("検査の内容（check）がありません", "The gate has no check"),
            Fault::BadCheck => tr!(
                "検査の列の指定が正しくありません",
                "The check's columns are invalid"
            ),
            Fault::TargetNotBefore => tr!(
                "判定の対象・戻り先は、この工程か前の工程にしてください",
                "The target and return step must be this step or an earlier one"
            ),
            Fault::ReviewsOwnWork => tr!(
                "レビューは、別の工程の成果物を対象にしてください",
                "A review must target another step's deliverable"
            ),
            Fault::CriterionUncovered => tr!(
                "確かめる方法のない受け入れ条件です（空でないことの検査だけでは足りません）",
                "No gate verifies this criterion (checking that it isn't empty is not enough)"
            ),
            Fault::CriterionRemoved => tr!(
                "外せない受け入れ条件を消したか、書き換えました",
                "A mandatory criterion was removed or rewritten"
            ),
            Fault::StepRemoved => tr!("外せない工程を消しました", "A mandatory step was removed"),
            Fault::InvalidOmission => tr!(
                "対象外にできるのは初回の計画だけです。工程ごとに理由を書き、承認と残す工程の判定は維持してください",
                "Only the initial plan can exclude steps. Give each a reason and keep approvals and gates for retained steps"
            ),
            Fault::StepWeakened => tr!(
                "必須の工程を任意にしました",
                "A required step was made optional"
            ),
            Fault::StepOrderChanged => tr!(
                "プレイブックの工程の順序を変えました",
                "The playbook's step order was changed"
            ),
            Fault::GateRemoved => tr!(
                "外せない判定を消したか、弱めました",
                "A mandatory gate was removed or weakened"
            ),
            Fault::QuestionDropped => tr!(
                "前の質問への回答（answers）がありません",
                "The answer to an earlier question is missing"
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub code: Fault,
    /// 工程・条件・ゲートの ID（ゲートは `工程/ゲート`）
    pub id: String,
    pub text: String,
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// 受け入れ条件を確かめるのに使えるゲートか（空でないことの検査は数えない）
fn verifies(g: &Gate) -> bool {
    g.kind != GateKind::Check || !matches!(g.check, None | Some(CheckSpec::Exists))
}

/// new が old と同じか、より多くの条件を確かめるか
fn keeps(old: &Gate, new: &Gate, own: &str) -> bool {
    old.id == new.id
        && old.kind == new.kind
        && old.text == new.text
        && old.return_to(own) == new.return_to(own)
        && old.check == new.check
        && old.target_or(own) == new.target_or(own)
        && old.criteria.iter().all(|c| new.criteria.contains(c))
}

/// 仕様と計画を確かめる。空なら確定できる。
/// base：プレイブックの外せないもの。prev：前に確定した仕様と計画（あれば、必須のものを減らせない）。
pub fn validate(
    spec: &Spec,
    plan: &Plan,
    base: &Base,
    prev: Option<(&Spec, &Plan)>,
) -> Vec<Problem> {
    let mut out: Vec<Problem> = vec![];
    let mut push = |code: Fault, id: &str| {
        out.push(Problem {
            code,
            id: id.into(),
            text: code.text().into(),
        })
    };
    if spec.goal.trim().is_empty() {
        push(Fault::EmptyGoal, "goal");
    }
    if spec.criteria.iter().all(|c| c.text.trim().is_empty()) {
        push(Fault::EmptyCriteria, "criteria");
    }
    let lists = [
        &spec.in_scope,
        &spec.out_of_scope,
        &spec.constraints,
        &spec.assumptions,
        &spec.open_questions,
    ];
    let texts: Vec<&str> = [spec.goal.as_str(), spec.background.as_str()]
        .into_iter()
        .chain(lists.iter().flat_map(|l| l.iter().map(String::as_str)))
        .chain(spec.criteria.iter().map(|c| c.text.as_str()))
        .chain(
            spec.answers
                .iter()
                .flat_map(|a| [a.question.as_str(), a.answer.as_str()]),
        )
        .chain(plan.steps.iter().flat_map(|s| {
            [s.title.as_str(), s.instructions.as_str(), s.output.as_str()]
                .into_iter()
                .chain(s.gates.iter().map(|g| g.text.as_str()))
        }))
        .collect();
    if texts.iter().any(|t| t.chars().count() > TEXT_MAX)
        || lists.iter().any(|l| l.len() > LIST_MAX)
        || spec.criteria.len() > LIST_MAX
        || spec.answers.len() > LIST_MAX
        || plan.steps.len() > STEPS_MAX
        || plan
            .steps
            .iter()
            .any(|s| s.gates.len() > LIST_MAX || s.skill_ids.len() > LIST_MAX)
    {
        push(Fault::TooLarge, "proposal");
    }
    if texts.iter().any(|t| has_secret(t)) {
        push(Fault::Secret, "proposal");
    }

    let mut criteria: BTreeSet<&str> = BTreeSet::new();
    for c in &spec.criteria {
        if !valid_id(&c.id) || c.text.trim().is_empty() {
            push(Fault::BadId, &c.id);
        }
        if !criteria.insert(&c.id) {
            push(Fault::DuplicateId, &c.id);
        }
    }
    let mut steps: BTreeSet<&str> = BTreeSet::new();
    for s in &plan.steps {
        if !valid_id(&s.id) || s.title.trim().is_empty() {
            push(Fault::BadId, &s.id);
        }
        if !steps.insert(&s.id) {
            push(Fault::DuplicateId, &s.id);
        }
    }
    if !plan.steps.iter().any(|s| s.required) {
        push(Fault::NoRequiredStep, "steps");
    }
    let mut covered: BTreeSet<&str> = BTreeSet::new();
    for s in &plan.steps {
        for n in &s.needs {
            if !steps.contains(n.as_str()) {
                push(Fault::UnknownStep, &format!("{}→{n}", s.id));
            }
        }
        let before = plan.ancestors(&s.id);
        if before.contains(&s.id) {
            push(Fault::Cycle, &s.id);
        }
        if s.required && s.gates.is_empty() {
            push(Fault::StepWithoutGate, &s.id);
        }
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for g in &s.gates {
            let gid = format!("{}/{}", s.id, g.id);
            if !valid_id(&g.id) {
                push(Fault::BadId, &gid);
            }
            if !ids.insert(&g.id) {
                push(Fault::DuplicateId, &gid);
            }
            for c in &g.criteria {
                if !criteria.contains(c.as_str()) {
                    push(Fault::UnknownCriterion, &format!("{gid}→{c}"));
                }
            }
            match (&g.check, g.kind) {
                (None, GateKind::Check) => push(Fault::CheckMissing, &gid),
                (Some(CheckSpec::Columns { columns }), _)
                    if columns.is_empty()
                        || columns.len() > gate::COLUMNS_MAX
                        || columns.iter().any(|c| {
                            c.trim().is_empty() || c.chars().count() > gate::COLUMN_NAME_MAX
                        }) =>
                {
                    push(Fault::BadCheck, &gid)
                }
                _ => {}
            }
            for t in [g.target_or(&s.id), g.return_to(&s.id)] {
                if t != s.id && !before.contains(t) {
                    push(Fault::TargetNotBefore, &gid);
                    break;
                }
            }
            if g.kind == GateKind::Review && g.target_or(&s.id) == s.id {
                push(Fault::ReviewsOwnWork, &gid);
            }
            if s.required && verifies(g) {
                covered.extend(g.criteria.iter().map(String::as_str));
            }
        }
    }
    for c in &spec.criteria {
        if !covered.contains(c.id.as_str()) {
            push(Fault::CriterionUncovered, &c.id);
        }
    }

    // 初回に人に示す範囲だけを絞る。残す工程を対象とする判定や承認は外せない。
    if let Some((_, old)) = prev
        && old.omitted != plan.omitted
    {
        push(Fault::InvalidOmission, "omitted");
    }
    for (id, reason) in &plan.omitted {
        let allowed = base.steps.iter().any(|s| {
            s.id == *id
                && s.gates.iter().all(|g| {
                    g.kind != GateKind::Approval && plan.omitted.contains_key(g.target_or(id))
                })
        });
        if !allowed || plan.step(id).is_some() || reason.trim().is_empty() {
            push(Fault::InvalidOmission, id);
        }
        if reason.chars().count() > 1000 {
            push(Fault::TooLarge, id);
        }
        if has_secret(reason) {
            push(Fault::Secret, id);
        }
    }
    // PB-done は常に全体の条件。除外に同意しても、確定済みの条件やゲートは削れない。
    let mut scoped = base.clone();
    scoped.steps.retain(|s| !plan.omitted.contains_key(&s.id));
    scoped.criteria.retain(|c| {
        c.id == "PB-done"
            || !c
                .id
                .strip_prefix("PB-")
                .is_some_and(|id| plan.omitted.contains_key(id))
    });
    let base = &scoped;
    // 外せないもの：プレイブックと、前に確定した版
    let kept: Vec<(&[Criterion], &[PlanStep])> =
        std::iter::once((base.criteria.as_slice(), base.steps.as_slice()))
            .chain(prev.map(|(s, p)| (s.criteria.as_slice(), p.steps.as_slice())))
            .collect();
    for b in &base.steps {
        // 任意の工程も計画には残す（省くときは、完了の申告で理由を書く）
        if !b.required && plan.step(&b.id).is_none() {
            push(Fault::StepRemoved, &b.id);
        }
    }
    for (cs, ss) in kept {
        for c in cs {
            if !spec.criteria.iter().any(|x| x == c) {
                push(Fault::CriterionRemoved, &c.id);
            }
        }
        for old in ss.iter().filter(|s| s.required) {
            let Some(new) = plan.step(&old.id) else {
                push(Fault::StepRemoved, &old.id);
                continue;
            };
            if !new.required {
                push(Fault::StepWeakened, &old.id);
            }
            for g in &old.gates {
                if !new.gates.iter().any(|n| keeps(g, n, &old.id)) {
                    push(Fault::GateRemoved, &format!("{}/{}", old.id, g.id));
                }
            }
        }
    }
    let ordered: Vec<&str> = base
        .steps
        .iter()
        .filter(|s| plan.step(&s.id).is_some())
        .map(|s| s.id.as_str())
        .collect();
    for w in ordered.windows(2) {
        if !plan.ancestors(w[1]).contains(w[0]) {
            push(Fault::StepOrderChanged, w[1]);
        }
    }
    out.dedup();
    out
}

/// 前の案の質問のうち、回答のないもの（黙って消せない）
pub fn dropped_questions(before: &[String], now: &Spec) -> Vec<Problem> {
    before
        .iter()
        .filter(|q| {
            !now.open_questions.contains(q)
                && !now
                    .answers
                    .iter()
                    .any(|a| a.question == **q && !a.answer.trim().is_empty())
        })
        .map(|q| Problem {
            code: Fault::QuestionDropped,
            id: q.clone(),
            text: Fault::QuestionDropped.text().into(),
        })
        .collect()
}

/// 確定した仕様の意味が変わったか（質問・回答・仮定の言い直しは含めない）
pub fn meaning_changed(old: &Spec, new: &Spec) -> bool {
    old.goal != new.goal
        || old.in_scope != new.in_scope
        || old.out_of_scope != new.out_of_scope
        || old.constraints != new.constraints
        || old.criteria != new.criteria
}

/// プレイブックの工程のスキルを計画に入れる（AI が書き漏らしても、担当は同じスキルを使う）
pub fn with_base_skills(mut plan: Plan, base: &Base) -> Plan {
    for b in &base.steps {
        if let Some(s) = plan.steps.iter_mut().find(|s| s.id == b.id) {
            for k in &b.skill_ids {
                if !s.skill_ids.contains(k) {
                    s.skill_ids.push(k.clone());
                }
            }
            if s.profile_id.is_none() {
                s.profile_id = b.profile_id.clone();
            }
        }
    }
    plan
}

// ---- 判定 ----

#[derive(Debug, Clone, PartialEq)]
pub struct StepNow {
    pub state: StepState,
    pub attempt_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArtifactNow {
    pub target: Target,
    pub producer: Work,
    /// 今も同じ内容を確かめられるか
    pub readable: bool,
}

/// 判定に使う今の事実。成果物は、作った工程の ID で引く
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub plan_version: i64,
    pub steps: BTreeMap<String, StepNow>,
    pub artifacts: BTreeMap<String, ArtifactNow>,
    pub evidence: Vec<Evidence>,
}

/// 満たしていないもの
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unmet {
    pub reason: Reason,
    pub step_id: Option<String>,
    pub gate_id: Option<String>,
    pub criteria: Vec<String>,
    /// 直す工程
    pub return_to: Option<String>,
    /// 足りない列の名前・レビューの理由など
    #[serde(default)]
    pub detail: Vec<String>,
}

impl Unmet {
    fn step(reason: Reason, step: &str) -> Unmet {
        Unmet {
            reason,
            step_id: Some(step.into()),
            gate_id: None,
            criteria: vec![],
            return_to: None,
            detail: vec![],
        }
    }
    pub fn json(&self) -> Value {
        let mut v = json!(self);
        v["text"] = json!(self.reason.text());
        v
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StepResult {
    Pass,
    AwaitApproval,
    /// 不合格。直す工程へ戻す
    Return(String),
    /// 調べられない
    Hold,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepEval {
    pub result: StepResult,
    pub gates: Vec<(String, Judgement)>,
    pub unmet: Vec<Unmet>,
}

// 作り直し中や別の計画で出した古い版は対象にしない。
fn current_artifact<'a>(id: &str, f: &'a Facts) -> Option<&'a ArtifactNow> {
    let attempt = f.steps.get(id)?.attempt_id.as_deref()?;
    f.artifacts
        .get(id)
        .filter(|a| a.producer.attempt_id == attempt)
}

fn judge_gate(step: &PlanStep, g: &Gate, f: &Facts) -> Judgement {
    let art = current_artifact(g.target_or(&step.id), f);
    gate::judge(
        &step.id,
        g,
        &Current {
            plan_version: f.plan_version,
            attempt_id: f.steps.get(&step.id).and_then(|s| s.attempt_id.as_deref()),
            target: art.map(|a| &a.target),
            readable: art.is_some_and(|a| a.readable),
            producer: art.map(|a| &a.producer),
        },
        &f.evidence,
    )
}

/// 提出された工程を判定する。不合格 > 調べられない > 承認待ち > 合格 の順に決める。
pub fn evaluate_step(step: &PlanStep, f: &Facts) -> StepEval {
    let mut gates = vec![];
    let mut unmet = vec![];
    let mut failed: Option<String> = None;
    let mut hold = false;
    let mut waiting = false;
    for g in &step.gates {
        let j = judge_gate(step, g, f);
        if j.outcome != Outcome::Passed {
            unmet.push(Unmet {
                reason: j.reason,
                step_id: Some(step.id.clone()),
                gate_id: Some(g.id.clone()),
                criteria: g.criteria.clone(),
                return_to: Some(g.return_to(&step.id).into()),
                detail: vec![],
            });
        }
        match (j.outcome, g.kind) {
            (Outcome::Passed, _) => {}
            (Outcome::Failed, _) => {
                failed.get_or_insert_with(|| g.return_to(&step.id).into());
            }
            (Outcome::Missing, GateKind::Approval) if j.reason == Reason::ApprovalMissing => {
                waiting = true
            }
            _ => hold = true,
        }
        gates.push((g.id.clone(), j));
    }
    let result = match failed {
        Some(to) => StepResult::Return(to),
        None if hold => StepResult::Hold,
        None if waiting => StepResult::AwaitApproval,
        None => StepResult::Pass,
    };
    StepEval {
        result,
        gates,
        unmet,
    }
}

/// 完了してよいか。全条件・全工程・全ゲートを、今の版で判定し直す。空なら完了できる。
/// final_ok：最終の承認が要るとき、今の成果物の組に対する承認があるか（要らなければ None）
pub fn completion(
    spec: &Spec,
    plan: &Plan,
    f: &Facts,
    final_ok: Option<Option<bool>>,
) -> Vec<Unmet> {
    let mut out = vec![];
    let mut verified: BTreeSet<&str> = BTreeSet::new();
    let mut broken: BTreeSet<&str> = BTreeSet::new();
    for s in &plan.steps {
        let state = f.steps.get(&s.id).map_or(StepState::Pending, |x| x.state);
        match state {
            StepState::Skipped if !s.required => continue,
            StepState::Passed => {}
            StepState::Assigned
            | StepState::Running
            | StepState::Submitted
            | StepState::Checking => {
                out.push(Unmet::step(Reason::ActiveAttempt, &s.id));
                continue;
            }
            StepState::Pending if !s.required => {
                out.push(Unmet::step(Reason::StepUndecided, &s.id));
                continue;
            }
            _ => {
                out.push(Unmet::step(Reason::StepNotPassed, &s.id));
                continue;
            }
        }
        // レビューの対象が前工程でも、提出した報告書自体が今の版で読める必要がある。
        let missing = match current_artifact(&s.id, f) {
            None => Some(Reason::NoArtifact),
            Some(a) if !a.readable => Some(Reason::ArtifactChanged),
            Some(_) => None,
        };
        if let Some(reason) = missing {
            out.push(Unmet {
                return_to: Some(s.id.clone()),
                ..Unmet::step(reason, &s.id)
            });
            continue;
        }
        let e = evaluate_step(s, f);
        for g in &s.gates {
            let ok = !e.unmet.iter().any(|u| u.gate_id.as_deref() == Some(&g.id));
            let ids = g.criteria.iter().map(String::as_str);
            if !ok {
                broken.extend(ids);
            } else if verifies(g) {
                verified.extend(ids);
            }
        }
        out.extend(e.unmet);
    }
    // 工程の不足が出ていれば、条件の不足はその結果なので繰り返さない
    if out.is_empty() {
        out.extend(
            spec.criteria
                .iter()
                .filter(|c| !verified.contains(c.id.as_str()) || broken.contains(c.id.as_str()))
                .map(|c| Unmet {
                    reason: Reason::NoEvidence,
                    step_id: None,
                    gate_id: None,
                    criteria: vec![c.id.clone()],
                    return_to: None,
                    detail: vec![],
                }),
        );
    }
    if out.is_empty()
        && let Some(ok) = final_ok
        && ok != Some(true)
    {
        out.push(Unmet {
            reason: if ok.is_none() {
                Reason::FinalApprovalMissing
            } else {
                Reason::FinalApprovalRejected
            },
            step_id: None,
            gate_id: None,
            criteria: vec![],
            return_to: None,
            detail: vec![],
        });
    }
    out
}

/// 委任できない理由
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Refusal {
    UnknownStep,
    NotDelegable,
    NeedsNotPassed,
    /// 初版は一度に1人だけ（同じ場所への同時の書き込みを避ける）
    AnotherAttemptActive,
    AttemptLimit,
}

impl Refusal {
    pub fn text(self) -> &'static str {
        match self {
            Refusal::UnknownStep => tr!("その工程は計画にありません", "The step isn't in the plan"),
            Refusal::NotDelegable => tr!(
                "この工程は今は委任できません",
                "The step can't be delegated now"
            ),
            Refusal::NeedsNotPassed => tr!(
                "前の工程がまだ通っていません",
                "An earlier step hasn't passed yet"
            ),
            Refusal::AnotherAttemptActive => tr!(
                "別の担当が作業中です。終わってから委任してください",
                "Another worker is active. Delegate after it finishes"
            ),
            Refusal::AttemptLimit => tr!(
                "やり直しの上限に達しています",
                "The attempt limit has been reached"
            ),
        }
    }
}

/// 工程を始められるか
pub fn can_delegate(
    plan: &Plan,
    step_id: &str,
    steps: &BTreeMap<String, StepNow>,
    attempts: i64,
    allowance: i64,
) -> Result<(), Refusal> {
    let s = plan.step(step_id).ok_or(Refusal::UnknownStep)?;
    let state = |id: &str| steps.get(id).map_or(StepState::Pending, |x| x.state);
    if steps.values().any(|x| {
        matches!(
            x.state,
            StepState::Assigned | StepState::Running | StepState::Submitted | StepState::Checking
        )
    }) {
        return Err(Refusal::AnotherAttemptActive);
    }
    if !state(step_id).delegable() {
        return Err(Refusal::NotDelegable);
    }
    if !s
        .needs
        .iter()
        .all(|n| matches!(state(n), StepState::Passed | StepState::Skipped))
    {
        return Err(Refusal::NeedsNotPassed);
    }
    if attempts >= allowance {
        return Err(Refusal::AttemptLimit);
    }
    Ok(())
}

/// 同じ会話で続けられる候補。承認・独立レビュー・任意工程・やり直しの境で切る。
/// 先頭から何件を選ぶかは、確定した計画を変えずに委任ごとに決められる。
pub fn follow_ups(plan: &Plan, id: &str, steps: &BTreeMap<String, StepNow>) -> Vec<String> {
    let mut ids = Vec::new();
    let Some(start) = plan.steps.iter().position(|s| s.id == id) else {
        return ids;
    };
    let first = &plan.steps[start];
    let mut previous = first;
    for (i, s) in plan.steps[start..]
        .iter()
        .take(WORKER_STEPS_MAX)
        .enumerate()
    {
        if !s.required
            || s.profile_id != first.profile_id
            || s.gates.iter().any(|g| g.kind != GateKind::Check)
            || steps
                .get(&s.id)
                .is_some_and(|x| x.state != StepState::Pending)
        {
            break;
        }
        if i > 0 {
            if !s.needs.contains(&previous.id)
                || !s.needs.iter().all(|n| {
                    n == id
                        || ids.contains(n)
                        || steps.get(n).is_some_and(|x| {
                            matches!(x.state, StepState::Passed | StepState::Skipped)
                        })
                })
            {
                break;
            }
            ids.push(s.id.clone());
        }
        previous = s;
    }
    ids
}

/// 判定対象や戻り先は、それを使う工程を先に省くまで必要。
pub fn skip_blocker<'a>(
    plan: &'a Plan,
    id: &str,
    steps: &BTreeMap<String, StepNow>,
) -> Option<&'a PlanStep> {
    plan.steps.iter().find(|s| {
        s.id != id
            && !steps
                .get(&s.id)
                .is_some_and(|x| x.state == StepState::Skipped)
            && s.gates
                .iter()
                .any(|g| g.target_or(&s.id) == id || g.return_to(&s.id) == id)
    })
}

/// 親が次にできること（画面と yoke-cli が同じものを出す）
pub fn next_actions(
    state: ExecState,
    plan: Option<&Plan>,
    steps: &BTreeMap<String, StepNow>,
) -> Vec<Value> {
    let act = |a: &str| json!({ "action": a });
    match state {
        ExecState::Drafting => vec![act("propose")],
        ExecState::AwaitingInput => vec![act("ask_user"), act("propose"), act("wait")],
        ExecState::Paused => vec![act("wait_for_resume")],
        ExecState::Completed => vec![act("report")],
        ExecState::Cancelled | ExecState::Failed => vec![],
        ExecState::FinalReview => vec![act("wait")],
        ExecState::Ready | ExecState::Running => {
            let Some(plan) = plan else {
                return vec![act("propose")];
            };
            let mut v: Vec<Value> = plan
                .steps
                .iter()
                .filter(|s| can_delegate(plan, &s.id, steps, 0, 1).is_ok())
                .map(|s| {
                    let mut action = json!({ "action": "delegate", "stepId": s.id });
                    let ids = follow_ups(plan, &s.id, steps);
                    if !ids.is_empty() {
                        action["canContinueWith"] = json!(ids);
                    }
                    action
                })
                .collect();
            let st = |s: &PlanStep| steps.get(&s.id).map_or(StepState::Pending, |x| x.state);
            let waiting = plan.steps.iter().any(|s| {
                !st(s).delegable() && !matches!(st(s), StepState::Passed | StepState::Skipped)
            });
            if waiting {
                v.push(act("wait"));
            } else if plan
                .steps
                .iter()
                .all(|s| st(s) == StepState::Passed || (!s.required && st(s) == StepState::Skipped))
            {
                v.push(act("request_completion"));
            } else {
                for s in plan.steps.iter().rev() {
                    if !s.required
                        && st(s) == StepState::Pending
                        && skip_blocker(plan, &s.id, steps).is_none()
                    {
                        v.push(json!({ "action": "skip", "stepId": s.id }));
                    }
                }
            }
            v
        }
    }
}

#[cfg(test)]
#[path = "execution_tests.rs"]
mod tests;
