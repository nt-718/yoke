//! 画面の操作（DEC-20261129-assistant-screen-control）。yoke-cli（アシスタントなど）から、画面の移動・ペインの表示・ダイアログへの入力までを頼む。
//! 対象の存在はここで確かめ、実際に動かすのは画面（WebView）。画面は結果を返す（人が操作中・ダイアログ表示中なら断る）。
//! 保存・作成・起動・確認への回答の口は持たない（押すのは人）。
//! シェル・エディタのペインは開くだけ（DEC-20261129-assistant-open-and-read。runからは確認の後）。入力・終了の口は持たない。

use super::Core;
use super::control::Caller;
use crate::error::{AppError, ErrorCode, Result};
use crate::util::new_id;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

/// 画面の返事を待つ時間。画面側はこれより短く切り上げる（EXPIRES_MS を過ぎた指示は実行しない）。
const REPLY_TIMEOUT: Duration = Duration::from_secs(20);
const EXPIRES_MS: u64 = 15_000;
/// runからの画面の操作の回数（1分あたり）。画面が勝手に動き続けないように
pub const MAX_SCREEN_OPS_PER_MINUTE: usize = 20;
const TITLE_MAX: usize = 200;
const OBJECTIVE_MAX: usize = crate::domain::workspace_unit::MAX_GOAL_CHARS;

/// 開く前に確かめた内容（DEC-20261129-assistant-open-and-read）
pub(crate) struct OpenPane {
    pub target: String,
    pub base: std::path::PathBuf,
    /// 開くものの表示
    pub program: String,
    pub path: Option<String>,
    pub line: Option<u32>,
}

/// 画面の指示の実行時の状態（DBには保存しない）。
#[derive(Default)]
pub(crate) struct ScreenState {
    pending: Mutex<HashMap<String, crossbeam_channel::Sender<Result<Value>>>>,
    recent: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl ScreenState {
    pub(crate) fn forget_run(&self, run_id: &str) {
        self.recent.lock().remove(run_id);
    }
}

fn text<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn need<'a>(p: &'a Value, key: &str) -> Result<&'a str> {
    text(p, key)
        .ok_or_else(|| AppError::validation(trf!("{key} を指定してください", "Specify {key}")))
}

fn strings(p: &Value, key: &str) -> Result<Vec<String>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(vec![]),
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| {
            AppError::validation(trf!(
                "{key} は文字列の配列で指定してください",
                "{key} must be an array of strings"
            ))
        }),
    }
}

fn limited(p: &Value, key: &str, label: &str, max: usize) -> Result<String> {
    let s = text(p, key).unwrap_or("");
    if s.chars().count() > max {
        return Err(AppError::validation(trf!(
            "{label}が長すぎます（{max}文字まで）",
            "{label} is too long (up to {max} characters)"
        )));
    }
    Ok(s.to_string())
}

/// 開く場所：auto（既定）・tab・row（右に分割）・col（下に分割）
fn place(p: &Value) -> Result<&str> {
    match text(p, "where").unwrap_or("auto") {
        w @ ("auto" | "tab" | "row" | "col") => Ok(w),
        _ => Err(AppError::validation(tr!(
            "where は auto・tab・row・col のどれかです",
            "where must be auto, tab, row, or col"
        ))),
    }
}

