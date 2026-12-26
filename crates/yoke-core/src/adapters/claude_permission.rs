//! Claude CodeのPermissionRequest hook（DEC-20261130-chat-approvals-questions・DEC-20261202-plan-approval-in-chat）：表示する内容と、CLIへ返す答えの形。純粋関数。
//!
//! - 何を許可するのかを省略しない。長すぎて全部を出せないものは、端末で答えてもらう。
//! - CLI・モデル由来の文字列は信頼しない。見た目を偽る文字（制御文字・文字の向き・幅0）は見える形にする。

use super::transcript::DiffLine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use yoke_i18n::{tr, trf};

/// この版で、フックの応答を待つ間も端末の承認画面が出ることを実機で確かめた。
/// 古い版では端末の画面を止める恐れがあるため、待たない（観測だけ）。
pub const MIN_VERIFIED_VERSION: &str = "2.1.332";
/// フックのtimeout（秒）。答えを待つ間にCLIが打ち切らないよう長くする
/// （CLIがフックを終了した＝画面が閉じた、と分かるようにするためでもある）。
pub const HOOK_TIMEOUT_SECS: u64 = 86_400;

const MAX_TEXT: usize = 100_000;
const MAX_LINES: usize = 3_000;
const MAX_ANSWER: usize = 10_000;

