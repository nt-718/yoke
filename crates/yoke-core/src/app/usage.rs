//! ダッシュボード/Usageの読取モデル。各値は value/unit/quality/source/scope/observedAt/coverage/status を持つ。
//! ローカル計測とアカウント履歴は別系列。未取得はnull（0で埋めない）。

use super::{Core, query_json};
use crate::domain::period;
use crate::domain::quota::{QuotaFreshness, QuotaSnapshot, freshness};
use crate::domain::types::Metric;
use crate::domain::usage::{DerivedTokens, TokenCategories, derive_sum, derive_totals};
use crate::error::{AppError, Result};
use crate::util::{now, parse_ts};
use chrono::NaiveDate;
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use yoke_i18n::{tr, trf};

struct Range {
    tz: chrono_tz::Tz,
    from: NaiveDate,
    to: NaiveDate,
    start_utc: String,
    end_utc: String,
}

fn parse_range(core: &Core, req: &Value) -> Result<Range> {
    let tz = req
        .get("timezone")
        .and_then(Value::as_str)
        .and_then(period::parse_tz)
        .unwrap_or_else(|| core.timezone());
    let today = period::local_day_of(tz, now());
    let d = |k: &str| {
        req.pointer(&format!("/range/{k}"))
            .and_then(Value::as_str)
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
    };
    let from = d("from").unwrap_or(today);
    let to = d("to").unwrap_or(today);
    if to < from || (to - from).num_days() > 366 {
        return Err(AppError::validation(tr!(
            "期間が不正です（最大366日）",
            "Invalid period (up to 366 days)"
        )));
    }
    let (s, e) = period::range_bounds(tz, from, to);
    Ok(Range {
        tz,
        from,
        to,
        start_utc: crate::util::ts(&s),
        end_utc: crate::util::ts(&e),
    })
}

fn categories_json(c: &TokenCategories) -> Value {
    let d = derive_totals(c);
    json!({ "categories": c, "derived": d })
}

/// runごとの内訳を合わせたもの（runのID → 内訳）
type Parts = BTreeMap<String, TokenCategories>;

fn parts_sum(parts: &Parts) -> (TokenCategories, DerivedTokens) {
    derive_sum(&parts.values().cloned().collect::<Vec<_>>())
}

fn parts_json(parts: &Parts) -> Value {
    let (c, d) = parts_sum(parts);
    json!({ "categories": c, "derived": d })
}

fn is_live(r: &Value) -> bool {
    matches!(
        r["processState"].as_str(),
        Some("starting" | "running" | "stopping")
    )
}

/// ダッシュボードの作業一覧：同じセッションのrun（再開で増える）を1行にまとめる（DEC-20261130-resumed-runs-one-row）。
/// 行の順は各セッションが最初に現れた位置。状態・経過・更新・開く対象は最新のrun、
/// トークン・推定費用は渡されたrun（期間内）の合計、承認待ち・対応待ちは合算する。
/// runごとのusageは別プロセスの計測（run単位の差分の合計）なので、足しても二重にならない。
fn group_runs_by_session(rows: Vec<Value>) -> Vec<Value> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: std::collections::HashMap<String, Vec<Value>> = Default::default();
    for r in rows {
        let key = r["sessionId"]
            .as_str()
            .or_else(|| r["runId"].as_str())
            .unwrap_or("")
            .to_string();
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(r);
    }
    order
        .into_iter()
        .filter_map(|k| groups.remove(&k))
        .map(merge_session_runs)
        .collect()
}

