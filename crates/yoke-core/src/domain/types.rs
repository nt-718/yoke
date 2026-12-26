//! 列挙型と基本型。DBの文字列値・IPCのJSON値と1対1で対応させる。

macro_rules! str_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $s:literal),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
        pub enum $name { $( #[serde(rename = $s)] $variant ),* }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];
            pub fn as_str(&self) -> &'static str { match self { $( Self::$variant => $s ),* } }
            pub fn parse(s: &str) -> Option<Self> { match s { $( $s => Some(Self::$variant), )* _ => None } }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.as_str()) }
        }
    };
}

str_enum!(
    /// 管理対象のCLI。
    Adapter { ClaudeCode => "claude_code", Codex => "codex" }
);

impl Adapter {
    pub fn label(&self) -> &'static str {
        match self {
            Adapter::ClaudeCode => "Claude Code",
            Adapter::Codex => "Codex",
        }
    }
}

str_enum!(
    /// 1回のローカルプロセス起動の状態。
    ProcessState {
        Starting => "starting",
        Running => "running",
        Stopping => "stopping",
        Exited => "exited",
        Failed => "failed",
        Lost => "lost",
    }
);

impl ProcessState {
    pub fn is_live(&self) -> bool {
        matches!(
            self,
            ProcessState::Starting | ProcessState::Running | ProcessState::Stopping
        )
    }
}

str_enum!(
    /// 公式シグナルから得た活動状態。プロセス状態・タスク状態とは別物。
    ActivityState {
        Unknown => "unknown",
        Working => "working",
        AwaitingApproval => "awaiting_approval",
        AwaitingInput => "awaiting_input",
        ResponseFinished => "response_finished",
    }
);

str_enum!(Quality { Reported => "reported", Derived => "derived", Estimated => "estimated", Unknown => "unknown" });

str_enum!(SourceAdapter { ClaudeCode => "claude_code", Codex => "codex", System => "system" });

str_enum!(Channel {
    Host => "host",
    Hook => "hook",
    Statusline => "statusline",
    Otel => "otel",
    AppServer => "app_server",
    Demo => "demo",
});

str_enum!(ScopeKind {
    Run => "run",
    Session => "session",
    Account => "account",
    Project => "project",
    Task => "task",
    Personal => "personal",
});

str_enum!(EventType {
    ProcessStarted => "process.started",
    ProcessExited => "process.exited",
    ActivityChanged => "activity.changed",
    UsageObserved => "usage.observed",
    ContextObserved => "context.observed",
    QuotaObserved => "quota.observed",
    KnowledgeApplied => "knowledge.applied",
    SkillInvoked => "skill.invoked",
});

str_enum!(Metric {
    TokensTotal => "tokens.total",
    TokensInputTotal => "tokens.input_total",
    TokensInputUncached => "tokens.input_uncached",
    TokensOutputTotal => "tokens.output_total",
    TokensCacheRead => "tokens.cache_read",
    TokensCacheWrite => "tokens.cache_write",
    TokensReasoning => "tokens.reasoning",
    CostEstimatedUsd => "cost.estimated_usd",
});

impl Metric {
    pub fn is_tokens(&self) -> bool {
        !matches!(self, Metric::CostEstimatedUsd)
    }
}

str_enum!(UsageMode {
    CounterDelta => "counter_delta",
    CounterCumulative => "counter_cumulative",
    BucketSnapshot => "bucket_snapshot",
});

str_enum!(Coverage {
    CompleteForRun => "complete_for_run",
    SinceAttach => "since_attach",
    NativePeriod => "native_period",
    Unknown => "unknown",
});

str_enum!(AttentionKind { Approval => "approval", Input => "input", Error => "error", Review => "review" });

str_enum!(AttentionState { Open => "open", Resolved => "resolved", Dismissed => "dismissed", Stale => "stale" });

str_enum!(KnowledgeKind { Memory => "memory", Rule => "rule", NativeAutoMemory => "native_auto_memory" });

str_enum!(KnowledgeScope { Personal => "personal", Project => "project", Task => "task" });

str_enum!(SourceKind { Managed => "managed", NativeReference => "native_reference" });

str_enum!(SkillSourceKind { Managed => "managed", NativeReference => "native_reference", Vendor => "vendor" });

str_enum!(VerificationStatus { Draft => "draft", Confirmed => "confirmed", NeedsReview => "needs_review" });

str_enum!(DeploymentState {
    Draft => "draft",
    Prepared => "prepared",
    Deployed => "deployed",
    ReadConfirmed => "read_confirmed",
    Outdated => "outdated",
    Conflict => "conflict",
    Unsupported => "unsupported",
});

str_enum!(
    /// capabilityの値。不明は不明のまま保持する。
    Tri { True => "true", False => "false", Unknown => "unknown" }
);

/// CLI能力の1項目。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    pub value: Tri,
    pub reason: Option<String>,
    pub verified_version: Option<String>,
    pub checked_at: String,
}

impl Capability {
    pub fn new(
        value: Tri,
        reason: impl Into<Option<String>>,
        version: Option<String>,
        checked_at: &str,
    ) -> Self {
        Self {
            value,
            reason: reason.into(),
            verified_version: version,
            checked_at: checked_at.to_string(),
        }
    }
}

/// capability名の一覧（docs/05-cli-adapters.md）。
pub const CAPABILITY_KEYS: &[&str] = &[
    "pty",
    "initialPrompt",
    "resume",
    "activityEvents",
    "sessionTokenUsage",
    "contextUsage",
    "estimatedCost",
    "accountQuota",
    "accountHistory",
    "nativeMemoryRead",
    "nativeSkillRead",
    "nativeSkillDeploy",
];

/// モデル名の指定に使える文字（エイリアス・ID）
pub fn valid_model(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= 80
        && m.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '[' | ']'))
}

pub type Capabilities = std::collections::BTreeMap<String, Capability>;

/// 能力のキー：エージェントに紐づけたスキルを、そのセッションだけに読み込めるか（DEC-20261128-agent-skills-per-session）
pub const SESSION_SKILLS: &str = "sessionSkills";
/// 能力のキー：CLIが自分で読み込む文脈（設定・CLAUDE.md・MCP）を、そのセッションだけ絞れるか（DEC-20261128-agent-only-knowledge）
pub const SESSION_ISOLATION: &str = "sessionIsolation";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_round_trip_with_db_strings() {
        assert_eq!(
            serde_json::to_string(&ActivityState::AwaitingApproval).unwrap(),
            "\"awaiting_approval\""
        );
        assert_eq!(
            Metric::parse("tokens.cache_read"),
            Some(Metric::TokensCacheRead)
        );
        assert!(ProcessState::Stopping.is_live());
        assert!(!ProcessState::Lost.is_live());
    }
}
