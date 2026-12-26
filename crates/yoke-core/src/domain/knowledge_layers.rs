//! 知識の層と渡し方（DEC-20261205-layered-knowledge）。純粋関数。
//!
//! 層：「常に渡す」にした知識を、範囲（個人＝yoke共通・プロジェクト・タスク）ごとに、エージェントで選んだ知識より
//! 先に重ねる。同じ知識は最初の層に1回だけ。
//! 渡し方：全文（起動時の指示に入れる）か、必要なときだけ（セッション専用のスキルにして名前と説明だけを文脈に入れる）。

use serde::Serialize;
use yoke_i18n::trf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Layer {
    /// 個人の範囲で「常に渡す」（yoke から起動するすべてのセッション）
    Common,
    Project,
    Task,
    /// エージェントで選んだ
    Agent,
}

impl Layer {
    pub fn from_scope(scope_kind: &str) -> Layer {
        match scope_kind {
            "personal" => Layer::Common,
            "project" => Layer::Project,
            _ => Layer::Task,
        }
    }
    fn order(self) -> u8 {
        match self {
            Layer::Common => 0,
            Layer::Project => 1,
            Layer::Task => 2,
            Layer::Agent => 3,
        }
    }
}

pub const DELIVERY_ALWAYS: &str = "always";
pub const DELIVERY_ON_DEMAND: &str = "on_demand";
/// 「使う場面」の上限（文字数）
pub const USE_WHEN_MAX: usize = 200;

/// 「常に渡す」知識（id, 範囲）とエージェントの知識を重ねる。共通 → プロジェクト → タスク → エージェントの順、
/// 同じ層の中は与えた順。重複は先の層に残す
pub fn combine(auto: &[(String, String)], agent: &[String]) -> Vec<(String, Layer)> {
    let mut v: Vec<(usize, String, Layer)> = auto
        .iter()
        .enumerate()
        .map(|(i, (id, scope))| (i, id.clone(), Layer::from_scope(scope)))
        .collect();
    v.sort_by_key(|(i, _, l)| (l.order(), *i));
    let mut out: Vec<(String, Layer)> = vec![];
    for (_, id, l) in v {
        if !out.iter().any(|(x, _)| *x == id) {
            out.push((id, l));
        }
    }
    for id in agent {
        if !out.iter().any(|(x, _)| x == id) {
            out.push((id.clone(), Layer::Agent));
        }
    }
    out
}

/// 必要なときだけ渡す知識のスキル名（英数字とハイフン）。題名が英数字ならそれから、なければ ID から
pub fn skill_name(id: &str, title: &str) -> String {
    let slug: String = title
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug = slug
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let ascii_title = title.is_ascii();
    let tail: String = id
        .chars()
        .rev()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(6)
        .collect::<String>()
        .chars()
        .rev()
        .collect::<String>()
        .to_ascii_lowercase();
    if ascii_title && !slug.is_empty() {
        let s: String = slug.chars().take(40).collect();
        format!("{}-{tail}", s.trim_end_matches('-'))
    } else {
        format!("knowledge-{tail}")
    }
}

/// スキルの説明（いつ読むか）。使う場面がなければ題名から
pub fn description(title: &str, use_when: Option<&str>) -> String {
    let t = title.trim();
    match use_when.map(str::trim).filter(|s| !s.is_empty()) {
        Some(w) => trf!("{w}（yoke の知識「{t}」）", "{w} (yoke knowledge “{t}”)"),
        None => trf!(
            "「{t}」に関わる作業のときに読む（yoke の知識）",
            "Read when the work involves “{t}” (yoke knowledge)"
        ),
    }
}

/// スキルの SKILL.md。説明は1行にし、YAML の文字列として引用する
pub fn skill_md(name: &str, description: &str, title: &str, body: &str) -> String {
    let one_line: String = description
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let q = serde_json::to_string(one_line.trim()).unwrap_or_else(|_| "\"\"".into());
    format!(
        "---\nname: {name}\ndescription: {q}\n---\n\n# {}\n\n{}\n",
        title.trim(),
        body.trim()
    )
}

/// 使う場面を1行に整える。長すぎれば None（呼び出し側で断る）
pub fn normalize_use_when(s: &str) -> Option<String> {
    let t: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let t = t.trim().to_string();
    (t.chars().count() <= USE_WHEN_MAX).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn layers_are_ordered_and_deduplicated() {
        let auto = s(&[
            ("p1", "project"),
            ("c1", "personal"),
            ("t1", "task"),
            ("c2", "personal"),
        ]);
        let agent = vec!["a1".to_string(), "p1".to_string()];
        let got = combine(&auto, &agent);
        assert_eq!(
            got,
            vec![
                ("c1".into(), Layer::Common),
                ("c2".into(), Layer::Common),
                ("p1".into(), Layer::Project),
                ("t1".into(), Layer::Task),
                ("a1".into(), Layer::Agent),
            ]
        );
        assert_eq!(combine(&[], &agent).len(), 2);
    }

    #[test]
    fn skill_names_are_safe() {
        assert_eq!(
            skill_name("kn_01HABCDEF", "Auth Rules!"),
            "auth-rules-abcdef"
        );
        assert_eq!(skill_name("kn_01HABCDEF", "認証の方式"), "knowledge-abcdef");
        assert_eq!(skill_name("kn_x", "---"), "knowledge-knx");
        let n = skill_name("kn_1", &"a".repeat(80));
        assert!(n.len() <= 48 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    }

    #[test]
    fn skill_md_quotes_a_one_line_description() {
        let md = skill_md("k", "認証を変えるとき\n: 注意", "認証", "本文");
        assert!(md.starts_with(
            "---\nname: k\ndescription: \"認証を変えるとき : 注意\"\n---\n\n# 認証\n\n本文"
        ));
        let parsed = super::super::skill_check::parse_skill_md(&md);
        assert!(parsed.frontmatter_error.is_none());
        assert_eq!(normalize_use_when(" a\nb "), Some("a b".into()));
        assert_eq!(normalize_use_when(&"x".repeat(USE_WHEN_MAX + 1)), None);
        assert!(description("認証", None).contains("認証"));
        assert!(
            description("認証", Some("ログインを変えるとき")).starts_with("ログインを変えるとき")
        );
    }
}
