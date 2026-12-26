//! スキルがCLIから「実際に使える状態か」の判定（純粋関数。ファイル・DBに触れない）。
//!
//! 「CLIの設定で無効化されていない（有効）」だけでは使えるとは限らない。yoke管理の原本は
//! CLIのスキルのフォルダに無いため、配置するまでCLIからは見えない。そこで
//! 未配置 → 配置済み → 読み込み確認済み を分け、無効化と配置の問題は別の状態で示す（DEC-20261126-skill-usage-state）。

use serde::Serialize;
use yoke_i18n::{tr, trf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    /// CLIのスキルのフォルダに無い。このCLIからは使えない
    NotDeployed,
    /// CLIのスキルのフォルダにある（配置コピー、またはCLIの場所にある原本）。新しいセッションから読み込まれる
    Deployed,
    /// CLIの公式イベントで呼出を確認した
    ReadConfirmed,
    /// CLIのスキルのフォルダにあるが、CLIの設定で無効化されている
    Disabled,
    /// 配置コピーが外部で変更・削除されていて、使える配置が無い
    NeedsAttention,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NextAction {
    Deploy,
    Enable,
    Redeploy,
}

#[derive(Debug, Clone, Default)]
pub struct AvailabilityInput {
    /// 原本がこのCLIのスキルのフォルダにある（ネイティブ・提供元のスキル）
    pub source_in_cli_dir: bool,
    /// yokeが配置したコピーのうち、内容が配置時と一致しているもの
    pub deployed_copies: usize,
    /// 外部で変更・削除された配置コピー
    pub broken_copies: usize,
    /// このCLIで呼出を確認した回数（公式イベント由来のみ）
    pub invocations: usize,
    /// CLIの設定での有効状態。Some(false)=無効、None=設定なし（既定）
    pub enabled: Option<bool>,
    /// このCLIで呼出を観測できるか（Claude Codeはhooks、CodexはV1では不可）
    pub invocation_observable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityView {
    pub state: Availability,
    pub label: &'static str,
    pub detail: String,
    pub next: Option<NextAction>,
}

pub fn judge(i: &AvailabilityInput) -> AvailabilityView {
    let reachable = i.source_in_cli_dir || i.deployed_copies > 0;
    if !reachable {
        if i.broken_copies > 0 {
            return AvailabilityView {
                state: Availability::NeedsAttention,
                label: tr!("配置に問題", "Deployment issue"),
                detail:
                    tr!("配置したコピーが外部で変更・削除されています。配置タブで状態を確認してください", "The deployed copy was changed or deleted externally. Check its status on the Deployment tab")
                        .into(),
                next: Some(NextAction::Redeploy),
            };
        }
        return AvailabilityView {
            state: Availability::NotDeployed,
            label: tr!("未配置", "Not deployed"),
            detail: tr!(
                "このCLIのスキルのフォルダにありません。配置するまで、このCLIからは使えません",
                "Not in this CLI's skills folder. Unavailable to this CLI until deployed"
            )
            .into(),
            next: Some(NextAction::Deploy),
        };
    }
    if i.enabled == Some(false) {
        return AvailabilityView {
            state: Availability::Disabled,
            label: tr!("無効", "Disabled"),
            detail: tr!("CLIのスキルのフォルダにありますが、CLIの設定で無効化されています（スキル本体は残っています）", "In the CLI's skills folder but disabled in its settings (the skill itself remains)").into(),
            next: Some(NextAction::Enable),
        };
    }
    let mut detail = if i.invocations > 0 {
        trf!(
            "CLIの公式イベントで呼出を{}回確認しました",
            "Calls confirmed by the CLI's official events: {}",
            i.invocations
        )
    } else if i.invocation_observable {
        tr!("CLIのスキルのフォルダにあります。新しいセッションから読み込まれます（呼出はまだ確認していません）", "In the CLI's skills folder. Loaded by new sessions (no calls confirmed yet)").into()
    } else {
        tr!("CLIのスキルのフォルダにあります。新しいセッションから読み込まれます（このCLIでは呼出を観測できません）", "In the CLI's skills folder. Loaded by new sessions (calls can't be observed with this CLI)").into()
    };
    if i.broken_copies > 0 {
        detail.push_str(tr!(
            "。一部の配置コピーが外部で変更・削除されています",
            ". Some deployed copies were changed or deleted externally"
        ));
    }
    if i.invocations > 0 {
        AvailabilityView {
            state: Availability::ReadConfirmed,
            label: tr!("読み込み確認済み", "Load confirmed"),
            detail,
            next: None,
        }
    } else {
        AvailabilityView {
            state: Availability::Deployed,
            label: tr!("配置済み", "Deployed"),
            detail,
            next: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> AvailabilityInput {
        AvailabilityInput {
            invocation_observable: true,
            ..Default::default()
        }
    }

    #[test]
    fn managed_skill_without_deployment_is_not_usable_even_if_not_disabled() {
        // 作成直後のyoke管理スキル：CLI設定は既定（有効）でも、CLIからは見えない
        let v = judge(&base());
        assert_eq!(v.state, Availability::NotDeployed);
        assert_eq!(v.next, Some(NextAction::Deploy));
    }

    #[test]
    fn deployed_then_confirmed_by_invocation() {
        let v = judge(&AvailabilityInput {
            deployed_copies: 1,
            ..base()
        });
        assert_eq!(v.state, Availability::Deployed);
        assert_eq!(v.next, None);
        let v = judge(&AvailabilityInput {
            deployed_copies: 1,
            invocations: 2,
            ..base()
        });
        assert_eq!(v.state, Availability::ReadConfirmed);
        assert!(v.detail.contains("2回"));
    }

    #[test]
    fn native_skill_in_cli_dir_is_deployed_without_copy() {
        let v = judge(&AvailabilityInput {
            source_in_cli_dir: true,
            invocation_observable: false,
            ..base()
        });
        assert_eq!(v.state, Availability::Deployed);
        assert!(v.detail.contains("観測できません"));
    }

    #[test]
    fn disabled_overrides_deployed_but_not_undeployed() {
        let v = judge(&AvailabilityInput {
            deployed_copies: 1,
            invocations: 3,
            enabled: Some(false),
            ..base()
        });
        assert_eq!(v.state, Availability::Disabled);
        assert_eq!(v.next, Some(NextAction::Enable));
        // 配置されていなければ、無効化より「未配置」を先に示す（有効にしても使えないため）
        let v = judge(&AvailabilityInput {
            enabled: Some(false),
            ..base()
        });
        assert_eq!(v.state, Availability::NotDeployed);
    }

    #[test]
    fn past_invocations_do_not_hide_removed_deployment() {
        // 以前の呼出記録があっても、現在どこにも無ければ未配置
        let v = judge(&AvailabilityInput {
            invocations: 5,
            ..base()
        });
        assert_eq!(v.state, Availability::NotDeployed);
    }

    #[test]
    fn broken_copy_only_needs_attention() {
        let v = judge(&AvailabilityInput {
            broken_copies: 1,
            ..base()
        });
        assert_eq!(v.state, Availability::NeedsAttention);
        assert_eq!(v.next, Some(NextAction::Redeploy));
        let v = judge(&AvailabilityInput {
            deployed_copies: 1,
            broken_copies: 1,
            ..base()
        });
        assert_eq!(v.state, Availability::Deployed);
        assert!(v.detail.contains("一部の配置コピー"));
    }
}