fn merge_session_runs(mut runs: Vec<Value>) -> Value {
    // 最新のrun：稼働中を優先し、次に開始が新しいもの
    runs.sort_by(|a, b| {
        is_live(b).cmp(&is_live(a)).then_with(|| {
            b["startedAt"]
                .as_str()
                .unwrap_or("")
                .cmp(a["startedAt"].as_str().unwrap_or(""))
        })
    });
    let mut base = runs[0].clone();
    base["runCount"] = json!(runs.len());
    base["runIds"] = json!(runs.iter().map(|r| r["runId"].clone()).collect::<Vec<_>>());
    if runs.len() == 1 {
        return base;
    }
    let sum = |k: &str| runs.iter().map(|r| r[k].as_i64().unwrap_or(0)).sum::<i64>();
    base["openApprovals"] = json!(sum("openApprovals"));
    base["openAttention"] = json!(sum("openAttention"));
    base["usage"] = merge_run_usage(&runs);
    base
}

/// runごとのusage（run_usageの形）を合計する。計測のないrunは足さず、部分計測として理由を残す。
fn merge_run_usage(runs: &[Value]) -> Value {
    let parts: Vec<TokenCategories> = runs
        .iter()
        .filter_map(|r| serde_json::from_value(r["usage"]["tokens"]["categories"].clone()).ok())
        .filter(|c: &TokenCategories| *c != TokenCategories::default())
        .collect();
    if parts.is_empty() {
        // どのrunも計測なし：最新のrunの状態（受信待ち・無効など）をそのまま出す
        return runs[0]["usage"].clone();
    }
    let (cats, d) = derive_sum(&parts);
    let costs: Vec<f64> = runs
        .iter()
        .filter_map(|r| r["usage"]["costUsd"].as_f64())
        .collect();
    let cost = (!costs.is_empty()).then(|| costs.iter().sum::<f64>());
    let n = runs.len();
    let measured = parts.len();
    let mut reasons = vec![trf!(
        "{n}回の起動（再開を含む）の合計",
        "Total of {n} launches (including resumes)"
    )];
    if measured < n {
        reasons.push(trf!(
            "計測できたのは{measured}回分です",
            "Measured launches: {measured}"
        ));
    }
    let status = if d.partial || measured < n {
        "partial"
    } else {
        "available"
    };
    json!({
        "tokens": { "categories": cats, "derived": d },
        "costUsd": cost,
        "costSource": tr!("CLI報告の推定費用（OpenTelemetry）", "Estimated cost reported by the CLI (OpenTelemetry)"),
        "status": status,
        "reason": reasons.join(tr!("。", ". ")),
    })
}

fn metric_card(
    value: Option<f64>,
    unit: &str,
    quality: &str,
    source: &str,
    scope: &str,
    coverage: &str,
    status: &str,
    notes: Vec<String>,
) -> Value {
    json!({ "value": value, "unit": unit, "quality": quality, "source": source, "scope": scope, "observedAt": crate::util::now_str(), "coverage": coverage, "status": status, "notes": notes })
}

