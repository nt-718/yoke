//! アシスタント（docs/16-assistant-plan.md、DEC-20261128-assistant-and-proposals）。yoke の右端に常駐する「yoke 操作」エージェントの run。
//! 自前でモデルを呼ばず、ユーザーの Claude Code を PTY で起動する（利用枠もユーザーのもの）。
//! run はタスク・プロジェクトに属するため、アシスタント専用の内部プロジェクト（projects.kind='assistant'）を1つ持つ。
//! 内部プロジェクトの作業フォルダは `<データ>/<mode>/assistant/`（リポジトリではない）。

use super::{Core, Mode};
use crate::adapters::probe;
use crate::domain::types::Adapter;
use crate::error::{AppError, Result};
use crate::util::{display_path, new_id, now_str};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::PathBuf;
use yoke_i18n::{tr, trf};

/// 操作エージェントのひな形の名前（日本語・英語）
const OPERATOR_NAMES: [&str; 2] = ["yoke 操作", "yoke operator"]; // i18n-ignore
const HOME_NAMES: [&str; 2] = ["yoke アシスタント", "yoke assistant"]; // i18n-ignore

/// 内部プロジェクトとタスクの表示名（種類で引くので、名前では判定しない）
fn home_name() -> &'static str {
    tr!("yoke アシスタント", "yoke assistant")
}
pub const AGENT_KEY: &str = "assistantAgentId";
pub const MODEL_KEY: &str = "assistantModel";
/// 起動と一緒に渡す最初の依頼の上限
const PROMPT_MAX: usize = 20_000;
const LIVE: &str = "('starting','running','stopping')";

impl Core {
    /// run の PATH の先頭に置くフォルダ。起動中のアプリに同梱の yoke-cli（yoke-bridge と同じ場所。開発時は target/debug）
    /// だけを指すリンクを `<データ>/runtime/bin/` に置く。`~/.local/bin` 等の古い版より先に見つかり、アプリの版と合う。
    /// 同梱のフォルダをそのまま PATH に入れないのは、yoke 本体・yoke-bridge まで PATH に出さないため。
    pub(crate) fn bundled_cli_dir(&self) -> Option<PathBuf> {
        let target = self.bridge_path.as_ref()?.parent()?.join("yoke-cli");
        if !probe::is_executable(&target) {
            return None;
        }
        let dir = self.paths.runtime.join("bin");
        let link = dir.join("yoke-cli");
        if std::fs::read_link(&link).ok().as_deref() != Some(target.as_path()) {
            std::fs::create_dir_all(&dir).ok()?;
            // 既存のリンク・ファイル（前の版の場所を指すもの）は置き換える。runtime はyokeが管理するフォルダ
            let _ = std::fs::remove_file(&link);
            if let Err(e) = std::os::unix::fs::symlink(&target, &link) {
                log::warn!("yoke-cli のリンクを作れません: {e}");
                return None;
            }
        }
        Some(dir)
    }

    fn assistant_dir(&self) -> PathBuf {
        self.paths.root.join("assistant")
    }

    fn assistant_project_id(&self) -> Result<Option<String>> {
        self.db.with(|c| {
            Ok(c.query_row(
                "SELECT id FROM projects WHERE kind='assistant' ORDER BY created_at LIMIT 1",
                [],
                |r| r.get(0),
            )
            .ok())
        })
    }

