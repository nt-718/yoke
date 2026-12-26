//! CLI実行ファイルの登録・診断、capabilityの実受信による確定、Codexアカウント情報。

use super::{Core, query_json, query_one_json};
use crate::adapters::{codex, probe};
use crate::domain::event::EventBuilder;
use crate::domain::types::*;
use crate::error::{AppError, Result};
use crate::util::{new_id, now_str};
use rusqlite::params;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

/// 実際に受信して確かめた能力の理由（DBに残る）
fn confirmed_reason(what: &str) -> String {
    trf!("実受信を確認: {what}", "Confirmed by receiving: {what}")
}

/// 言語を切り替えた後も読めるよう、どちらの言語で書いたものも判定する
fn is_confirmed_reason(reason: &str) -> bool {
    reason.starts_with("実受信") || reason.starts_with("Confirmed by receiving") // i18n-ignore
}

impl Core {
    /// 既知の場所からCLIを検出して登録・診断する（既存の手動登録は保持）。
    pub fn agent_detect(&self) -> Result<Vec<Value>> {
        let extra = self.extra_path_dirs();
        for adapter in [Adapter::ClaudeCode, Adapter::Codex] {
            for p in probe::candidate_paths(adapter, &extra) {
                let ps = p.to_string_lossy().to_string();
                self.db.with(|c| {
                    c.execute(
                        "INSERT OR IGNORE INTO registered_executables(id, adapter, path, origin) VALUES(?1,?2,?3,'detected')",
                        params![new_id("exe"), adapter.as_str(), ps],
                    )?;
                    Ok(())
                })?;
            }
            // 選択済みがなければ最初の候補を選ぶ
            self.db.with(|c| {
                let sel: i64 = c.query_row("SELECT count(*) FROM registered_executables WHERE adapter=?1 AND selected=1", [adapter.as_str()], |r| r.get(0))?;
                if sel == 0 {
                    c.execute(
                        "UPDATE registered_executables SET selected=1 WHERE id=(SELECT id FROM registered_executables WHERE adapter=?1 ORDER BY origin='manual' DESC, rowid LIMIT 1)",
                        [adapter.as_str()],
                    )?;
                }
                Ok(())
            })?;
        }
        let ids: Vec<String> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id FROM registered_executables")?;
            let v = st
                .query_map([], |r| r.get(0))?
                .collect::<std::result::Result<Vec<String>, _>>()?;
            Ok(v)
        })?;
        for id in ids {
            let _ = self.agent_probe(&id);
        }
        self.emit("agents", None);
        self.agent_list()
    }

    pub fn agent_list(&self) -> Result<Vec<Value>> {
        let mut v = self.db.with(|c| {
            query_json(
                c,
                "SELECT id, adapter, path, origin, version, capabilities_json, probe_error, selected, probed_at FROM registered_executables ORDER BY adapter, selected DESC, rowid",
                [],
            )
        })?;
        for e in v.iter_mut() {
            let p = PathBuf::from(e["path"].as_str().unwrap_or(""));
            e["exists"] = json!(probe::is_executable(&p));
            e["resolvedPath"] = json!(
                std::fs::canonicalize(&p)
                    .ok()
                    .map(|x| x.to_string_lossy().to_string())
            );
            e["displayPath"] = json!(crate::util::display_path(&p));
        }
        Ok(v)
    }

    /// 手動で実行ファイルを登録する（ネイティブのファイル選択で得たパス）。
    pub fn agent_register_manual(&self, adapter: Adapter, path: &Path) -> Result<Value> {
        if !path.is_absolute() || !probe::is_executable(path) {
            return Err(AppError::validation(tr!(
                "実行可能なファイルを選択してください",
                "Choose an executable file"
            )));
        }
        let id = new_id("exe");
        let ps = path.to_string_lossy().to_string();
        self.db.with(|c| {
            c.execute(
                "INSERT INTO registered_executables(id, adapter, path, origin) VALUES(?1,?2,?3,'manual') ON CONFLICT(adapter, path) DO UPDATE SET origin='manual'",
                params![id, adapter.as_str(), ps],
            )?;
            Ok(())
        })?;
        let id: String = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT id FROM registered_executables WHERE adapter=?1 AND path=?2",
                params![adapter.as_str(), ps],
                |r| r.get(0),
            )?)
        })?;
        self.agent_select(&id)?;
        self.agent_probe(&id)
    }

    pub fn agent_select(&self, id: &str) -> Result<()> {
        self.db.tx(|tx| {
            let adapter: String = tx
                .query_row(
                    "SELECT adapter FROM registered_executables WHERE id=?1",
                    [id],
                    |r| r.get(0),
                )
                .map_err(|_| {
                    AppError::not_found(tr!("実行ファイルが見つかりません", "Executable not found"))
                })?;
            tx.execute(
                "UPDATE registered_executables SET selected=0 WHERE adapter=?1",
                [&adapter],
            )?;
            tx.execute(
                "UPDATE registered_executables SET selected=1 WHERE id=?1",
                [id],
            )?;
            Ok(())
        })?;
        self.emit("agents", Some(id));
        Ok(())
    }

    /// 能力を診断する。実受信で確定した能力（同じversion）は維持する。
    pub fn agent_probe(&self, id: &str) -> Result<Value> {
        let (adapter, path, old_caps, old_version): (String, String, String, Option<String>) = self.db.with(|c| {
            c.query_row("SELECT adapter, path, capabilities_json, version FROM registered_executables WHERE id=?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .map_err(|_| AppError::not_found(tr!("実行ファイルが見つかりません", "Executable not found")))
        })?;
        let adapter = Adapter::parse(&adapter).unwrap();
        let now = now_str();
        let res = probe::probe(adapter, Path::new(&path), &now);
        let mut caps = res.capabilities.clone();
        let old: Capabilities = serde_json::from_str(&old_caps).unwrap_or_default();
        if old_version.is_some() && old_version == res.version {
            for (k, v) in old {
                if v.value == Tri::True && v.reason.as_deref().is_some_and(is_confirmed_reason) {
                    caps.insert(k, v);
                }
            }
        }
        let flags: Vec<String> = res.flags.iter().cloned().collect();
        self.db.with(|c| {
            c.execute(
                "UPDATE registered_executables SET version=?2, capabilities_json=?3, known_flags_json=?4, probe_error=?5, probed_at=?6 WHERE id=?1",
                params![id, res.version, serde_json::to_string(&caps)?, serde_json::to_string(&flags)?, res.error, now],
            )?;
            Ok(())
        })?;
        if let Some(events) = &res.hook_events {
            self.db.with(|c| {
                c.execute(
                    "INSERT INTO settings(key, value_json) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json",
                    params![format!("_hookEvents:{id}"), serde_json::to_string(events)?],
                )?;
                Ok(())
            })?;
        }
        self.emit("agents", Some(id));
        self.db
            .with(|c| query_one_json(c, "SELECT id, adapter, path, origin, version, capabilities_json, probe_error, selected, probed_at FROM registered_executables WHERE id=?1", [id]))?
            .ok_or_else(|| AppError::not_found(tr!("実行ファイルが見つかりません", "Executable not found")))
    }

    pub(crate) fn selected_executable(
        &self,
        adapter: Adapter,
    ) -> Result<(String, PathBuf, Option<String>, Capabilities, Vec<String>)> {
        self.db.with(|c| {
            c.query_row(
                "SELECT id, path, version, capabilities_json, known_flags_json FROM registered_executables WHERE adapter=?1 AND selected=1",
                [adapter.as_str()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        PathBuf::from(r.get::<_, String>(1)?),
                        r.get::<_, Option<String>>(2)?,
                        serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
                        serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
                    ))
                },
            )
            .map_err(|_| AppError::new(crate::error::ErrorCode::Unsupported, trf!("{}が見つかりません。設定のCLI診断でインストール場所を確認してください", "{} was not found. Check its install location in CLI diagnostics in Settings", adapter.label())))
        })
    }

    pub(crate) fn hook_events_for(
        &self,
        exe_id: &str,
    ) -> Option<std::collections::BTreeSet<String>> {
        self.setting(&format!("_hookEvents:{exe_id}"))
            .and_then(|v| serde_json::from_value(v).ok())
    }

    /// 実受信した能力を確定する（同じversionの実行ファイルに記録）。
    pub(crate) fn confirm_capability(&self, run_id: &str, key: &str, reason: &str) {
        let _ = self.db.with(|c| {
            let row: Option<(String, String, Option<String>)> = c
                .query_row(
                    "SELECT e.id, e.capabilities_json, e.version FROM runs r JOIN registered_executables e ON e.path=r.executable_path AND e.adapter=r.adapter WHERE r.id=?1",
                    [run_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .ok();
            let Some((id, caps, ver)) = row else { return Ok(()) };
            let mut caps: Capabilities = serde_json::from_str(&caps).unwrap_or_default();
            if caps.get(key).is_some_and(|c| c.value == Tri::True) {
                return Ok(());
            }
            caps.insert(key.into(), Capability::new(Tri::True, Some(confirmed_reason(reason)), ver, &now_str()));
            c.execute("UPDATE registered_executables SET capabilities_json=?2 WHERE id=?1", params![id, serde_json::to_string(&caps)?])?;
            Ok(())
        });
        self.emit("agents", None);
    }

    // ---- Codex account（読み取り専用app-server） ----

    /// Codex を使っているか（DEC-20261128-prune-weak-features）：yoke から Codex を直近30日に起動した、または稼働中。
    /// 使っていないのにアカウント情報を15分ごとに取りに行かない（app-server を起動するため）。
    /// 使っていない場合も、使用量・設定の「取得」ボタンでは取得できる。
    pub fn codex_in_use(&self) -> bool {
        let since = crate::util::ts(&(crate::util::now() - chrono::Duration::days(30)));
        self.db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM runs WHERE adapter='codex' AND (started_at >= ?1 OR process_state IN ('starting','running','stopping')))",
                    [since],
                    |r| r.get::<_, bool>(0),
                )?)
            })
            .unwrap_or(false)
    }

    pub fn refresh_codex_account(&self, explicit: bool) -> Result<Value> {
        if self.mode == super::Mode::Demo {
            return Err(AppError::unsupported(tr!(
                "デモモードではアカウント情報を取得しません",
                "Account information isn't retrieved in demo mode"
            )));
        }
        let (exe_id, exe, _ver, caps, _) = self.selected_executable(Adapter::Codex)?;
        if caps
            .get("accountQuota")
            .is_some_and(|c| c.value == Tri::False)
        {
            return Err(AppError::unsupported(
                caps["accountQuota"]
                    .reason
                    .clone()
                    .unwrap_or_else(|| tr!("未対応", "Not supported").into()),
            ));
        }
        let path_env = probe::launch_path(&exe, &self.extra_path_dirs());
        let now = crate::util::now();
        let info = match codex::read_account(&exe, &path_env, &self.app_version) {
            Ok(i) => i,
            Err(e) => {
                let msg = e.to_string();
                self.set_codex_status(json!({ "ok": false, "error": msg, "checkedAt": now_str(), "explicit": explicit }));
                return Err(AppError::new(crate::error::ErrorCode::ProcessFailed, msg));
            }
        };
        let mut status = json!({ "ok": true, "kind": info.kind, "display": info.display, "planType": info.plan_type,
            "rateLimitsError": info.rate_limits_error, "usageError": info.usage_error, "checkedAt": now_str(),
            "ptyLink": tr!("未確認（同じCODEX_HOMEの認証を使いますが、セッションのアカウントは確認できません）", "Not verified (uses the same CODEX_HOME authentication, but the session's account can't be checked)") });
        if info.kind == "none" {
            status["error"] = json!(tr!(
                "Codexにログインしていません。Codexの端末で /login または codex login を実行してください",
                "Not logged in to Codex. Run /login in a Codex terminal, or codex login"
            ));
            self.set_codex_status(status.clone());
            return Ok(status);
        }
        let subject = info
            .opaque_subject
            .clone()
            .unwrap_or_else(|| "unknown".into());
        let account_id = self.ensure_account(
            Adapter::Codex,
            &subject,
            &info.display,
            Some(&info.kind),
            info.plan_type.as_deref(),
        )?;
        status["accountId"] = json!(account_id);
        // quota
        let mut caps_update = vec![];
        for w in &info.rate_limits {
            let window_id = format!("{}:{}", w.limit_id, w.slot);
            let resets = w
                .resets_at
                .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
                .map(|d| crate::util::ts(&d));
            let ev = EventBuilder {
                source: crate::domain::event::EventSource {
                    adapter: SourceAdapter::Codex,
                    channel: Channel::AppServer,
                    stream_id: format!("account:{account_id}"),
                    epoch: "account".into(),
                    sequence: None,
                },
                scope: crate::domain::event::EventScope { kind: ScopeKind::Account, id: account_id.clone(), project_id: None, task_id: None, run_id: None },
            }
            .build(
                &new_id("evt"),
                &format!("quota:{window_id}:{}", now.timestamp_millis()),
                EventType::QuotaObserved,
                &now,
                &now,
                Quality::Reported,
                json!({ "windowId": window_id, "usedPercentage": w.used_percent, "windowDurationMins": w.window_duration_mins, "resetsAt": resets }),
            );
            self.ingest_value(
                &ev,
                Some(&format!(
                    "Codex {}",
                    w.limit_name.clone().unwrap_or_else(|| w.limit_id.clone())
                )),
            )?;
            caps_update.push("accountQuota");
        }
        // 日別アカウント履歴（bucket_snapshot、tokens.totalのみ）
        for (date, tokens) in &info.daily_usage {
            let Ok(d) = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d") else {
                continue;
            };
            let start = d.and_hms_opt(0, 0, 0).unwrap().and_utc();
            let end = start + chrono::Duration::days(1);
            let ev = EventBuilder {
                source: crate::domain::event::EventSource {
                    adapter: SourceAdapter::Codex,
                    channel: Channel::AppServer,
                    stream_id: format!("account:{account_id}:usage"),
                    epoch: "account".into(),
                    sequence: None,
                },
                scope: crate::domain::event::EventScope { kind: ScopeKind::Account, id: account_id.clone(), project_id: None, task_id: None, run_id: None },
            }
            .build(
                &new_id("evt"),
                &format!("bucket:{date}:{}", now.timestamp_millis()),
                EventType::UsageObserved,
                &now,
                &now,
                Quality::Reported,
                json!({ "metric": "tokens.total", "mode": "bucket_snapshot", "value": tokens, "unit": "tokens", "model": null,
                        "periodStart": crate::util::ts(&start), "periodEnd": crate::util::ts(&end), "coverage": "native_period" }),
            );
            self.ingest_value(&ev, None)?;
            caps_update.push("accountHistory");
        }
        let now_s = now_str();
        let _ = self.db.with(|c| {
            let caps_json: String = c.query_row(
                "SELECT capabilities_json FROM registered_executables WHERE id=?1",
                [&exe_id],
                |r| r.get(0),
            )?;
            let mut caps: Capabilities = serde_json::from_str(&caps_json).unwrap_or_default();
            for k in ["accountQuota", "accountHistory"] {
                let ok = caps_update.contains(&k);
                let reason = match (k, ok) {
                    ("accountQuota", false) => {
                        info.rate_limits_error.clone().unwrap_or_else(|| {
                            tr!(
                                "利用枠が返されませんでした",
                                "No usage limits were returned"
                            )
                            .into()
                        })
                    }
                    ("accountHistory", false) => info.usage_error.clone().unwrap_or_else(|| {
                        tr!(
                            "利用履歴が返されませんでした",
                            "No usage history was returned"
                        )
                        .into()
                    }),
                    _ => confirmed_reason("app-server"),
                };
                caps.insert(
                    k.into(),
                    Capability::new(
                        if ok { Tri::True } else { Tri::False },
                        Some(reason),
                        info.server_version.clone(),
                        &now_s,
                    ),
                );
            }
            c.execute(
                "UPDATE registered_executables SET capabilities_json=?2 WHERE id=?1",
                params![exe_id, serde_json::to_string(&caps)?],
            )?;
            Ok(())
        });
        self.set_codex_status(status.clone());
        self.emit("usage", None);
        self.emit("agents", None);
        Ok(status)
    }

    fn set_codex_status(&self, v: Value) {
        let _ = self.db.with(|c| {
            c.execute(
                "INSERT INTO settings(key, value_json) VALUES('_codexAccountStatus', ?1) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json",
                [v.to_string()],
            )?;
            Ok(())
        });
    }

    pub(crate) fn ensure_account(
        &self,
        adapter: Adapter,
        subject: &str,
        display: &str,
        auth_kind: Option<&str>,
        plan: Option<&str>,
    ) -> Result<String> {
        let now = now_str();
        self.db.with(|c| {
            c.execute(
                "INSERT INTO accounts(id, adapter, opaque_subject, display_name, auth_kind, plan_label, updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(adapter, opaque_subject) DO UPDATE SET display_name=excluded.display_name, auth_kind=COALESCE(excluded.auth_kind, auth_kind), plan_label=COALESCE(excluded.plan_label, plan_label), updated_at=excluded.updated_at",
                params![new_id("acc"), adapter.as_str(), subject, display, auth_kind, plan, now],
            )?;
            Ok(c.query_row("SELECT id FROM accounts WHERE adapter=?1 AND opaque_subject=?2", params![adapter.as_str(), subject], |r| r.get(0))?)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmed_reasons_are_recognized_in_either_language() {
        for w in [yoke_i18n::Lang::Ja, yoke_i18n::Lang::En] {
            let r = yoke_i18n::with_lang(w, || confirmed_reason("hooks"));
            assert!(is_confirmed_reason(&r), "{r}");
        }
        assert!(!is_confirmed_reason("OpenTelemetryの受信で確定します"));
        assert!(!is_confirmed_reason(
            "Confirmed once OpenTelemetry is received"
        ));
    }
}