impl Core {
    /// runのusage（全期間）。OTelの累積を主系列にし、status lineの費用はsnapshotとして別に返す。
    pub fn run_usage(&self, run_id: &str) -> Result<Value> {
        let rows: Vec<(String, f64)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT metric, sum(local_total) FROM usage_series WHERE scope_kind='run' AND scope_id=?1 GROUP BY metric")?;
            let v = st.query_map([run_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let mut cats = TokenCategories::default();
        let mut cost = None;
        for (m, v) in &rows {
            match Metric::parse(m) {
                Some(Metric::CostEstimatedUsd) => cost = Some(*v),
                Some(metric) => cats.add(metric, *v),
                None => {}
            }
        }
        let (integration, adapter, process): (String, String, String) = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT integration_json, adapter, process_state FROM runs WHERE id=?1",
                [run_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?)
        })?;
        let live = matches!(process.as_str(), "starting" | "running" | "stopping");
        let integ: Value = serde_json::from_str(&integration).unwrap_or(json!({}));
        let (status, reason) = if !rows.is_empty() {
            let d = derive_totals(&cats);
            (if d.partial { "partial" } else { "available" }, None)
        } else if adapter == "codex" {
            (
                "unavailable",
                Some(tr!(
                    "Codexのセッションのトークンは取得できません（アカウント利用枠は別欄）",
                    "Tokens aren't available for Codex sessions (account usage limits are shown separately)"
                )),
            )
        } else {
            match integ["telemetry"].as_str() {
                Some("on") if live => (
                    "pending",
                    Some(tr!(
                        "OpenTelemetryの受信待ち（送信間隔は約10秒）",
                        "Waiting for OpenTelemetry (sent about every 10 seconds)"
                    )),
                ),
                Some("on") => (
                    "unavailable",
                    Some(tr!(
                        "このセッションからOpenTelemetryを受信しませんでした（応答前に終了した等）",
                        "No OpenTelemetry was received from this session (it may have ended before responding)"
                    )),
                ),
                Some("blocked") => (
                    "unavailable",
                    Some(tr!(
                        "既存のOTel設定を保護するため計測していません",
                        "Not measured, to protect existing OTel settings"
                    )),
                ),
                _ => (
                    "unavailable",
                    Some(tr!("トークン計測が無効です", "Token measurement is off")),
                ),
            }
        };
        Ok(
            json!({ "tokens": categories_json(&cats), "costUsd": cost, "costSource": tr!("CLI報告の推定費用（OpenTelemetry）", "Estimated cost reported by the CLI (OpenTelemetry)"), "status": status, "reason": reason }),
        )
    }

    fn work_overview(
        &self,
        project: Option<&str>,
        adapter: Option<&str>,
    ) -> Result<(Value, Vec<Value>)> {
        // 対応待ちは、件数と一覧を同じ対象（開いている承認・入力）・同じ絞り込み（プロジェクト・CLI）で出す（DEC-20261212-dashboard-waiting-consistency）
        let attention_items = self.attention_open_filtered(project, adapter)?;
        let (live, review): (i64, i64) = self.db.with(|c| {
            let live = c.query_row(
                "SELECT count(*) FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                 WHERE r.process_state IN ('starting','running','stopping') AND (?1 IS NULL OR t.project_id=?1) AND (?2 IS NULL OR r.adapter=?2)",
                params![project, adapter],
                |x| x.get(0),
            )?;
            let rev = c.query_row(
                // 確認待ち（アーカイブしていない、AIの作業が止まっているタスク。DEC-20261127-archive-instead-of-status）
                // 一覧（task_list の awaiting）と同じく、プロジェクト・CLI で絞る（DEC-20261213-dashboard-filters）
                &format!("SELECT count(*) FROM tasks t JOIN projects p ON p.id=t.project_id WHERE t.archived_at IS NULL AND {} AND p.unregistered_at IS NULL AND p.kind='normal' AND (?1 IS NULL OR t.project_id=?1) AND (?4 IS NULL OR {})", super::projects::AWAITING, super::projects::USED_ADAPTER),
                params![project, Option::<&str>::None, Option::<&str>::None, adapter],
                |x| x.get(0),
            )?;
            Ok((live, rev))
        })?;

        let kpis = json!({
            "liveRuns": metric_card(Some(live as f64), "count", "reported", tr!("yokeのプロセス管理", "yoke process management"), tr!("このMac", "This Mac"), "complete", "available", vec![]),
            "attention": metric_card(Some(attention_items.len() as f64), "count", "reported", tr!("CLI からの承認・入力の要求（hooks）", "Approval and input requests from the CLI (hooks)"), tr!("このMac", "This Mac"), tr!("計測の「承認待ち・応答終了」がオンのセッションのみ", "Only sessions with “Approval requests and finished responses” measurement on"), "available", vec![tr!("計測の「承認待ち・応答終了」がオフのセッションの承認待ちは検知できません", "Approval requests can't be detected in sessions with “Approval requests and finished responses” measurement off").into()]),
            "reviewTasks": metric_card(Some(review as f64), "count", "reported", tr!("タスク（ユーザーが設定）", "Tasks (set by the user)"), tr!("プロジェクト・CLI", "Project and CLI"), "complete", "available", vec![]),
        });
        Ok((kpis, attention_items))
    }