impl Core {
    /// 画面へ指示を送り、返事を待つ。
    fn screen_request(&self, caller: &Caller, write: bool, action: Value) -> Result<Value> {
        if write && let Caller::Run(run) = caller {
            let mut recent = self.control.screen.recent.lock();
            let q = recent.entry(run.clone()).or_default();
            while q
                .front()
                .is_some_and(|t| t.elapsed() > Duration::from_secs(60))
            {
                q.pop_front();
            }
            if q.len() >= MAX_SCREEN_OPS_PER_MINUTE {
                return Err(AppError::denied(trf!(
                    "画面の操作が多すぎます（1分あたり{MAX_SCREEN_OPS_PER_MINUTE}回まで）",
                    "Too many screen operations (up to {MAX_SCREEN_OPS_PER_MINUTE} per minute)"
                )));
            }
            q.push_back(Instant::now());
        }
        let by = match caller {
            Caller::Human => "yoke-cli".to_string(),
            Caller::Run(run) => self.run_label(run),
        };
        let id = new_id("scr");
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.control.screen.pending.lock().insert(id.clone(), tx);
        self.sink.ui_command(
            "control:screen",
            &json!({
                "id": id, "by": by, "expiresInMs": EXPIRES_MS, "action": action,
                // 人が端末から頼んだときだけウィンドウを前に出す（AIは前面のアプリを奪わない）
                "focusWindow": write && *caller == Caller::Human,
                // 確認の画面が閉じるのを待ってから動かす
                "afterConfirm": *caller != Caller::Human
                    && matches!(action["type"].as_str(), Some("shell" | "editor")),
            }),
        );
        let r = rx.recv_timeout(REPLY_TIMEOUT);
        self.control.screen.pending.lock().remove(&id);
        r.unwrap_or_else(|_| {
            Err(AppError::conflict(tr!(
                "yokeの画面が応答しませんでした",
                "The yoke screen didn't respond"
            ))
            .retryable())
        })
    }

    /// 画面からの返事（Tauriコマンドだけ。ソケットに口はない）。
    pub fn screen_reply(
        &self,
        id: &str,
        ok: bool,
        data: Value,
        message: Option<&str>,
    ) -> Result<Value> {
        let tx = self
            .control
            .screen
            .pending
            .lock()
            .remove(id)
            .ok_or_else(|| {
                AppError::not_found(tr!(
                    "画面の指示は時間切れです",
                    "The screen request timed out"
                ))
            })?;
        let _ = tx.send(if ok {
            Ok(data)
        } else {
            Err(AppError::new(
                ErrorCode::Conflict,
                message.unwrap_or(tr!(
                    "画面を変えられませんでした",
                    "Couldn't change the screen"
                )),
            )
            .retryable())
        });
        Ok(json!({}))
    }

    /// 今の画面（表示中の画面・タブとペイン・ダイアログの有無）。本文や入力中の文字は含まない。
    pub(crate) fn screen_get(&self, caller: &Caller) -> Result<Value> {
        let mut v = self.screen_request(caller, false, json!({ "type": "state" }))?;
        for tab in v["tabs"].as_array_mut().into_iter().flatten() {
            for pane in tab["panes"].as_array_mut().into_iter().flatten() {
                if let Some(run) = pane["runId"].as_str().map(str::to_string) {
                    pane["label"] = json!(self.run_label(&run));
                }
            }
        }
        Ok(v)
    }

