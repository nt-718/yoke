//! プレイブック（作業の進め方の型。DEC-20261216-playbooks）：段・終わりの条件・エージェント・頼むことのひな形。純粋関数。
//!
//! - 手順の本文は持たない（スキルに置き、段から参照する）。
//! - 開始時にタスクへ写し（`Snapshot`）、計画（DEC-20261212-live-work-plan）の Next に段を入れる。後でプレイブックを直しても、始めた作業は変わらない。

use super::tool::{clean_text, has_secret};
use super::work_plan::Seed;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use yoke_i18n::{tr, trf};

pub const NAME_MAX: usize = 80;
pub const USE_WHEN_MAX: usize = 200;
pub const REQUEST_MAX: usize = 20_000;
pub const STEPS_MAX: usize = 30;
pub const STEP_MAX: usize = 300;
pub const DONE_WHEN_MAX: usize = 2000;

/// 段1つ
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// この段でやること（1行）
    pub text: String,
    /// 参照するスキル（任意）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_id: Option<String>,
    /// この段の終わりの条件（任意）
    #[serde(default)]
    pub done_when: String,
}

/// 保存する内容（検証済み）
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub name: String,
    pub use_when: String,
    pub request: String,
    pub steps: Vec<Step>,
    pub done_when: String,
    pub profile_id: Option<String>,
}

fn one_line(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn text_of(v: &Value, key: &str) -> Result<String, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(trf!(
            "{key} は文字列で指定してください",
            "{key} must be a string"
        )),
    }
}

fn too_long(label: &str, max: usize) -> String {
    trf!(
        "{label}は{max}文字までにしてください",
        "Keep the {label} within {max} characters"
    )
}

/// 画面から受け取った値（name・useWhen・request・steps・doneWhen・profileId）を確かめ、整えて返す。
pub fn validate(v: &Value) -> Result<Draft, String> {
    if !v.is_object() {
        return Err(tr!("プレイブックの形式が不正です", "Invalid playbook").into());
    }
    let name = text_of(v, "name")?;
    let name = name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX || name.chars().any(char::is_control) {
        return Err(trf!(
            "名前は1〜{NAME_MAX}文字の1行で入力してください",
            "The name must be a single line of 1–{NAME_MAX} characters"
        ));
    }
    let use_when = one_line(&text_of(v, "useWhen")?);
    if use_when.chars().count() > USE_WHEN_MAX {
        return Err(too_long(tr!("使う場面", "use-when text"), USE_WHEN_MAX));
    }
    let request = clean_text(&text_of(v, "request")?);
    if request.chars().count() > REQUEST_MAX {
        return Err(too_long(
            tr!("頼むことのひな形", "request template"),
            REQUEST_MAX,
        ));
    }
    let done_when = clean_text(&text_of(v, "doneWhen")?);
    if done_when.chars().count() > DONE_WHEN_MAX {
        return Err(too_long(
            tr!("終わりの条件", "done-when text"),
            DONE_WHEN_MAX,
        ));
    }
    let raw_steps = match v.get("steps") {
        None | Some(Value::Null) => vec![],
        Some(Value::Array(a)) => a.clone(),
        Some(_) => {
            return Err(tr!("段は配列で指定してください", "steps must be an array").into());
        }
    };
    let mut steps = vec![];
    for s in &raw_steps {
        let text = one_line(&text_of(s, "text")?);
        let skill_id = Some(text_of(s, "skillId")?.trim().to_string()).filter(|x| !x.is_empty());
        let done = one_line(&text_of(s, "doneWhen")?);
        // 内容もスキルもない段は空の行として捨てる
        if text.is_empty() && skill_id.is_none() {
            if !done.is_empty() {
                return Err(tr!(
                    "終わりの条件だけの段があります。段の内容を書いてください",
                    "A step has only a done-when condition. Write what the step does"
                )
                .into());
            }
            continue;
        }
        if text.chars().count() > STEP_MAX || done.chars().count() > STEP_MAX {
            return Err(too_long(tr!("段", "step"), STEP_MAX));
        }
        steps.push(Step {
            text,
            skill_id,
            done_when: done,
        });
    }
    if steps.is_empty() {
        return Err(tr!("段を1つ以上入れてください", "Add at least one step").into());
    }
    if steps.len() > STEPS_MAX {
        return Err(trf!(
            "段は{STEPS_MAX}個までにしてください",
            "Keep it to {STEPS_MAX} steps"
        ));
    }
    let all = std::iter::once(request.as_str())
        .chain([use_when.as_str(), done_when.as_str()])
        .chain(
            steps
                .iter()
                .flat_map(|s| [s.text.as_str(), s.done_when.as_str()]),
        );
    if all.into_iter().any(has_secret) {
        return Err(tr!(
            "APIキーなどの秘密の値が含まれています。環境変数の名前（$API_KEY など）で書いてください",
            "It contains a secret such as an API key. Write the environment variable name instead (such as $API_KEY)"
        )
        .into());
    }
    let profile_id = Some(text_of(v, "profileId")?.trim().to_string()).filter(|x| !x.is_empty());
    Ok(Draft {
        name: name.to_string(),
        use_when,
        request,
        steps,
        done_when,
        profile_id,
    })
}

/// タスクへ写した段（スキルは名前も残す。後でスキルの名前が変わっても計画の文は変わらない）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapStep {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
    #[serde(default)]
    pub done_when: String,
}

