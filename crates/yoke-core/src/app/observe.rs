//! 観測パイプライン：schema検証→出典/run対応の検証→冪等保存→系列更新→投影更新（1トランザクション）→UI通知。

use super::Core;
use crate::adapters::{claude, otlp};
use crate::domain::activity::{self, RunActivity, Signal};
use crate::domain::event::{
    EventBuilder, EventPayload, EventRejection, EventScope, EventSource, ValidatedEvent, rfc3339,
    validate_event,
};
use crate::domain::period;
use crate::domain::quota;
use crate::domain::types::*;
use crate::domain::usage::{self, Observation, SeriesKey, SeriesState, UsageDecision};
use crate::error::{AppError, Result};
use crate::util::{new_id, now, now_str, parse_ts, ts};
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};
use yoke_i18n::{tr, trf};

#[derive(Debug, Clone, PartialEq)]
pub enum IngestOutcome {
    Stored,
    Duplicate,
    BeforeWatermark,
}

#[derive(Debug, Clone)]
pub(crate) struct RunCtx {
    pub session_id: String,
    pub task_id: String,
    pub project_id: String,
    pub adapter: Adapter,
    pub process_state: ProcessState,
    pub account_id: Option<String>,
    pub task_title: String,
}

/// 契約に合うイベントだけを保存する。
pub(crate) fn store_if_valid(
    tx: &rusqlite::Transaction,
    ev: &Value,
    tz: chrono_tz::Tz,
) -> Result<()> {
    if let Ok(v) = validate_event(ev) {
        ingest_validated(tx, &v, tz)?;
    }
    Ok(())
}

