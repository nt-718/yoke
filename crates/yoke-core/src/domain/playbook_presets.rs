//! 最初から入れておくプレイブック（DEC-20261219-default-playbooks）。純粋関数。
//!
//! - 段の切り方は AI-DLC（awslabs/aidlc-workflows、MIT-0）の作業の型を、手元の開発向けに軽くしたもの。
//! - 文は計画（DEC-20261212-live-work-plan）に入って AI にも渡る。1行ずつ Next に並ぶので、段の番号では参照しない。
//! - `id` は保存先の行を見分ける固定の値。変えると、同じものがもう1つ入る。

use super::playbook::{Draft, Step};
use yoke_i18n::tr;

pub struct Preset {
    pub id: &'static str,
    pub draft: Draft,
}

fn preset(
    id: &'static str,
    name: &str,
    use_when: &str,
    steps: &[(&str, &str)],
    done_when: &str,
) -> Preset {
    Preset {
        id,
        draft: Draft {
            name: name.into(),
            use_when: use_when.into(),
            steps: steps
                .iter()
                .enumerate()
                .map(|(i, (text, done))| Step {
                    id: format!("s{}", i + 1),
                    text: (*text).into(),
                    skill_id: None,
                    done_when: (*done).into(),
                    ..Default::default()
                })
                .collect(),
            done_when: done_when.into(),
            ..Default::default()
        },
    }
}