    pub(crate) fn screen_open(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let screen = need(p, "screen")?;
        let id = text(p, "id");
        let place = place(p)?;
        let need_id = || {
            id.ok_or_else(|| {
                AppError::validation(trf!(
                    "{screen} は対象を指定してください",
                    "Specify a target for {screen}"
                ))
            })
        };
        let tab = text(p, "tab");
        if tab.is_some() && screen != "project" {
            return Err(AppError::validation(tr!(
                "tab は project だけで使えます",
                "tab is available only for project"
            )));
        }
        if place != "auto" && !matches!(screen, "task" | "session") {
            return Err(AppError::validation(tr!(
                "where は task と session だけで使えます",
                "where is available only for task and session"
            )));
        }
        let mut a = json!({ "type": "open", "screen": screen, "where": place });
        match screen {
            "dashboard" | "workspace" | "projects" | "usage" | "settings" => {
                if id.is_some() {
                    return Err(AppError::validation(trf!(
                        "{screen} には対象を指定できません",
                        "{screen} doesn't take a target"
                    )));
                }
            }
            "project" => {
                let proj = self.project_get(need_id()?)?;
                if let Some(t) = tab {
                    if !matches!(
                        t,
                        "tasks"
                            | "issues"
                            | "files"
                            | "editor"
                            | "worktrees"
                            | "units"
                            | "context"
                            | "settings"
                    ) {
                        return Err(AppError::validation(tr!(
                            "tab は tasks・issues・files・editor・worktrees・units・context・settings のどれかです",
                            "tab must be tasks, issues, files, editor, worktrees, units, context, or settings"
                        )));
                    }
                    a["tab"] = json!(t);
                }
                a["id"] = proj["id"].clone();
                a["label"] = proj["displayName"].clone();
            }
            "task" => {
                let t = self.task_get(need_id()?)?;
                a["id"] = t["id"].clone();
                a["label"] = t["title"].clone();
                a["projectId"] = t["projectId"].clone();
                a["projectName"] = t["projectName"].clone();
            }
            "session" => {
                let run = need_id()?;
                self.run_ctx(run)?;
                a["id"] = json!(run);
                a["label"] = json!(self.run_label(run));
            }
            "rules" | "memory" => {
                if let Some(id) = id {
                    let k = self.knowledge_get(id)?;
                    if (k["kind"] == "rule") != (screen == "rules") {
                        return Err(AppError::validation(trf!(
                            "「{}」は {screen} ではありません",
                            "“{}” is not a {screen}",
                            k["title"].as_str().unwrap_or(id)
                        )));
                    }
                    a["id"] = k["id"].clone();
                    a["label"] = k["title"].clone();
                }
            }
            "skills" => {
                if let Some(key) = id {
                    let sid = self.resolve_skill(key)?;
                    a["label"] = self.skill_get(&sid)?["name"].clone();
                    a["id"] = json!(sid);
                }
            }
            "tools" => {
                if let Some(key) = id {
                    let tid = self.resolve_tool(key, false)?;
                    a["label"] = self.tool_get(&tid)?["name"].clone();
                    a["id"] = json!(tid);
                }
            }
            "playbooks" => {
                if let Some(key) = id {
                    let bid = self.resolve_playbook(key)?;
                    a["label"] = self.playbook_get(&bid)?["name"].clone();
                    a["id"] = json!(bid);
                }
            }
            "agents" => {
                if let Some(key) = id {
                    let pid = self.resolve_agent(&json!({ "name": key }))?;
                    a["label"] = json!(self.load_profile(&pid)?.1);
                    a["id"] = json!(pid);
                }
            }
            "automations" => {
                if let Some(key) = id {
                    let x = self.automation_get(key)?;
                    a["id"] = x["id"].clone();
                    a["label"] = x["name"].clone();
                }
            }
            _ => {
                return Err(AppError::validation(tr!(
                    "screen は dashboard・workspace・projects・project・task・session・usage・rules・memory・skills・tools・agents・automations・settings のどれかです",
                    "screen must be dashboard, workspace, projects, project, task, session, usage, rules, memory, skills, tools, agents, automations, or settings"
                )));
            }
        }
        self.screen_request(caller, true, a)
    }

    /// ファイル表示（読み取り専用。DEC-20261129-file-viewers）。表示できるファイルかは画面と同じ処理で確かめる。
    pub(crate) fn screen_file(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let target = need(p, "target")?;
        let path = need(p, "path")?;
        self.file_view(target, path, None)?;
        self.screen_request(
            caller,
            true,
            json!({ "type": "file", "target": target, "path": path }),
        )
    }

    /// 変更レビュー（差分）。
    pub(crate) fn screen_changes(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let target = need(p, "target")?;
        let place = place(p)?;
        let base = self.open_base(target)?;
        let (label, project) = self.shell_label(target, &base);
        let name = match &project {
            Some(pid) => self.project_get(pid)?["displayName"].clone(),
            None => Value::Null,
        };
        self.screen_request(
            caller,
            true,
            json!({
                "type": "changes", "target": target, "where": place, "label": label,
                "projectId": project.unwrap_or_default(), "projectName": name.as_str().unwrap_or(""),
            }),
        )
    }

    /// プロジェクトの「課題」タブで課題を開く。
    pub(crate) fn screen_issue(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let project = need(p, "projectId")?;
        self.project_get(project)?;
        let doc = self.issue_get(project, need(p, "key")?)?;
        let d = &doc["issue"];
        self.screen_request(
            caller,
            true,
            json!({ "type": "issue", "projectId": project, "key": d["key"], "title": d["title"], "url": d["url"] }),
        )
    }