impl Core {
    pub(crate) fn run_ctx(&self, run_id: &str) -> Result<RunCtx> {
        self.db.with(|c| {
            c.query_row(
                "SELECT r.session_id, s.task_id, t.project_id, r.adapter, r.process_state, s.account_id, t.title
                 FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id WHERE r.id=?1",
                [run_id],
                |r| {
                    Ok(RunCtx {
                        session_id: r.get(0)?,
                        task_id: r.get(1)?,
                        project_id: r.get(2)?,
                        adapter: Adapter::parse(&r.get::<_, String>(3)?).unwrap_or(Adapter::ClaudeCode),
                        process_state: ProcessState::parse(&r.get::<_, String>(4)?).unwrap_or(ProcessState::Lost),
                        account_id: r.get(5)?,
                        task_title: r.get(6)?,
                    })
                },
            )
            .map_err(|_| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))
        })
    }

    fn run_builder(
        &self,
        ctx: &RunCtx,
        run_id: &str,
        channel: Channel,
        stream: &str,
        epoch: &str,
        seq: Option<i64>,
    ) -> EventBuilder {
        EventBuilder {
            source: EventSource {
                adapter: match ctx.adapter {
                    Adapter::ClaudeCode => SourceAdapter::ClaudeCode,
                    Adapter::Codex => SourceAdapter::Codex,
                },
                channel,
                stream_id: stream.into(),
                epoch: epoch.into(),
                sequence: seq,
            },
            scope: EventScope {
                kind: ScopeKind::Run,
                id: run_id.into(),
                project_id: Some(ctx.project_id.clone()),
                task_id: Some(ctx.task_id.clone()),
                run_id: Some(run_id.into()),
            },
        }
    }

    /// 生の正規化イベントを検証して保存する。未知の版・不正なものは隔離して診断に出す。
    pub fn ingest_value(&self, raw: &Value, quota_label: Option<&str>) -> Result<IngestOutcome> {
        let ev = match validate_event(raw) {
            Ok(ev) => ev,
            Err(EventRejection::UnknownSchemaVersion(_)) => {
                self.quarantine(tr!("未知のschemaVersion", "unknown schemaVersion"), raw);
                return Err(AppError::validation(tr!(
                    "未知のschemaVersionのイベントを隔離しました",
                    "Quarantined an event with an unknown schemaVersion"
                )));
            }
            Err(EventRejection::Invalid(errs)) => {
                self.quarantine(&errs.join("; "), raw);
                return Err(AppError::validation(trf!(
                    "イベントが契約に適合しません: {}",
                    "The event doesn't match the contract: {}",
                    errs.first().cloned().unwrap_or_default()
                )));
            }
        };
        let tz = self.timezone();
        let out = self.db.tx(|tx| ingest_validated(tx, &ev, tz))?;
        if out == IngestOutcome::Stored
            && let EventPayload::Quota { .. } = &ev.payload
        {
            self.check_quota_thresholds(&ev.scope.id, quota_label);
        }
        Ok(out)
    }

    fn quarantine(&self, reason: &str, raw: &Value) {
        let excerpt = crate::util::truncate(&raw.to_string(), 2000);
        let run = raw
            .pointer("/scope/runId")
            .and_then(Value::as_str)
            .map(str::to_string);
        let ch = raw
            .pointer("/source/channel")
            .and_then(Value::as_str)
            .map(str::to_string);
        let _ = self.db.with(|c| {
            c.execute(
                "INSERT INTO quarantined_events(id, reason, channel, run_id, raw_excerpt, received_at) VALUES(?1,?2,?3,?4,?5,?6)",
                params![new_id("q"), crate::util::truncate(reason, 500), ch, run, excerpt, now_str()],
            )?;
            Ok(())
        });
        self.emit("diagnostics", None);
    }

    // ---- hooks ----

    pub(crate) fn hook_event_builder(&self, ctx: &RunCtx, run_id: &str) -> EventBuilder {
        self.run_builder(ctx, run_id, Channel::Hook, run_id, run_id, None)
    }

    pub(crate) fn ingest_hook(&self, run_id: &str, seq: Option<i64>, body: &Value) -> Result<()> {
        self.ingest_hook_request(run_id, seq, body).map(|_| ())
    }

    /// hookを取り込む。PermissionRequestなら、承認のIDを返す。
    pub(crate) fn ingest_hook_request(
        &self,
        run_id: &str,
        seq: Option<i64>,
        body: &Value,
    ) -> Result<Option<String>> {
        let ctx = self.run_ctx(run_id)?;
        if ctx.adapter != Adapter::ClaudeCode {
            return Err(AppError::validation(tr!(
                "このセッションはhooks連携の対象ではありません",
                "This session doesn't use hooks integration"
            )));
        }
        let obs = claude::parse_hook(body);
        if obs.event.is_empty() {
            return Err(AppError::validation(tr!(
                "hook_event_nameがありません",
                "hook_event_name is missing"
            )));
        }
        if let Some(sid) = &obs.native_session_id
            && !sid.is_empty()
            && sid.len() < 200
        {
            self.db.with(|c| {
                    c.execute(
                        "UPDATE sessions SET native_session_id=?2 WHERE id=?1 AND (native_session_id IS NULL OR native_session_id<>?2)",
                        params![ctx.session_id, sid],
                    )?;
                    Ok(())
                })?;
        }
        let now_t = now();
        let mut opened_for_notify = vec![];
        let finished: bool;
        let permission: Option<String>;
        let closed: Vec<String>;
        {
            let mut map = self.activity.lock();
            let st = map
                .entry(run_id.to_string())
                .or_insert_with(|| self.load_activity(run_id, ctx.process_state));
            let fx = activity::reduce(
                st,
                Signal::Hook {
                    seq,
                    prompt_id: obs.prompt_id.clone(),
                    kind: obs.kind.clone(),
                },
            );
            if fx.ignored_as_stale {
                return Ok(None);
            }
            permission = fx.permission_request_id.clone();
            closed = fx.closed.iter().map(|(id, _)| id.clone()).collect();
            finished = matches!(
                fx.activity_changed,
                Some((ActivityState::ResponseFinished, _))
            );
            let effective = activity::effective_activity(st);
            let snapshot = serde_json::to_string(&*st)?;
            let reason = st.reason.clone();
            let tz = self.timezone();
            let builder = self.run_builder(&ctx, run_id, Channel::Hook, run_id, run_id, seq);
            self.db.tx(|tx| {
                tx.execute(
                    "UPDATE runs SET activity_state=?2, activity_reason=?3, activity_source='hook', activity_updated_at=?4, activity_json=?5 WHERE id=?1",
                    params![run_id, effective.as_str(), reason, ts(&now_t), snapshot],
                )?;
                for a in &fx.opened {
                    tx.execute(
                        "INSERT INTO attention_requests(id, run_id, native_request_id, kind, state, summary, turn_id, weak, created_at)
                         VALUES(?1,?2,?3,?4,'open',?5,?6,?7,?8)
                         ON CONFLICT(run_id, native_request_id) DO UPDATE SET state='open', summary=excluded.summary, resolved_at=NULL, dismissed_at=NULL",
                        params![new_id("att"), run_id, a.request_id, a.kind.as_str(), a.summary, a.turn_id, a.weak, ts(&now_t)],
                    )?;
                    opened_for_notify.push(a.clone());
                }
                for (rid, state) in &fx.closed {
                    tx.execute(
                        "UPDATE attention_requests SET state=?3, resolved_at=?4 WHERE run_id=?1 AND native_request_id=?2 AND state IN ('open','dismissed')",
                        params![run_id, rid, state.as_str(), ts(&now_t)],
                    )?;
                }
                if let Some((state, reason)) = &fx.activity_changed {
                    let ev = builder.build(
                        &new_id("evt"),
                        &format!("hook:{run_id}:{}:{}", seq.map(|s| s.to_string()).unwrap_or_else(|| now_t.timestamp_nanos_opt().unwrap_or(0).to_string()), obs.event),
                        EventType::ActivityChanged,
                        &now_t,
                        &now_t,
                        Quality::Reported,
                        json!({ "state": state.as_str(), "reason": reason, "requestId": fx.opened.first().map(|a| a.request_id.clone()), "turnId": obs.prompt_id }),
                    );
                    if let Ok(v) = validate_event(&ev) {
                        ingest_validated(tx, &v, tz)?;
                    }
                }
                Ok(())
            })?;
        }
        if !closed.is_empty() {
            self.permission_release(run_id, &closed);
        }
        if let Some((name, call_id)) = &obs.skill_call {
            let _ = self.record_skill_invocation(run_id, name, call_id.as_deref(), "hook:Skill");
        }
        if !obs.instruction_paths.is_empty() {
            let _ = self.confirm_instruction_reads(run_id, &obs.instruction_paths);
        }
        if let Some(l) = &obs.instruction_load {
            let _ = self.record_instruction_load(run_id, l);
        }
        // 圧縮の回数（DEC-20261205-context-estimate-and-measure）。圧縮の後の SessionStart は source=compact
        if let activity::HookKind::SessionStart { source } = &obs.kind
            && source.as_deref() == Some("compact")
        {
            self.db.with(|c| {
                c.execute(
                    "UPDATE runs SET ctx_compactions=ctx_compactions+1 WHERE id=?1",
                    [run_id],
                )?;
                Ok(())
            })?;
        }
        self.confirm_capability(run_id, "activityEvents", "hooks");
        for a in opened_for_notify {
            let (key, title) = match a.kind {
                AttentionKind::Approval => ("notifyApproval", tr!("承認待ち", "Needs approval")),
                AttentionKind::Input => ("notifyInput", tr!("入力待ち", "Needs input")),
                _ => ("notifyError", tr!("エラー", "Error")),
            };
            self.os_notify_if(
                key,
                &format!("{title}: {}", ctx.task_title),
                &a.summary,
                Some(run_id),
            );
            if matches!(a.kind, AttentionKind::Approval | AttentionKind::Input) {
                self.push_when_waiting(run_id);
            }
        }
        self.note_permission_mode(run_id, obs.permission_mode.as_deref());
        // 計画の承認でモードが変わった（会話ログにはモードの行が書かれない。DEC-20261202-plan-approval-in-chat）
        if obs.event == "PostToolUse" && obs.tool_name.as_deref() == Some("ExitPlanMode") {
            self.note_plan_exit_mode(run_id, obs.permission_mode.as_deref());
        }
        self.emit("runs", Some(run_id));
        self.emit("attention", Some(run_id));
        // 自動化（DEC-20261127-automations）：応答終了。同じ応答で1回だけ（turn → hookの連番 → 時刻）
        if finished {
            let turn_key = obs
                .prompt_id
                .clone()
                .or_else(|| seq.map(|s| format!("seq{s}")))
                .unwrap_or_else(|| now_t.timestamp_millis().to_string());
            self.suggest_after_response(run_id, &turn_key);
            self.execution_watch(run_id);
            self.automation_notify(super::automations::AutoEvent::ResponseFinished {
                run_id: run_id.to_string(),
                turn_key,
            });
        }
        Ok(permission)
    }

    pub(crate) fn load_activity(&self, run_id: &str, process: ProcessState) -> RunActivity {
        let json: Option<String> = self
            .db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT activity_json FROM runs WHERE id=?1",
                    [run_id],
                    |r| r.get(0),
                )
                .ok()
                .flatten())
            })
            .ok()
            .flatten();
        let mut st: RunActivity = json
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        st.process = process;
        st
    }

    pub(crate) fn os_notify_if(&self, key: &str, title: &str, body: &str, run_id: Option<&str>) {
        if self.os_notify_on(key) {
            self.sink.os_notify(title, body, run_id);
        }
    }

    pub(crate) fn os_notify_on(&self, key: &str) -> bool {
        self.mode == super::Mode::Real
            && self.setting_bool("notificationsEnabled", false)
            && self.setting_bool(key, true)
    }

    // ---- status line ----

    pub(crate) fn ingest_statusline(
        &self,
        run_id: &str,
        seq: Option<i64>,
        body: &Value,
    ) -> Result<()> {
        let ctx = self.run_ctx(run_id)?;
        let o = claude::parse_statusline(body);
        let now_t = now();
        if let Some(sid) = &o.native_session_id {
            self.db.with(|c| {
                c.execute("UPDATE sessions SET native_session_id=?2 WHERE id=?1 AND native_session_id IS NULL", params![ctx.session_id, sid])?;
                Ok(())
            })?;
        }
        if let Some(m) = o.model_display.clone().or(o.model_id.clone()) {
            self.db.with(|c| {
                c.execute("UPDATE runs SET model_label=?2 WHERE id=?1 AND (model_label IS NULL OR model_label<>?2)", params![run_id, m])?;
                Ok(())
            })?;
        }
        let seq_s = seq
            .map(|s| s.to_string())
            .unwrap_or_else(|| now_t.timestamp_nanos_opt().unwrap_or(0).to_string());
        if let Some((used, size)) = o.context {
            let mut val =
                json!({ "usedPercentage": used, "windowSize": size, "model": o.model_id });
            if let Some(t) = o.context_tokens {
                val["usedTokens"] = json!(t);
                // 起動して最初に測れた量と、最大の量（DEC-20261205-context-estimate-and-measure）
                self.db.with(|c| {
                    c.execute(
                        "UPDATE runs SET ctx_first_tokens=COALESCE(ctx_first_tokens, ?2), ctx_peak_tokens=MAX(COALESCE(ctx_peak_tokens, 0), ?2) WHERE id=?1",
                        params![run_id, t],
                    )?;
                    Ok(())
                })?;
            }
            if self.gauge_changed(run_id, "context", &val)? {
                let ev = self
                    .run_builder(&ctx, run_id, Channel::Statusline, run_id, run_id, seq)
                    .build(
                        &new_id("evt"),
                        &format!("statusline:{run_id}:{seq_s}:context"),
                        EventType::ContextObserved,
                        &now_t,
                        &now_t,
                        if used.is_some() {
                            Quality::Reported
                        } else {
                            Quality::Unknown
                        },
                        val,
                    );
                self.ingest_value(&ev, None)?;
            } else {
                self.touch_gauge(run_id, "context", &now_t)?;
            }
            self.confirm_capability(run_id, "contextUsage", "status line");
        }
        if let Some(cost) = o.cost_usd {
            let val = json!({ "usd": cost, "label": tr!("CLI報告の推定費用", "Estimated cost reported by the CLI"), "scope": tr!("このClaude Codeセッションの累計（status line）", "Total for this Claude Code session (status line)") });
            if self.gauge_changed(run_id, "cli_cost", &val)? {
                self.db.with(|c| {
                    c.execute(
                        "INSERT INTO run_gauges(run_id, kind, value_json, source, observed_at) VALUES(?1,'cli_cost',?2,'statusline',?3)
                         ON CONFLICT(run_id, kind) DO UPDATE SET value_json=excluded.value_json, source=excluded.source, observed_at=excluded.observed_at",
                        params![run_id, val.to_string(), ts(&now_t)],
                    )?;
                    Ok(())
                })?;
            }
            self.confirm_capability(run_id, "estimatedCost", "status line");
        }
        // OTelでアカウントを識別できる見込みがある間（起動後60秒）は、利用枠を未識別アカウントへ記録しない。
        // 別アカウントの枠を根拠なく割り当てないため。status lineは応答ごとに届くので識別後に記録される。
        let defer_quota = ctx.account_id.is_none() && !o.rate_limits.is_empty() && {
            let (integ, started): (String, String) = self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT integration_json, started_at FROM runs WHERE id=?1",
                    [run_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?)
            })?;
            let telemetry_on = serde_json::from_str::<Value>(&integ)
                .map(|v| v["telemetry"] == "on")
                .unwrap_or(false);
            let young =
                parse_ts(&started).is_some_and(|s| now_t - s < chrono::Duration::seconds(60));
            telemetry_on && young
        };
        if !o.rate_limits.is_empty() && !defer_quota {
            let account_id = match &ctx.account_id {
                Some(a) => a.clone(),
                None => self.ensure_account(
                    Adapter::ClaudeCode,
                    "unidentified",
                    tr!(
                        "Claude Code（このMacの認証・アカウント未識別）",
                        "Claude Code (authenticated on this Mac, account unidentified)"
                    ),
                    None,
                    None,
                )?,
            };
            for (window, used, resets, dur) in &o.rate_limits {
                let resets_s = resets
                    .and_then(|s| DateTime::from_timestamp(s, 0))
                    .map(|d| ts(&d));
                let changed = self.db.with(|c| {
                    let cur: Option<(Option<f64>, Option<String>)> = c
                        .query_row("SELECT used_percentage, resets_at FROM account_quotas WHERE account_id=?1 AND window_id=?2", params![account_id, window], |r| {
                            Ok((r.get(0)?, r.get(1)?))
                        })
                        .optional()?;
                    Ok(cur.is_none_or(|(u, r)| u != *used || r != resets_s))
                })?;
                if changed {
                    let ev = EventBuilder {
                        source: EventSource { adapter: SourceAdapter::ClaudeCode, channel: Channel::Statusline, stream_id: run_id.into(), epoch: run_id.into(), sequence: seq },
                        scope: EventScope { kind: ScopeKind::Account, id: account_id.clone(), project_id: None, task_id: None, run_id: None },
                    }
                    .build(
                        &new_id("evt"),
                        &format!("statusline:{run_id}:{seq_s}:quota:{window}"),
                        EventType::QuotaObserved,
                        &now_t,
                        &now_t,
                        Quality::Reported,
                        json!({ "windowId": window, "usedPercentage": used, "windowDurationMins": dur, "resetsAt": resets_s }),
                    );
                    self.ingest_value(&ev, Some(&format!("Claude {window}")))?;
                } else {
                    self.db.with(|c| {
                        c.execute("UPDATE account_quotas SET observed_at=?3 WHERE account_id=?1 AND window_id=?2", params![account_id, window, ts(&now_t)])?;
                        Ok(())
                    })?;
                }
            }
            self.confirm_capability(run_id, "accountQuota", "status line rate_limits");
            self.emit("quota", None);
        }
        self.emit("runs", Some(run_id));
        Ok(())
    }

    fn gauge_changed(&self, run_id: &str, kind: &str, val: &Value) -> Result<bool> {
        self.db.with(|c| {
            let cur: Option<String> = c
                .query_row(
                    "SELECT value_json FROM run_gauges WHERE run_id=?1 AND kind=?2",
                    params![run_id, kind],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(cur
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .as_ref()
                != Some(val))
        })
    }

    fn touch_gauge(&self, run_id: &str, kind: &str, at: &DateTime<Utc>) -> Result<()> {
        self.db.with(|c| {
            c.execute(
                "UPDATE run_gauges SET observed_at=?3 WHERE run_id=?1 AND kind=?2",
                params![run_id, kind, ts(at)],
            )?;
            Ok(())
        })
    }

    // ---- OpenTelemetry ----

    pub(crate) fn ingest_otlp(&self, run_id: &str, body: &[u8]) -> Result<()> {
        let ctx = self.run_ctx(run_id)?;
        let decoded = otlp::decode_metrics(body, "claude_code.").map_err(AppError::validation)?;
        // 出典とrunの対応を検証（別runのトークンで送られたデータを混ぜない）
        for p in &decoded.points {
            let rid = p
                .resource
                .get("yoke.run_id")
                .or_else(|| p.attributes.get("yoke.run_id"));
            if rid.map(String::as_str) != Some(run_id) {
                return Err(AppError::validation(tr!(
                    "OTLPのyoke.run_idが送信元runと一致しません",
                    "yoke.run_id in OTLP doesn't match the sending run"
                )));
            }
        }
        let mut saw_tokens = false;
        let mut saw_cost = false;
        let received = now();
        for p in &decoded.points {
            let (metric, unit) = match p.metric.as_str() {
                "claude_code.token.usage" => match p.attributes.get("type").map(String::as_str) {
                    Some("input") => (Metric::TokensInputUncached, "tokens"),
                    Some("output") => (Metric::TokensOutputTotal, "tokens"),
                    Some("cacheRead") => (Metric::TokensCacheRead, "tokens"),
                    Some("cacheCreation") => (Metric::TokensCacheWrite, "tokens"),
                    _ => continue,
                },
                "claude_code.cost.usage" => (Metric::CostEstimatedUsd, "USD"),
                _ => continue,
            };
            let mode = match p.temporality {
                otlp::Temporality::Delta => UsageMode::CounterDelta,
                otlp::Temporality::Cumulative => UsageMode::CounterCumulative,
                otlp::Temporality::Unspecified => continue,
            };
            if p.value < 0.0 || !p.value.is_finite() {
                continue;
            }
            if let Some(acc) = p
                .attributes
                .get("user.account_uuid")
                .filter(|s| !s.is_empty())
                && ctx.account_id.is_none()
            {
                let subject = crate::util::sha256_hex(acc.as_bytes())[..24].to_string();
                let display = trf!(
                    "Claude アカウント（…{}）",
                    "Claude account (…{})",
                    &acc[acc.len().saturating_sub(4)..]
                );
                let aid =
                    self.ensure_account(Adapter::ClaudeCode, &subject, &display, None, None)?;
                self.db.with(|c| {
                    c.execute(
                        "UPDATE sessions SET account_id=?2 WHERE id=?1 AND account_id IS NULL",
                        params![ctx.session_id, aid],
                    )?;
                    Ok(())
                })?;
            }
            let model = p.attributes.get("model").cloned();
            // 属性の組（type/model以外）ごとに別系列。stream_idに属性hashを入れる
            let dims: std::collections::BTreeMap<&String, &String> = p
                .attributes
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "type" | "model" | "yoke.run_id"))
                .collect();
            let dim_hash = &crate::util::sha256_hex(
                serde_json::to_string(&dims).unwrap_or_default().as_bytes(),
            )[..12];
            let stream = format!(
                "{run_id}/{}/{dim_hash}",
                p.attributes
                    .get("type")
                    .map(String::as_str)
                    .unwrap_or("cost")
            );
            let epoch = match mode {
                UsageMode::CounterCumulative => format!("{run_id}@{}", p.start_ns),
                _ => run_id.to_string(),
            };
            let observed = DateTime::from_timestamp_nanos(p.time_ns as i64);
            let start = DateTime::from_timestamp_nanos(p.start_ns as i64);
            let value = if unit == "tokens" {
                json!(p.value.round() as i64)
            } else {
                json!(p.value)
            };
            let mut payload = json!({ "metric": metric.as_str(), "mode": mode.as_str(), "value": value, "unit": unit, "model": model, "coverage": "complete_for_run" });
            if mode == UsageMode::CounterDelta && p.start_ns > 0 && p.start_ns < p.time_ns {
                payload["periodStart"] = json!(rfc3339(&start));
                payload["periodEnd"] = json!(rfc3339(&observed));
            }
            let ev = self
                .run_builder(
                    &ctx,
                    run_id,
                    Channel::Otel,
                    &stream,
                    &epoch,
                    Some((p.time_ns / 1000) as i64),
                )
                .build(
                    &new_id("evt"),
                    &format!(
                        "otel:{stream}:{}:{}:{}",
                        metric.as_str(),
                        p.start_ns,
                        p.time_ns
                    ),
                    EventType::UsageObserved,
                    &observed,
                    &received,
                    Quality::Reported,
                    payload,
                );
            self.ingest_value(&ev, None)?;
            if unit == "tokens" {
                saw_tokens = true;
            } else {
                saw_cost = true;
            }
        }
        if saw_tokens {
            self.confirm_capability(run_id, "sessionTokenUsage", "OpenTelemetry");
        }
        if saw_cost {
            self.confirm_capability(run_id, "estimatedCost", "OpenTelemetry");
        }
        if saw_tokens || saw_cost {
            self.emit("usage", Some(run_id));
        }
        Ok(())
    }

    // ---- quota thresholds ----

    fn check_quota_thresholds(&self, account_id: &str, label: Option<&str>) {
        let thresholds: Vec<u8> = self
            .setting("quotaThresholds")
            .and_then(|v| serde_json::from_value::<Vec<u8>>(v).ok())
            .unwrap_or_else(|| quota::DEFAULT_THRESHOLDS.to_vec());
        let max_age = chrono::Duration::minutes(
            self.setting("quotaStaleMinutes")
                .and_then(|v| v.as_i64())
                .unwrap_or(15),
        );
        let rows: Vec<(String, Option<f64>, Option<i64>, Option<String>, String)> = self
            .db
            .with(|c| {
                let mut st = c.prepare("SELECT window_id, used_percentage, window_duration_mins, resets_at, observed_at FROM account_quotas WHERE account_id=?1")?;
                let v = st
                    .query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(v)
            })
            .unwrap_or_default();
        for (window_id, used, dur, resets, observed) in rows {
            let snap = quota::QuotaSnapshot {
                account_id: account_id.into(),
                window_id: window_id.clone(),
                used_percentage: used,
                window_duration_mins: dur,
                resets_at: resets.as_deref().and_then(parse_ts),
                observed_at: parse_ts(&observed).unwrap_or_else(now),
            };
            let prev: Option<quota::ThresholdState> = self
                .db
                .with(|c| {
                    Ok(c.query_row("SELECT state_json FROM quota_notifications WHERE account_id=?1 AND window_id=?2", params![account_id, window_id], |r| r.get::<_, String>(0))
                        .optional()?
                        .and_then(|s| serde_json::from_str(&s).ok()))
                })
                .ok()
                .flatten();
            let (fire, state) =
                quota::thresholds_to_notify(prev.as_ref(), &snap, now(), max_age, &thresholds);
            let _ = self.db.with(|c| {
                c.execute(
                    "INSERT INTO quota_notifications(account_id, window_id, state_json) VALUES(?1,?2,?3) ON CONFLICT(account_id, window_id) DO UPDATE SET state_json=excluded.state_json",
                    params![account_id, window_id, serde_json::to_string(&state)?],
                )?;
                Ok(())
            });
            for t in fire {
                self.os_notify_if(
                    "notifyQuota",
                    &trf!("利用枠が{t}%を超えました", "Usage limit passed {t}%"),
                    &trf!(
                        "{}（{}）: {:.0}%使用。金額の上限を保証するものではありません",
                        "{} ({}): {:.0}% used. This doesn't guarantee a spending cap",
                        label.unwrap_or(tr!("アカウント", "Account")),
                        window_id,
                        used.unwrap_or(0.0)
                    ),
                    None,
                );
            }
        }
    }

    /// タイムゾーン変更時：保持しているsampleから日別投影を作り直す（sampleを削除した古い日は消さない）。
    pub fn rebuild_rollups(&self) -> Result<()> {
        let tz = self.timezone();
        let tz_name = tz.name().to_string();
        self.db.tx(|tx| {
            let oldest: Option<String> = tx.query_row("SELECT min(observed_at) FROM usage_samples", [], |r| r.get(0))?;
            let Some(oldest) = oldest.and_then(|s| parse_ts(&s)) else { return Ok(()) };
            let from_day = period::local_day_of(tz, oldest).to_string();
            tx.execute("DELETE FROM daily_rollups WHERE timezone=?1 AND day>=?2", params![tz_name, from_day])?;
            let mut st = tx.prepare("SELECT series_id, applied_delta, observed_at, period_start, period_end FROM usage_samples WHERE applied_delta > 0")?;
            let rows: Vec<(String, f64, String, Option<String>, Option<String>)> =
                st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<std::result::Result<_, _>>()?;
            drop(st);
            for (series, delta, at, ps, pe) in rows {
                let Some(at) = parse_ts(&at) else { continue };
                let span = match (ps.and_then(|s| parse_ts(&s)), pe.and_then(|s| parse_ts(&s))) {
                    (Some(a), Some(b)) => period::spans_day_boundary(tz, a, b),
                    _ => false,
                };
                add_rollup(tx, &series, &tz_name, &period::local_day_of(tz, at).to_string(), delta, span)?;
            }
            Ok(())
        })
    }
}

