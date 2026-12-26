//! ゲート（工程を通すかどうかの判定。DEC-20261226-task-orchestration）。純粋関数。
//!
//! - 判定の種類は3つ：Yoke が調べる検査・別の担当のレビュー・人の承認。互いに代わりにならない。
//! - 証拠は「どの計画の版・試行・成果物の版（内容のハッシュ）を、誰が判定したか」に結び付く。どれかが違えば使わない。
//! - AI の「できました」は証拠にしない（種類と出どころが合わないものは `Untrusted`）。

use serde::{Deserialize, Serialize};
use yoke_i18n::tr;

/// 検査のしかたを変えたら上げる。前の版の合格は使わない。
pub const CHECK_REV: i64 = 1;
pub const COLUMNS_MAX: usize = 50;
pub const COLUMN_NAME_MAX: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateKind {
    /// Yoke が成果物を調べる
    Check,
    /// 成果物を作った担当とは別の担当が判定する
    Review,
    /// 人が画面で承認する
    Approval,
}

impl GateKind {
    pub fn as_str(self) -> &'static str {
        match self {
            GateKind::Check => "check",
            GateKind::Review => "review",
            GateKind::Approval => "approval",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Json,
    Csv,
    MarkdownTable,
}

/// Yoke が自分で行う検査。コマンドは実行しない。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CheckSpec {
    /// 空でない成果物がある（受け入れ条件を満たした根拠には数えない）
    Exists,
    /// 形式どおりに読める
    Format { format: Format },
    /// 表（CSV・Markdownの表・JSONのオブジェクトの配列）に指定した列がすべてあり、行が1つ以上ある
    Columns { columns: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gate {
    pub id: String,
    pub kind: GateKind,
    /// このゲートで確かめる受け入れ条件の ID
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub criteria: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<CheckSpec>,
    /// 判定する成果物を作った工程（省略時はこの工程）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// 不合格のときに戻す工程（省略時は target）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_fail: Option<String>,
    /// 何を見て判定するか（レビューと承認の観点）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

impl Gate {
    pub fn target_or<'a>(&'a self, own: &'a str) -> &'a str {
        self.target.as_deref().unwrap_or(own)
    }
    pub fn return_to<'a>(&'a self, own: &'a str) -> &'a str {
        self.on_fail
            .as_deref()
            .unwrap_or_else(|| self.target_or(own))
    }
}

/// 判定した対象（成果物の版と内容）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub artifact_id: String,
    pub version: i64,
    pub hash: String,
}

/// 試行と、それを行った run
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub attempt_id: String,
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Checker,
    Reviewer(Work),
    Human,
    /// 担当・親の申告。どのゲートの証拠にもならない
    Claim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Fail,
    /// 調べられなかった（読めない・途中で止まった）。合格にしない
    Unavailable,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Fail => "fail",
            Verdict::Unavailable => "unavailable",
        }
    }
    pub fn parse(s: &str) -> Option<Verdict> {
        Some(match s {
            "pass" => Verdict::Pass,
            "fail" => Verdict::Fail,
            "unavailable" => Verdict::Unavailable,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Evidence {
    pub id: String,
    pub step_id: String,
    pub gate_id: String,
    pub plan_version: i64,
    /// このゲートのある工程の試行
    pub attempt_id: String,
    pub target: Target,
    pub source: Source,
    pub check: Option<CheckSpec>,
    pub check_rev: i64,
    pub verdict: Verdict,
}

/// 理由コード。文言で判定しない（画面・yoke-cli・AI には `text` を添える）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Reason {
    Ok,
    // ゲート
    NoArtifact,
    NoEvidence,
    StaleEvidence,
    UntrustedSource,
    SelfReview,
    CheckFailed,
    ReviewFailed,
    ApprovalRejected,
    ApprovalMissing,
    CheckUnavailable,
    ArtifactChanged,
    // 検査の内訳
    Empty,
    BadFormat,
    NotATable,
    MissingColumns,
    NoRows,
    // 進行
    StepNotPassed,
    StepUndecided,
    ActiveAttempt,
    FinalApprovalMissing,
    FinalApprovalRejected,
    AttemptLimit,
    PlanLimit,
    WorkerStopped,
    ParentStopped,
    LaunchFailed,
    PausedByUser,
    CheckInterrupted,
}

impl Reason {
    pub fn as_str(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
    }
    pub fn parse(s: &str) -> Option<Reason> {
        serde_json::from_value(serde_json::Value::String(s.into())).ok()
    }
    pub fn text(self) -> &'static str {
        match self {
            Reason::Ok => tr!("合格", "Passed"),
            Reason::NoArtifact => tr!("成果物がまだありません", "No deliverable yet"),
            Reason::NoEvidence => tr!("まだ判定していません", "Not judged yet"),
            Reason::StaleEvidence => tr!(
                "判定が今の版のものではありません",
                "The judgment is for an older version"
            ),
            Reason::UntrustedSource => tr!(
                "この種類の判定に使えない出どころです",
                "The source can't be used for this kind of gate"
            ),
            Reason::SelfReview => tr!(
                "作った担当は自分の成果物を合格にできません",
                "The worker who made it can't pass their own work"
            ),
            Reason::CheckFailed => tr!("検査に落ちました", "The check failed"),
            Reason::ReviewFailed => tr!("レビューで不合格でした", "The review rejected it"),
            Reason::ApprovalRejected => tr!("却下されました", "Rejected"),
            Reason::ApprovalMissing => {
                tr!("人の承認を待っています", "Waiting for a person's approval")
            }
            Reason::CheckUnavailable => tr!("検査できませんでした", "The check couldn't be run"),
            Reason::ArtifactChanged => tr!(
                "提出の後に成果物が変わったか、読めなくなりました",
                "The deliverable changed or became unreadable after submission"
            ),
            Reason::Empty => tr!("成果物が空です", "The deliverable is empty"),
            Reason::BadFormat => tr!(
                "指定した形式で読めません",
                "It can't be read in the required format"
            ),
            Reason::NotATable => tr!("表が見つかりません", "No table found"),
            Reason::MissingColumns => tr!("必要な列がありません", "Required columns are missing"),
            Reason::NoRows => tr!("表に行がありません", "The table has no rows"),
            Reason::StepNotPassed => tr!("工程がまだ通っていません", "The step hasn't passed yet"),
            Reason::StepUndecided => tr!(
                "任意の工程を行うか、省く理由を書いてください",
                "Do the optional step, or give a reason for skipping it"
            ),
            Reason::ActiveAttempt => tr!("担当がまだ作業中です", "A worker is still working"),
            Reason::FinalApprovalMissing => {
                tr!("最終の承認を待っています", "Waiting for the final approval")
            }
            Reason::FinalApprovalRejected => tr!(
                "最終の承認で却下されました",
                "The final approval was rejected"
            ),
            Reason::AttemptLimit => tr!(
                "やり直しの上限に達しました",
                "Reached the limit of attempts"
            ),
            Reason::PlanLimit => tr!(
                "計画の変更の上限に達しました",
                "Reached the limit of plan changes"
            ),
            Reason::WorkerStopped => tr!(
                "担当が提出の前に止まりました",
                "The worker stopped before submitting"
            ),
            Reason::ParentStopped => {
                tr!(
                    "まとめ役の会話が止まりました",
                    "The lead's conversation stopped"
                )
            }
            Reason::LaunchFailed => tr!("起動できませんでした", "Couldn't start the session"),
            Reason::PausedByUser => tr!("止めています", "Paused"),
            Reason::CheckInterrupted => {
                tr!("検査が途中で止まりました", "The check was interrupted")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    Failed,
    /// 調べられない。合格にも不合格にもしない
    Unavailable,
    /// 判定がない・古い・出どころが違う
    Missing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Judgement {
    pub outcome: Outcome,
    pub reason: Reason,
    pub evidence_id: Option<String>,
}

/// 今の状態のうち、1つのゲートの判定に使う分
pub struct Current<'a> {
    pub plan_version: i64,
    /// ゲートのある工程の今の試行
    pub attempt_id: Option<&'a str>,
    /// 対象の成果物の今の版。`readable` は内容を今も確かめられるか
    pub target: Option<&'a Target>,
    pub readable: bool,
    /// 対象の成果物を作った試行
    pub producer: Option<&'a Work>,
}

/// 1つのゲートを判定する。同じゲートの証拠が複数あれば、最後のものだけを見る。
pub fn judge(step_id: &str, gate: &Gate, cur: &Current, evidence: &[Evidence]) -> Judgement {
    let missing = |reason| Judgement {
        outcome: Outcome::Missing,
        reason,
        evidence_id: None,
    };
    let Some(target) = cur.target else {
        return missing(Reason::NoArtifact);
    };
    if !cur.readable {
        return missing(Reason::ArtifactChanged);
    }
    let Some(e) = evidence
        .iter()
        .rev()
        .find(|e| e.step_id == step_id && e.gate_id == gate.id)
    else {
        return missing(if gate.kind == GateKind::Approval {
            Reason::ApprovalMissing
        } else {
            Reason::NoEvidence
        });
    };
    let with = |outcome, reason| Judgement {
        outcome,
        reason,
        evidence_id: Some(e.id.clone()),
    };
    if e.plan_version != cur.plan_version
        || Some(e.attempt_id.as_str()) != cur.attempt_id
        || e.target != *target
    {
        // 承認は「古い」より「待っている」のほうが次の操作が分かる
        return with(
            Outcome::Missing,
            if gate.kind == GateKind::Approval {
                Reason::ApprovalMissing
            } else {
                Reason::StaleEvidence
            },
        );
    }
    match (gate.kind, &e.source) {
        (GateKind::Check, Source::Checker) => {
            if e.check != gate.check || e.check_rev != CHECK_REV {
                return with(Outcome::Missing, Reason::StaleEvidence);
            }
        }
        (GateKind::Review, Source::Reviewer(w)) => {
            let own = cur.producer.is_none_or(|p| {
                p.attempt_id == w.attempt_id || p.run_id.is_none() || p.run_id == w.run_id
            });
            if own {
                return with(Outcome::Missing, Reason::SelfReview);
            }
        }
        (GateKind::Approval, Source::Human) => {}
        _ => return with(Outcome::Missing, Reason::UntrustedSource),
    }
    match (e.verdict, gate.kind) {
        (Verdict::Pass, _) => with(Outcome::Passed, Reason::Ok),
        (Verdict::Fail, GateKind::Check) => with(Outcome::Failed, Reason::CheckFailed),
        (Verdict::Fail, GateKind::Review) => with(Outcome::Failed, Reason::ReviewFailed),
        (Verdict::Fail, GateKind::Approval) => with(Outcome::Failed, Reason::ApprovalRejected),
        (Verdict::Unavailable, _) => with(Outcome::Unavailable, Reason::CheckUnavailable),
    }
}

// ---- 検査 ----

/// 検査の結果。detail は足りない列の名前など（本文は入れない）
#[derive(Debug, Clone, PartialEq)]
pub struct CheckResult {
    pub verdict: Verdict,
    pub reason: Reason,
    pub detail: Vec<String>,
}

fn result(verdict: Verdict, reason: Reason, detail: Vec<String>) -> CheckResult {
    CheckResult {
        verdict,
        reason,
        detail,
    }
}

/// 成果物の内容を調べる。content は読めなければ None。
pub fn run_check(spec: &CheckSpec, content: Option<&str>) -> CheckResult {
    let Some(text) = content else {
        return result(Verdict::Unavailable, Reason::CheckUnavailable, vec![]);
    };
    if text.trim().is_empty() {
        return result(Verdict::Fail, Reason::Empty, vec![]);
    }
    let ok = || result(Verdict::Pass, Reason::Ok, vec![]);
    match spec {
        CheckSpec::Exists => ok(),
        CheckSpec::Format { format } => {
            let good = match format {
                Format::Json => serde_json::from_str::<serde_json::Value>(text).is_ok(),
                Format::Csv => csv_table(text).is_some(),
                Format::MarkdownTable => markdown_table(text).is_some(),
            };
            if good {
                ok()
            } else {
                result(Verdict::Fail, Reason::BadFormat, vec![])
            }
        }
        CheckSpec::Columns { columns } => {
            let Some(t) = json_table(text)
                .or_else(|| markdown_table(text))
                .or_else(|| csv_table(text))
            else {
                return result(Verdict::Fail, Reason::NotATable, vec![]);
            };
            let missing: Vec<String> = columns
                .iter()
                .filter(|c| !t.columns.iter().any(|x| x == c.trim()))
                .cloned()
                .collect();
            if !missing.is_empty() {
                return result(Verdict::Fail, Reason::MissingColumns, missing);
            }
            if t.rows == 0 {
                return result(Verdict::Fail, Reason::NoRows, vec![]);
            }
            ok()
        }
    }
}

struct Table {
    columns: Vec<String>,
    rows: usize,
}

/// オブジェクトの配列。列は、すべての行にあるキー
fn json_table(text: &str) -> Option<Table> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let rows = v.as_array()?;
    let mut columns: Option<Vec<String>> = None;
    for r in rows {
        let keys: Vec<String> = r
            .as_object()?
            .keys()
            .map(|k| k.trim().to_string())
            .collect();
        columns = Some(match columns {
            None => keys,
            Some(c) => c.into_iter().filter(|k| keys.contains(k)).collect(),
        });
    }
    Some(Table {
        columns: columns.unwrap_or_default(),
        rows: rows.len(),
    })
}

fn md_cells(line: &str) -> Option<Vec<String>> {
    let l = line.trim();
    if !l.contains('|') {
        return None;
    }
    let l = l.strip_prefix('|').unwrap_or(l);
    let l = l.strip_suffix('|').unwrap_or(l);
    // `\|` はセルの中の文字
    let mut cells = vec![String::new()];
    let mut esc = false;
    for c in l.chars() {
        match c {
            '|' if !esc => cells.push(String::new()),
            _ => {
                let cur = cells.last_mut()?;
                if esc && c == '|' {
                    cur.pop();
                }
                cur.push(c);
            }
        }
        esc = c == '\\' && !esc;
    }
    Some(cells.iter().map(|c| c.trim().to_string()).collect())
}

/// 最初の Markdown の表（コードブロックの中は見ない）
fn markdown_table(text: &str) -> Option<Table> {
    let mut fence = false;
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| {
            if l.trim_start().starts_with("```") {
                fence = !fence;
                return false;
            }
            !fence
        })
        .collect();
    for (i, w) in lines.windows(2).enumerate() {
        let (Some(head), Some(sep)) = (md_cells(w[0]), md_cells(w[1])) else {
            continue;
        };
        let is_sep = head.len() == sep.len()
            && sep.iter().all(|c| {
                let c = c.trim_matches(':');
                !c.is_empty() && c.chars().all(|x| x == '-')
            });
        if is_sep {
            let rows = lines[i + 2..]
                .iter()
                .take_while(|l| md_cells(l).is_some())
                .count();
            return Some(Table {
                columns: head,
                rows,
            });
        }
    }
    None
}

/// CSV（引用符と、引用符の中の改行・カンマに対応）。列の数が見出しと違う行があれば読めない扱い
fn csv_table(text: &str) -> Option<Table> {
    let text = text.trim_start_matches('\u{feff}');
    let mut records: Vec<Vec<String>> = vec![vec![String::new()]];
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let rec = records.last_mut()?;
        let cell = rec.last_mut()?;
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            ',' if !quoted => rec.push(String::new()),
            '\r' if !quoted => {}
            '\n' if !quoted => records.push(vec![String::new()]),
            _ => cell.push(c),
        }
    }
    if quoted {
        return None;
    }
    records.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    let head: Vec<String> = records
        .first()?
        .iter()
        .map(|c| c.trim().to_string())
        .collect();
    if head.len() < 2 || records.iter().any(|r| r.len() != head.len()) {
        return None;
    }
    Some(Table {
        columns: head,
        rows: records.len() - 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(v: i64) -> Target {
        Target {
            artifact_id: "S1".into(),
            version: v,
            hash: format!("h{v}"),
        }
    }
    fn work(a: &str) -> Work {
        Work {
            attempt_id: a.into(),
            run_id: Some(format!("run-{a}")),
        }
    }
    fn gate(kind: GateKind) -> Gate {
        Gate {
            id: "g".into(),
            kind,
            criteria: vec!["C1".into()],
            check: (kind == GateKind::Check).then_some(CheckSpec::Columns {
                columns: vec!["価格".into()],
            }),
            target: None,
            on_fail: None,
            text: String::new(),
        }
    }
    fn ev(kind: GateKind, source: Source, verdict: Verdict) -> Evidence {
        Evidence {
            id: "e".into(),
            step_id: "S".into(),
            gate_id: "g".into(),
            plan_version: 1,
            attempt_id: "a2".into(),
            target: target(1),
            source,
            check: gate(kind).check,
            check_rev: CHECK_REV,
            verdict,
        }
    }
    fn run(kind: GateKind, version: i64, plan: i64, e: &[Evidence]) -> (Outcome, Reason) {
        let (t, p) = (target(version), work("a1"));
        let cur = Current {
            plan_version: plan,
            attempt_id: Some("a2"),
            target: Some(&t),
            readable: true,
            producer: Some(&p),
        };
        let j = judge("S", &gate(kind), &cur, e);
        (j.outcome, j.reason)
    }

    #[test]
    fn only_current_evidence_from_the_right_source_passes() {
        use GateKind::*;
        use Outcome::*;
        let check = ev(Check, Source::Checker, Verdict::Pass);
        let review = ev(Review, Source::Reviewer(work("a2")), Verdict::Pass);
        let human = ev(Approval, Source::Human, Verdict::Pass);
        assert_eq!(
            run(Check, 1, 1, std::slice::from_ref(&check)),
            (Passed, Reason::Ok)
        );
        assert_eq!(
            run(Review, 1, 1, std::slice::from_ref(&review)),
            (Passed, Reason::Ok)
        );
        assert_eq!(
            run(Approval, 1, 1, std::slice::from_ref(&human)),
            (Passed, Reason::Ok)
        );
        // 証拠なし・古い成果物・古い計画
        assert_eq!(run(Check, 1, 1, &[]), (Missing, Reason::NoEvidence));
        assert_eq!(
            run(Check, 2, 1, std::slice::from_ref(&check)),
            (Missing, Reason::StaleEvidence)
        );
        assert_eq!(
            run(Check, 1, 2, std::slice::from_ref(&check)),
            (Missing, Reason::StaleEvidence)
        );
        assert_eq!(
            run(Approval, 2, 1, std::slice::from_ref(&human)),
            (Missing, Reason::ApprovalMissing)
        );
        // 種類の違う判定・申告は代わりにならない
        for (kind, e) in [
            (Check, ev(Check, Source::Claim, Verdict::Pass)),
            (
                Check,
                ev(Check, Source::Reviewer(work("a2")), Verdict::Pass),
            ),
            (Check, ev(Check, Source::Human, Verdict::Pass)),
            (Review, ev(Review, Source::Claim, Verdict::Pass)),
            (Review, ev(Review, Source::Checker, Verdict::Pass)),
            (Approval, ev(Approval, Source::Claim, Verdict::Pass)),
            (
                Approval,
                ev(Approval, Source::Reviewer(work("a2")), Verdict::Pass),
            ),
        ] {
            assert_eq!(run(kind, 1, 1, &[e]), (Missing, Reason::UntrustedSource));
        }
        // 調べられない・不合格は、前に合格があっても最後のものを見る
        assert_eq!(
            run(
                Check,
                1,
                1,
                &[
                    check.clone(),
                    ev(Check, Source::Checker, Verdict::Unavailable)
                ]
            ),
            (Unavailable, Reason::CheckUnavailable)
        );
        assert_eq!(
            run(
                Check,
                1,
                1,
                &[check.clone(), ev(Check, Source::Checker, Verdict::Fail)]
            ),
            (Failed, Reason::CheckFailed)
        );
        // 検査の定義が変わったら使わない
        let mut other = check;
        other.check = Some(CheckSpec::Exists);
        assert_eq!(run(Check, 1, 1, &[other]), (Missing, Reason::StaleEvidence));
    }

    #[test]
    fn a_worker_cannot_pass_its_own_work() {
        // 同じ試行・同じ run・誰が作ったか分からないものは、独立したレビューと認めない
        let own_attempt = Work {
            attempt_id: "a1".into(),
            run_id: Some("x".into()),
        };
        let own_run = Work {
            attempt_id: "a2".into(),
            run_id: Some("run-a1".into()),
        };
        for w in [own_attempt, own_run] {
            assert_eq!(
                run(
                    GateKind::Review,
                    1,
                    1,
                    &[ev(GateKind::Review, Source::Reviewer(w), Verdict::Pass)]
                ),
                (Outcome::Missing, Reason::SelfReview)
            );
        }
        let t = target(1);
        let unknown = Work {
            attempt_id: "a1".into(),
            run_id: None,
        };
        for producer in [None, Some(&unknown)] {
            let cur = Current {
                plan_version: 1,
                attempt_id: Some("a2"),
                target: Some(&t),
                readable: true,
                producer,
            };
            let e = ev(
                GateKind::Review,
                Source::Reviewer(work("a2")),
                Verdict::Pass,
            );
            assert_eq!(
                judge("S", &gate(GateKind::Review), &cur, &[e]).reason,
                Reason::SelfReview
            );
        }
    }

    #[test]
    fn unreadable_or_missing_artifacts_never_pass() {
        let t = target(1);
        let p = work("a1");
        let e = [ev(GateKind::Check, Source::Checker, Verdict::Pass)];
        let mut cur = Current {
            plan_version: 1,
            attempt_id: Some("a2"),
            target: Some(&t),
            readable: false,
            producer: Some(&p),
        };
        assert_eq!(
            judge("S", &gate(GateKind::Check), &cur, &e).reason,
            Reason::ArtifactChanged
        );
        cur.target = None;
        assert_eq!(
            judge("S", &gate(GateKind::Check), &cur, &e).reason,
            Reason::NoArtifact
        );
    }

    #[test]
    fn column_checks_read_markdown_csv_and_json() {
        let spec = CheckSpec::Columns {
            columns: vec!["項目".into(), "価格".into()],
        };
        let r = |t: &str| run_check(&spec, Some(t)).reason;
        assert_eq!(
            r("前文\n\n| 項目 | 価格 |\n| --- | ---: |\n| A | 1 |\n"),
            Reason::Ok
        );
        assert_eq!(r("項目,価格\n\"A, B\",1\n"), Reason::Ok);
        assert_eq!(r("[{\"項目\":\"A\",\"価格\":1}]"), Reason::Ok);
        assert_eq!(r("| 項目 | 価格 |\n| --- | --- |\n"), Reason::NoRows);
        assert_eq!(r("[]"), Reason::MissingColumns);
        assert_eq!(r("ただの文"), Reason::NotATable);
        assert_eq!(r("  \n"), Reason::Empty);
        // 1行でも欠けたキーは列に数えない
        assert_eq!(
            r("[{\"項目\":\"A\",\"価格\":1},{\"項目\":\"B\"}]"),
            Reason::MissingColumns
        );
        // コードブロックの中の表は成果物の表ではない
        assert_eq!(
            r("```\n| 項目 | 価格 |\n| --- | --- |\n| A | 1 |\n```\n"),
            Reason::NotATable
        );
        let m = run_check(&spec, Some("| 項目 | 値段 |\n|---|---|\n| A | 1 |"));
        assert_eq!(
            (m.verdict, m.detail),
            (Verdict::Fail, vec!["価格".to_string()])
        );
        assert_eq!(run_check(&spec, None).verdict, Verdict::Unavailable);
        assert_eq!(
            run_check(
                &CheckSpec::Format {
                    format: Format::Json
                },
                Some("{")
            )
            .reason,
            Reason::BadFormat
        );
        assert_eq!(
            run_check(
                &CheckSpec::Format {
                    format: Format::Csv
                },
                Some("a,b\n1\n")
            )
            .reason,
            Reason::BadFormat
        );
    }
}
