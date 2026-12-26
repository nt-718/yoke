//! 管理実行の親と担当に渡す指示（DEC-20261226-task-orchestration）。純粋関数。
//!
//! 進め方と `yoke-cli execution` の使い方だけを書く。依頼・計画・成果物の中身は入れず、`execution get` で読ませる。

use super::skill_ref;
use serde::{Deserialize, Serialize};
use yoke_i18n::{tr, trf};

/// 読んでよい資料の目次の1件。本文は `execution read` で必要なときに取る
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    /// knowledge / skill
    pub kind: String,
    pub title: String,
    /// 使う場面・スキルの説明
    #[serde(default)]
    pub when: String,
    pub revision: i64,
    pub hash: String,
    /// この資料を指しているスキル（スキルの本文の参照から来たとき）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_skill: Option<String>,
}

/// Claude Code に、確認なしで使わせる操作（管理実行の口だけ）
pub const ALLOWED_TOOL: &str = "Bash(yoke-cli execution:*)";

/// Codex の起動引数が、サンドボックスの中から yoke の制御ソケットへつなぐことを許しているか。
/// 既定（read-only・workspace-write）では、ソケットへの接続が拒まれる（codex-cli 0.172.0 の `codex sandbox` で確認）
pub fn codex_reaches_yoke(argv: &[String]) -> bool {
    let joined = argv.join(" ");
    joined
        .split([' ', '='])
        .any(|a| a == "--dangerously-bypass-approvals-and-sandbox")
        || joined.contains("danger-full-access")
        || joined
            .replace([' ', '"', '\''], "")
            .contains("sandbox_workspace_write.network_access=true")
}

fn index(assets: &[Asset]) -> String {
    if assets.is_empty() {
        return String::new();
    }
    let mut out = String::from(tr!(
        "\n\n### 資料の目次\n\n本文は渡していません。手順で必要になったときだけ `yoke-cli execution read --asset <ID>` で読んでください。スキルの手順の `yoke-ref:<ID>` は、同じ ID の資料を指します。読めないときは、推測で進めずにそのことを伝えてください。\n",
        "\n\n### Reference index\n\nThe bodies are not included. Read one with `yoke-cli execution read --asset <ID>` only when a step needs it. `yoke-ref:<ID>` in a skill refers to the entry with that ID. If it can't be read, say so instead of guessing.\n"
    ));
    for a in assets {
        let title: String = one_line(&a.title);
        let when = one_line(&a.when);
        out.push_str(&if when.is_empty() {
            format!("\n- `{}` {title}", a.id)
        } else {
            format!("\n- `{}` {title}: {when}", a.id)
        });
    }
    out
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parent_text() -> &'static str {
    match yoke_i18n::lang() {
        yoke_i18n::Lang::Ja => include_str!("../../assets/execution-parent.md"),
        yoke_i18n::Lang::En => include_str!("../../assets/execution-parent.en.md"),
    }
}

fn worker_text() -> &'static str {
    match yoke_i18n::lang() {
        yoke_i18n::Lang::Ja => include_str!("../../assets/execution-worker.md"),
        yoke_i18n::Lang::En => include_str!("../../assets/execution-worker.en.md"),
    }
}

pub fn parent(assets: &[Asset]) -> String {
    format!("{}{}", parent_text().trim_end(), index(assets))
}

pub fn worker(assets: &[Asset]) -> String {
    format!("{}{}", worker_text().trim_end(), index(assets))
}

/// 担当への最初のメッセージ
pub fn worker_prompt(step_id: &str, title: &str, instructions: &str, number: i64) -> String {
    let head = trf!(
        "工程 {step_id}「{title}」を担当してください（{number}回目）。まず `yoke-cli execution get` を実行し、内容と判定のしかたを読んでください。",
        "Work on step {step_id} “{title}” (attempt {number}). First run `yoke-cli execution get` and read the details and how it is judged."
    );
    let body = instructions.trim();
    if body.is_empty() {
        head
    } else {
        format!("{head}\n\n{body}")
    }
}

/// 止めた後に親を続けさせるメッセージ
pub fn resume_prompt(completed: bool) -> String {
    if completed {
        tr!(
            "この依頼は完了しています。`yoke-cli execution get` の `report` を読み、成果物・確かめたこと・残る制約を報告してください。",
            "This request is complete. Read `report` in `yoke-cli execution get`, then report the deliverables, what was verified, and the remaining limitations."
        )
    } else {
        tr!(
            "続きを進めてください。まず `yoke-cli execution get` で今の状態を読み、`nextActions` から進めてください。",
            "Please continue. First read the current state with `yoke-cli execution get`, then proceed from `nextActions`."
        )
    }
    .into()
}

/// スキルの本文が指す資料の ID（書いた順・重複なし）
pub fn refs_in(body: &str) -> Vec<String> {
    skill_ref::ids(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guides_list_titles_but_not_bodies_and_differ_by_role() {
        let a = Asset {
            id: "kn_1".into(),
            kind: "knowledge".into(),
            title: "表記\nルール".into(),
            when: "表を出す前".into(),
            revision: 1,
            hash: "h".into(),
            from_skill: None,
        };
        for l in [yoke_i18n::Lang::Ja, yoke_i18n::Lang::En] {
            yoke_i18n::with_lang(l, || {
                let (p, w) = (parent(std::slice::from_ref(&a)), worker(&[]));
                assert!(p.contains("`kn_1` 表記 ルール: 表を出す前"));
                assert!(!w.contains("--asset") && !w.contains("execution delegate"));
                assert!(p.contains("execution delegate") && !p.contains("execution submit"));
            });
        }
        assert!(worker_prompt("S1", "作る", " ", 2).ends_with("ください。"));
    }

    #[test]
    fn codex_needs_an_explicit_choice_to_reach_the_socket() {
        let v =
            |a: &[&str]| codex_reaches_yoke(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(!v(&[]) && !v(&["--sandbox", "workspace-write"]));
        assert!(!v(&["-c", "sandbox_workspace_write.network_access=false"]));
        assert!(v(&["-c", "sandbox_workspace_write.network_access=true"]));
        assert!(v(&["--sandbox", "danger-full-access"]));
        assert!(v(&["--dangerously-bypass-approvals-and-sandbox"]));
    }

    /// 指示に書いた JSON の例は、そのまま読める形にする
    #[test]
    fn the_example_in_the_parent_guide_parses() {
        for l in [yoke_i18n::Lang::Ja, yoke_i18n::Lang::En] {
            yoke_i18n::with_lang(l, || {
                let p = parent(&[]);
                assert!(p.contains("plan.omitted") && p.contains("--reuse"));
                assert!(
                    p.contains("canContinueWith")
                        && p.contains("--then")
                        && p.contains("handoffReason")
                );
                let w = worker(&[]);
                assert!(
                    w.contains("passed:true")
                        && w.contains("continueWith")
                        && w.contains("handoff")
                );
                check_example(&p);
            });
        }
    }

    fn check_example(p: &str) {
        use super::super::execution::{Base, Plan, Spec, validate};
        let json = p
            .split("```json")
            .nth(1)
            .unwrap()
            .split("```")
            .next()
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        let spec: Spec = serde_json::from_value(v["spec"].clone()).unwrap();
        let plan: Plan = serde_json::from_value(v["plan"].clone()).unwrap();
        assert!(validate(&spec, &plan, &Base::default(), None).is_empty());
        assert_eq!(plan.steps[1].gates[0].target.as_deref(), Some("S1"));
    }
}