fn add_rollup(
    tx: &Transaction,
    series_id: &str,
    tz: &str,
    day: &str,
    delta: f64,
    span: bool,
) -> Result<()> {
    tx.execute(
        "INSERT INTO daily_rollups(series_id, timezone, day, value, sample_count, boundary_spans) VALUES(?1,?2,?3,?4,1,?5)
         ON CONFLICT(series_id, timezone, day) DO UPDATE SET value=value+excluded.value, sample_count=sample_count+1, boundary_spans=boundary_spans+excluded.boundary_spans",
        params![series_id, tz, day, delta, span as i64],
    )?;
    Ok(())
}

/// 検証済みイベントを1トランザクション内で保存する。
pub(crate) fn ingest_validated(
    tx: &Transaction,
    ev: &ValidatedEvent,
    tz: chrono_tz::Tz,
) -> Result<IngestOutcome> {
    let source_key = ev.source.source_key();
    // 保持期間後の再送防止
    let wm: Option<String> = tx
        .query_row(
            "SELECT observed_before FROM replay_watermarks WHERE source_key=?1",
            [&source_key],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(wm) = wm.and_then(|s| parse_ts(&s))
        && ev.observed_at < wm
    {
        return Ok(IngestOutcome::BeforeWatermark);
    }
    let inserted = tx.execute(
        "INSERT OR IGNORE INTO ingest_receipts(source_key, dedup_key, first_event_id, observed_at, received_at) VALUES(?1,?2,?3,?4,?5)",
        params![source_key, ev.dedup_key, ev.event_id, rfc3339(&ev.observed_at), rfc3339(&ev.received_at)],
    )?;
    if inserted == 0 {
        return Ok(IngestOutcome::Duplicate);
    }
    let (project_id, task_id, run_id) = match ev.scope.kind {
        ScopeKind::Account => (None, None, None),
        _ => (
            ev.scope.project_id.clone(),
            ev.scope.task_id.clone(),
            ev.scope.run_id.clone(),
        ),
    };
    tx.execute(
        "INSERT INTO observations(event_id, source_key, dedup_key, schema_version, event_type, scope_kind, scope_id, project_id, task_id, run_id, observed_at, received_at, quality, normalized_json)
         VALUES(?1,?2,?3,1,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        params![
            ev.event_id,
            source_key,
            ev.dedup_key,
            ev.event_type.as_str(),
            ev.scope.kind.as_str(),
            ev.scope.id,
            project_id,
            task_id,
            run_id,
            rfc3339(&ev.observed_at),
            rfc3339(&ev.received_at),
            ev.quality.as_str(),
            ev.raw.to_string()
        ],
    )?;
    match &ev.payload {
        EventPayload::Usage(u) => apply_usage(tx, ev, u, tz)?,
        EventPayload::Quota {
            window_id,
            used_percentage,
            window_duration_mins,
            resets_at,
        } => {
            let source = format!(
                "{}:{}",
                ev.source.adapter.as_str(),
                ev.source.channel.as_str()
            );
            let at = rfc3339(&ev.observed_at);
            // 新しい観測だけで最新値を置き換える
            tx.execute(
                "INSERT INTO account_quotas(account_id, window_id, used_percentage, window_duration_mins, resets_at, observed_at, source) VALUES(?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(account_id, window_id) DO UPDATE SET used_percentage=excluded.used_percentage, window_duration_mins=excluded.window_duration_mins,
                   resets_at=excluded.resets_at, observed_at=excluded.observed_at, source=excluded.source WHERE excluded.observed_at >= account_quotas.observed_at",
                params![ev.scope.id, window_id, used_percentage, window_duration_mins, resets_at, at, source],
            )?;
            tx.execute(
                "INSERT INTO quota_snapshots(account_id, window_id, used_percentage, resets_at, observed_at, source) VALUES(?1,?2,?3,?4,?5,?6)",
                params![ev.scope.id, window_id, used_percentage, resets_at, at, source],
            )?;
        }
        EventPayload::Context {
            used_percentage,
            window_size,
            model,
            used_tokens,
        } => {
            if let Some(run) = &ev.scope.run_id {
                tx.execute(
                    "INSERT INTO run_gauges(run_id, kind, value_json, source, observed_at) VALUES(?1,'context',?2,?3,?4)
                     ON CONFLICT(run_id, kind) DO UPDATE SET value_json=excluded.value_json, source=excluded.source, observed_at=excluded.observed_at
                     WHERE excluded.observed_at >= run_gauges.observed_at",
                    params![run, json!({ "usedPercentage": used_percentage, "windowSize": window_size, "model": model, "usedTokens": used_tokens }).to_string(), ev.source.channel.as_str(), rfc3339(&ev.observed_at)],
                )?;
            }
        }
        _ => {}
    }
    Ok(IngestOutcome::Stored)
}

fn apply_usage(
    tx: &Transaction,
    ev: &ValidatedEvent,
    u: &crate::domain::event::UsagePayload,
    tz: chrono_tz::Tz,
) -> Result<()> {
    let Some(value) = u.value else {
        // 不明値は系列へ数値として入れない（観測としては残る）
        return Ok(());
    };
    let key = SeriesKey {
        scope_kind: ev.scope.kind.as_str().into(),
        scope_id: ev.scope.id.clone(),
        metric: u.metric.as_str().into(),
        model: u.model.clone(),
        source_key: ev.source.source_key(),
        epoch: ev.source.epoch.clone(),
        dimensions: Default::default(),
    };
    let skey = key.canonical();
    let (project_id, task_id, run_id) = match ev.scope.kind {
        ScopeKind::Account => (None, None, None),
        _ => (
            ev.scope.project_id.clone(),
            ev.scope.task_id.clone(),
            ev.scope.run_id.clone(),
        ),
    };
    tx.execute(
        "INSERT OR IGNORE INTO usage_series(id, scope_kind, scope_id, project_id, task_id, run_id, adapter, source_channel, metric, unit, model, source_key, epoch, series_key, coverage)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
        params![
            new_id("ser"),
            key.scope_kind,
            key.scope_id,
            project_id,
            task_id,
            run_id,
            ev.source.adapter.as_str(),
            ev.source.channel.as_str(),
            key.metric,
            u.unit,
            u.model,
            key.source_key,
            key.epoch,
            skey,
            u.coverage.as_str()
        ],
    )?;
    let (series_id, last_seq, last_at, last_cum, held, total): (String, Option<i64>, Option<String>, Option<f64>, Option<f64>, f64) = tx.query_row(
        "SELECT id, last_sequence, last_observed_at, last_cumulative, held_discontinuity, local_total FROM usage_series WHERE series_key=?1",
        [&skey],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
    )?;
    let mut state = SeriesState {
        last_sequence: last_seq,
        last_observed_at: last_at.as_deref().and_then(parse_ts),
        last_cumulative: last_cum,
        total,
        held_discontinuity: held,
    };
    let mut obs = Observation::new(
        u.mode,
        value,
        ev.source.sequence,
        ev.observed_at,
        u.coverage,
    );
    if u.mode == UsageMode::BucketSnapshot {
        obs.existing_bucket = tx
            .query_row(
                "SELECT value, source_observed_at FROM usage_buckets WHERE series_id=?1 AND period_start=?2 AND period_end=?3",
                params![series_id, u.period_start, u.period_end],
                |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?
            .and_then(|(v, at)| parse_ts(&at).map(|a| (v, a)));
    }
    let decision = usage::decide(&state, &obs);
    usage::apply(&mut state, &obs, &decision);
    let (decision_s, applied) = match &decision {
        UsageDecision::Apply { delta } => ("apply", Some(*delta)),
        UsageDecision::Baseline { .. } => ("baseline", None),
        UsageDecision::IgnoreStale => ("ignore_stale", None),
        UsageDecision::HoldDiscontinuity { .. } => ("hold_discontinuity", None),
        UsageDecision::ReplaceBucket { .. } => ("replace_bucket", None),
        UsageDecision::IgnoreOlderBucket => ("ignore_older_bucket", None),
    };
    if let UsageDecision::ReplaceBucket { previous, value } = &decision {
        tx.execute(
            "INSERT INTO usage_buckets(series_id, period_start, period_end, value, source_observed_at) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(series_id, period_start, period_end) DO UPDATE SET value=excluded.value, source_observed_at=excluded.source_observed_at",
            params![series_id, u.period_start, u.period_end, value, rfc3339(&ev.observed_at)],
        )?;
        state.total = (state.total - previous.unwrap_or(0.0) + value).max(0.0);
    }
    tx.execute(
        "UPDATE usage_series SET last_sequence=?2, last_observed_at=?3, last_cumulative=?4, held_discontinuity=?5, local_total=?6,
           discontinuity_count=discontinuity_count + ?7 WHERE id=?1",
        params![
            series_id,
            state.last_sequence,
            state.last_observed_at.as_ref().map(rfc3339),
            state.last_cumulative,
            state.held_discontinuity,
            state.total,
            matches!(decision, UsageDecision::HoldDiscontinuity { .. }) as i64
        ],
    )?;
    tx.execute(
        "INSERT INTO usage_samples(id, observation_id, series_id, mode, decision, reported_value, applied_delta, period_start, period_end, observed_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![new_id("smp"), ev.event_id, series_id, u.mode.as_str(), decision_s, value, applied, u.period_start, u.period_end, rfc3339(&ev.observed_at)],
    )?;
    if let Some(delta) = applied
        && delta > 0.0
        && ev.scope.kind != ScopeKind::Account
    {
        let span = match (
            u.period_start.as_deref().and_then(parse_ts),
            u.period_end.as_deref().and_then(parse_ts),
        ) {
            (Some(a), Some(b)) => period::spans_day_boundary(tz, a, b),
            _ => false,
        };
        add_rollup(
            tx,
            &series_id,
            tz.name(),
            &period::local_day_of(tz, ev.observed_at).to_string(),
            delta,
            span,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::Db;

    /// examples/events.jsonl をDB経由で取り込み、expected-results.json と一致すること。
    #[test]
    fn fixture_events_through_db_match_expected_results() {
        let db = Db::open_in_memory().unwrap();
        db.with(|c| {
            c.execute_batch(
                "INSERT INTO projects(id, canonical_path, display_name, created_at, updated_at) VALUES('project-example','/x','x','t','t');
                 INSERT INTO tasks(id, project_id, title, status, created_at, updated_at) VALUES('task-example','project-example','t','open','t','t');
                 INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, created_at) VALUES('s','task-example','claude_code','{}','t');
                 INSERT INTO runs(id, session_id, adapter, executable_path, cwd, process_state, started_at, capability_snapshot_json) VALUES('run-example-1','s','claude_code','/c','/x','running','t','{}');
                 INSERT INTO accounts(id, adapter, opaque_subject, display_name) VALUES('account-example','claude_code','a','a'),('account-codex-example','codex','b','b');",
            )?;
            Ok(())
        })
        .unwrap();
        let tz = chrono_tz::Asia::Tokyo;
        let mut outcomes = vec![];
        for line in include_str!("../../../../examples/events.jsonl")
            .lines()
            .filter(|l| !l.trim().is_empty())
        {
            let v: Value = serde_json::from_str(line).unwrap();
            let ev = validate_event(&v).unwrap();
            outcomes.push(db.tx(|tx| ingest_validated(tx, &ev, tz)).unwrap());
        }
        assert_eq!(
            outcomes
                .iter()
                .filter(|o| **o == IngestOutcome::Duplicate)
                .count(),
            1,
            "retry must be deduplicated"
        );
        let expected: Value =
            serde_json::from_str(include_str!("../../../../examples/expected-results.json"))
                .unwrap();
        let local: f64 = db
            .with(|c| Ok(c.query_row("SELECT sum(local_total) FROM usage_series WHERE scope_kind='run' AND metric='tokens.input_total'", [], |r| r.get(0))?))
            .unwrap();
        assert_eq!(
            local,
            expected["localInputTokensAfterDedupAndEpochAggregation"]
                .as_f64()
                .unwrap()
        );
        let account: f64 =
            db.with(|c| Ok(c.query_row("SELECT sum(value) FROM usage_buckets b JOIN usage_series s ON s.id=b.series_id WHERE s.scope_kind='account'", [], |r| r.get(0))?)).unwrap();
        assert_eq!(account, expected["accountBucketTokens"].as_f64().unwrap());
        // 日別投影はローカル分のみ（account bucketを混ぜない）
        let rolled: f64 = db
            .with(|c| Ok(c.query_row("SELECT sum(value) FROM daily_rollups", [], |r| r.get(0))?))
            .unwrap();
        assert_eq!(rolled, 1750.0);
        // 同じイベントの再送（retentionでraw削除後）もreceiptで拒否される
        db.with(|c| Ok(c.execute_batch("DELETE FROM observations")?))
            .unwrap();
        let v: Value = serde_json::from_str(
            include_str!("../../../../examples/events.jsonl")
                .lines()
                .next()
                .unwrap(),
        )
        .unwrap();
        let ev = validate_event(&v).unwrap();
        assert_eq!(
            db.tx(|tx| ingest_validated(tx, &ev, tz)).unwrap(),
            IngestOutcome::Duplicate
        );
    }
}