    /// 「新しい作業」を値を入れて開く。作成は人が押す。
    pub(crate) fn screen_new_work(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let project = self.project_get(need(p, "projectId")?)?;
        let title = limited(p, "title", tr!("タスク名", "The task name"), TITLE_MAX)?;
        let objective = limited(p, "objective", tr!("依頼文", "The request"), OBJECTIVE_MAX)?;
        if title.is_empty() && objective.is_empty() {
            return Err(AppError::validation(tr!(
                "title か objective を指定してください",
                "Specify title or objective"
            )));
        }
        let repos = strings(p, "repos")?;
        let known: Vec<&str> = project["repos"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r["repo"].as_str())
            .collect();
        if let Some(x) = repos.iter().find(|r| !known.contains(&r.as_str())) {
            return Err(AppError::validation(trf!(
                "リポジトリ「{x}」はプロジェクトにありません（{}）",
                "Repository “{x}” is not in the project ({})",
                known.join(tr!("・", ", "))
            )));
        }
        let a = json!({
            "type": "new_work", "projectId": project["id"], "label": project["displayName"],
            "title": title, "objective": objective, "repos": repos,
            "branch": limited(p, "branch", tr!("ブランチ名", "The branch name"), TITLE_MAX)?,
            "base": limited(p, "base", tr!("分岐元", "The starting point"), TITLE_MAX)?,
            "issues": strings(p, "issues")?,
        });
        self.screen_request(caller, true, a)
    }

    /// 起動ダイアログを、エージェント・作業フォルダを選んだ状態で開く。起動は人が押す。
    pub(crate) fn screen_launch(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let t = self.task_get(need(p, "taskId")?)?;
        if !t["archivedAt"].is_null() {
            return Err(AppError::conflict(tr!(
                "アーカイブしたタスクは起動できません（先に戻してください）",
                "Archived tasks can't be launched (restore it first)"
            )));
        }
        let project = t["projectId"].as_str().unwrap_or("").to_string();
        let agent = match text(p, "agent") {
            Some(a) => Some(self.resolve_agent(&json!({ "name": a }))?),
            None => None,
        };
        // 起動ダイアログの作業場所の値（project／repo:名前／unit:ID／worktreeはID）
        let ws = &p["workspace"];
        let has = |rows: &[Value], key: &str, v: &str| {
            rows.iter().any(|r| r[key] == v && r["exists"] != false)
        };
        let proj = self.project_get(&project)?;
        let repos = proj["repos"].as_array().map_or(&[][..], Vec::as_slice);
        // 起動ダイアログの選択肢に合わせる（複数リポジトリだけ repo、1つだけなら以前のworktree）
        let multi = repos.len() >= 2;
        let no = |what: &str| {
            AppError::not_found(trf!(
                "{what}がこのプロジェクトにありません",
                "{what} is not in this project"
            ))
        };
        let workspace = match ws["kind"].as_str() {
            None => None,
            Some("project") => Some("project".to_string()),
            Some("repo") => {
                let r = need(ws, "repo")?;
                if !multi || !has(repos, "repo", r) {
                    return Err(no(tr!("リポジトリ", "Repository")));
                }
                Some(format!("repo:{r}"))
            }
            Some("unit") => {
                let id = need(ws, "id")?;
                let units = self.unit_list(&project)?;
                if !has(
                    units["units"].as_array().map_or(&[], Vec::as_slice),
                    "id",
                    id,
                ) {
                    return Err(no(tr!("作業フォルダ", "Working folder")));
                }
                Some(format!("unit:{id}"))
            }
            Some("worktree") => {
                let id = need(ws, "id")?;
                if multi || !has(&self.worktree_list(&project)?, "id", id) {
                    return Err(no("worktree"));
                }
                Some(id.to_string())
            }
            Some(_) => {
                return Err(AppError::validation(tr!(
                    "作業フォルダの種類が不正です",
                    "Invalid kind of working folder"
                )));
            }
        };
        self.screen_request(
            caller,
            true,
            json!({ "type": "launch", "taskId": t["id"], "label": t["title"], "profileId": agent, "workspace": workspace }),
        )
    }

