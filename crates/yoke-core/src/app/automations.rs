//! 自動化（DEC-20261127-automations）：保存、スケジューラ（定時・繰り返し）、イベント（応答終了・承認待ち・CLI終了・ステータス変更）、
//! アクション（タスクを起動・依頼を送る・ステータスを変える・通知）。判定は domain::automation の純粋関数。
//!
//! - 起動は手動と同じ通常の端末セッション（PTY）。承認が要る操作はCLIで止まり、受信箱・通知で知らせる。
//! - 依頼を送るのは、hooksで応答終了を観測していて、承認待ち・入力待ちがないセッションだけ（Codexには送らない）。
//! - 同じきっかけでは1回だけ（dedup_key）。1セッション・1時間あたりの上限で、自動化の連鎖を止める。
//! - 自動化によるステータス変更は、ステータス変更のトリガーに渡さない。
//! - yokeの実行中だけ動く（ウィンドウを閉じても動く）。起動していなかった間の予定は「見送り」として記録する。
//! - GitHub の確認（DEC-20261208-scheduled-tasks-and-pr-checks）：決めた間隔で gh を読み、新しく見つかった1件ごとに実行する（タスクを作って起動・通知）。

use super::{Core, Mode, query_json, query_one_json};
use crate::adapters::{issues, probe};
use crate::domain::activity;
use crate::domain::automation::{
    self as au, Action, Due, EventFacts, EventKind, IfRunning, Options, RepoScope, Seen, Trigger,
    WatchItem,
};
use crate::domain::initial_prompt;
use crate::domain::task_launch::{self, TaskLaunch};
use crate::domain::types::ActivityState;
use crate::error::{AppError, Result};
use crate::util::{new_id, now, now_str, parse_ts, ts};
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;
use yoke_i18n::{tr, trf};

/// GitHub の確認（gh search）の打ち切り
const WATCH_TIMEOUT: Duration = Duration::from_secs(30);

/// 自動化へ渡すイベント
#[derive(Debug, Clone)]
pub enum AutoEvent {
    ResponseFinished { run_id: String, turn_key: String },
    ProcessExited { run_id: String, success: bool },
}

/// ワーカーへのメッセージ
#[derive(Debug, Clone)]
pub enum AutoMsg {
    Event(AutoEvent),
    Tick,
}

#[derive(Debug, Clone)]
struct AutoRow {
    id: String,
    name: String,
    trigger: Trigger,
    action: Action,
    options: Options,
    next_fire_at: Option<DateTime<Utc>>,
}

struct Fire {
    dedup: String,
    detail: String,
    scheduled_for: Option<DateTime<Utc>>,
    source_run: Option<String>,
    source_task: Option<String>,
    note: Option<String>,
    /// GitHub の確認で見つけた1件（DEC-20261208-scheduled-tasks-and-pr-checks）
    item: Option<WatchItem>,
}

/// アクションの結果（outcome, message, 起動・送信したrun）
type Outcome = (&'static str, String, Option<String>);

const AUTO_COLS: &str = "id, name, enabled, trigger_json, action_json, options_json, trigger_kind, next_fire_at, last_fired_at, poll_json, revision, created_at, updated_at";

/// DBの trigger_kind。GitHub の確認も next_fire_at の時刻で動くので 'schedule'（DEC-20261208-scheduled-tasks-and-pr-checks）
fn kind_of(t: &Trigger) -> &'static str {
    match t {
        Trigger::Schedule { .. } | Trigger::Github { .. } => "schedule",
        Trigger::Event { .. } => "event",
    }
}

fn managed_note() -> String {
    tr!(
        "任せている途中のタスクです",
        "The task has unfinished handed-off work"
    )
    .into()
}

impl Core {
    // ---- 保存 ----