    pub fn dashboard_query(&self, req: &Value) -> Result<Value> {
        let r = parse_range(self, req)?;
        let f = req.get("filters").cloned().unwrap_or(json!({}));
        let project = f.get("projectId").and_then(Value::as_str);
        let adapter = f.get("adapter").and_then(Value::as_str);
        let model = f.get("model").and_then(Value::as_str);
        let (kpis, attention) = self.work_overview(project, adapter)?;
        // 作業一覧はアーカイブしたタスクのセッションを除く（DEC-20261127-archive-instead-of-status）
        let mut sessions =
            self.session_list(&json!({ "projectId": project, "hideArchived": true }))?;
        sessions.retain(|s| {
            let started = s["startedAt"].as_str().unwrap_or("");
            let ended = s["endedAt"].as_str();
            let live = matches!(
                s["processState"].as_str(),
                Some("starting" | "running" | "stopping")
            );
            let overlaps =
                started < r.end_utc.as_str() && ended.is_none_or(|e| e >= r.start_utc.as_str());
            (live || overlaps)
                && adapter.is_none_or(|a| s["adapter"] == a)
                && model.is_none_or(|m| s["modelLabel"] == m)
        });
        // 再開（同じセッションの新しいrun）を別の行にしない（DEC-20261130-resumed-runs-one-row）
        let sessions = group_runs_by_session(sessions);
        Ok(json!({ "kpis": kpis, "sessions": sessions, "attention": attention }))
    }

    /// 制御ソケットの usage_summary は従来の作業件数・使用量・利用枠を返す。セッション一覧は不要。
    pub(super) fn usage_summary(&self, req: &Value) -> Result<Value> {
        let r = parse_range(self, req)?;
        let project = req.pointer("/filters/projectId").and_then(Value::as_str);
        let (mut kpis, _) = self.work_overview(project, None)?;
        let (parts, cost, _) = self.rollup_sum(&r, r.tz.name(), project, None, None)?;
        let (_, d) = parts_sum(&parts);
        let coverage = self.coverage(&r, project, None, None)?;
        let measured = coverage["measured"].as_i64().unwrap_or(0);
        let total_runs = coverage["runs"].as_i64().unwrap_or(0);
        let cov_label = trf!(
            "計測済み{measured}/{total_runs}件",
            "Measured {measured}/{total_runs}"
        );
        let token_status = if measured == 0 {
            "unavailable"
        } else if d.partial || measured < total_runs {
            "partial"
        } else {
            "available"
        };
        let tokens = metric_card(
            d.total,
            "tokens",
            if d.total_derived {
                "derived"
            } else {
                "reported"
            },
            "Claude Code OpenTelemetry",
            tr!("yokeで起動したセッション", "Sessions started from yoke"),
            &cov_label,
            token_status,
            d.notes.clone(),
        );
        let cost_card = metric_card(
            cost,
            "USD",
            "reported",
            tr!(
                "CLI報告の推定費用（OpenTelemetry）",
                "Estimated cost reported by the CLI (OpenTelemetry)"
            ),
            tr!("yokeで起動したセッション", "Sessions started from yoke"),
            &cov_label,
            if cost.is_none() {
                "unavailable"
            } else if measured < total_runs {
                "partial"
            } else {
                "available"
            },
            vec![
                tr!(
                    "確定請求ではありません。定額プランの追加請求を意味しません",
                    "Not a final bill. Doesn't mean extra charges on a flat-rate plan"
                )
                .into(),
            ],
        );
        kpis["tokens"] = tokens;
        kpis["cost"] = cost_card;
        Ok(json!({
            "range": { "from": r.from.to_string(), "to": r.to.to_string(), "timezone": r.tz.name(), "startUtc": r.start_utc, "endUtc": r.end_utc },
            "kpis": kpis,
            "coverage": coverage,
            "quotas": self.quota_cards()?,
            "filtersNotApplied": { "quotas": tr!("アカウント全体の値（絞り込み対象外）", "For the whole account (not filtered)") },
        }))
    }