    /// ペインの操作：移る・最大化・戻す・閉じる（シェル・エディタと未保存のペインは画面側が断る）。
    pub(crate) fn screen_pane(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let op = need(p, "op")?;
        if !matches!(op, "focus" | "zoom" | "unzoom" | "close") {
            return Err(AppError::validation(tr!(
                "op は focus・zoom・unzoom・close のどれかです",
                "op must be focus, zoom, unzoom, or close"
            )));
        }
        self.screen_request(
            caller,
            true,
            json!({ "type": "pane", "op": op, "paneId": need(p, "paneId")? }),
        )
    }

    pub(crate) fn shell_open_prepare(&self, p: &Value) -> Result<OpenPane> {
        let target = need(p, "target")?;
        place(p)?;
        self.pane_open_check()?;
        let shell = super::shells::login_shell();
        Ok(OpenPane {
            target: target.to_string(),
            base: self.open_base(target)?,
            program: trf!(
                "シェル（{}）",
                "Shell ({})",
                crate::util::display_path(&shell)
            ),
            path: None,
            line: None,
        })
    }

    pub(crate) fn editor_open_prepare(&self, p: &Value) -> Result<OpenPane> {
        let target = need(p, "target")?;
        place(p)?;
        self.pane_open_check()?;
        let base = self.open_base(target)?;
        let path = text(p, "path");
        if let Some(rel) = path
            && !self.file_to_open(&base, rel)?.is_file()
        {
            return Err(AppError::validation(tr!(
                "エディタで開けるのはファイルだけです",
                "Only files can be opened in the editor"
            )));
        }
        let line = match p.get("line") {
            None | Some(Value::Null) => None,
            Some(v) => Some(
                v.as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0)
                    .ok_or_else(|| {
                        AppError::validation(tr!(
                            "line は1以上の数で指定してください",
                            "line must be a number of at least 1"
                        ))
                    })?,
            ),
        };
        if line.is_some() && path.is_none() {
            return Err(AppError::validation(tr!(
                "line は path と一緒に指定してください",
                "line requires path"
            )));
        }
        // 実行ファイルと環境はここで解決しておく（画面の返事を待つ時間に入れない）
        let (exe, _, _) = self.editor_resolve()?;
        Ok(OpenPane {
            target: target.to_string(),
            base,
            program: trf!(
                "エディタ（{}）",
                "Editor ({})",
                crate::util::display_path(&exe)
            ),
            path: path.map(str::to_string),
            line,
        })
    }

    /// シェルのペインを開く（開くだけ）。起動は画面が行う（人が操作中なら起動しないように）。
    pub(crate) fn screen_shell(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let o = self.shell_open_prepare(p)?;
        let (label, _) = self.shell_label(&o.target, &o.base);
        self.screen_request(
            caller,
            true,
            json!({ "type": "shell", "target": o.target, "where": place(p)?, "label": label }),
        )
    }

    /// エディタのペインを開く。同じ作業フォルダの nvim が開いていれば、そこでファイルを開く（画面の操作と同じ）。
    pub(crate) fn screen_editor(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let o = self.editor_open_prepare(p)?;
        let (label, _) = self.shell_label(&o.target, &o.base);
        self.screen_request(
            caller,
            true,
            json!({
                "type": "editor", "target": o.target, "where": place(p)?, "label": label,
                "path": o.path, "line": o.line,
            }),
        )
    }

    pub(crate) fn screen_arrange(&self, caller: &Caller, p: &Value) -> Result<Value> {
        let arrange = need(p, "arrange")?;
        if !matches!(arrange, "tab" | "auto" | "row" | "col") {
            return Err(AppError::validation(tr!(
                "arrange は tab・auto・row・col のどれかです",
                "arrange must be tab, auto, row, or col"
            )));
        }
        self.screen_request(
            caller,
            true,
            json!({ "type": "arrange", "arrange": arrange }),
        )?;
        Ok(json!({ "arrange": arrange }))
    }
}