    fn parse_spec(&self, req: &Value) -> Result<(String, bool, Trigger, Action, Options)> {
        let name = req
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let enabled = req.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        let trigger: Trigger =
            serde_json::from_value(req.get("trigger").cloned().unwrap_or(Value::Null)).map_err(
                |_| AppError::validation(tr!("トリガーの形式が不正です", "Invalid trigger format")),
            )?;
        let mut action: Action = serde_json::from_value(
            req.get("action").cloned().unwrap_or(Value::Null),
        )
        .map_err(|_| {
            AppError::validation(tr!("アクションの形式が不正です", "Invalid action format"))
        })?;
        // タスクの起動の設定はタスク詳細と同じ検証・正規化（DEC-20261205-task-agent-model-mode）
        if let Action::CreateTask { launch, .. } = &mut action {
            *launch = task_launch::parse(&serde_json::to_value(&*launch)?)
                .map_err(AppError::validation)?;
            if let Some(pid) = &launch.profile_id {
                self.load_profile(pid).map_err(|_| {
                    AppError::validation(tr!("エージェントが見つかりません", "Agent not found"))
                })?;
            }
        }
        let options: Options = match req.get("options") {
            Some(o) if !o.is_null() => serde_json::from_value(o.clone()).map_err(|_| {
                AppError::validation(tr!("上限の形式が不正です", "Invalid limit format"))
            })?,
            _ => Options::default(),
        };
        au::validate(&name, &trigger, &action, &options).map_err(AppError::validation)?;
        // 対象の存在（rendererから受け取ったIDはDBで確かめる）
        let mut tasks: Vec<&str> = vec![];
        let mut projects: Vec<&str> = vec![];
        if let Some(t) = action.task_id().filter(|s| !s.trim().is_empty()) {
            tasks.push(t);
        }
        if let Action::CreateTask { project_id, .. } = &action {
            projects.push(project_id);
        }
        if let Trigger::Event { filter, .. } = &trigger {
            if let Some(t) = filter.task_id.as_deref().filter(|s| !s.trim().is_empty()) {
                tasks.push(t);
            }
            if let Some(p) = filter
                .project_id
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                projects.push(p);
            }
        }
        for t in tasks {
            self.task_get(t).map_err(|_| {
                AppError::validation(tr!(
                    "対象のタスクが見つかりません",
                    "The target task was not found"
                ))
            })?;
        }
        for p in projects {
            self.project_get(p).map_err(|_| {
                AppError::validation(tr!(
                    "対象のプロジェクトが見つかりません",
                    "The target project was not found"
                ))
            })?;
        }
        Ok((name, enabled, trigger, action, options))
    }

    fn schedule_next(
        &self,
        trigger: &Trigger,
        enabled: bool,
        after: DateTime<Utc>,
    ) -> Option<String> {
        match trigger {
            Trigger::Schedule { schedule } if enabled => {
                au::next_fire(schedule, after, self.timezone()).map(|t| ts(&t))
            }
            // 作成・変更・有効にしたら、次の判定ですぐ確認する
            Trigger::Github { .. } if enabled => Some(ts(&after)),
            _ => None,
        }
    }

    pub fn automation_create(&self, req: &Value) -> Result<Value> {
        let (name, enabled, trigger, action, options) = self.parse_spec(req)?;
        let id = new_id("auto");
        let now_s = now_str();
        let next = self.schedule_next(&trigger, enabled, now());
        let kind = kind_of(&trigger);
        self.db.with(|c| {
            c.execute(
                "INSERT INTO automations(id, name, enabled, trigger_json, action_json, options_json, trigger_kind, next_fire_at, created_at, updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
                params![id, name, enabled, serde_json::to_string(&trigger)?, serde_json::to_string(&action)?, serde_json::to_string(&options)?, kind, next, now_s],
            )?;
            Ok(())
        })?;
        self.emit("automations", Some(&id));
        self.automation_get(&id)
    }

    pub fn automation_update(
        &self,
        id: &str,
        expected_revision: i64,
        req: &Value,
    ) -> Result<Value> {
        let (name, enabled, trigger, action, options) = self.parse_spec(req)?;
        let next = self.schedule_next(&trigger, enabled, now());
        let kind = kind_of(&trigger);
        self.db.tx(|tx| {
            let rev: i64 = tx
                .query_row("SELECT revision FROM automations WHERE id=?1 AND archived_at IS NULL", [id], |r| r.get(0))
                .map_err(|_| AppError::not_found(tr!("自動化が見つかりません", "Automation not found")))?;
            if rev != expected_revision {
                return Err(AppError::conflict(tr!("ほかの場所で更新されました。開き直してから編集してください", "Updated elsewhere. Reopen it before editing")));
            }
            tx.execute(
                "UPDATE automations SET name=?2, enabled=?3, trigger_json=?4, action_json=?5, options_json=?6, trigger_kind=?7, next_fire_at=?8, revision=revision+1, updated_at=?9 WHERE id=?1",
                params![id, name, enabled, serde_json::to_string(&trigger)?, serde_json::to_string(&action)?, serde_json::to_string(&options)?, kind, next, now_str()],
            )?;
            Ok(())
        })?;
        self.emit("automations", Some(id));
        self.automation_get(id)
    }

    pub fn automation_set_enabled(&self, id: &str, enabled: bool) -> Result<Value> {
        let a = self.load_auto(id)?;
        let next = self.schedule_next(&a.trigger, enabled, now());
        self.db.with(|c| {
            c.execute(
                "UPDATE automations SET enabled=?2, next_fire_at=?3, revision=revision+1, updated_at=?4 WHERE id=?1 AND archived_at IS NULL",
                params![id, enabled, next, now_str()],
            )?;
            Ok(())
        })?;
        self.emit("automations", Some(id));
        self.automation_get(id)
    }

    /// 削除（記録を残すため非表示にする）
    pub fn automation_delete(&self, id: &str) -> Result<Value> {
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE automations SET archived_at=?2, enabled=0, next_fire_at=NULL WHERE id=?1 AND archived_at IS NULL",
                params![id, now_str()],
            )?)
        })?;
        if n == 0 {
            return Err(AppError::not_found(tr!(
                "自動化が見つかりません",
                "Automation not found"
            )));
        }
        self.emit("automations", Some(id));
        Ok(json!({ "deleted": true }))
    }

    /// タイムゾーンの変更後に次の予定を計算し直す
    pub(crate) fn automation_reschedule_all(&self) -> Result<()> {
        let now_t = now();
        let rows: Vec<(String, String, bool)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id, trigger_json, enabled FROM automations WHERE archived_at IS NULL AND trigger_kind='schedule'")?;
            let v = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .filter_map(|r| r.ok())
                .collect();
            Ok(v)
        })?;
        for (id, tj, enabled) in rows {
            let Ok(t) = serde_json::from_str::<Trigger>(&tj) else {
                continue;
            };
            let next = self.schedule_next(&t, enabled, now_t);
            self.db.with(|c| {
                c.execute(
                    "UPDATE automations SET next_fire_at=?2 WHERE id=?1",
                    params![id, next],
                )?;
                Ok(())
            })?;
        }
        self.emit("automations", None);
        Ok(())
    }

    fn auto_json(&self, c: &rusqlite::Connection, mut v: Value) -> Result<Value> {
        // trigger_json等は query_json がJSONとして読み、キーから _json を外している
        v["enabled"] = json!(v["enabled"] == json!(1) || v["enabled"] == json!(true));
        let id = v["id"].as_str().unwrap_or("").to_string();
        v["last"] = query_one_json(
            c,
            "SELECT id, outcome, message, fired_at, run_id, detail FROM automation_firings WHERE automation_id=?1 ORDER BY fired_at DESC LIMIT 1",
            [&id],
        )?
        .unwrap_or(Value::Null);
        // 表示用の名前（タスク・プロジェクト）
        let mut names = serde_json::Map::new();
        let mut ids: Vec<String> = vec![];
        if let Some(t) = v["action"]["taskId"].as_str() {
            ids.push(t.to_string());
        }
        if let Some(t) = v["trigger"]["filter"]["taskId"].as_str() {
            ids.push(t.to_string());
        }
        for t in ids {
            if let Some(title) = c
                .query_row("SELECT title FROM tasks WHERE id=?1", [&t], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
            {
                names.insert(t, json!(title));
            }
        }
        for p in [
            v["trigger"]["filter"]["projectId"].as_str(),
            v["action"]["projectId"].as_str(),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(n) = c
                .query_row("SELECT display_name FROM projects WHERE id=?1", [p], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
            {
                names.insert(p.to_string(), json!(n));
            }
        }
        v["names"] = Value::Object(names);
        Ok(v)
    }

    pub fn automation_list(&self) -> Result<Vec<Value>> {
        self.db.with(|c| {
            let rows = query_json(
                c,
                &format!("SELECT {AUTO_COLS} FROM automations WHERE archived_at IS NULL ORDER BY created_at"),
                [],
            )?;
            rows.into_iter().map(|v| self.auto_json(c, v)).collect()
        })
    }

    pub fn automation_get(&self, id: &str) -> Result<Value> {
        self.db.with(|c| {
            let v = query_one_json(
                c,
                &format!("SELECT {AUTO_COLS} FROM automations WHERE id=?1 AND archived_at IS NULL"),
                [id],
            )?
            .ok_or_else(|| {
                AppError::not_found(tr!("自動化が見つかりません", "Automation not found"))
            })?;
            self.auto_json(c, v)
        })
    }

    /// 実行の記録（新しい順）。automationId・firingIdで絞り込める
    pub fn automation_firings(&self, filter: &Value) -> Result<Vec<Value>> {
        let auto = filter.get("automationId").and_then(Value::as_str);
        let fid = filter.get("firingId").and_then(Value::as_str);
        let limit = filter
            .get("limit")
            .and_then(Value::as_i64)
            .unwrap_or(50)
            .clamp(1, 500);
        self.db.with(|c| {
            query_json(
                c,
                "SELECT f.id, f.automation_id, a.name AS automation_name, f.fired_at, f.scheduled_for, f.detail, f.source_run_id, f.source_task_id,
                        f.outcome, f.message, f.run_id, f.finished_at, t.title AS task_title
                 FROM automation_firings f JOIN automations a ON a.id=f.automation_id LEFT JOIN tasks t ON t.id=f.source_task_id
                 WHERE (?1 IS NULL OR f.automation_id=?1) AND (?2 IS NULL OR f.id=?2)
                 ORDER BY f.fired_at DESC LIMIT ?3",
                params![auto, fid, limit],
            )
        })
    }

    fn load_auto(&self, id: &str) -> Result<AutoRow> {
        let (name, tj, aj, oj, next): (String, String, String, String, Option<String>) = self.db.with(|c| {
            c.query_row(
                "SELECT name, trigger_json, action_json, options_json, next_fire_at FROM automations WHERE id=?1 AND archived_at IS NULL",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .map_err(|_| AppError::not_found(tr!("自動化が見つかりません", "Automation not found")))
        })?;
        Ok(AutoRow {
            id: id.to_string(),
            name,
            trigger: serde_json::from_str(&tj)?,
            action: serde_json::from_str(&aj)?,
            options: serde_json::from_str(&oj).unwrap_or_default(),
            next_fire_at: next.as_deref().and_then(parse_ts),
        })
    }

    fn enabled_autos(&self, kind: &str) -> Vec<AutoRow> {
        let ids: Vec<String> = self
            .db
            .with(|c| {
                let mut st = c.prepare(
                    "SELECT id FROM automations WHERE archived_at IS NULL AND enabled=1 AND trigger_kind=?1 ORDER BY created_at",
                )?;
                let v = st.query_map([kind], |r| r.get(0))?.filter_map(|r| r.ok()).collect();
                Ok(v)
            })
            .unwrap_or_default();
        ids.iter()
            .filter_map(|id| self.load_auto(id).ok())
            .collect()
    }

    // ---- きっかけ ----

    /// ワーカーへ渡す（ワーカーがなければ同じスレッドで処理する：テスト・GUIなしのハーネス）
    pub(crate) fn automation_notify(&self, ev: AutoEvent) {
        if self.mode != Mode::Real {
            return;
        }
        if let Some(tx) = self.automation_tx.get() {
            let _ = tx.send(AutoMsg::Event(ev));
        } else {
            self.automation_handle_event(&ev);
        }
    }

    pub(crate) fn automation_request_tick(&self) {
        if let Some(tx) = self.automation_tx.get() {
            let _ = tx.send(AutoMsg::Tick);
        }
    }

    /// ワーカーを起動する（1本。発火は順に処理するので同じ自動化が並行して動かない）
    pub(crate) fn start_automation_worker(self: &std::sync::Arc<Self>) {
        if self.mode != Mode::Real || self.automation_tx.get().is_some() {
            return;
        }
        let (tx, rx) = crossbeam_channel::unbounded::<AutoMsg>();
        if self.automation_tx.set(tx).is_err() {
            return;
        }
        let weak = std::sync::Arc::downgrade(self);
        std::thread::Builder::new()
            .name("yoke-automation".into())
            .spawn(move || {
                while let Ok(msg) = rx.recv() {
                    let Some(core) = weak.upgrade() else { break };
                    match msg {
                        AutoMsg::Event(ev) => core.automation_handle_event(&ev),
                        AutoMsg::Tick => core.automation_tick(now()),
                    }
                }
            })
            .ok();
    }

    /// 予定時刻の到来と、承認待ちの継続を調べる
    pub fn automation_tick(&self, now_t: DateTime<Utc>) {
        if self.mode != Mode::Real {
            return;
        }
        let tz = self.timezone();
        for a in self.enabled_autos("schedule") {
            // GitHub の確認：時刻を過ぎたら次の確認の時刻へ進めてから確認する。
            // スリープ等で遅れても、見送りにはせずその場で1回確認する（見つけたものはまだ一覧にある）
            if let (Trigger::Github { minutes, .. }, Some(at)) = (&a.trigger, a.next_fire_at) {
                if at <= now_t {
                    let next = now_t + chrono::Duration::minutes(i64::from(*minutes));
                    let _ = self.db.with(|c| {
                        c.execute(
                            "UPDATE automations SET next_fire_at=?2 WHERE id=?1",
                            params![a.id, ts(&next)],
                        )?;
                        Ok(())
                    });
                    self.github_poll(&a, now_t);
                }
                continue;
            }
            let (Trigger::Schedule { schedule }, Some(at)) = (&a.trigger, a.next_fire_at) else {
                continue;
            };
            let (d, next) = au::due(schedule, at, now_t, tz, a.options.catch_up);
            if d == Due::NotYet {
                continue;
            }
            // 先に次の予定へ進める（実行中に落ちても同じ予定を二重に実行しない。dedup_keyでも防ぐ）
            let _ = self.db.with(|c| {
                c.execute(
                    "UPDATE automations SET next_fire_at=?2 WHERE id=?1",
                    params![a.id, next.map(|t| ts(&t))],
                )?;
                Ok(())
            });
            let local = at.with_timezone(&tz).format("%m/%d %H:%M").to_string();
            match d {
                Due::Fire { missed } => {
                    self.fire(
                        &a,
                        Fire {
                            dedup: format!("sch:{}:{}", a.id, ts(&at)),
                            detail: trf!("予定 {local}", "Scheduled {local}"),
                            scheduled_for: Some(at),
                            source_run: None,
                            source_task: None,
                            note: (missed > 0).then(|| {
                                trf!(
                                    "見送った予定{missed}回分をまとめて1回実行",
                                    "Ran once for {missed} missed schedules"
                                )
                            }),
                            item: None,
                        },
                    );
                }
                Due::Missed { count } => self.record_missed(&a, at, &local, count),
                Due::NotYet => {}
            }
        }
        // 承認待ちが続いている（hooksの承認待ち。入力待ちは含めない）
        let autos: Vec<AutoRow> = self
            .enabled_autos("event")
            .into_iter()
            .filter(|a| {
                matches!(
                    a.trigger,
                    Trigger::Event {
                        event: EventKind::ApprovalWaiting,
                        ..
                    }
                )
            })
            .collect();
        if autos.is_empty() {
            return;
        }
        let open: Vec<(String, String, String, String, String, String, String)> = self
            .db
            .with(|c| {
                let mut st = c.prepare(
                    "SELECT a.id, a.run_id, a.created_at, a.summary, s.task_id, t.project_id, t.title
                     FROM attention_requests a JOIN runs r ON r.id=a.run_id JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                     WHERE a.state='open' AND a.kind='approval' AND r.process_state IN ('starting','running','stopping')",
                )?;
                let v = st
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?
                    .filter_map(|r| r.ok())
                    .collect();
                Ok(v)
            })
            .unwrap_or_default();
        for (att, run, created, summary, task, project, title) in open {
            let minutes = parse_ts(&created)
                .map(|t| (now_t - t).num_minutes())
                .unwrap_or(0);
            let facts = EventFacts {
                kind: EventKind::ApprovalWaiting,
                project_id: &project,
                task_id: &task,
                exit_success: None,
                waiting_minutes: Some(minutes),
            };
            for a in &autos {
                if au::event_matches(&a.trigger, &facts) {
                    self.fire(
                        a,
                        Fire {
                            dedup: format!("ap:{}:{att}", a.id),
                            detail: trf!(
                                "承認待ち{minutes}分: {title}（{}）",
                                "Waiting for approval for {minutes} min: {title} ({})",
                                crate::util::truncate(&summary, 60)
                            ),
                            scheduled_for: None,
                            source_run: Some(run.clone()),
                            source_task: Some(task.clone()),
                            note: None,
                            item: None,
                        },
                    );
                }
            }
        }
    }

    pub fn automation_handle_event(&self, ev: &AutoEvent) {
        if self.mode != Mode::Real {
            return;
        }
        let autos = self.enabled_autos("event");
        if autos.is_empty() {
            return;
        }
        let (kind, run_id, task_id, project_id, title, exit_success, key) = match ev {
            AutoEvent::ResponseFinished { run_id, turn_key } => {
                let Ok(ctx) = self.run_ctx(run_id) else {
                    return;
                };
                (
                    EventKind::ResponseFinished,
                    Some(run_id.clone()),
                    ctx.task_id,
                    ctx.project_id,
                    ctx.task_title,
                    None,
                    format!("{run_id}:{turn_key}"),
                )
            }
            AutoEvent::ProcessExited { run_id, success } => {
                let Ok(ctx) = self.run_ctx(run_id) else {
                    return;
                };
                (
                    EventKind::ProcessExited,
                    Some(run_id.clone()),
                    ctx.task_id,
                    ctx.project_id,
                    ctx.task_title,
                    Some(*success),
                    run_id.clone(),
                )
            }
        };
        let facts = EventFacts {
            kind,
            project_id: &project_id,
            task_id: &task_id,
            exit_success,
            waiting_minutes: None,
        };
        let label = match kind {
            EventKind::ResponseFinished => tr!("応答終了", "Response finished").to_string(),
            EventKind::ProcessExited => {
                if exit_success == Some(true) {
                    tr!("CLI終了", "CLI exited").into()
                } else {
                    tr!("CLI異常終了", "CLI crashed").into()
                }
            }
            EventKind::ApprovalWaiting => tr!("承認待ち", "Needs approval").into(),
        };
        let prefix = match kind {
            EventKind::ResponseFinished => "rf",
            EventKind::ProcessExited => "px",
            EventKind::ApprovalWaiting => "ap",
        };
        for a in autos {
            if au::event_matches(&a.trigger, &facts) {
                self.fire(
                    &a,
                    Fire {
                        dedup: format!("{prefix}:{}:{key}", a.id),
                        detail: format!("{label}: {title}"),
                        scheduled_for: None,
                        source_run: run_id.clone(),
                        source_task: Some(task_id.clone()),
                        note: None,
                        item: None,
                    },
                );
            }
        }
    }

    /// 手動で1回実行する（スケジュール、または対象のタスクを指定した自動化）
    pub fn automation_run_now(&self, id: &str) -> Result<Value> {
        if self.mode != Mode::Real {
            return Err(AppError::unsupported(tr!(
                "デモモードでは自動化を実行しません",
                "Automations don't run in demo mode"
            )));
        }
        let a = self.load_auto(id)?;
        // GitHub の確認は、今すぐ確認する（見つけた1件ごとの実行は記録に残る）
        if matches!(a.trigger, Trigger::Github { .. }) {
            let p = self.github_poll(&a, now());
            return Ok(if p["ok"] == json!(true) {
                json!({ "outcome": "done", "message": poll_message(&p) })
            } else {
                json!({ "outcome": "failed", "message": p["error"] })
            });
        }
        let needs_event = matches!(a.trigger, Trigger::Event { .. })
            && a.action.task_id().is_none_or(|t| t.trim().is_empty())
            && !matches!(a.action, Action::Notify { .. });
        if needs_event {
            return Err(AppError::validation(tr!(
                "対象をイベントから決める自動化は、手動では実行できません（アクションのタスクを指定してください）",
                "An automation whose target comes from an event can't be run manually (set a task on the action)"
            )));
        }
        let fid = self.fire(
            &a,
            Fire {
                dedup: format!("man:{}:{}", a.id, new_id("m")),
                detail: tr!("手動で実行", "Run manually").into(),
                scheduled_for: None,
                source_run: None,
                source_task: a.action.task_id().map(str::to_string),
                note: None,
                item: None,
            },
        );
        let rows = self.automation_firings(&json!({ "firingId": fid }))?;
        Ok(rows.into_iter().next().unwrap_or(Value::Null))
    }

    // ---- 実行 ----

    fn record_missed(&self, a: &AutoRow, at: DateTime<Utc>, local: &str, count: u32) {
        let id = new_id("fire");
        let msg = if count > 1 {
            trf!(
                "yokeが起動していなかった（またはスリープ中だった）ため、{local}からの予定{count}回を見送りました",
                "Skipped {count} schedules since {local} because yoke wasn't running (or was asleep)"
            )
        } else {
            tr!(
                "yokeが起動していなかった（またはスリープ中だった）ため見送りました",
                "Skipped because yoke wasn't running (or was asleep)"
            )
            .to_string()
        };
        let _ = self.db.with(|c| {
            c.execute(
                "INSERT OR IGNORE INTO automation_firings(id, automation_id, dedup_key, fired_at, scheduled_for, detail, outcome, message, finished_at)
                 VALUES(?1,?2,?3,?4,?5,?6,'missed',?7,?4)",
                params![id, a.id, format!("sch:{}:{}", a.id, ts(&at)), now_str(), ts(&at), trf!("予定 {local}", "Scheduled {local}"), msg],
            )?;
            Ok(())
        });
        self.emit("automations", Some(&a.id));
    }

    /// 1回の実行。同じdedup_keyなら何もしない。返すのは記録のID
    fn fire(&self, a: &AutoRow, f: Fire) -> String {
        let fid = new_id("fire");
        let now_s = now_str();
        let inserted = self
            .db
            .with(|c| {
                Ok(c.execute(
                    "INSERT OR IGNORE INTO automation_firings(id, automation_id, dedup_key, fired_at, scheduled_for, detail, source_run_id, source_task_id, outcome)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'running')",
                    params![fid, a.id, f.dedup, now_s, f.scheduled_for.map(|t| ts(&t)), f.detail, f.source_run, f.source_task],
                )?)
            })
            .unwrap_or(0);
        if inserted == 0 {
            return fid;
        }
        let since = ts(&(now() - chrono::Duration::hours(1)));
        let (per_run, per_hour): (Option<u32>, u32) = self
            .db
            .with(|c| {
                let per_run = match &f.source_run {
                    Some(r) => Some(c.query_row(
                        "SELECT count(*) FROM automation_firings WHERE automation_id=?1 AND source_run_id=?2 AND outcome='done'",
                        params![a.id, r],
                        |x| x.get(0),
                    )?),
                    None => None,
                };
                let per_hour = c.query_row(
                    "SELECT count(*) FROM automation_firings WHERE automation_id=?1 AND outcome='done' AND fired_at>=?2",
                    params![a.id, since],
                    |x| x.get(0),
                )?;
                Ok((per_run, per_hour))
            })
            .unwrap_or((None, 0));
        let result: Outcome = match au::limit_reason(&a.options, per_run, per_hour) {
            Some(why) => ("skipped", why, None),
            None => match self.execute_action(a, &f, &fid) {
                Ok(o) => o,
                Err(e) => ("failed", e.message, None),
            },
        };
        let message = match &f.note {
            Some(n) => trf!("{}（{n}）", "{} ({n})", result.1),
            None => result.1.clone(),
        };
        let _ = self.db.tx(|tx| {
            tx.execute(
                "UPDATE automation_firings SET outcome=?2, message=?3, run_id=?4, finished_at=?5 WHERE id=?1",
                params![fid, result.0, message, result.2, now_str()],
            )?;
            if result.0 == "done" {
                tx.execute("UPDATE automations SET last_fired_at=?2 WHERE id=?1", params![a.id, now_s])?;
            }
            Ok(())
        });
        self.emit("automations", Some(&a.id));
        // 画面へ知らせる（トースト）。起動したセッションはワークスペースの一覧に出る
        self.emit("automation_fired", Some(&fid));
        fid
    }

    fn execute_action(&self, a: &AutoRow, f: &Fire, fid: &str) -> Result<Outcome> {
        let event_task = f.source_task.as_deref();
        match &a.action {
            Action::LaunchTask {
                prompt, if_running, ..
            } => {
                let task = au::target_task(&a.action, event_task).ok_or_else(|| {
                    AppError::validation(tr!(
                        "起動するタスクがありません",
                        "There's no task to launch"
                    ))
                })?;
                let custom = prompt.as_deref().map(str::trim).filter(|p| !p.is_empty());
                self.auto_launch(&a.id, task, custom.is_some(), *if_running, custom, fid)
            }
            Action::SendPrompt { prompt, .. } => {
                // イベントのセッション、なければ（スケジュール・ステータス変更）タスクの稼働中のセッション
                let run = match (&f.source_run, au::target_task(&a.action, event_task)) {
                    (Some(r), _) if a.action.task_id().is_none_or(|t| t.trim().is_empty()) => {
                        Some(r.clone())
                    }
                    (_, Some(t)) => self.live_run_of_task(t)?,
                    _ => None,
                };
                match run {
                    Some(r) => self.auto_send(&r, prompt),
                    None => Ok((
                        "skipped",
                        tr!("稼働中のセッションがありません", "No session is running").into(),
                        None,
                    )),
                }
            }
            Action::Notify { message } => {
                let body = message
                    .as_deref()
                    .map(str::trim)
                    .filter(|m| !m.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| f.detail.clone());
                self.sink.os_notify(
                    &trf!("自動化: {}", "Automation: {}", a.name),
                    &body,
                    f.source_run.as_deref(),
                );
                Ok((
                    "done",
                    tr!("通知しました", "Notified").into(),
                    f.source_run.clone(),
                ))
            }
            Action::CreateTask {
                project_id,
                prompt,
                launch,
            } => self.auto_create_task(a, f, fid, project_id, prompt, launch),
        }
    }

    /// プロジェクトに新しいタスクを作り、そのタスクを起動する（DEC-20261208-scheduled-tasks-and-pr-checks）。
    /// 依頼がタスクの依頼文になり、起動時に最初のメッセージとして送られる（DEC-20261126-request-as-first-message）。
    fn auto_create_task(
        &self,
        a: &AutoRow,
        f: &Fire,
        fid: &str,
        project_id: &str,
        prompt: &str,
        launch: &TaskLaunch,
    ) -> Result<Outcome> {
        // 保存後にアーカイブされたエージェントでは、タスクを作る前に止める
        if let Some(pid) = &launch.profile_id
            && self.load_profile(pid).is_err()
        {
            return Ok((
                "failed",
                tr!(
                    "エージェントが見つからないため、タスクを作りませんでした",
                    "Didn't create the task because the agent wasn't found"
                )
                .into(),
                None,
            ));
        }
        let title = au::created_task_title(&a.name, f.item.as_ref(), &f.detail);
        let objective = au::created_task_prompt(prompt, f.item.as_ref());
        let task = self.task_create(project_id, &title, &objective)?;
        let task_id = task["id"].as_str().unwrap_or("").to_string();
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE automation_firings SET source_task_id=?2 WHERE id=?1",
                params![fid, task_id],
            )?;
            Ok(())
        });
        if !launch.is_empty() {
            let rev = task["revision"].as_i64().unwrap_or(1);
            if let Err(e) = self.task_update(&task_id, rev, &json!({ "launch": launch })) {
                return Ok((
                    "failed",
                    trf!(
                        "タスクを作りましたが、起動の設定を保存できませんでした（{}）",
                        "Created the task, but couldn't save its launch settings ({})",
                        e.message
                    ),
                    None,
                ));
            }
        }
        Ok(
            match self.auto_launch(&a.id, &task_id, false, IfRunning::Launch, None, fid) {
                Ok((o, m, r)) => (o, trf!("タスクを作りました。{m}", "Created a task. {m}"), r),
                Err(e) => (
                    "failed",
                    trf!(
                        "タスクを作りましたが、起動できませんでした（{}）",
                        "Created the task, but couldn't launch it ({})",
                        e.message
                    ),
                    None,
                ),
            },
        )
    }

    /// GitHub を確認し、新しく見つかった1件（または一覧に戻ってきた1件）ごとに実行する（DEC-20261208-scheduled-tasks-and-pr-checks）。
    /// 1時間あたりの上限に達したら残りは次の確認へ回す（見送りとして消費しない）。結果は poll_json に残して返す。
    fn github_poll(&self, a: &AutoRow, now_t: DateTime<Utc>) -> Value {
        let prev: Value = self
            .db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT poll_json FROM automations WHERE id=?1",
                    [&a.id],
                    |r| r.get::<_, Option<String>>(0),
                )?)
            })
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        let prev_ok = prev["okAt"].as_str().and_then(parse_ts);
        let result = self.github_poll_inner(a, now_t, prev_ok);
        let status = match result {
            Ok((count, fired, deferred)) => json!({
                "at": ts(&now_t), "okAt": ts(&now_t), "ok": true,
                "count": count, "fired": fired, "deferred": deferred,
            }),
            Err(e) => json!({
                "at": ts(&now_t), "okAt": prev["okAt"], "ok": false, "error": e.message,
            }),
        };
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE automations SET poll_json=?2 WHERE id=?1",
                params![a.id, status.to_string()],
            )?;
            Ok(())
        });
        self.emit("automations", Some(&a.id));
        status
    }

    /// 戻り値は（一覧の件数、実行した件数、上限で次へ回した件数）
    fn github_poll_inner(
        &self,
        a: &AutoRow,
        now_t: DateTime<Utc>,
        prev_ok: Option<DateTime<Utc>>,
    ) -> Result<(usize, usize, usize)> {
        let Trigger::Github { scope, .. } = &a.trigger else {
            return Ok((0, 0, 0));
        };
        let repos = match (scope, &a.action) {
            (RepoScope::Project, Action::CreateTask { project_id, .. }) => {
                let slugs = self.project_github_slugs(project_id)?;
                if slugs.is_empty() {
                    return Err(AppError::validation(tr!(
                        "作成先のプロジェクトに、origin が GitHub のリポジトリがありません",
                        "The target project has no repository whose origin is on GitHub"
                    )));
                }
                slugs
            }
            _ => vec![],
        };
        let gh = self.gh_path().ok_or_else(|| {
            AppError::unsupported(tr!(
                "gh が見つかりません（https://cli.github.com/ から導入し、gh auth login で認証してください）",
                "gh was not found (install it from https://cli.github.com/ and run gh auth login)"
            ))
        })?;
        let path_env = probe::launch_path(&gh, &self.extra_path_dirs());
        let items = issues::search_review_requested(&gh, &path_env, &repos, WATCH_TIMEOUT)
            .map_err(AppError::process)?;
        let seen: HashMap<String, Seen> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT item_key, round, fired_round, last_seen_at FROM automation_items WHERE automation_id=?1",
            )?;
            let v = st
                .query_map([&a.id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, u32>(1)?,
                        r.get::<_, u32>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })?
                .filter_map(|r| r.ok())
                .filter_map(|(k, round, fired_round, at)| {
                    Some((
                        k,
                        Seen {
                            round,
                            fired_round,
                            last_seen_at: parse_ts(&at)?,
                        },
                    ))
                })
                .collect();
            Ok(v)
        })?;
        let keys: Vec<String> = items.iter().map(|i| i.key.clone()).collect();
        let steps = au::plan_poll(&keys, &seen, prev_ok);
        let now_s = ts(&now_t);
        self.db.tx(|tx| {
            for s in &steps {
                tx.execute(
                    "INSERT INTO automation_items(automation_id, item_key, round, fired_round, first_seen_at, last_seen_at)
                     VALUES(?1,?2,?3,0,?4,?4)
                     ON CONFLICT(automation_id, item_key) DO UPDATE SET round=excluded.round, last_seen_at=excluded.last_seen_at",
                    params![a.id, s.key, s.round, now_s],
                )?;
            }
            Ok(())
        })?;
        let (mut fired, mut deferred) = (0usize, 0usize);
        for (s, item) in steps.iter().zip(items.iter()) {
            if !s.fire {
                continue;
            }
            if deferred > 0 || self.hourly_limit_reached(a) {
                deferred += 1;
                continue;
            }
            self.fire(
                a,
                Fire {
                    dedup: format!("gh:{}:{}:{}", a.id, s.key, s.round),
                    detail: trf!(
                        "レビュー依頼: {} {}",
                        "Review request: {} {}",
                        s.key,
                        crate::util::truncate(&item.title, 80)
                    ),
                    scheduled_for: None,
                    source_run: None,
                    source_task: None,
                    note: None,
                    item: Some(item.clone()),
                },
            );
            fired += 1;
            let _ = self.db.with(|c| {
                c.execute(
                    "UPDATE automation_items SET fired_round=?3 WHERE automation_id=?1 AND item_key=?2",
                    params![a.id, s.key, s.round],
                )?;
                Ok(())
            });
        }
        Ok((items.len(), fired, deferred))
    }

    fn hourly_limit_reached(&self, a: &AutoRow) -> bool {
        let since = ts(&(now() - chrono::Duration::hours(1)));
        let n: u32 = self
            .db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT count(*) FROM automation_firings WHERE automation_id=?1 AND outcome='done' AND fired_at>=?2",
                    params![a.id, since],
                    |x| x.get(0),
                )?)
            })
            .unwrap_or(0);
        au::limit_reason(&a.options, None, n).is_some()
    }

    fn live_run_of_task(&self, task_id: &str) -> Result<Option<String>> {
        self.db.with(|c| {
            Ok(c.query_row(
                "SELECT r.id FROM runs r JOIN sessions s ON s.id=r.session_id
                 WHERE s.task_id=?1 AND r.process_state IN ('starting','running','stopping') ORDER BY r.started_at DESC LIMIT 1",
                [task_id],
                |r| r.get(0),
            )
            .optional()?)
        })
    }

    /// タスクで前回使った作業場所（片付けていないテーマ）。なければプロジェクトの既定の作業フォルダ（DEC-20261203-read-only-main-clone）、
    /// それもなければプロジェクト
    pub(crate) fn last_workspace_of_task(&self, task_id: &str) -> Result<Value> {
        let unit: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT r.unit_id FROM runs r JOIN sessions s ON s.id=r.session_id JOIN workspace_units u ON u.id=r.unit_id
                 WHERE s.task_id=?1 AND u.removed_at IS NULL ORDER BY r.started_at DESC LIMIT 1",
                [task_id],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        let unit = match unit {
            Some(u) => Some(u),
            None => {
                let pid: Option<String> = self.db.with(|c| {
                    Ok(
                        c.query_row("SELECT project_id FROM tasks WHERE id=?1", [task_id], |r| {
                            r.get(0)
                        })
                        .optional()?,
                    )
                })?;
                pid.and_then(|p| self.project_home_unit(&p))
            }
        };
        Ok(match unit {
            Some(u) => json!({ "kind": "unit", "id": u }),
            None => json!({ "kind": "project" }),
        })
    }

    /// 自動化の依頼文（起動の計画・起動時の読み直しに使う）
    pub(crate) fn automation_prompt(&self, id: &str) -> Result<String> {
        let a = self.load_auto(id)?;
        match &a.action {
            Action::LaunchTask {
                prompt: Some(p), ..
            } if !p.trim().is_empty() => Ok(p.clone()),
            _ => Err(AppError::not_found(tr!(
                "自動化の依頼文がありません",
                "The automation has no request"
            ))),
        }
    }

    fn auto_launch(
        &self,
        auto_id: &str,
        task_id: &str,
        custom_prompt: bool,
        if_running: IfRunning,
        prompt: Option<&str>,
        fid: &str,
    ) -> Result<Outcome> {
        let task = self.task_get(task_id)?;
        if task["status"].as_str() == Some("closed") {
            return Ok((
                "skipped",
                tr!("完了したタスクです", "The task is done").into(),
                None,
            ));
        }
        if self.managed_task(task_id)?.is_some() {
            return Ok(("skipped", managed_note(), None));
        }
        if let Some(live) = self.live_run_of_task(task_id)? {
            match if_running {
                IfRunning::Skip => {
                    return Ok((
                        "skipped",
                        tr!("稼働中のセッションがあります", "A session is running").into(),
                        Some(live),
                    ));
                }
                IfRunning::Send => {
                    let text = prompt
                        .map(str::to_string)
                        .unwrap_or_else(|| task["objective"].as_str().unwrap_or("").to_string());
                    return self.auto_send(&live, &text);
                }
                IfRunning::Launch => {}
            }
        }
        let project = self.project_get(task["projectId"].as_str().unwrap_or(""))?;
        // エージェントはタスクの起動の設定（DEC-20261205-task-agent-model-mode。アーカイブ済みなら使わない）、なければプロジェクトの既定
        let profile = task["launch"]["profileId"]
            .as_str()
            .filter(|p| self.load_profile(p).is_ok())
            .map(Value::from)
            .unwrap_or_else(|| project["defaultProfileId"].clone());
        let mut req = json!({
            "taskId": task_id,
            "profileId": profile,
            "workspace": self.last_workspace_of_task(task_id)?,
            "setTaskInProgress": true,
            "initialPrompt": true,
            "rows": 40, "cols": 140,
        });
        if custom_prompt {
            req["promptAutomationId"] = json!(auto_id);
        }
        let preview = self.session_plan_launch(&req)?;
        let ip = &preview["initialPrompt"];
        if ip["send"] != json!(true) {
            return Ok((
                "failed",
                trf!(
                    "依頼を最初のメッセージとして送れないため起動しませんでした（{}）",
                    "Not launched because the request can't be sent as the first message ({})",
                    ip["reason"]
                        .as_str()
                        .unwrap_or(tr!("依頼文が空です", "the request is empty"))
                ),
                None,
            ));
        }
        let mut notes: Vec<String> = vec![];
        for w in preview["integration"]["warnings"]
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            notes.push(w.as_str().unwrap_or("").to_string());
        }
        for i in preview["profileIssues"]
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            if i["severity"] == "warning" {
                notes.push(i["message"].as_str().unwrap_or("").to_string());
            }
        }
        let plan_id = preview["planId"].as_str().unwrap_or("").to_string();
        let r = self.session_launch(&format!("auto_{fid}"), &plan_id)?;
        let run_id = r["runId"].as_str().map(str::to_string);
        let mut msg = trf!(
            "起動しました（{}）",
            "Launched ({})",
            preview["cwdDisplay"].as_str().unwrap_or("")
        );
        if !notes.is_empty() {
            msg.push_str(&trf!(
                "。注意: {}",
                ". Note: {}",
                notes.join(tr!("／", " / "))
            ));
        }
        Ok(("done", msg, run_id))
    }

    /// 応答終了のセッションへ依頼を送る（貼り付け＋Enter）
    fn auto_send(&self, run_id: &str, prompt: &str) -> Result<Outcome> {
        let ctx = self.run_ctx(run_id)?;
        if !ctx.process_state.is_live() {
            return Ok((
                "skipped",
                tr!("セッションは終了しています", "The session has ended").into(),
                None,
            ));
        }
        // 管理実行の親・担当は yoke が進める。ほかからの自動の依頼を混ぜない（DEC-20261226-task-orchestration）
        if self.managed_session(&ctx.session_id)?.is_some() {
            return Ok(("skipped", managed_note(), None));
        }
        // CLI の名前ではなく、応答の終わりを観測できるか（能力）で決める（DEC-20261212-feature-based-ui）
        if !self.run_features_of(run_id)?.send_prompt {
            return Ok((
                "skipped",
                trf!(
                    "{}は応答終了を観測できないため送りません",
                    "Not sent because finished responses can't be observed with {}",
                    ctx.adapter.label()
                ),
                None,
            ));
        }
        if let Some(reason) = self.prompt_block_reason(run_id)? {
            return Ok(("skipped", reason, Some(run_id.to_string())));
        }
        if initial_prompt::clean_text(prompt).is_empty() {
            return Ok((
                "failed",
                tr!("送る依頼が空です", "The request to send is empty").into(),
                None,
            ));
        }
        let chars = self.deliver_prompt(run_id, prompt)?;
        Ok((
            "done",
            trf!(
                "依頼を送りました（{chars}文字）",
                "Sent the request ({chars} characters)"
            ),
            Some(run_id.to_string()),
        ))
    }

    /// 依頼を送れない理由（DEC-20261127-automations）。稼働中で応答の終わりを観測できる（DEC-20261212-feature-based-ui）セッションで、応答終了・承認待ち/入力待ちなしのときだけ送れる。
    /// 自動化と yoke-cli の `session send` で共通（承認の代行はしない）。
    pub(crate) fn prompt_block_reason(&self, run_id: &str) -> Result<Option<String>> {
        let ctx = self.run_ctx(run_id)?;
        if !ctx.process_state.is_live() {
            return Ok(Some(
                tr!("セッションは終了しています", "The session has ended").into(),
            ));
        }
        if !self.run_features_of(run_id)?.send_prompt {
            return Ok(Some(trf!(
                "{}は応答終了を観測できないため送りません",
                "Not sent because finished responses can't be observed with {}",
                ctx.adapter.label()
            )));
        }
        let state = self
            .activity
            .lock()
            .get(run_id)
            .map(activity::effective_activity)
            .unwrap_or(ActivityState::Unknown);
        if state != ActivityState::ResponseFinished {
            return Ok(Some(trf!(
                "応答終了ではないため送りませんでした（{}）",
                "Not sent because the response hasn't finished ({})",
                activity_label(state)
            )));
        }
        let open: i64 = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM attention_requests WHERE run_id=?1 AND state='open' AND kind IN ('approval','input')",
                [run_id],
                |r| r.get(0),
            )?)
        })?;
        if open > 0 {
            return Ok(Some(
                tr!(
                    "承認待ち・入力待ちがあるため送りませんでした",
                    "Not sent because an approval or input is pending"
                )
                .into(),
            ));
        }
        Ok(None)
    }

    /// 依頼を貼り付けて、取り込みを待ってからEnterを送る。送った文字数を返す。
    pub(crate) fn deliver_prompt(&self, run_id: &str, prompt: &str) -> Result<usize> {
        let text = initial_prompt::clean_text(prompt);
        if text.is_empty() {
            return Err(AppError::validation(tr!(
                "送る依頼が空です",
                "The request to send is empty"
            )));
        }
        self.send_text_to_run(run_id, &text)?;
        std::thread::sleep(Duration::from_millis(250));
        // 貼り付けている間に承認の画面が開いたら、Enterを送らない（DEC-20261130-chat-approvals-questions）
        self.ensure_not_waiting_for_answer(run_id)?;
        self.session_input(run_id, b"\r")?;
        Ok(text.chars().count())
    }
}

