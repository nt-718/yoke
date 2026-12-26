//! 正規化イベント（contracts/normalized-event.schema.json）の型と検証。
//! JSON Schemaの不変条件をRustで再現し、schemaVersionが未知のイベントは隔離対象として区別する。

use super::types::*;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use yoke_i18n::{tr, trf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventSource {
    pub adapter: SourceAdapter,
    pub channel: Channel,
    pub stream_id: String,
    pub epoch: String,
    pub sequence: Option<i64>,
}

impl EventSource {
    /// 再送判定に使うsourceの安定キー。epochは含めない（dedupKey側で区別する）。
    pub fn source_key(&self) -> String {
        format!(
            "{}:{}:{}",
            self.adapter.as_str(),
            self.channel.as_str(),
            self.stream_id
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventScope {
    pub kind: ScopeKind,
    pub id: String,
    pub project_id: Option<String>,
    pub task_id: Option<String>,
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsagePayload {
    pub metric: Metric,
    pub mode: UsageMode,
    pub value: Option<f64>,
    pub unit: String,
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_end: Option<String>,
    pub coverage: Coverage,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EventPayload {
    ProcessStarted {
        pid: i64,
        executable_name: String,
        cwd_label: String,
    },
    ProcessExited {
        exit_code: Option<i64>,
        signal: Option<String>,
        expected: bool,
    },
    ActivityChanged {
        state: ActivityState,
        reason: String,
        request_id: Option<String>,
        turn_id: Option<String>,
    },
    Usage(UsagePayload),
    Context {
        used_percentage: Option<f64>,
        window_size: Option<i64>,
        model: Option<String>,
        /// 今の会話が文脈に占めるトークン（任意。DEC-20261205-context-estimate-and-measure）
        used_tokens: Option<i64>,
    },
    Quota {
        window_id: String,
        used_percentage: Option<f64>,
        window_duration_mins: Option<i64>,
        resets_at: Option<String>,
    },
    KnowledgeApplied {
        deployment_id: String,
        artifact_ids: Vec<String>,
        state: DeploymentState,
    },
    SkillInvoked {
        skill_id: String,
        revision: Option<String>,
        native_call_id: Option<String>,
    },
}

/// 検証済みイベント。`raw`は正規化JSON（保存用）。
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedEvent {
    pub event_id: String,
    pub dedup_key: String,
    pub source: EventSource,
    pub scope: EventScope,
    pub event_type: EventType,
    pub observed_at: DateTime<Utc>,
    pub received_at: DateTime<Utc>,
    pub quality: Quality,
    pub payload: EventPayload,
    pub raw: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EventRejection {
    /// 未知のschemaVersion。既存データを書き換えず隔離する。
    UnknownSchemaVersion(Value),
    Invalid(Vec<String>),
}

const ENVELOPE_KEYS: &[&str] = &[
    "schemaVersion",
    "eventId",
    "dedupKey",
    "source",
    "scope",
    "eventType",
    "observedAt",
    "receivedAt",
    "quality",
    "payload",
];

struct Check {
    errors: Vec<String>,
}

impl Check {
    fn fail(&mut self, msg: impl Into<String>) {
        self.errors.push(msg.into());
    }
    fn exact_keys(
        &mut self,
        obj: &Map<String, Value>,
        required: &[&str],
        optional: &[&str],
        ctx: &str,
    ) {
        for k in required {
            if !obj.contains_key(*k) {
                self.fail(trf!(
                    "{ctx}: 必須キー {k} がありません",
                    "{ctx}: required key {k} is missing"
                ));
            }
        }
        for k in obj.keys() {
            if !required.contains(&k.as_str()) && !optional.contains(&k.as_str()) {
                self.fail(trf!("{ctx}: 未定義のキー {k}", "{ctx}: undefined key {k}"));
            }
        }
    }
    fn nonempty_str<'a>(
        &mut self,
        obj: &'a Map<String, Value>,
        key: &str,
        ctx: &str,
    ) -> Option<&'a str> {
        match obj.get(key) {
            Some(Value::String(s)) if !s.is_empty() => Some(s),
            _ => {
                self.fail(trf!(
                    "{ctx}.{key}: 空でない文字列が必要です",
                    "{ctx}.{key}: must be a non-empty string"
                ));
                None
            }
        }
    }
    fn string<'a>(&mut self, obj: &'a Map<String, Value>, key: &str, ctx: &str) -> Option<&'a str> {
        match obj.get(key) {
            Some(Value::String(s)) => Some(s),
            _ => {
                self.fail(trf!(
                    "{ctx}.{key}: 文字列が必要です",
                    "{ctx}.{key}: must be a string"
                ));
                None
            }
        }
    }
    fn nullable_string(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        ctx: &str,
    ) -> Option<String> {
        match obj.get(key) {
            Some(Value::Null) | None => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => {
                self.fail(trf!(
                    "{ctx}.{key}: 文字列またはnullが必要です",
                    "{ctx}.{key}: must be a string or null"
                ));
                None
            }
        }
    }
    fn nullable_int(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        min: i64,
        ctx: &str,
    ) -> Option<i64> {
        match obj.get(key) {
            Some(Value::Null) | None => None,
            Some(v) if v.is_i64() || v.is_u64() => match v.as_i64() {
                Some(n) if n >= min => Some(n),
                _ => {
                    self.fail(trf!(
                        "{ctx}.{key}: {min}以上の整数が必要です",
                        "{ctx}.{key}: must be an integer of at least {min}"
                    ));
                    None
                }
            },
            Some(_) => {
                self.fail(trf!(
                    "{ctx}.{key}: 整数が必要です",
                    "{ctx}.{key}: must be an integer"
                ));
                None
            }
        }
    }
    fn nullable_pct(&mut self, obj: &Map<String, Value>, key: &str, ctx: &str) -> Option<f64> {
        match obj.get(key) {
            Some(Value::Null) | None => None,
            Some(v) => match v.as_f64() {
                Some(n) if (0.0..=100.0).contains(&n) => Some(n),
                _ => {
                    self.fail(trf!(
                        "{ctx}.{key}: 0〜100の数値が必要です",
                        "{ctx}.{key}: must be a number from 0 to 100"
                    ));
                    None
                }
            },
        }
    }
    fn datetime(&mut self, s: Option<&str>, ctx: &str) -> Option<DateTime<Utc>> {
        let s = s?;
        match DateTime::parse_from_rfc3339(s) {
            Ok(d) => Some(d.with_timezone(&Utc)),
            Err(_) => {
                self.fail(trf!(
                    "{ctx}: RFC 3339の日時が必要です",
                    "{ctx}: must be an RFC 3339 date-time"
                ));
                None
            }
        }
    }
    fn nullable_datetime(
        &mut self,
        obj: &Map<String, Value>,
        key: &str,
        ctx: &str,
    ) -> Option<String> {
        let s = self.nullable_string(obj, key, ctx)?;
        self.datetime(Some(&s), &format!("{ctx}.{key}"))?;
        Some(s)
    }
}

fn obj<'a>(v: &'a Value, ctx: &str, c: &mut Check) -> Option<&'a Map<String, Value>> {
    match v.as_object() {
        Some(o) => Some(o),
        None => {
            c.fail(trf!(
                "{ctx}: オブジェクトが必要です",
                "{ctx}: must be an object"
            ));
            None
        }
    }
}

/// 生のJSON値を検証し、型付きイベントへ変換する。
pub fn validate_event(raw: &Value) -> Result<ValidatedEvent, EventRejection> {
    let mut c = Check { errors: vec![] };
    let Some(root) = raw.as_object() else {
        return Err(EventRejection::Invalid(vec![
            tr!(
                "イベントはオブジェクトである必要があります",
                "The event must be an object"
            )
            .into(),
        ]));
    };
    match root.get("schemaVersion") {
        Some(v) if v.as_u64() == Some(1) => {}
        Some(v) if v.is_i64() || v.is_u64() => {
            return Err(EventRejection::UnknownSchemaVersion(raw.clone()));
        }
        _ => c.fail(tr!(
            "schemaVersion: 1 が必要です",
            "schemaVersion: must be 1"
        )),
    }
    c.exact_keys(root, ENVELOPE_KEYS, &[], "event");
    let event_id = c.nonempty_str(root, "eventId", "event").map(str::to_string);
    let dedup_key = c
        .nonempty_str(root, "dedupKey", "event")
        .map(str::to_string);

    // source
    let source = root
        .get("source")
        .and_then(|v| obj(v, "source", &mut c))
        .and_then(|s| {
            c.exact_keys(
                s,
                &["adapter", "channel", "streamId", "epoch", "sequence"],
                &[],
                "source",
            );
            let adapter = s
                .get("adapter")
                .and_then(Value::as_str)
                .and_then(SourceAdapter::parse);
            if adapter.is_none() {
                c.fail(tr!(
                    "source.adapter: 未知の値",
                    "source.adapter: unknown value"
                ));
            }
            let channel = s
                .get("channel")
                .and_then(Value::as_str)
                .and_then(Channel::parse);
            if channel.is_none() {
                c.fail(tr!(
                    "source.channel: 未知の値",
                    "source.channel: unknown value"
                ));
            }
            let stream_id = c.nonempty_str(s, "streamId", "source").map(str::to_string);
            let epoch = c.nonempty_str(s, "epoch", "source").map(str::to_string);
            let sequence = match s.get("sequence") {
                Some(Value::Null) => None,
                Some(v) if v.is_u64() || (v.is_i64() && v.as_i64().unwrap_or(-1) >= 0) => {
                    v.as_i64()
                }
                _ => {
                    c.fail(tr!(
                        "source.sequence: 0以上の整数またはnullが必要です",
                        "source.sequence: must be an integer of at least 0 or null"
                    ));
                    None
                }
            };
            Some(EventSource {
                adapter: adapter?,
                channel: channel?,
                stream_id: stream_id?,
                epoch: epoch?,
                sequence,
            })
        });

    // scope
    let scope = root
        .get("scope")
        .and_then(|v| obj(v, "scope", &mut c))
        .and_then(|s| {
            c.exact_keys(
                s,
                &["kind", "id", "projectId", "taskId", "runId"],
                &[],
                "scope",
            );
            let kind = s
                .get("kind")
                .and_then(Value::as_str)
                .and_then(ScopeKind::parse);
            if kind.is_none() {
                c.fail(tr!("scope.kind: 未知の値", "scope.kind: unknown value"));
            }
            let id = c.nonempty_str(s, "id", "scope").map(str::to_string);
            let project_id = c.nullable_string(s, "projectId", "scope");
            let task_id = c.nullable_string(s, "taskId", "scope");
            let run_id = c.nullable_string(s, "runId", "scope");
            Some(EventScope {
                kind: kind?,
                id: id?,
                project_id,
                task_id,
                run_id,
            })
        });

    let event_type = root
        .get("eventType")
        .and_then(Value::as_str)
        .and_then(EventType::parse);
    if event_type.is_none() {
        c.fail(tr!("eventType: 未知の値", "eventType: unknown value"));
    }
    let observed_at = c.datetime(root.get("observedAt").and_then(Value::as_str), "observedAt");
    if root.get("observedAt").and_then(Value::as_str).is_none() {
        c.fail(tr!(
            "observedAt: 日時文字列が必要です",
            "observedAt: must be a date-time string"
        ));
    }
    let received_at = c.datetime(root.get("receivedAt").and_then(Value::as_str), "receivedAt");
    if root.get("receivedAt").and_then(Value::as_str).is_none() {
        c.fail(tr!(
            "receivedAt: 日時文字列が必要です",
            "receivedAt: must be a date-time string"
        ));
    }
    let quality = root
        .get("quality")
        .and_then(Value::as_str)
        .and_then(Quality::parse);
    if quality.is_none() {
        c.fail(tr!("quality: 未知の値", "quality: unknown value"));
    }

    // scope invariants
    if let Some(sc) = &scope {
        if sc.kind == ScopeKind::Account
            && (sc.project_id.is_some() || sc.task_id.is_some() || sc.run_id.is_some())
        {
            c.fail(tr!(
                "scope: accountのprojectId/taskId/runIdはnullである必要があります",
                "scope: projectId/taskId/runId must be null for account"
            ));
        }
        if sc.kind == ScopeKind::Run && sc.run_id.as_deref() != Some(sc.id.as_str()) {
            c.fail(tr!(
                "scope: runのidとrunIdが一致しません",
                "scope: id and runId don't match for run"
            ));
        }
    }

    let payload = match (
        event_type,
        root.get("payload").and_then(|v| obj(v, "payload", &mut c)),
    ) {
        (Some(et), Some(p)) => parse_payload(et, p, quality, scope.as_ref(), &mut c),
        _ => None,
    };

    if !c.errors.is_empty() {
        return Err(EventRejection::Invalid(c.errors));
    }
    Ok(ValidatedEvent {
        event_id: event_id.unwrap(),
        dedup_key: dedup_key.unwrap(),
        source: source.unwrap(),
        scope: scope.unwrap(),
        event_type: event_type.unwrap(),
        observed_at: observed_at.unwrap(),
        received_at: received_at.unwrap(),
        quality: quality.unwrap(),
        payload: payload.expect("payload parsed when no errors"),
        raw: raw.clone(),
    })
}

fn parse_payload(
    et: EventType,
    p: &Map<String, Value>,
    quality: Option<Quality>,
    scope: Option<&EventScope>,
    c: &mut Check,
) -> Option<EventPayload> {
    let ctx = "payload";
    match et {
        EventType::ProcessStarted => {
            c.exact_keys(p, &["pid", "executableName", "cwdLabel"], &[], ctx);
            let pid = c.nullable_int(p, "pid", 1, ctx);
            if pid.is_none() {
                c.fail(tr!(
                    "payload.pid: 1以上の整数が必要です",
                    "payload.pid: must be an integer of at least 1"
                ));
            }
            let exe = c.string(p, "executableName", ctx)?.to_string();
            let cwd = c.string(p, "cwdLabel", ctx)?.to_string();
            Some(EventPayload::ProcessStarted {
                pid: pid?,
                executable_name: exe,
                cwd_label: cwd,
            })
        }
        EventType::ProcessExited => {
            c.exact_keys(p, &["exitCode", "signal", "expected"], &[], ctx);
            let exit_code = match p.get("exitCode") {
                Some(Value::Null) => None,
                Some(v) if v.is_i64() => v.as_i64(),
                _ => {
                    c.fail(tr!(
                        "payload.exitCode: 整数またはnullが必要です",
                        "payload.exitCode: must be an integer or null"
                    ));
                    None
                }
            };
            let signal = c.nullable_string(p, "signal", ctx);
            let expected = p.get("expected").and_then(Value::as_bool);
            if expected.is_none() {
                c.fail(tr!(
                    "payload.expected: booleanが必要です",
                    "payload.expected: must be a boolean"
                ));
            }
            Some(EventPayload::ProcessExited {
                exit_code,
                signal,
                expected: expected?,
            })
        }
        EventType::ActivityChanged => {
            c.exact_keys(p, &["state", "reason", "requestId", "turnId"], &[], ctx);
            let state = p
                .get("state")
                .and_then(Value::as_str)
                .and_then(ActivityState::parse);
            if state.is_none() {
                c.fail(tr!(
                    "payload.state: 未知の値",
                    "payload.state: unknown value"
                ));
            }
            let reason = c.string(p, "reason", ctx)?.to_string();
            let request_id = c.nullable_string(p, "requestId", ctx);
            let turn_id = c.nullable_string(p, "turnId", ctx);
            Some(EventPayload::ActivityChanged {
                state: state?,
                reason,
                request_id,
                turn_id,
            })
        }
        EventType::UsageObserved => {
            c.exact_keys(
                p,
                &["metric", "mode", "value", "unit", "model", "coverage"],
                &["periodStart", "periodEnd"],
                ctx,
            );
            if let Some(sc) = scope
                && !matches!(
                    sc.kind,
                    ScopeKind::Run | ScopeKind::Session | ScopeKind::Account
                )
            {
                c.fail(tr!(
                    "scope.kind: usageはrun/session/accountのみ",
                    "scope.kind: usage must be run, session, or account"
                ));
            }
            let metric = p
                .get("metric")
                .and_then(Value::as_str)
                .and_then(Metric::parse);
            if metric.is_none() {
                c.fail(tr!(
                    "payload.metric: 未知の値",
                    "payload.metric: unknown value"
                ));
            }
            let mode = p
                .get("mode")
                .and_then(Value::as_str)
                .and_then(UsageMode::parse);
            if mode.is_none() {
                c.fail(tr!("payload.mode: 未知の値", "payload.mode: unknown value"));
            }
            let unit = c.string(p, "unit", ctx).map(str::to_string);
            let coverage = p
                .get("coverage")
                .and_then(Value::as_str)
                .and_then(Coverage::parse);
            if coverage.is_none() {
                c.fail(tr!(
                    "payload.coverage: 未知の値",
                    "payload.coverage: unknown value"
                ));
            }
            let model = c.nullable_string(p, "model", ctx);
            let value_v = p.get("value").cloned().unwrap_or(Value::Null);
            let value = match &value_v {
                Value::Null => None,
                Value::Number(n) => n.as_f64(),
                _ => {
                    c.fail(tr!(
                        "payload.value: 数値またはnullが必要です",
                        "payload.value: must be a number or null"
                    ));
                    None
                }
            };
            if let Some(v) = value
                && v < 0.0
            {
                c.fail(tr!(
                    "payload.value: 0以上が必要です",
                    "payload.value: must be at least 0"
                ));
            }
            if let Some(m) = metric {
                match (m.is_tokens(), unit.as_deref()) {
                    (true, Some("tokens")) => {
                        if !value_v.is_null() && !(value_v.is_u64() || value_v.is_i64()) {
                            c.fail(tr!(
                                "payload.value: tokensは整数が必要です",
                                "payload.value: tokens must be an integer"
                            ));
                        }
                    }
                    (false, Some("USD")) => {}
                    _ => c.fail(tr!(
                        "payload.unit: metricと単位が一致しません",
                        "payload.unit: doesn't match the metric"
                    )),
                }
            }
            match quality {
                Some(Quality::Unknown) if value.is_some() => {
                    c.fail(tr!("payload.value: quality=unknownではnullが必要です", "payload.value: must be null when quality=unknown"))
                }
                Some(q) if q != Quality::Unknown && value.is_none() => c.fail(
                    tr!("payload.value: 報告/導出/推定の値は数値が必要です（不明はquality=unknown）", "payload.value: reported, derived, and estimated values must be numbers (use quality=unknown otherwise)"),
                ),
                _ => {}
            }
            let period_start = c.nullable_datetime(p, "periodStart", ctx);
            let period_end = c.nullable_datetime(p, "periodEnd", ctx);
            if mode == Some(UsageMode::BucketSnapshot) {
                match (&period_start, &period_end) {
                    (Some(s), Some(e)) => {
                        let s = DateTime::parse_from_rfc3339(s).ok();
                        let e = DateTime::parse_from_rfc3339(e).ok();
                        if let (Some(s), Some(e)) = (s, e)
                            && e <= s
                        {
                            c.fail(tr!(
                                "payload.periodEnd: periodStartより後である必要があります",
                                "payload.periodEnd: must be after periodStart"
                            ));
                        }
                    }
                    _ => c.fail(tr!(
                        "payload: bucket_snapshotにはperiodStart/periodEndが必要です",
                        "payload: bucket_snapshot requires periodStart and periodEnd"
                    )),
                }
            }
            Some(EventPayload::Usage(UsagePayload {
                metric: metric?,
                mode: mode?,
                value,
                unit: unit?,
                model,
                period_start,
                period_end,
                coverage: coverage?,
            }))
        }
        EventType::ContextObserved => {
            c.exact_keys(
                p,
                &["usedPercentage", "windowSize", "model"],
                &["usedTokens"],
                ctx,
            );
            let used = c.nullable_pct(p, "usedPercentage", ctx);
            let window = c.nullable_int(p, "windowSize", 0, ctx);
            let model = c.nullable_string(p, "model", ctx);
            let used_tokens = c.nullable_int(p, "usedTokens", 0, ctx);
            Some(EventPayload::Context {
                used_percentage: used,
                window_size: window,
                model,
                used_tokens,
            })
        }
        EventType::QuotaObserved => {
            c.exact_keys(
                p,
                &[
                    "windowId",
                    "usedPercentage",
                    "windowDurationMins",
                    "resetsAt",
                ],
                &[],
                ctx,
            );
            if let Some(sc) = scope
                && sc.kind != ScopeKind::Account
            {
                c.fail(tr!(
                    "scope.kind: quotaはaccountのみ",
                    "scope.kind: quota must be account"
                ));
            }
            let window_id = c.string(p, "windowId", ctx)?.to_string();
            let used = c.nullable_pct(p, "usedPercentage", ctx);
            let dur = c.nullable_int(p, "windowDurationMins", 0, ctx);
            let resets = c.nullable_datetime(p, "resetsAt", ctx);
            Some(EventPayload::Quota {
                window_id,
                used_percentage: used,
                window_duration_mins: dur,
                resets_at: resets,
            })
        }
        EventType::KnowledgeApplied => {
            c.exact_keys(p, &["deploymentId", "artifactIds", "state"], &[], ctx);
            let dep = c.string(p, "deploymentId", ctx)?.to_string();
            let ids: Vec<String> = p
                .get("artifactIds")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            if ids.is_empty() {
                c.fail(tr!(
                    "payload.artifactIds: 1件以上必要です",
                    "payload.artifactIds: at least one is required"
                ));
            }
            let state = p
                .get("state")
                .and_then(Value::as_str)
                .and_then(DeploymentState::parse);
            if state.is_none() || state == Some(DeploymentState::Draft) {
                c.fail(tr!(
                    "payload.state: 未知の値",
                    "payload.state: unknown value"
                ));
            }
            Some(EventPayload::KnowledgeApplied {
                deployment_id: dep,
                artifact_ids: ids,
                state: state?,
            })
        }
        EventType::SkillInvoked => {
            c.exact_keys(p, &["skillId", "revision", "nativeCallId"], &[], ctx);
            let skill_id = c.string(p, "skillId", ctx)?.to_string();
            let revision = c.nullable_string(p, "revision", ctx);
            let native = c.nullable_string(p, "nativeCallId", ctx);
            Some(EventPayload::SkillInvoked {
                skill_id,
                revision,
                native_call_id: native,
            })
        }
    }
}

/// イベントのJSONを組み立てるビルダー（アダプタの正規化で使用）。
pub struct EventBuilder {
    pub source: EventSource,
    pub scope: EventScope,
}

impl EventBuilder {
    pub fn build(
        &self,
        event_id: &str,
        dedup_key: &str,
        event_type: EventType,
        observed_at: &DateTime<Utc>,
        received_at: &DateTime<Utc>,
        quality: Quality,
        payload: Value,
    ) -> Value {
        serde_json::json!({
            "schemaVersion": 1,
            "eventId": event_id,
            "dedupKey": dedup_key,
            "source": self.source,
            "scope": self.scope,
            "eventType": event_type.as_str(),
            "observedAt": rfc3339(observed_at),
            "receivedAt": rfc3339(received_at),
            "quality": quality.as_str(),
            "payload": payload,
        })
    }
}

/// UTCのRFC 3339（ミリ秒、Z）。保存・比較用の正規形。
pub fn rfc3339(t: &DateTime<Utc>) -> String {
    t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_rows() -> Vec<Value> {
        let text = include_str!("../../../../examples/events.jsonl");
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn all_fixture_events_are_valid() {
        let rows = fixture_rows();
        assert_eq!(rows.len(), 10);
        for r in &rows {
            validate_event(r).unwrap_or_else(|e| panic!("{:?} {:?}", r["eventId"], e));
        }
    }

    #[test]
    fn rejects_the_six_invalid_variants_from_the_package_validator() {
        let rows = fixture_rows();
        let mut invalid = vec![];
        let mut negative = rows[0].clone();
        negative["payload"]["value"] = serde_json::json!(-1);
        invalid.push(negative);
        let mut fractional = rows[0].clone();
        fractional["payload"]["value"] = serde_json::json!(0.5);
        invalid.push(fractional);
        let mut unknown_numeric = rows[0].clone();
        unknown_numeric["quality"] = serde_json::json!("unknown");
        invalid.push(unknown_numeric);
        let mut attributed_account = rows[6].clone();
        attributed_account["scope"]["projectId"] = serde_json::json!("project-example");
        invalid.push(attributed_account);
        let mut invalid_quota_scope = rows[5].clone();
        invalid_quota_scope["scope"] = rows[0]["scope"].clone();
        invalid.push(invalid_quota_scope);
        let mut wrong_unit = rows[0].clone();
        wrong_unit["payload"]["unit"] = serde_json::json!("USD");
        invalid.push(wrong_unit);
        for row in invalid {
            assert!(
                matches!(validate_event(&row), Err(EventRejection::Invalid(_))),
                "accepted: {row}"
            );
        }
    }

    #[test]
    fn unknown_value_must_be_null_and_null_needs_unknown_quality() {
        let rows = fixture_rows();
        let mut ok_unknown = rows[0].clone();
        ok_unknown["quality"] = serde_json::json!("unknown");
        ok_unknown["payload"]["value"] = Value::Null;
        assert!(validate_event(&ok_unknown).is_ok());
        let mut null_reported = rows[0].clone();
        null_reported["payload"]["value"] = Value::Null;
        assert!(validate_event(&null_reported).is_err());
    }

    #[test]
    fn unknown_schema_version_is_quarantined_not_invalid() {
        let mut row = fixture_rows()[0].clone();
        row["schemaVersion"] = serde_json::json!(2);
        assert!(matches!(
            validate_event(&row),
            Err(EventRejection::UnknownSchemaVersion(_))
        ));
    }

    #[test]
    fn bucket_requires_period_and_extra_keys_rejected() {
        let rows = fixture_rows();
        let mut b = rows[6].clone();
        b["payload"].as_object_mut().unwrap().remove("periodEnd");
        assert!(validate_event(&b).is_err());
        let mut extra = rows[0].clone();
        extra["payload"]["foo"] = serde_json::json!(1);
        assert!(validate_event(&extra).is_err());
        let mut run_mismatch = rows[0].clone();
        run_mismatch["scope"]["runId"] = serde_json::json!("other");
        assert!(validate_event(&run_mismatch).is_err());
    }
}