/// 今の言語の文で返す
pub fn presets() -> Vec<Preset> {
    let checks = tr!(
        "プロジェクトの検査を通す",
        "Run the project's checks and make them pass"
    );
    let checks_done = tr!(
        "テスト・lint など、プロジェクトの検査が通る",
        "The project's checks (tests, lint, and so on) pass"
    );
    vec![
        preset(
            "pbk_default_bugfix",
            tr!("バグ修正", "Bug fix"),
            tr!("不具合を直すとき", "When fixing a bug"),
            &[
                (
                    tr!(
                        "不具合の起きる箇所を読み、原因の見当をつける",
                        "Read the code where the bug occurs and find the likely cause"
                    ),
                    tr!(
                        "原因の候補と、根拠のファイル・行を計画に書いた",
                        "The plan lists likely causes with the files and lines that support them"
                    ),
                ),
                (
                    tr!(
                        "直ったと言える条件を書く",
                        "Write down what counts as fixed"
                    ),
                    tr!(
                        "期待する振る舞いと、変えてはいけない振る舞いを計画に書いた",
                        "The plan states the expected behavior and the behavior that must not change"
                    ),
                ),
                (
                    tr!(
                        "不具合を再現するテストを書く",
                        "Write a test that reproduces the bug"
                    ),
                    tr!(
                        "修正前に失敗するテストがある",
                        "There is a test that fails before the fix"
                    ),
                ),
                (
                    tr!("原因を直す", "Fix the cause"),
                    tr!("再現するテストが通る", "The reproducing test passes"),
                ),
                (checks, checks_done),
            ],
            tr!(
                "不具合が再現しなくなり、再現するテストを含む検査が通る。原因と直したことを人に伝えた",
                "The bug no longer occurs, the checks pass including the reproducing test, and the cause and the fix have been reported"
            ),
        ),
        preset(
            "pbk_default_feature",
            tr!("機能の追加", "New feature"),
            tr!(
                "設計が要る新しい機能を作るとき",
                "When building a new feature that needs design"
            ),
            &[
                (
                    tr!("要件を書く", "Write the requirements"),
                    tr!(
                        "誰が何をできるようになるか、受け入れ条件、範囲外を計画に書いた",
                        "The plan states who can do what, the acceptance criteria, and what is out of scope"
                    ),
                ),
                (
                    tr!("設計する", "Design it"),
                    tr!(
                        "変えるモジュール・データ・画面と、選ばなかった案を計画に書いた",
                        "The plan lists the modules, data, and screens to change, and the options not chosen"
                    ),
                ),
                (
                    tr!("作業を分ける", "Split the work"),
                    tr!(
                        "1つずつ確かめられる大きさに分け、計画の Next に順番に書いた",
                        "The plan's Next lists, in order, pieces small enough to verify one at a time"
                    ),
                ),
                (
                    tr!(
                        "分けたものごとに実装とテストをする",
                        "Implement and test each piece"
                    ),
                    tr!("それぞれのテストが通る", "The tests for each piece pass"),
                ),
                (checks, checks_done),
                (
                    tr!("差分を見直す", "Review the diff"),
                    tr!(
                        "差分を受け入れ条件と照らし、残った課題を計画に書いた",
                        "The diff has been compared with the acceptance criteria and remaining issues are in the plan"
                    ),
                ),
            ],
            tr!(
                "受け入れ条件をすべて満たし、検査が通る。残った課題を人に伝えた",
                "All acceptance criteria are met, the checks pass, and remaining issues have been reported"
            ),
        ),
        preset(
            "pbk_default_small_change",
            tr!("小さな変更", "Small change"),
            tr!(
                "やることがはっきりした小さな追加・変更をするとき",
                "When making a small, well-defined addition or change"
            ),
            &[
                (
                    tr!("受け入れ条件を書く", "Write the acceptance criteria"),
                    tr!(
                        "やること・やらないこと・受け入れ条件を計画に書いた",
                        "The plan states what to do, what not to do, and the acceptance criteria"
                    ),
                ),
                (
                    tr!("実装する", "Implement it"),
                    tr!("受け入れ条件を満たす", "The acceptance criteria are met"),
                ),
                (
                    tr!(
                        "テストを書き、プロジェクトの検査を通す",
                        "Write tests and make the project's checks pass"
                    ),
                    tr!(
                        "受け入れ条件を確かめるテストがあり、検査が通る",
                        "Tests cover the acceptance criteria and the checks pass"
                    ),
                ),
            ],
            tr!(
                "受け入れ条件をすべて満たし、検査が通る",
                "All acceptance criteria are met and the checks pass"
            ),
        ),
        preset(
            "pbk_default_refactor",
            tr!("リファクタリング", "Refactoring"),
            tr!(
                "振る舞いを変えずにコードを整理するとき",
                "When cleaning up code without changing its behavior"
            ),
            &[
                (
                    tr!(
                        "対象のコードと呼び出し元を読む",
                        "Read the target code and its callers"
                    ),
                    tr!(
                        "変更の範囲（ファイル）を計画に書いた",
                        "The plan lists the files in scope"
                    ),
                ),
                (
                    tr!(
                        "変えない振る舞いを書き出す",
                        "List the behavior that must not change"
                    ),
                    tr!(
                        "守る振る舞いと、それを確かめるテストを計画に挙げた（足りないテストは足した）",
                        "The plan lists the behavior to keep and the tests that check it (missing tests have been added)"
                    ),
                ),
                (
                    tr!("変え方を決める", "Decide how to change it"),
                    tr!(
                        "方針と段取りを計画に書いた",
                        "The approach and its stages are in the plan"
                    ),
                ),
                (
                    tr!("段取りごとに変える", "Make the change stage by stage"),
                    tr!(
                        "段取りごとにテストが通る",
                        "The tests pass after each stage"
                    ),
                ),
                (checks, checks_done),
            ],
            tr!(
                "振る舞いが変わらず、検査が通る",
                "Behavior is unchanged and the checks pass"
            ),
        ),
        preset(
            "pbk_default_security_fix",
            tr!("セキュリティ修正", "Security fix"),
            tr!("脆弱性に対応するとき", "When addressing a vulnerability"),
            &[
                (
                    tr!(
                        "脆弱性と影響範囲を調べる",
                        "Investigate the vulnerability and what it affects"
                    ),
                    tr!(
                        "影響するバージョン・ファイル・入力の経路を計画に書いた",
                        "The plan lists the affected versions, files, and input paths"
                    ),
                ),
                (
                    tr!(
                        "直す方針と、防げたと言える条件を書く",
                        "Write the approach and what counts as protected"
                    ),
                    tr!(
                        "方針・条件・互換性への影響を計画に書いた",
                        "The plan states the approach, the conditions, and the effect on compatibility"
                    ),
                ),
                (
                    tr!(
                        "不正な入力を再現するテストを書く",
                        "Write a test that reproduces the malicious input"
                    ),
                    tr!(
                        "修正前に失敗するテストがある",
                        "There is a test that fails before the fix"
                    ),
                ),
                (
                    tr!("脆弱性を直す", "Fix the vulnerability"),
                    tr!("再現するテストが通る", "The reproducing test passes"),
                ),
                (
                    tr!(
                        "同じ問題のある箇所をほかに探す",
                        "Look for the same problem elsewhere"
                    ),
                    tr!(
                        "調べた範囲と結果を計画に書き、見つけた箇所を直した",
                        "The plan records what was searched and the result, and any other places found are fixed"
                    ),
                ),
                (checks, checks_done),
            ],
            tr!(
                "再現するテストを含む検査が通り、影響範囲と対応を人に伝えた",
                "The checks pass including the reproducing test, and the impact and the fix have been reported"
            ),
        ),
        preset(
            "pbk_default_prototype",
            tr!("試作", "Prototype"),
            tr!(
                "できるかどうかを確かめるとき",
                "When finding out whether something is feasible"
            ),
            &[
                (
                    tr!(
                        "確かめたいことと、成否の基準を書く",
                        "Write what to find out and how to judge success"
                    ),
                    tr!(
                        "確かめたいことと基準を計画に書いた",
                        "The question and the criteria are in the plan"
                    ),
                ),
                (
                    tr!(
                        "最小の実装で試す",
                        "Try it with the smallest implementation"
                    ),
                    tr!(
                        "基準に照らして成否を判定できる",
                        "Success or failure can be judged against the criteria"
                    ),
                ),
                (
                    tr!("結果をまとめる", "Summarize the result"),
                    tr!(
                        "分かったこと・分からなかったこと・本実装へ進むかの提案を書いた",
                        "What was learned, what remains unknown, and whether to proceed to a full implementation are written down"
                    ),
                ),
            ],
            tr!(
                "成否の基準に答えが出て、結果を人に伝えた",
                "The success criteria have an answer and the result has been reported"
            ),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::playbook::validate;
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn presets_pass_validation_in_both_languages() {
        for lang in [yoke_i18n::Lang::Ja, yoke_i18n::Lang::En] {
            yoke_i18n::with_lang(lang, || {
                let all = presets();
                assert_eq!(all.len(), 6);
                let ids: HashSet<_> = all.iter().map(|p| p.id).collect();
                let names: HashSet<_> = all.iter().map(|p| p.draft.name.as_str()).collect();
                assert_eq!((ids.len(), names.len()), (6, 6), "IDと名前は重ならない");
                for p in &all {
                    let d = &p.draft;
                    // 画面から保存するときと同じ検証を通り、整形でも変わらない
                    let v = json!({
                        "name": d.name, "useWhen": d.use_when, "request": d.request,
                        "steps": d.steps, "doneWhen": d.done_when,
                    });
                    assert_eq!(&validate(&v).unwrap(), d, "{}", p.id);
                    assert!(d.steps.iter().all(|s| !s.done_when.is_empty()), "{}", p.id);
                }
            });
        }
    }
}