/// タスクへ写したプレイブック（`tasks.playbook_json`）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: String,
    pub name: String,
    pub revision: i64,
    pub steps: Vec<SnapStep>,
    #[serde(default)]
    pub done_when: String,
}

impl Snapshot {
    /// 段で参照したスキル（順番どおり・重複なし）
    pub fn skill_ids(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for id in self.steps.iter().filter_map(|s| s.skill_id.clone()) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }
}

/// 計画の Next に入れる1行（`- [ ] ` は付けない）
pub fn step_line(s: &SnapStep) -> String {
    let mut line = if s.text.is_empty() {
        s.skill.clone().unwrap_or_default()
    } else {
        s.text.clone()
    };
    if let Some(k) = s.skill.as_deref().filter(|k| !k.is_empty()) {
        line.push_str(&trf!("（スキル: {k}）", " (skill: {k})"));
    }
    if !s.done_when.is_empty() {
        line.push_str(&trf!("（終わり: {}）", " (done when: {})", s.done_when));
    }
    line
}

/// 計画の雛形に入れる初期値
pub fn plan_seed(p: &Snapshot) -> Seed {
    Seed {
        note: trf!(
            "プレイブック「{}」の段。各段の「終わり」を満たしてから Done へ移す。足りない段は足し、要らない段は理由を書いて Done へ移してよい",
            "Steps from the playbook “{}”. Move a step to Done only after its “done when” is met. Add steps that are missing; a step that isn't needed may go to Done with the reason",
            p.name
        ),
        next: p.steps.iter().map(step_line).collect(),
        done_when: p.done_when.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base() -> Value {
        json!({
            "name": " バグ修正 ",
            "useWhen": "不具合を\n直すとき",
            "request": "直す不具合：\n",
            "steps": [
                { "text": "再現する", "doneWhen": "失敗するテストがある" },
                { "text": "", "skillId": "" },
                { "text": "根本原因を直す", "skillId": "skl_1" },
            ],
            "doneWhen": "テストが通る",
            "profileId": " ",
        })
    }

    #[test]
    fn validates_and_cleans() {
        let d = validate(&base()).unwrap();
        assert_eq!(d.name, "バグ修正");
        assert_eq!(d.use_when, "不具合を 直すとき");
        assert_eq!(d.request, "直す不具合：");
        assert_eq!(d.steps.len(), 2, "空の段は捨てる");
        assert_eq!(d.steps[1].skill_id.as_deref(), Some("skl_1"));
        assert_eq!(d.profile_id, None);
    }

    #[test]
    fn rejects_bad_values() {
        let mut v = base();
        v["name"] = json!("");
        assert!(validate(&v).is_err());
        let mut v = base();
        v["steps"] = json!([]);
        assert!(validate(&v).is_err(), "段は1つ以上");
        let mut v = base();
        v["steps"] = json!([{ "text": "", "doneWhen": "x" }]);
        assert!(validate(&v).is_err(), "条件だけの段");
        let mut v = base();
        v["steps"] = json!(
            (0..31)
                .map(|i| json!({ "text": format!("s{i}") }))
                .collect::<Vec<_>>()
        );
        assert!(validate(&v).is_err(), "31段");
        let mut v = base();
        v["steps"] = json!([{ "text": "x".repeat(301) }]);
        assert!(validate(&v).is_err());
        let mut v = base();
        v["request"] = json!("x --key=sk-0123456789abcdef");
        assert!(validate(&v).is_err(), "秘密");
        let mut v = base();
        v["steps"] = json!("a");
        assert!(validate(&v).is_err());
        let mut v = base();
        v["request"] = json!("$API_KEY を使う");
        assert!(validate(&v).is_ok(), "環境変数の名前は通す");
    }

    #[test]
    fn plan_seed_lists_steps_with_skill_and_condition() {
        let snap = Snapshot {
            id: "pb_1".into(),
            name: "バグ修正".into(),
            revision: 2,
            steps: vec![
                SnapStep {
                    text: "再現する".into(),
                    done_when: "失敗するテストがある".into(),
                    ..Default::default()
                },
                SnapStep {
                    text: "直す".into(),
                    skill_id: Some("skl_1".into()),
                    skill: Some("debugging".into()),
                    ..Default::default()
                },
                SnapStep {
                    text: "見直す".into(),
                    skill_id: Some("skl_1".into()),
                    skill: Some("debugging".into()),
                    ..Default::default()
                },
            ],
            done_when: "テストが通る".into(),
        };
        assert_eq!(snap.skill_ids(), vec!["skl_1".to_string()]);
        yoke_i18n::with_lang(yoke_i18n::Lang::Ja, || {
            let seed = plan_seed(&snap);
            assert_eq!(seed.next[0], "再現する（終わり: 失敗するテストがある）");
            assert_eq!(seed.next[1], "直す（スキル: debugging）");
            let md = super::super::work_plan::skeleton_with("t", "g", Some(&seed));
            assert!(md.contains(
                "- [ ] 再現する（終わり: 失敗するテストがある）\n- [ ] 直す（スキル: debugging）"
            ));
            assert!(md.contains("## Done when\n\nテストが通る"));
            let plan = super::super::work_plan::parse(&md);
            assert_eq!(
                plan.next.len(),
                3,
                "段だけが残りに出る（説明のコメントと終わりの条件は出ない）"
            );
            assert!(plan.now.is_empty() && plan.done.is_empty());
        });
    }
}