    /// 内部プロジェクトとタスク（なければ作る）。データフォルダが移っていれば場所を直す。
    pub(crate) fn assistant_home(&self) -> Result<(String, String)> {
        use std::os::unix::fs::PermissionsExt;
        let dir = self.assistant_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        let path = dir.canonicalize()?.to_string_lossy().to_string();
        let now = now_str();
        let pid = match self.assistant_project_id()? {
            Some(id) => {
                self.db.with(|c| {
                    c.execute(
                        "UPDATE projects SET canonical_path=?2, unregistered_at=NULL, updated_at=?3 WHERE id=?1 AND (canonical_path<>?2 OR unregistered_at IS NOT NULL)",
                        params![id, path, now],
                    )?;
                    // yoke が付けた名前のままなら、アプリの言語に合わせる（人には見えない内部の項目）
                    c.execute(
                        "UPDATE projects SET display_name=?2 WHERE id=?1 AND display_name IN (?3, ?4) AND display_name<>?2",
                        params![id, home_name(), HOME_NAMES[0], HOME_NAMES[1]],
                    )?;
                    c.execute(
                        "UPDATE tasks SET title=?2 WHERE project_id=?1 AND title IN (?3, ?4) AND title<>?2",
                        params![id, home_name(), HOME_NAMES[0], HOME_NAMES[1]],
                    )?;
                    Ok(())
                })?;
                id
            }
            None => {
                let id = new_id("prj");
                self.db.with(|c| {
                    c.execute(
                        "INSERT INTO projects(id, canonical_path, display_name, default_adapter, repos_initialized, kind, created_at, updated_at)
                         VALUES(?1,?2,?3,'claude_code',1,'assistant',?4,?4)",
                        params![id, path, home_name(), now],
                    )?;
                    Ok(())
                })?;
                id
            }
        };
        let task: Option<(String, Option<String>)> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT id, archived_at FROM tasks WHERE project_id=?1 ORDER BY created_at LIMIT 1",
                [&pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok())
        })?;
        let tid = match task {
            Some((id, archived)) => {
                if archived.is_some() {
                    self.db.with(|c| {
                        c.execute(
                            "UPDATE tasks SET archived_at=NULL, updated_at=?2 WHERE id=?1",
                            params![id, now],
                        )?;
                        Ok(())
                    })?;
                }
                id
            }
            None => self.task_create(&pid, home_name(), "")?["id"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        };
        Ok((pid, tid))
    }

    fn assistant_agent_setting(&self) -> Option<String> {
        self.setting(AGENT_KEY)
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|s| !s.is_empty())
    }

    fn profile_active(&self, id: &str) -> Result<bool> {
        self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM profiles WHERE id=?1 AND archived_at IS NULL",
                [id],
                |r| r.get::<_, i64>(0),
            )? > 0)
        })
    }

    /// アシスタントのエージェント。設定のものがなければ「yoke 操作」（同じ名前があればそれ、なければひな形から作る）。
    pub(crate) fn assistant_agent(&self) -> Result<String> {
        if let Some(id) = self.assistant_agent_setting()
            && self.profile_active(&id)?
        {
            return Ok(id);
        }
        let t = self.profile_template()?;
        let name = t["name"].as_str().unwrap_or("yoke").to_string();
        let same: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                // 言語を切り替えた後も、もう1つ作らずに前のものを使う（中身は人のものなので書き換えない）
                "SELECT id FROM profiles WHERE archived_at IS NULL AND name IN (?1, ?2, ?3) ORDER BY name<>?1, id LIMIT 1",
                [name.as_str(), OPERATOR_NAMES[0], OPERATOR_NAMES[1]],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        let id = match same {
            Some(id) => id,
            None => {
                let cfg: crate::domain::profile::ProfileConfig =
                    serde_json::from_value(t["config"].clone())?;
                self.profile_save(None, &name, &cfg, None)?["id"]
                    .as_str()
                    .unwrap_or("")
                    .to_string()
            }
        };
        self.update_settings(&json!({ AGENT_KEY: id }))?;
        Ok(id)
    }

    /// パネルの表示用（何も作らない）。
    pub fn assistant_state(&self) -> Result<Value> {
        let pid = self.assistant_project_id()?;
        let model = self
            .setting(MODEL_KEY)
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        let (available, reason) = if self.mode == Mode::Demo {
            (
                false,
                Some(
                    tr!(
                        "デモモードではCLIを起動しません",
                        "CLIs aren't started in demo mode"
                    )
                    .to_string(),
                ),
            )
        } else {
            match self.selected_executable(Adapter::ClaudeCode) {
                Ok((_, exe, ..)) if probe::is_executable(&exe) => (true, None),
                Ok((_, exe, ..)) => (
                    false,
                    Some(trf!(
                        "Claude Codeの実行ファイルが見つかりません（{}）。設定のCLI診断を実行してください",
                        "The Claude Code executable was not found ({}). Run CLI diagnostics in Settings",
                        display_path(&exe)
                    )),
                ),
                Err(e) => (false, Some(e.message)),
            }
        };
        let agent = match self.assistant_agent_setting() {
            Some(id) if self.profile_active(&id)? => {
                let (_, name, cfg) = self.load_profile(&id)?;
                json!({ "id": id, "name": name, "icon": cfg.icon, "model": cfg.model })
            }
            _ => Value::Null,
        };
        let mut run = Value::Null;
        let mut resumable: Option<String> = None;
        if let Some(pid) = &pid {
            let (live, last): (Option<String>, Option<String>) = self.db.with(|c| {
                let live = c
                    .query_row(
                        &format!("SELECT r.id FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                                  WHERE t.project_id=?1 AND r.process_state IN {LIVE} ORDER BY r.started_at DESC LIMIT 1"),
                        [pid],
                        |r| r.get(0),
                    )
                    .ok();
                let last = c
                    .query_row(
                        "SELECT r.id FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                          WHERE t.project_id=?1 ORDER BY r.started_at DESC, r.rowid DESC LIMIT 1",
                        [pid],
                        |r| r.get(0),
                    )
                    .ok();
                Ok((live, last))
            })?;
            if let Some(id) = live.or(last) {
                run = self
                    .session_list(&json!({ "runId": id }))?
                    .into_iter()
                    .next()
                    .unwrap_or(Value::Null);
            }
            resumable = self.assistant_resumable(pid)?;
        }
        Ok(json!({
            "available": available, "reason": reason, "model": model, "agent": agent,
            "run": run, "live": run["processState"].as_str().is_some_and(|s| matches!(s, "starting" | "running" | "stopping")),
            "resumeSessionId": resumable,
            "cwd": display_path(&self.assistant_dir()),
            // 制御ソケットがなければ、アシスタントは yoke-cli で yoke を操作できない（起動はできる）
            "controlAvailable": self.control_socket_path().is_some(),
            "pendingProposals": self.db.with(|c| Ok(c.query_row("SELECT count(*) FROM proposals WHERE status='pending'", [], |r| r.get::<_, i64>(0))?))?,
        }))
    }

    /// 再開できる前回の会話（Claude Codeで native session ID があり、稼働中でないもの）。
    fn assistant_resumable(&self, pid: &str) -> Result<Option<String>> {
        self.db.with(|c| {
            Ok(c.query_row(
                &format!("SELECT s.id FROM sessions s JOIN tasks t ON t.id=s.task_id
                          WHERE t.project_id=?1 AND s.adapter='claude_code' AND s.native_session_id IS NOT NULL
                            AND NOT EXISTS (SELECT 1 FROM runs r WHERE r.session_id=s.id AND r.process_state IN {LIVE})
                          ORDER BY s.created_at DESC, s.rowid DESC LIMIT 1"),
                [pid],
                |r| r.get(0),
            )
            .ok())
        })
    }

    /// アシスタントを起動する（稼働中ならそれを返す）。req: model（"" はCLIの既定。省略時は設定）、resume（前回の会話を再開）、
    /// prompt（最初のメッセージ。CLIの起動時の引数で渡すので、フォルダの信頼の確認が出ても失われない。DEC-20261129-prepare-diff-review）。
    /// prompt を渡せたかは promptSent で返す（再開・稼働中・CLIが未対応なら false と理由。本文は呼び出し側が持っている）。
    pub fn assistant_start(&self, req: &Value) -> Result<Value> {
        if self.mode == Mode::Demo {
            return Err(AppError::unsupported(tr!(
                "デモモードではCLIを起動しません。設定から実データモードへ切り替えてください",
                "CLIs aren't started in demo mode. Switch to real data in Settings"
            )));
        }
        let prompt = req
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if prompt.is_some_and(|p| p.chars().count() > PROMPT_MAX) {
            return Err(AppError::validation(trf!(
                "最初の依頼は{PROMPT_MAX}文字以内にしてください",
                "The first request must be up to {PROMPT_MAX} characters"
            )));
        }
        if let Some(m) = req.get("model").and_then(Value::as_str) {
            self.update_settings(&json!({ MODEL_KEY: m.trim() }))?;
        }
        let st = self.assistant_state()?;
        if st["live"] == json!(true) {
            return Ok(json!({
                "runId": st["run"]["runId"], "existing": true, "promptSent": false,
                "promptReason": tr!("すでに起動しています", "Already running"),
            }));
        }
        let (pid, tid) = self.assistant_home()?;
        let agent = self.assistant_agent()?;
        let model = self
            .setting(MODEL_KEY)
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        let resume = if req.get("resume").and_then(Value::as_bool).unwrap_or(false) {
            Some(self.assistant_resumable(&pid)?.ok_or_else(|| {
                AppError::not_found(tr!(
                    "再開できる前回の会話がありません",
                    "There's no previous conversation to resume"
                ))
            })?)
        } else {
            None
        };
        let mut plan_req = json!({
            "taskId": tid, "profileId": agent, "workspace": { "kind": "project" },
            "profilePolicy": "current", "rows": 40, "cols": 100,
        });
        // 空ならCLIの既定にする（エージェントにモデルが書いてあればそちら）
        if !model.is_empty() {
            plan_req["model"] = json!(model);
        }
        if let Some(sid) = &resume {
            plan_req["resumeSessionId"] = json!(sid);
        }
        let plan = self.plan_launch(&plan_req, prompt)?;
        let r = self.session_launch(
            &new_id("ast"),
            plan["planId"].as_str().ok_or_else(|| {
                AppError::conflict(tr!(
                    "起動の計画を作れませんでした",
                    "Couldn't plan the launch"
                ))
            })?,
        )?;
        self.emit("assistant", None);
        Ok(json!({
            "runId": r["runId"], "existing": false, "resumed": resume.is_some(),
            "promptSent": plan["initialPrompt"]["send"], "promptReason": plan["initialPrompt"]["reason"],
        }))
    }
}