    fn rollup_sum(
        &self,
        r: &Range,
        tz_name: &str,
        project: Option<&str>,
        adapter: Option<&str>,
        model: Option<&str>,
    ) -> Result<(Parts, Option<f64>, Vec<Value>)> {
        let rows: Vec<(String, String, String, f64, i64)> = self.db.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT d.day, s.scope_id, s.metric, sum(d.value), sum(d.boundary_spans) FROM daily_rollups d JOIN usage_series s ON s.id=d.series_id
                 WHERE d.timezone=?1 AND d.day BETWEEN ?2 AND ?3 AND s.scope_kind='run'
                   AND (?4 IS NULL OR s.project_id=?4) AND (?5 IS NULL OR s.adapter=?5) AND (?6 IS NULL OR s.model=?6)
                 GROUP BY d.day, s.scope_id, s.metric",
            )?;
            let v = st
                .query_map(params![tz_name, r.from.to_string(), r.to.to_string(), project, adapter, model], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?, x.get(4)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let mut total = Parts::new();
        let mut cost: Option<f64> = None;
        let mut per_day: BTreeMap<String, (Parts, Option<f64>, i64)> = BTreeMap::new();
        for (day, run, metric, value, spans) in rows {
            let e = per_day.entry(day).or_default();
            e.2 += spans;
            match Metric::parse(&metric) {
                Some(Metric::CostEstimatedUsd) => {
                    cost = Some(cost.unwrap_or(0.0) + value);
                    e.1 = Some(e.1.unwrap_or(0.0) + value);
                }
                Some(m) => {
                    total.entry(run.clone()).or_default().add(m, value);
                    e.0.entry(run).or_default().add(m, value);
                }
                None => {}
            }
        }
        let days = period::days_in_range(r.from, r.to)
            .into_iter()
            .map(|d| {
                let k = d.to_string();
                match per_day.get(&k) {
                    Some((c, cost, spans)) => json!({ "day": k, "observed": true, "tokens": parts_json(c), "costUsd": cost, "boundarySpans": spans }),
                    None => json!({ "day": k, "observed": false, "tokens": null, "costUsd": null, "boundarySpans": 0 }),
                }
            })
            .collect();
        Ok((total, cost, days))
    }

    /// 期間に稼働していたrunのうち、計測できたものの件数と未計測理由。
    fn coverage(
        &self,
        r: &Range,
        project: Option<&str>,
        adapter: Option<&str>,
        model: Option<&str>,
    ) -> Result<Value> {
        let rows = self.db.with(|c| {
            query_json(
                c,
                "SELECT r.id, r.adapter, r.integration_json, r.model_label,
                        EXISTS(SELECT 1 FROM usage_series s WHERE s.scope_kind='run' AND s.scope_id=r.id) AS measured
                 FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                 WHERE r.started_at < ?1 AND (r.ended_at IS NULL OR r.ended_at >= ?2) AND r.process_state <> 'failed'
                   AND (?3 IS NULL OR t.project_id=?3) AND (?4 IS NULL OR r.adapter=?4) AND (?5 IS NULL OR r.model_label=?5)",
                params![r.end_utc, r.start_utc, project, adapter, model],
            )
        })?;
        let mut reasons: BTreeMap<String, i64> = BTreeMap::new();
        let mut measured = 0;
        for row in &rows {
            if row["measured"].as_i64() == Some(1) {
                measured += 1;
                continue;
            }
            let reason = if row["adapter"] == "codex" {
                tr!(
                    "Codex（セッションのトークンは取得できません）",
                    "Codex (session tokens aren't available)"
                )
                .to_string()
            } else {
                match row["integration"]["telemetry"].as_str() {
                    Some("on") => tr!("受信前または未送信", "Not received or not sent yet").into(),
                    Some("blocked") => tr!(
                        "既存OTel設定を保護（未計測）",
                        "Existing OTel settings protected (not measured)"
                    )
                    .into(),
                    _ => tr!("計測無効", "Measurement off").into(),
                }
            };
            *reasons.entry(reason).or_default() += 1;
        }
        Ok(json!({ "runs": rows.len(), "measured": measured, "unmeasuredReasons": reasons }))
    }