#[cfg(test)]
impl Core {
    pub(crate) fn auto_send_for_test(&self, run_id: &str, prompt: &str) -> Outcome {
        self.auto_send(run_id, prompt).unwrap()
    }
}

/// GitHub の確認の結果の1行（今すぐ確認したときのトースト）
fn poll_message(p: &Value) -> String {
    let count = p["count"].as_u64().unwrap_or(0);
    let fired = p["fired"].as_u64().unwrap_or(0);
    let deferred = p["deferred"].as_u64().unwrap_or(0);
    let mut m = trf!(
        "確認しました（レビュー依頼{count}件、今回の実行{fired}件）",
        "Checked ({count} review requests, {fired} run now)"
    );
    if deferred > 0 {
        m.push_str(&trf!(
            "。1時間あたりの上限のため{deferred}件は次の確認で実行します",
            ". {deferred} will run at the next check because of the hourly limit"
        ));
    }
    m
}

fn activity_label(s: ActivityState) -> &'static str {
    match s {
        ActivityState::Unknown => tr!("詳細状態不明", "Status unknown"),
        ActivityState::Working => tr!("作業中", "Working"),
        ActivityState::AwaitingApproval => tr!("承認待ち", "Needs approval"),
        ActivityState::AwaitingInput => tr!("入力待ち", "Needs input"),
        ActivityState::ResponseFinished => tr!("応答終了", "Response finished"),
    }
}