pub fn version_supported(version: Option<&str>) -> bool {
    fn parts(s: &str) -> Vec<u64> {
        s.split('.').map(|p| p.parse().unwrap_or(0)).collect()
    }
    version
        .and_then(crate::domain::slash_command::version_number)
        .is_some_and(|v| parts(&v) >= parts(MIN_VERIFIED_VERSION))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Answerable {
    /// 許可／拒否
    Tool,
    /// 選択肢つきの質問
    Question,
    /// 計画の承認（ExitPlanMode。DEC-20261202-plan-approval-in-chat）
    Plan,
    /// チャットでは答えられない（端末で答える）
    Terminal,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOption {
    pub label: String,
    pub description: String,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub question: String,
    pub header: String,
    pub multi_select: bool,
    pub options: Vec<QuestionOption>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub answerable: Answerable,
    /// 端末で答える理由（answerable = terminal）
    pub reason: Option<String>,
    pub tool: String,
    pub command: Option<String>,
    pub path: Option<String>,
    pub diff: Vec<DiffLine>,
    /// 上に出していない入力（すべて）
    pub fields: Vec<Field>,
    pub questions: Vec<Question>,
    /// 計画の本文（Markdown。answerable = plan）
    pub plan: Option<String>,
}

/// 計画を承認したあとの権限モード。端末の「Yes, auto-accept edits」「Yes, manually approve edits」と同じ2つだけ
/// （bypass などは端末で選ぶ）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanMode {
    AcceptEdits,
    Default,
}

impl PlanMode {
    pub fn as_str(self) -> &'static str {
        match self {
            PlanMode::AcceptEdits => "acceptEdits",
            PlanMode::Default => "default",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    #[serde(default)]
    pub selected: Vec<usize>,
    #[serde(default)]
    pub other: Option<String>,
}

/// 見た目を偽る文字を `\u{202e}` の形にする（改行・タブは残す）。
pub fn visible(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let hidden = (c.is_control() && !matches!(c, '\n' | '\t'))
            || matches!(c,
                '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
        if hidden {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(visible)
}

fn push_lines(out: &mut Vec<DiffLine>, tag: &str, s: &str) {
    for l in s.split('\n') {
        out.push(DiffLine {
            tag: tag.into(),
            text: visible(l),
            old_no: None,
            new_no: None,
        });
    }
}

/// 置き換えの前後。前後が空なら行を出さない。
fn push_replace(out: &mut Vec<DiffLine>, old: &str, new: &str) {
    if !old.is_empty() {
        push_lines(out, "-", old.strip_suffix('\n').unwrap_or(old));
    }
    if !new.is_empty() {
        push_lines(out, "+", new.strip_suffix('\n').unwrap_or(new));
    }
}

fn parse_questions(input: &Value) -> Option<Vec<Question>> {
    let qs = input.get("questions")?.as_array()?;
    let mut seen = HashSet::new();
    let mut out = vec![];
    for q in qs {
        let raw = q.get("question")?.as_str()?;
        // 答えは質問文をキーに返す。同じ質問文があると区別できない
        if raw.is_empty() || !seen.insert(raw) {
            return None;
        }
        let mut options = vec![];
        for o in q
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            options.push(QuestionOption {
                label: text(o, "label")?,
                description: text(o, "description").unwrap_or_default(),
                preview: text(o, "preview"),
            });
        }
        out.push(Question {
            question: visible(raw),
            header: text(q, "header").unwrap_or_default(),
            multi_select: q
                .get("multiSelect")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            options,
        });
    }
    (!out.is_empty()).then_some(out)
}

pub fn preview(tool: &str, input: &Value) -> Preview {
    let mut p = Preview {
        answerable: Answerable::Tool,
        reason: None,
        tool: visible(tool),
        command: None,
        path: None,
        diff: vec![],
        fields: vec![],
        questions: vec![],
        plan: None,
    };
    let terminal = |mut p: Preview, why: &str| {
        p.answerable = Answerable::Terminal;
        p.reason = Some(why.to_string());
        p
    };
    let mut shown: HashSet<&str> = HashSet::new();
    match tool {
        "AskUserQuestion" => {
            return match parse_questions(input) {
                Some(q) => {
                    p.answerable = Answerable::Question;
                    p.questions = q;
                    p
                }
                None => terminal(
                    p,
                    tr!(
                        "この質問の形式はチャットで扱えません",
                        "This question's format can't be handled in chat"
                    ),
                ),
            };
        }
        // 計画の承認（DEC-20261202-plan-approval-in-chat）。本文は入力の `plan`（CLIが計画ファイルから入れる）。
        // 本文がない（計画ファイルがない）ときの端末の画面は別の形なので、端末で答える
        "ExitPlanMode" => {
            match input
                .get("plan")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                Some(plan) => {
                    p.answerable = Answerable::Plan;
                    p.plan = Some(visible(plan));
                    p.path = text(input, "planFilePath");
                    shown.extend(["plan", "planFilePath"]);
                }
                None => {
                    return terminal(
                        p,
                        tr!(
                            "計画の本文がないため、端末で答えてください",
                            "There's no plan text, so answer in the terminal"
                        ),
                    );
                }
            }
        }
        // 2.1.332 では確認なしで計画モードに入る（実機で確認）。確認が出たときは端末で答える
        "EnterPlanMode" => {
            return terminal(
                p,
                tr!(
                    "計画モードへの切り替えは端末で答えてください",
                    "Answer plan-mode switches in the terminal"
                ),
            );
        }
        "Bash" => {
            p.command = text(input, "command");
            shown.insert("command");
        }
        "Write" => {
            p.path = text(input, "file_path");
            push_replace(
                &mut p.diff,
                "",
                input.get("content").and_then(Value::as_str).unwrap_or(""),
            );
            shown.extend(["file_path", "content"]);
        }
        "Edit" => {
            p.path = text(input, "file_path");
            let f = |k| input.get(k).and_then(Value::as_str).unwrap_or("");
            push_replace(&mut p.diff, f("old_string"), f("new_string"));
            shown.extend(["file_path", "old_string", "new_string"]);
        }
        _ => {}
    }
    // 文字列でない値（想定外の形）は「上に出した」ことにしない
    if let Some(m) = input.as_object() {
        for (k, v) in m {
            if shown.contains(k.as_str()) && v.is_string() {
                continue;
            }
            p.fields.push(Field {
                key: visible(k),
                value: visible(&match v {
                    Value::String(s) => s.clone(),
                    v => serde_json::to_string_pretty(v).unwrap_or_default(),
                }),
            });
        }
    } else if !input.is_null() {
        p.fields.push(Field {
            key: "input".into(),
            value: visible(&input.to_string()),
        });
    }
    let chars = p.command.as_deref().map_or(0, |s| s.chars().count())
        + p.plan.as_deref().map_or(0, |s| s.chars().count())
        + p.fields
            .iter()
            .map(|f| f.value.chars().count())
            .sum::<usize>()
        + p.diff.iter().map(|d| d.text.chars().count()).sum::<usize>();
    if chars > MAX_TEXT || p.diff.len() > MAX_LINES {
        p.command = None;
        p.plan = None;
        p.diff.clear();
        p.fields.clear();
        return terminal(
            p,
            tr!("長すぎて全部を表示できません", "Too long to show in full"),
        );
    }
    p
}

fn output(decision: Value) -> Value {
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
}

pub fn allow() -> Value {
    output(json!({ "behavior": "allow" }))
}

/// 拒否。理由があればCLIに伝えて続けさせ、なければ止める（端末の「No」と同じ）。
pub fn deny(reason: Option<&str>) -> Value {
    match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => output(json!({
            "behavior": "deny",
            "message": trf!(
                "ユーザーがこの操作を許可しませんでした。ユーザーからの伝言: {}",
                "The user denied this action. Message from the user: {}",
                crate::domain::initial_prompt::clean_text(&r.chars().take(MAX_ANSWER).collect::<String>())
            ),
        })),
        None => output(json!({
            "behavior": "deny",
            "message": tr!("ユーザーがこの操作を許可しませんでした", "The user denied this action"),
            "interrupt": true,
        })),
    }
}

/// 計画の承認。元の入力をそのまま `updatedInput` に入れ、承認後のモードを `setMode` で渡す。
/// `updatedInput` がないと、CLIはこの許可を使わず端末の画面が残る（Claude Code 2.1.332 で確認。質問と同じ）。
/// `setMode` は端末の「Yes, auto-accept edits」（acceptEdits）・「Yes, manually approve edits」（default）と同じ着地になる。
pub fn approve_plan(input: &Value, mode: PlanMode) -> Value {
    output(json!({
        "behavior": "allow",
        "updatedInput": input,
        "updatedPermissions": [{ "type": "setMode", "mode": mode.as_str(), "destination": "session" }],
    }))
}

/// 計画の見直しを頼む（端末の「Tell Claude what to change」と同じく、拒否して伝える。CLIは計画モードのまま続ける）。
pub fn revise_plan(feedback: &str) -> Result<Value, String> {
    let f = crate::domain::initial_prompt::clean_text(feedback);
    if f.is_empty() {
        return Err(tr!(
            "直してほしいことを書いてください",
            "Write what should change"
        )
        .into());
    }
    if f.chars().count() > MAX_ANSWER {
        return Err(trf!(
            "長すぎます（{MAX_ANSWER}文字まで）",
            "Too long (up to {MAX_ANSWER} characters)"
        ));
    }
    Ok(output(json!({
        "behavior": "deny",
        "message": trf!(
            "ユーザーは計画の見直しを求めています。ユーザーからの伝言: {}",
            "The user wants the plan revised. Message from the user: {}",
            f
        ),
    })))
}

/// 質問への答え。元の入力に `answers`（質問文 → 選んだ項目）を足して返す。
pub fn answer(input: &Value, answers: &[Answer]) -> Result<Value, String> {
    let bad = || tr!("質問の形式が想定と異なります", "Unexpected question format").to_string();
    let qs = input
        .get("questions")
        .and_then(Value::as_array)
        .ok_or_else(bad)?;
    if qs.len() != answers.len() {
        return Err(tr!("すべての質問に答えてください", "Answer every question").into());
    }
    let mut map = serde_json::Map::new();
    for (q, a) in qs.iter().zip(answers) {
        let text = q.get("question").and_then(Value::as_str).ok_or_else(bad)?;
        let multi = q
            .get("multiSelect")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let empty = vec![];
        let options = q.get("options").and_then(Value::as_array).unwrap_or(&empty);
        let mut picked: Vec<String> = vec![];
        for i in &a.selected {
            let label = options
                .get(*i)
                .and_then(|o| o.get("label"))
                .and_then(Value::as_str)
                .ok_or_else(bad)?;
            if !picked.iter().any(|p| p == label) {
                picked.push(label.to_string());
            }
        }
        let other = a
            .other
            .as_deref()
            .map(crate::domain::initial_prompt::clean_text)
            .filter(|s| !s.is_empty());
        if let Some(o) = other {
            if o.chars().count() > MAX_ANSWER {
                return Err(trf!(
                    "答えが長すぎます（{MAX_ANSWER}文字まで）",
                    "The answer is too long (up to {MAX_ANSWER} characters)"
                ));
            }
            picked.push(o);
        }
        if picked.is_empty() {
            return Err(tr!("すべての質問に答えてください", "Answer every question").into());
        }
        if !multi && picked.len() > 1 {
            return Err(trf!(
                "1つだけ選んでください: {text}",
                "Choose only one: {text}"
            ));
        }
        map.insert(text.to_string(), Value::String(picked.join(", ")));
    }
    let mut updated = input.clone();
    updated["answers"] = Value::Object(map);
    Ok(output(
        json!({ "behavior": "allow", "updatedInput": updated }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(version_supported(Some("2.1.332 (Claude Code)")));
        assert!(version_supported(Some("2.2.0")));
        assert!(version_supported(Some("9.9.9 (Claude Code fixture)")));
        assert!(!version_supported(Some("2.1.331 (Claude Code)")));
        assert!(!version_supported(Some("2.1.99")));
        assert!(!version_supported(Some("unknown")));
        assert!(!version_supported(None));
    }

    #[test]
    fn nothing_in_the_input_is_hidden() {
        let p = preview(
            "Bash",
            &json!({"command":"line1\nrm -rf x","dangerouslyDisableSandbox":true,"description":"list files"}),
        );
        assert_eq!(p.answerable, Answerable::Tool);
        assert_eq!(p.command.as_deref(), Some("line1\nrm -rf x"));
        let keys: Vec<_> = p.fields.iter().map(|f| f.key.as_str()).collect();
        assert!(keys.contains(&"dangerouslyDisableSandbox") && keys.contains(&"description"));
        let p = preview(
            "Edit",
            &json!({"file_path":"/a","old_string":"a\nb\n","new_string":"c","replace_all":true}),
        );
        let d: Vec<_> = p
            .diff
            .iter()
            .map(|d| format!("{}{}", d.tag, d.text))
            .collect();
        assert_eq!(d, ["-a", "-b", "+c"]);
        assert_eq!(p.fields[0].key, "replace_all");
        // 想定外の型は消えずに出る
        let p = preview("Bash", &json!({"command":["rm","x"]}));
        assert_eq!((p.command, p.fields.len()), (None, 1));
        let p = preview("mcp__x__y", &json!({"a":{"b":1}}));
        assert!(p.fields[0].value.contains("\"b\": 1"));
    }

    #[test]
    fn too_long_or_unverified_goes_to_the_terminal() {
        let p = preview("Bash", &json!({"command":"x".repeat(MAX_TEXT + 1)}));
        assert_eq!(p.answerable, Answerable::Terminal);
        assert!(p.command.is_none() && p.reason.is_some());
        let p = preview(
            "Write",
            &json!({"file_path":"/a","content":"x\n".repeat(MAX_LINES + 1)}),
        );
        assert_eq!(p.answerable, Answerable::Terminal);
        let p = preview("ExitPlanMode", &json!({"plan":"x".repeat(MAX_TEXT + 1)}));
        assert_eq!(p.answerable, Answerable::Terminal);
        assert!(p.plan.is_none());
        // 計画の本文がない・計画モードに入る確認は端末で
        for (tool, input) in [
            ("ExitPlanMode", json!({})),
            ("ExitPlanMode", json!({"plan":"  "})),
            ("EnterPlanMode", json!({})),
        ] {
            assert_eq!(preview(tool, &input).answerable, Answerable::Terminal);
        }
    }

    #[test]
    fn plans_are_shown_in_full_and_approved_with_a_mode() {
        let input = json!({"plan":"# Plan\n\n1. Edit\u{202e}","planFilePath":"/c/plans/p.md","allowedPrompts":[{"tool":"Bash","prompt":"run tests"}]});
        let p = preview("ExitPlanMode", &input);
        assert_eq!(p.answerable, Answerable::Plan);
        assert_eq!(p.plan.as_deref(), Some("# Plan\n\n1. Edit\\u{202e}"));
        assert_eq!(p.path.as_deref(), Some("/c/plans/p.md"));
        // 本文と計画ファイル以外の入力（権限の要求など）も隠さない
        assert_eq!(p.fields.len(), 1);
        assert_eq!(p.fields[0].key, "allowedPrompts");
        assert!(p.fields[0].value.contains("run tests"));

        for (mode, want) in [
            (PlanMode::AcceptEdits, "acceptEdits"),
            (PlanMode::Default, "default"),
        ] {
            let d = &approve_plan(&input, mode)["hookSpecificOutput"]["decision"];
            assert_eq!(d["behavior"], "allow");
            assert_eq!(d["updatedInput"], input, "入力はそのまま返す");
            assert_eq!(
                d["updatedPermissions"],
                json!([{"type":"setMode","mode":want,"destination":"session"}])
            );
        }
        // 画面から選べるのは2つだけ（bypass などは受けない）
        assert!(serde_json::from_value::<PlanMode>(json!("bypassPermissions")).is_err());
        assert_eq!(
            serde_json::from_value::<PlanMode>(json!("acceptEdits")).unwrap(),
            PlanMode::AcceptEdits
        );

        let d = revise_plan(" add a rollback step ").unwrap();
        let d = &d["hookSpecificOutput"]["decision"];
        assert_eq!(d["behavior"], "deny");
        assert!(
            d["message"]
                .as_str()
                .unwrap()
                .contains("add a rollback step")
        );
        assert!(d.get("interrupt").is_none(), "止めずに計画を続けさせる");
        assert!(revise_plan("  ").is_err());
        assert!(revise_plan(&"x".repeat(MAX_ANSWER + 1)).is_err());
    }

    #[test]
    fn deceptive_characters_are_made_visible() {
        assert_eq!(
            visible("a\u{202e}b\u{200b}\x1b[2K\n\tあ"),
            "a\\u{202e}b\\u{200b}\\u{1b}[2K\n\tあ"
        );
        // 異体字セレクタ・絵文字の一部は、普通の文字として残す
        assert_eq!(visible("☀\u{fe0f}"), "☀\u{fe0f}");
    }

    #[test]
    fn questions_and_answers() {
        let input = json!({"questions":[
            {"question":"Pick?","header":"P","multiSelect":true,"options":[{"label":"A","description":"a"},{"label":"B","description":"b"}]},
            {"question":"Free?","header":"F","multiSelect":false,"options":[{"label":"X","description":"x"}]}
        ]});
        let p = preview("AskUserQuestion", &input);
        assert_eq!(p.answerable, Answerable::Question);
        assert!(p.questions[0].multi_select && p.questions[1].options[0].label == "X");
        let a = |sel: &[usize], other: Option<&str>| Answer {
            selected: sel.to_vec(),
            other: other.map(str::to_string),
        };
        let out = answer(&input, &[a(&[0, 1], None), a(&[], Some(" my text "))]).unwrap();
        let d = &out["hookSpecificOutput"]["decision"];
        assert_eq!(d["behavior"], "allow");
        assert_eq!(
            d["updatedInput"]["answers"],
            json!({"Pick?":"A, B","Free?":"my text"})
        );
        assert_eq!(d["updatedInput"]["questions"], input["questions"]);
        assert!(answer(&input, &[a(&[0], None)]).is_err());
        assert!(answer(&input, &[a(&[0], None), a(&[], Some("  "))]).is_err());
        assert!(answer(&input, &[a(&[0], None), a(&[0], Some("x"))]).is_err());
        assert!(answer(&input, &[a(&[9], None), a(&[0], None)]).is_err());
        // 同じ質問文は区別できない
        let dup =
            json!({"questions":[{"question":"Q","options":[]},{"question":"Q","options":[]}]});
        assert_eq!(
            preview("AskUserQuestion", &dup).answerable,
            Answerable::Terminal
        );
    }

    #[test]
    fn decisions() {
        assert_eq!(
            allow()["hookSpecificOutput"]["decision"],
            json!({"behavior":"allow"})
        );
        let d = deny(Some("use rg")).to_string();
        assert!(d.contains("use rg") && !d.contains("interrupt"));
        let d = deny(Some("  "));
        assert_eq!(d["hookSpecificOutput"]["decision"]["interrupt"], true);
    }
}