    pub fn quota_cards(&self) -> Result<Vec<Value>> {
        let max_age = chrono::Duration::minutes(
            self.setting("quotaStaleMinutes")
                .and_then(|v| v.as_i64())
                .unwrap_or(15),
        );
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                "SELECT q.account_id, q.window_id, q.used_percentage, q.window_duration_mins, q.resets_at, q.observed_at, q.source,
                        a.adapter, a.display_name, a.plan_label, a.auth_kind
                 FROM account_quotas q JOIN accounts a ON a.id=q.account_id ORDER BY a.adapter, a.display_name, q.window_id",
                [],
            )
        })?;
        let now_t = now();
        for q in rows.iter_mut() {
            let snap = QuotaSnapshot {
                account_id: q["accountId"].as_str().unwrap_or("").into(),
                window_id: q["windowId"].as_str().unwrap_or("").into(),
                used_percentage: q["usedPercentage"].as_f64(),
                window_duration_mins: q["windowDurationMins"].as_i64(),
                resets_at: q["resetsAt"].as_str().and_then(parse_ts),
                observed_at: q["observedAt"].as_str().and_then(parse_ts).unwrap_or(now_t),
            };
            let f = freshness(&snap, now_t, max_age);
            q["status"] = json!(match (f, snap.used_percentage) {
                (QuotaFreshness::Stale, _) => "stale",
                (_, None) => "unavailable",
                _ => "available",
            });
            q["note"] = json!(tr!(
                "アカウント全体の値です。yoke経由のセッション分だけではありません",
                "For the whole account, not only sessions started from yoke"
            ));
        }
        let codex_status = self.setting("_codexAccountStatus");
        Ok(rows
            .into_iter()
            .chain(
                codex_status
                    .filter(|s| s["ok"] == false || s["kind"] == "none")
                    .map(|s| json!({ "accountStatus": s })),
            )
            .collect())
    }

    pub fn usage_query(&self, req: &Value) -> Result<Value> {
        let r = parse_range(self, req)?;
        let f = req.get("filters").cloned().unwrap_or(json!({}));
        let project = f.get("projectId").and_then(Value::as_str);
        let adapter = f.get("adapter").and_then(Value::as_str);
        let model = f.get("model").and_then(Value::as_str);
        let tz_name = r.tz.name();
        let (parts, cost, days) = self.rollup_sum(&r, tz_name, project, adapter, model)?;
        let group = |col: &str| -> Result<Vec<Value>> {
            let sql = format!(
                "SELECT {col} AS key, s.scope_id, s.metric, sum(d.value) AS value FROM daily_rollups d JOIN usage_series s ON s.id=d.series_id
                 LEFT JOIN projects p ON p.id=s.project_id
                 WHERE d.timezone=?1 AND d.day BETWEEN ?2 AND ?3 AND s.scope_kind='run'
                   AND (?4 IS NULL OR s.project_id=?4) AND (?5 IS NULL OR s.adapter=?5) AND (?6 IS NULL OR s.model=?6)
                 GROUP BY key, s.scope_id, s.metric"
            );
            let rows: Vec<(Option<String>, String, String, f64)> = self.db.with(|c| {
                let mut st = c.prepare(&sql)?;
                let v = st
                    .query_map(
                        params![
                            tz_name,
                            r.from.to_string(),
                            r.to.to_string(),
                            project,
                            adapter,
                            model
                        ],
                        |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?)),
                    )?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(v)
            })?;
            let mut m: BTreeMap<String, (Parts, Option<f64>)> = BTreeMap::new();
            for (k, run, metric, v) in rows {
                let e = m
                    .entry(k.unwrap_or_else(|| tr!("（不明）", "(unknown)").into()))
                    .or_default();
                match Metric::parse(&metric) {
                    Some(Metric::CostEstimatedUsd) => e.1 = Some(e.1.unwrap_or(0.0) + v),
                    Some(mm) => e.0.entry(run).or_default().add(mm, v),
                    None => {}
                }
            }
            Ok(m.into_iter()
                .map(
                    |(k, (c, cost))| json!({ "key": k, "tokens": parts_json(&c), "costUsd": cost }),
                )
                .collect())
        };
        let by_adapter = group("s.adapter")?;
        let by_model = group("s.model")?;
        let by_project = group("p.display_name")?;
        let models: Vec<String> = self.db.with(|c| {
            let mut st = c.prepare("SELECT DISTINCT model FROM usage_series WHERE model IS NOT NULL AND scope_kind='run' ORDER BY model")?;
            let v = st.query_map([], |x| x.get(0))?.collect::<std::result::Result<Vec<String>, _>>()?;
            Ok(v)
        })?;
        // アカウント履歴（別系列。プロジェクト・モデルの絞り込みは適用できない）
        let account_history = self.db.with(|c| {
            query_json(
                c,
                "SELECT a.display_name AS account, a.adapter, s.metric, b.period_start, b.period_end, b.value, b.source_observed_at
                 FROM usage_buckets b JOIN usage_series s ON s.id=b.series_id JOIN accounts a ON a.id=s.scope_id
                 WHERE s.scope_kind='account' AND b.period_end > ?1 AND b.period_start < ?2 AND (?3 IS NULL OR a.adapter=?3)
                 ORDER BY b.period_start",
                params![r.start_utc, r.end_utc, adapter],
            )
        })?;
        let coverage = self.coverage(&r, project, adapter, model)?;
        let runs = self.db.with(|c| {
            query_json(
                c,
                "SELECT r.id AS run_id, r.session_id, r.adapter, r.model_label, r.started_at, r.ended_at, s.title AS session_title, t.title AS task_title, p.display_name AS project_name
                 FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 WHERE r.started_at < ?1 AND (r.ended_at IS NULL OR r.ended_at >= ?2) AND (?3 IS NULL OR p.id=?3) AND (?4 IS NULL OR r.adapter=?4)
                 ORDER BY r.started_at DESC LIMIT 200",
                params![r.end_utc, r.start_utc, project, adapter],
            )
        })?;
        let runs: Vec<Value> = runs
            .into_iter()
            .map(|mut x| {
                x["usage"] = self
                    .run_usage(x["runId"].as_str().unwrap_or(""))
                    .unwrap_or(Value::Null);
                x
            })
            .collect();
        Ok(json!({
            "range": { "from": r.from.to_string(), "to": r.to.to_string(), "timezone": tz_name },
            "total": { "tokens": parts_json(&parts), "costUsd": cost },
            "daily": days,
            "byAdapter": by_adapter,
            "byModel": by_model,
            "byProject": by_project,
            "models": models,
            "runs": runs,
            "coverage": coverage,
            "accountHistory": account_history,
            "notes": [
                tr!("トークン：yokeで起動したセッションの実測（OpenTelemetry）", "Tokens: measured for sessions started from yoke (OpenTelemetry)"),
                tr!("金額：CLI報告の推定。確定請求ではありません", "Cost: estimate reported by the CLI. Not a final bill"),
                tr!("アカウント履歴：別系列（ローカル計測と合算しない）", "Account history: separate series (not added to local measurements)")
            ],
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: &str, sid: &str, state: &str, started: &str, usage: Value) -> Value {
        json!({ "runId": id, "sessionId": sid, "processState": state, "startedAt": started,
                "openApprovals": 0, "openAttention": 0, "usage": usage })
    }

    fn measured(
        input: f64,
        cache_read: f64,
        cache_write: f64,
        output: f64,
        cost: Option<f64>,
    ) -> Value {
        let c = TokenCategories {
            input_uncached: Some(input),
            cache_read: Some(cache_read),
            cache_write: Some(cache_write),
            output_total: Some(output),
            ..Default::default()
        };
        json!({ "tokens": { "categories": c, "derived": derive_totals(&c) }, "costUsd": cost, "status": "available", "reason": null })
    }

    fn unmeasured(status: &str) -> Value {
        let c = TokenCategories::default();
        json!({ "tokens": { "categories": c, "derived": derive_totals(&c) }, "costUsd": null, "status": status, "reason": "受信なし" })
    }

    #[test]
    fn 再開したrunはセッション1行にまとめ最新runの状態を出す() {
        let rows = vec![
            run(
                "r3",
                "s1",
                "exited",
                "2026-11-30T00:44:00Z",
                measured(100.0, 1000.0, 10.0, 50.0, Some(1.5)),
            ),
            run(
                "x1",
                "s2",
                "exited",
                "2026-11-30T00:30:00Z",
                unmeasured("unavailable"),
            ),
            run(
                "r2",
                "s1",
                "exited",
                "2026-11-30T00:18:00Z",
                unmeasured("unavailable"),
            ),
        ];
        let out = group_runs_by_session(rows);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["sessionId"], "s1");
        assert_eq!(out[0]["runId"], "r3", "開く対象・経過は最新のrun");
        assert_eq!(out[0]["runCount"], 2);
        assert_eq!(out[0]["runIds"], json!(["r3", "r2"]));
        assert_eq!(out[0]["usage"]["tokens"]["derived"]["total"], 1160.0);
        assert_eq!(out[0]["usage"]["costUsd"], 1.5);
        assert_eq!(out[0]["usage"]["status"], "partial", "計測のないrunがある");
        assert!(
            out[0]["usage"]["reason"]
                .as_str()
                .unwrap()
                .contains("1回分")
        );
        assert_eq!(out[1]["runCount"], 1);
        assert_eq!(out[1]["usage"]["status"], "unavailable", "1runならそのまま");
    }

    #[test]
    fn 各runのトークンと費用を足し稼働中のrunを最新とする() {
        let mut a = run(
            "a",
            "s1",
            "exited",
            "2026-11-30T02:00:00Z",
            measured(10.0, 0.0, 0.0, 5.0, Some(0.25)),
        );
        a["openApprovals"] = json!(1);
        let b = run(
            "b",
            "s1",
            "running",
            "2026-11-30T01:00:00Z",
            measured(20.0, 0.0, 0.0, 5.0, Some(0.5)),
        );
        let rows = vec![a, b];
        let out = group_runs_by_session(rows);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["runId"], "b");
        assert_eq!(out[0]["openApprovals"], 1);
        assert_eq!(out[0]["usage"]["tokens"]["derived"]["total"], 40.0);
        assert_eq!(out[0]["usage"]["costUsd"], 0.75);
        assert_eq!(out[0]["usage"]["status"], "available");
    }

    #[test]
    fn どのrunも計測なしなら最新runのusageを出す() {
        let rows = vec![
            run(
                "a",
                "s1",
                "running",
                "2026-11-30T02:00:00Z",
                unmeasured("pending"),
            ),
            run(
                "b",
                "s1",
                "exited",
                "2026-11-30T01:00:00Z",
                unmeasured("unavailable"),
            ),
        ];
        let out = group_runs_by_session(rows);
        assert_eq!(out[0]["usage"]["status"], "pending");
        assert!(out[0]["usage"]["tokens"]["derived"]["total"].is_null());
    }
}
