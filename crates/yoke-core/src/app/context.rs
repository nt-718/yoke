//! 文脈の見積もり・実測（DEC-20261205-context-estimate-and-measure）。起動前に CLI が読み込む指示ファイルを数え、起動後は
//! status line の current_usage と InstructionsLoaded フックで実際の量と読み込まれたファイルを残す。

use super::Core;
use crate::adapters::claude::InstructionLoad;
use crate::adapters::instructions::{self, ClaudeScan, Scan};
use crate::domain::context_estimate::{self as ce, ContextSource, Load};
use crate::domain::types::Adapter;
use crate::domain::work_plan;
use crate::error::Result;
use crate::util::now_str;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use yoke_i18n::tr;

/// 作業の計画（DEC-20261212-live-work-plan）：タスクごとのファイルの場所と中身。AI と人が書き換えるので毎回読む
fn read_plan(unit_path: &str, task_id: &str) -> (PathBuf, Option<work_plan::Plan>) {
    let file = PathBuf::from(unit_path).join(work_plan::file_rel(task_id));
    let plan = std::fs::read_to_string(&file)
        .ok()
        .map(|t| work_plan::parse(&t));
    (file, plan)
}

/// yoke が起動時に足す文（役割の指示・知識・ツールの一覧・作業場所の案内・最初のメッセージ）
#[derive(Default)]
pub(crate) struct YokeParts {
    pub instructions: Option<String>,
    /// （題名, 本文）
    pub knowledge: Vec<(String, String)>,
    /// 必要なときだけ渡す知識（スキル名, 説明）。名前と説明だけが文脈に入る（DEC-20261205-layered-knowledge）
    pub knowledge_on_demand: Vec<(String, String)>,
    pub tools_text: String,
    pub tool_count: usize,
    pub guide: Option<String>,
    /// 任された作業の進め方と資料の目次（DEC-20261226-task-orchestration）
    pub managed: Option<String>,
    pub prompt: Option<String>,
}

impl YokeParts {
    fn sources(&self) -> Vec<ContextSource> {
        let mut v = vec![];
        let mut push = |label: String, text: &str, note: Option<String>, kind: &str| {
            if text.trim().is_empty() {
                return;
            }
            let mut s = ContextSource::text(kind, label, None, text, Load::Start);
            s.note = note;
            s.scope = Some("yoke".into());
            v.push(s);
        };
        if let Some(i) = &self.instructions {
            push(
                tr!("役割の指示", "Role instructions").into(),
                i,
                None,
                "yoke",
            );
        }
        if !self.knowledge.is_empty() {
            let text: String = self
                .knowledge
                .iter()
                .map(|(t, b)| format!("## {t}\n\n{b}\n\n"))
                .collect();
            let titles: Vec<&str> = self.knowledge.iter().map(|(t, _)| t.as_str()).collect();
            push(
                yoke_i18n::trf!("知識（{}件）", "Knowledge ({})", self.knowledge.len()),
                &text,
                Some(titles.join(tr!("、", ", "))),
                "yoke",
            );
        }
        if !self.knowledge_on_demand.is_empty() {
            let text: String = self
                .knowledge_on_demand
                .iter()
                .map(|(n, d)| format!("- yoke-agent:{n}: {d}\n"))
                .collect();
            push(
                yoke_i18n::trf!(
                    "知識の目次（必要なときだけ、{}件）",
                    "Knowledge index (only when needed, {})",
                    self.knowledge_on_demand.len()
                ),
                &text,
                Some(
                    tr!(
                        "本文はスキルを読んだときだけ入ります",
                        "The body enters only when the skill is read"
                    )
                    .into(),
                ),
                "yoke",
            );
        }
        if self.tool_count > 0 {
            push(
                yoke_i18n::trf!("ツールの一覧（{}件）", "Tool list ({})", self.tool_count),
                &self.tools_text,
                None,
                "yoke",
            );
        }
        if let Some(g) = &self.guide {
            push(
                tr!("作業場所の案内", "Workspace guide").into(),
                g,
                None,
                "yoke",
            );
        }
        if let Some(m) = &self.managed {
            push(
                tr!("任された作業の進め方", "Handed-off work guide").into(),
                m,
                None,
                "yoke",
            );
        }
        if let Some(p) = &self.prompt {
            push(
                tr!("最初のメッセージ", "First message").into(),
                p,
                None,
                "prompt",
            );
        }
        v
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// CLI が自分で読み込む指示ファイルを探す（読むだけ）
pub(crate) fn scan_for(adapter: Adapter, cwd: &Path, cli_context: &str) -> Scan {
    let home = home_dir();
    match adapter {
        Adapter::ClaudeCode => {
            let cfg = instructions::default_config_dir(home.as_deref())
                .unwrap_or_else(|| PathBuf::from("/nonexistent"));
            instructions::scan_claude(&ClaudeScan {
                cwd,
                home: home.as_deref(),
                config_dir: &cfg,
                cli_context,
                managed: &instructions::managed_claude_md(),
            })
        }
        Adapter::Codex => {
            let codex_home = std::env::var_os("CODEX_HOME")
                .filter(|h| !h.is_empty())
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|h| h.join(".codex")));
            instructions::scan_codex(cwd, codex_home.as_deref())
        }
    }
}

impl Core {
    /// 起動計画に添える見積もり。`cli_context` は実際に効く値（絞れないときは all）
    pub(crate) fn context_estimate(
        &self,
        adapter: Adapter,
        cwd: &Path,
        cli_context: &str,
        parts: &YokeParts,
        project_id: &str,
        resume: bool,
    ) -> Value {
        let scan = scan_for(adapter, cwd, cli_context);
        let mut sources = scan.sources;
        sources.extend(parts.sources());
        let (start, cond) = ce::totals(&sources);
        let skipped: u64 = sources
            .iter()
            .filter(|s| s.load == Load::Skipped)
            .map(|s| s.tokens)
            .sum();
        let mut notes = scan.notes;
        if resume {
            notes.push(
                tr!(
                    "再開する会話の分は含みません",
                    "Doesn't include the resumed conversation"
                )
                .into(),
            );
        }
        let measured = self.last_measured_start(project_id, adapter, cli_context);
        json!({
            "cliContext": cli_context,
            "sources": sources,
            "startTokens": start,
            "conditionalTokens": cond,
            "skippedTokens": skipped,
            "missingImports": scan.missing_imports.iter().map(|m| json!({ "from": crate::util::display_path(&m.from), "target": m.target })).collect::<Vec<_>>(),
            "measured": measured,
            "notes": notes,
        })
    }

    /// 同じプロジェクト・CLI・文脈の設定で、最近測れた起動時の量（再開は除く）
    fn last_measured_start(
        &self,
        project_id: &str,
        adapter: Adapter,
        cli_context: &str,
    ) -> Option<Value> {
        self.db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT r.id, r.ctx_first_tokens, r.started_at, t.title FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id
                     WHERE t.project_id=?1 AND r.adapter=?2 AND r.ctx_first_tokens IS NOT NULL AND instr(r.argv_public_json, '\"--resume\"')=0
                       AND COALESCE(json_extract(r.integration_json, '$.cliContext'), 'all')=?3
                     ORDER BY r.started_at DESC LIMIT 1",
                    params![project_id, adapter.as_str(), cli_context],
                    |r| {
                        Ok(json!({ "runId": r.get::<_, String>(0)?, "tokens": r.get::<_, i64>(1)?, "at": r.get::<_, String>(2)?, "taskTitle": r.get::<_, String>(3)? }))
                    },
                )
                .optional()?)
            })
            .ok()
            .flatten()
    }

    /// 実際に読み込まれた指示ファイル（InstructionsLoaded）。大きさはそのときのファイルで数える
    pub(crate) fn record_instruction_load(&self, run_id: &str, l: &InstructionLoad) -> Result<()> {
        let chars = std::fs::metadata(&l.file_path)
            .ok()
            .filter(|m| m.is_file() && m.len() <= 1024 * 1024)
            .and_then(|_| std::fs::read(&l.file_path).ok())
            .map(|b| String::from_utf8_lossy(&b).chars().count() as i64);
        self.db.with(|c| {
            c.execute(
                "INSERT INTO run_instruction_loads(run_id, path, memory_type, load_reason, chars, observed_at) VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(run_id, path) DO UPDATE SET load_reason=excluded.load_reason, chars=excluded.chars, observed_at=excluded.observed_at",
                params![run_id, l.file_path, l.memory_type, l.load_reason, chars, now_str()],
            )?;
            Ok(())
        })
    }
}

/// 起動時に runs へ残す見積もりの要約
pub(crate) fn estimate_summary(estimate: &Value) -> Value {
    let files = estimate["sources"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|s| s["load"] == "start" && s["path"].is_string())
                .count()
        })
        .unwrap_or(0);
    json!({
        "startTokens": estimate["startTokens"],
        "conditionalTokens": estimate["conditionalTokens"],
        "files": files,
        "cliContext": estimate["cliContext"],
    })
}

impl Core {
    /// 新しいセッションで続けるときの引き継ぎメモと、同じ作業フォルダ・エージェント（DEC-20261205-continue-in-new-session）。何も書き込まない
    pub fn session_handoff_draft(&self, run_id: &str) -> Result<Value> {
        let row = self
            .session_list(&json!({ "runId": run_id }))?
            .into_iter()
            .next()
            .ok_or_else(|| {
                crate::error::AppError::not_found(tr!(
                    "セッションが見つかりません",
                    "Session not found"
                ))
            })?;
        let session_id = row["sessionId"].as_str().unwrap_or("").to_string();
        let turns = self.recent_dialogue(run_id, 10_000);
        let user_turns: Vec<String> = turns
            .iter()
            .filter(|t| t.from_user)
            .map(|t| t.text.clone())
            .collect();
        let last_reply = turns
            .iter()
            .rev()
            .find(|t| !t.from_user)
            .map(|t| t.text.clone());
        let mut changed_files = vec![];
        if let Ok(ch) = self.git_changes(&format!("run:{run_id}")) {
            let mut push = |prefix: Option<&str>, v: &Value| {
                for key in ["files", "committedSinceBase"] {
                    for f in v[key].as_array().into_iter().flatten() {
                        if let Some(p) = f["path"].as_str() {
                            let p = match prefix {
                                Some(r) => format!("{r}/{p}"),
                                None => p.to_string(),
                            };
                            if !changed_files.contains(&p) {
                                changed_files.push(p);
                            }
                        }
                    }
                }
            };
            if ch["multi"] == json!(true) {
                for r in ch["repos"].as_array().into_iter().flatten() {
                    push(r["repo"].as_str(), r);
                }
            } else {
                push(None, &ch);
            }
        }
        let label = row["sessionTitle"]
            .as_str()
            .or(row["taskTitle"].as_str())
            .unwrap_or("")
            .to_string();
        let text = crate::domain::handoff::text(&crate::domain::handoff::Input {
            task_title: row["taskTitle"].as_str().unwrap_or("").to_string(),
            objective: row["taskObjective"].as_str().unwrap_or("").to_string(),
            session_label: label,
            branch: row["branch"].as_str().map(str::to_string),
            user_turns,
            last_reply,
            changed_files: changed_files.clone(),
        });
        // エージェントは今も使えるものだけ（アーカイブ・削除されていれば使わない）
        let profile_id = row["agentId"]
            .as_str()
            .filter(|id| self.load_profile(id).is_ok())
            .map(str::to_string);
        let workspace = self.workspace_of_session(&session_id).ok();
        Ok(json!({
            "runId": run_id,
            "taskId": row["taskId"],
            "adapter": row["adapter"],
            "profileId": profile_id,
            "sessionName": row["sessionTitle"],
            "workspace": workspace,
            "changedFiles": changed_files.len(),
            "text": text,
            "live": matches!(row["processState"].as_str(), Some("starting" | "running" | "stopping")),
        }))
    }
}

// ---- 指示ファイルの診断と直し方（DEC-20261205-instruction-file-diagnosis） ----

/// 広い範囲のファイルを先に（全プロジェクト → 親フォルダ → リポジトリ）、同じ範囲は浅いパスから。
/// ファイルをまたぐ重複は、後ろ（より狭い範囲）のファイルに出す
fn load_rank(scope: Option<&str>, path: &str) -> (u8, usize) {
    let r = match scope {
        Some("everywhere") => 0,
        Some("parent") => 1,
        _ => 2,
    };
    (r, Path::new(path).components().count())
}

impl Core {
    /// 診断の対象：プロジェクトの既定の作業フォルダ（なければ起動の場所）と、エージェントの文脈の設定
    fn check_target(&self, req: &Value) -> Result<(PathBuf, Adapter, String, String)> {
        let project_id = req
            .get("projectId")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                crate::error::AppError::validation(tr!(
                    "projectId が必要です",
                    "projectId is required"
                ))
            })?
            .to_string();
        let project = self.project_get(&project_id)?;
        let (adapter, cli_context) = match req.get("profileId").and_then(Value::as_str) {
            Some(pid) => {
                let (_, _, cfg) = self.load_profile(pid)?;
                (cfg.adapter, cfg.cli_context)
            }
            None => {
                let adapter = project["defaultAdapter"]
                    .as_str()
                    .and_then(Adapter::parse)
                    .unwrap_or(Adapter::ClaudeCode);
                // エージェントなしの起動と同じ文脈で数える（DEC-20261212-agentless-repo-settings）。Codex は絞れないので all
                let ctx = if adapter == Adapter::ClaudeCode {
                    self.agentless_cli_context()
                } else {
                    crate::domain::profile::CLI_CONTEXT_ALL.to_string()
                };
                (adapter, ctx)
            }
        };
        let cwd = match self.project_home_unit(&project_id) {
            Some(u) => self.unit_for_launch(&u, &project_id)?.0,
            None => self.project_launch_dir(&project_id)?,
        };
        Ok((cwd, adapter, cli_context, project_id))
    }

    fn check_findings(
        &self,
        req: &Value,
    ) -> Result<(
        PathBuf,
        Adapter,
        String,
        String,
        Scan,
        Vec<crate::domain::instruction_check::Finding>,
    )> {
        use crate::domain::instruction_check::{FileText, check};
        let (cwd, adapter, cli_context, project_id) = self.check_target(req)?;
        let scan = scan_for(adapter, &cwd, &cli_context);
        let mut files: Vec<FileText> = scan
            .texts
            .iter()
            .filter_map(|(p, t)| {
                let ps = p.to_string_lossy().to_string();
                let src = scan
                    .sources
                    .iter()
                    .find(|s| s.path.as_deref() == Some(ps.as_str()))?;
                Some(FileText {
                    path: ps,
                    label: src.label.clone(),
                    text: t.clone(),
                    scope: src.scope.clone(),
                })
            })
            .collect();
        files.sort_by_key(|f| load_rank(f.scope.as_deref(), &f.path));
        let missing: Vec<(String, String)> = scan
            .missing_imports
            .iter()
            .map(|m| (m.from.to_string_lossy().to_string(), m.target.clone()))
            .collect();
        let findings = check(&files, &missing);
        Ok((cwd, adapter, cli_context, project_id, scan, findings))
    }

    fn is_tracked(&self, path: &Path) -> bool {
        let (Some(g), Some(dir), Some(name)) = (self.git.as_ref(), path.parent(), path.file_name())
        else {
            return false;
        };
        g.read(
            dir,
            &["ls-files", "--error-unmatch", "--", &name.to_string_lossy()],
        )
        .is_some()
    }

    /// 指示ファイルの一覧と見直しの候補（読むだけ）
    pub fn context_check(&self, req: &Value) -> Result<Value> {
        let (cwd, adapter, cli_context, _, scan, findings) = self.check_findings(req)?;
        let files: Vec<Value> = scan
            .sources
            .iter()
            .filter(|s| s.path.is_some() && s.kind != "listing")
            .map(|s| {
                let mut v = json!(s);
                v["tracked"] = json!(self.is_tracked(Path::new(s.path.as_deref().unwrap_or(""))));
                v
            })
            .collect();
        let (start, cond) = ce::totals(&scan.sources);
        Ok(json!({
            "cwd": crate::util::display_path(&cwd),
            "adapter": adapter.as_str(),
            "cliContext": cli_context,
            "files": files,
            "startTokens": start,
            "conditionalTokens": cond,
            "findings": findings,
            "notes": scan.notes,
        }))
    }

    /// 直し方の計画：差分と注意。ファイルはまだ変えない
    pub fn context_fix_plan(&self, req: &Value) -> Result<Value> {
        use crate::domain::instruction_check::{apply_fix, fix_label};
        let id = req
            .get("findingId")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                crate::error::AppError::validation(tr!(
                    "findingId が必要です",
                    "findingId is required"
                ))
            })?;
        let (_, _, _, project_id, scan, findings) = self.check_findings(req)?;
        let f = findings
            .into_iter()
            .find(|f| f.id == id && f.fix.is_some())
            .ok_or_else(|| {
                crate::error::AppError::conflict(tr!(
                    "この指摘はもうありません。もう一度診断してください",
                    "This finding is gone. Check again"
                ))
            })?;
        let path = PathBuf::from(&f.path);
        let snap = crate::adapters::filesystem::read_snapshot(&path)?.ok_or_else(|| {
            crate::error::AppError::not_found(tr!("ファイルが見つかりません", "File not found"))
        })?;
        let text = String::from_utf8_lossy(&snap.bytes).to_string();
        let (new_text, moved) = apply_fix(&text, &f).ok_or_else(|| {
            crate::error::AppError::conflict(tr!(
                "ファイルが変わったため直せません。もう一度診断してください",
                "The file changed, so it can't be fixed. Check again"
            ))
        })?;
        let scope = scan
            .sources
            .iter()
            .find(|s| s.path.as_deref() == Some(f.path.as_str()))
            .and_then(|s| s.scope.clone());
        let tracked = self.is_tracked(&path);
        let mut warnings: Vec<String> = vec![];
        if tracked {
            warnings.push(tr!("Git で共有しているファイルです。チームの人や yoke の外のセッションにも変わります", "This file is shared through Git. The change also reaches teammates and sessions outside yoke").into());
        }
        if scope.as_deref() == Some("everywhere") {
            warnings.push(
                tr!(
                    "ホームのファイルは、すべてのプロジェクトに効きます",
                    "Files in your home folder affect every project"
                )
                .into(),
            );
        }
        let knowledge = moved.as_ref().map(|m| {
            // 移した節は「常に渡す・必要なときだけ」の知識に。ホームのファイルなら共通、ほかはこのプロジェクト
            let personal = scope.as_deref() == Some("everywhere");
            json!({ "title": m.title, "body": m.body, "scopeKind": if personal { "personal" } else { "project" }, "scopeId": if personal { Value::Null } else { json!(project_id) } })
        });
        if moved.is_some() {
            warnings.push(tr!("移した節は、yoke から起動したセッションにだけ「必要なときだけ」で渡ります。yoke の外の CLI には入りません", "The moved section reaches only sessions launched from yoke, as “only when needed”. CLIs started outside yoke won't get it").into());
        }
        let plan = json!({
            "path": f.path, "expectedHash": snap.hash, "newText": new_text, "knowledge": knowledge,
            "fix": f.fix, "label": f.label,
        });
        let plan_id = super::save_plan(self, "context_fix", &plan, 15)?;
        Ok(json!({
            "planId": plan_id,
            "path": f.label,
            "fix": f.fix,
            "fixLabel": fix_label(f.fix.as_deref().unwrap_or("")),
            "diff": crate::domain::textdiff::line_diff(&text, &new_text, 400),
            "knowledge": knowledge.as_ref().map(|k| json!({ "title": k["title"], "scopeKind": k["scopeKind"] })),
            "warnings": warnings,
            "tracked": tracked,
        }))
    }

    /// 直す。原本の hash が計画のときと同じときだけ書き、元の中身を instruction-history に残す
    pub fn context_fix_apply(&self, plan_id: &str) -> Result<Value> {
        use crate::adapters::filesystem::{self, Expected, WriteError};
        let plan = super::take_plan(self, plan_id, "context_fix")?;
        let path = PathBuf::from(plan["path"].as_str().unwrap_or(""));
        let expected = plan["expectedHash"].as_str().unwrap_or("").to_string();
        let snap = filesystem::read_snapshot(&path)?.ok_or_else(|| {
            crate::error::AppError::not_found(tr!("ファイルが見つかりません", "File not found"))
        })?;
        if snap.hash != expected {
            return Err(crate::error::AppError::conflict(tr!(
                "計画の後にファイルが変わりました。もう一度診断してください",
                "The file changed after planning. Check again"
            )));
        }
        // 元の中身を残す（修復用）
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        let backup = self.paths.root.join("instruction-history").join(format!(
            "{}-{}-{name}",
            crate::util::now().format("%Y%m%dT%H%M%S"),
            &expected[..8]
        ));
        filesystem::write_private(&backup, &snap.bytes)?;
        // 移す節は先に知識へ（ファイルを書けなければアーカイブして戻す）
        let mut created: Option<Value> = None;
        if let Some(k) = plan["knowledge"].as_object() {
            let item = self.knowledge_save(&json!({
                "title": k.get("title"), "body": k.get("body"), "kind": "rule",
                "scopeKind": k.get("scopeKind"), "scopeId": k.get("scopeId"),
                "autoApply": true, "delivery": crate::domain::knowledge_layers::DELIVERY_ON_DEMAND,
                "sourceReference": crate::util::display_path(&path),
            }))?;
            created = Some(item);
        }
        let new_text = plan["newText"].as_str().unwrap_or("");
        match filesystem::atomic_write(&path, new_text.as_bytes(), &Expected::Hash(expected)) {
            Ok(_) => {}
            Err(e) => {
                if let Some(item) = &created {
                    let _ = self.knowledge_archive(
                        item["id"].as_str().unwrap_or(""),
                        item["revision"].as_i64().unwrap_or(1),
                        true,
                    );
                }
                return Err(match e {
                    WriteError::Conflict { .. } => crate::error::AppError::conflict(tr!(
                        "計画の後にファイルが変わりました。もう一度診断してください",
                        "The file changed after planning. Check again"
                    )),
                    WriteError::Io(e) => e.into(),
                });
            }
        }
        self.emit("context", None);
        Ok(json!({
            "path": crate::util::display_path(&path),
            "backup": crate::util::display_path(&backup),
            "knowledgeId": created.as_ref().map(|k| k["id"].clone()),
        }))
    }
}

// ---- 振り返り（DEC-20261205-context-review） ----

/// 大きい順に出すツールの出力の件数
const HEAVY_OUTPUTS: usize = 10;
/// 振り返りで読む会話ログの上限（大きすぎるものは読まない）
const TRANSCRIPT_MAX_BYTES: u64 = 64 * 1024 * 1024;

impl Core {
    /// セッション1つの文脈：起動時・最大・圧縮、実際に読まれた指示ファイル、大きかったツールの出力（読むだけ）
    pub fn run_context(&self, run_id: &str) -> Result<Value> {
        let row = self
            .session_list(&json!({ "runId": run_id }))?
            .into_iter()
            .next()
            .ok_or_else(|| {
                crate::error::AppError::not_found(tr!(
                    "セッションが見つかりません",
                    "Session not found"
                ))
            })?;
        let loads: Vec<Value> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT path, memory_type, load_reason, chars FROM run_instruction_loads WHERE run_id=?1 ORDER BY observed_at, path",
            )?;
            let v = st
                .query_map([run_id], |r| {
                    let path: String = r.get(0)?;
                    let chars: Option<i64> = r.get(3)?;
                    Ok(json!({
                        "path": crate::util::display_path(Path::new(&path)),
                        "memoryType": r.get::<_, Option<String>>(1)?,
                        "loadReason": r.get::<_, Option<String>>(2)?,
                        "chars": chars,
                    }))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        // 会話ログ（Claude Code）から、大きかったツールの出力
        let mut heavy = json!(null);
        let mut totals = json!(null);
        if row["adapter"] == "claude_code" {
            let path = {
                let mut all = self.conversations.lock();
                self.refresh_conversation(&mut all, run_id)
                    .ok()
                    .flatten()
                    .and_then(|c| (!c.compressed).then(|| c.path.clone()).flatten())
            };
            if let Some(p) = path
                && std::fs::metadata(&p).is_ok_and(|m| m.len() <= TRANSCRIPT_MAX_BYTES)
                && let Ok(text) = std::fs::read_to_string(&p)
            {
                let (top, tot) = ce::tool_outputs(text.lines(), HEAVY_OUTPUTS);
                heavy = json!(top);
                totals = json!(tot);
            }
        }
        Ok(json!({
            "runId": run_id,
            "adapter": row["adapter"],
            "current": row["context"],
            "firstTokens": row["ctxFirstTokens"],
            "peakTokens": row["ctxPeakTokens"],
            "compactions": row["ctxCompactions"],
            "estimate": row["ctxEstimate"],
            "resumed": row["argvPublic"].as_array().is_some_and(|a| a.iter().any(|x| x == "--resume")),
            "loads": loads,
            "heavyOutputs": heavy,
            "toolTotals": totals,
        }))
    }

    /// 会話ログから、コンテキストの推移を分析する（DEC-20261212-context-trend-analysis。読むだけ）：応答ごとの量と増え方・その間に入ったもの、
    /// 依頼ごとのまとめ、今の量の内訳、キャッシュ、圧縮、繰り返し、サブエージェント。
    /// 再開したセッションでは、会話ログに前の起動の分も入る（`runStartStep` から後がこの起動）
    pub fn context_analysis(&self, run_id: &str) -> Result<Value> {
        use super::conversation::TranscriptText;
        use crate::domain::context_analysis as ca;
        let row = self
            .session_list(&json!({ "runId": run_id }))?
            .into_iter()
            .next()
            .ok_or_else(|| {
                crate::error::AppError::not_found(tr!(
                    "セッションが見つかりません",
                    "Session not found"
                ))
            })?;
        let resumed = row["argvPublic"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x == "--resume"));
        let mut out = json!({
            "runId": run_id,
            "adapter": row["adapter"],
            "resumed": resumed,
            "runFirstTokens": row["ctxFirstTokens"],
            "estimateTokens": row["ctxEstimate"]["startTokens"],
        });
        let analysis = match self.transcript_text(run_id)? {
            TranscriptText::Text(format, text) => match format {
                crate::adapters::transcript::Format::Claude => ca::analyze_claude(text.lines()),
                crate::adapters::transcript::Format::Codex => ca::analyze_codex(text.lines()),
            },
            TranscriptText::Unavailable(reason) => {
                out["available"] = json!(false);
                out["reason"] = json!(reason);
                return Ok(out);
            }
            TranscriptText::Unsupported => {
                out["available"] = json!(false);
                out["reason"] = json!(tr!(
                    "このCLIの会話ログには対応していません",
                    "Conversation logs of this CLI aren't supported"
                ));
                return Ok(out);
            }
        };
        // この起動の最初の応答（再開のときだけ意味がある）
        let started = row["startedAt"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
        let run_start = match (resumed, started) {
            (true, Some(st)) => analysis.steps.iter().position(|s| {
                s.ts.as_deref()
                    .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                    .is_some_and(|t| t >= st)
            }),
            _ => None,
        };
        // 最初の応答の量から起動前の見積もりを引いた分（CLI本体のシステムの指示・ツールの定義など）。再開では出さない
        let cli_tokens = match (
            resumed,
            analysis.first_tokens,
            out["estimateTokens"].as_u64(),
        ) {
            (false, Some(first), Some(est)) if analysis.steps_omitted == 0 => {
                Some(first.saturating_sub(est))
            }
            _ => None,
        };
        let mut v = serde_json::to_value(&analysis).unwrap_or(Value::Null);
        if let (Some(o), Some(a)) = (out.as_object_mut(), v.as_object_mut()) {
            o.append(a);
        }
        out["available"] = json!(true);
        out["runStartStep"] = json!(run_start);
        out["cliTokens"] = json!(cli_tokens);
        Ok(out)
    }

    /// 稼働中のセッションと、その計画（作業フォルダで起動し、ファイルがあるときだけ。DEC-20261226-phone-fewer-taps）。
    /// アシスタントは含めない（一覧に出さないため）。
    pub(crate) fn live_plans(&self) -> Result<Vec<(String, Option<work_plan::Plan>)>> {
        let rows: Vec<(String, String, Option<String>)> = self.db.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT r.id, s.task_id, u.canonical_path
                 FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 LEFT JOIN workspace_units u ON u.id=r.unit_id AND u.removed_at IS NULL
                 WHERE r.process_state IN ('starting','running','stopping') AND p.kind='normal'",
            )?;
            let v = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        Ok(rows
            .into_iter()
            .map(|(run, task, unit)| (run, unit.and_then(|p| read_plan(&p, &task).1)))
            .collect())
    }

    /// セッションが従っているもの（DEC-20261212-model-picker-when-switchable の次。DEC-20261212-show-effective-instructions）：今やる1件（作業フォルダの TASK.md の今の内容）・
    /// エージェント・起動時に渡した知識・読み込んだスキル・読まれた指示ファイル。読むだけ。
    /// 取れないもの（作業フォルダでない・CLI が知らせない）は null で、空（0件）と分ける。
    pub fn run_guidance(&self, run_id: &str) -> Result<Value> {
        let row = self
            .session_list(&json!({ "runId": run_id }))?
            .into_iter()
            .next()
            .ok_or_else(|| {
                crate::error::AppError::not_found(tr!(
                    "セッションが見つかりません",
                    "Session not found"
                ))
            })?;
        let claude = row["adapter"] == "claude_code";
        // 今やる1件：作業フォルダ（テーマ）で起動したときだけ。ファイルは起動後に書き換わりうるので毎回読む
        let unit_path: Option<String> = match row["unitId"].as_str() {
            Some(uid) => self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT canonical_path FROM workspace_units WHERE id=?1 AND removed_at IS NULL",
                    [uid],
                    |r| r.get(0),
                )
                .optional()?)
            })?,
            None => None,
        };
        // 作業の計画（DEC-20261212-live-work-plan）
        let plan = match (&unit_path, row["taskId"].as_str()) {
            (Some(p), Some(tid)) if !tid.is_empty() => {
                let (file, read) = read_plan(p, tid);
                Some(json!({
                    "file": crate::util::display_path(&file),
                    "exists": read.is_some(),
                    "now": read.as_ref().map(|r| r.now.clone()).unwrap_or_default(),
                    "next": read.as_ref().map(|r| r.next.clone()).unwrap_or_default(),
                    "done": read.as_ref().map(|r| r.done.clone()).unwrap_or_default(),
                }))
            }
            _ => None,
        };
        let focus = unit_path.map(|p| {
            let file = PathBuf::from(p).join("config/TASK.md");
            let text = std::fs::read_to_string(&file)
                .ok()
                .map(|t| crate::domain::workspace_unit::read_focus(&t));
            json!({
                "file": crate::util::display_path(&file),
                "exists": text.is_some(),
                "text": text.unwrap_or_default(),
            })
        });
        // 起動時に渡した知識（層と渡し方は起動時の記録。名前は今の項目から。消えた項目は title=null）
        let snapshot: Option<Value> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT profile_snapshot_json FROM sessions WHERE id=?1",
                [row["sessionId"].as_str().unwrap_or("")],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten()
            .and_then(|t| serde_json::from_str(&t).ok()))
        })?;
        let knowledge: Vec<Value> = snapshot
            .as_ref()
            .and_then(|s| s["knowledgeLayers"].as_array().cloned())
            .unwrap_or_default()
            .into_iter()
            .map(|k| {
                let id = k["id"].as_str().unwrap_or("");
                let title = self.knowledge_get(id).ok().map(|i| i["title"].clone());
                json!({
                    "id": id,
                    "title": title.unwrap_or(Value::Null),
                    "layer": k["layer"],
                    "delivery": k["delivery"],
                })
            })
            .collect();
        // スキル：このセッションだけのプラグインとして読み込んだもの（Claude Code。DEC-20261128-agent-skills-per-session）
        let skills = if claude {
            row["integration"]["sessionSkills"]
                .as_array()
                .cloned()
                .map(Value::Array)
                .unwrap_or_else(|| json!([]))
        } else {
            Value::Null
        };
        // 指示ファイル：CLI が読んだと知らせたもの（Claude Code の hook。DEC-20261205-context-review）
        let instructions = if claude {
            json!(self.db.with(|c| {
                let mut st = c.prepare(
                    "SELECT path, memory_type FROM run_instruction_loads WHERE run_id=?1 ORDER BY observed_at, path",
                )?;
                let v = st
                    .query_map([run_id], |r| {
                        let path: String = r.get(0)?;
                        Ok(json!({
                            "path": crate::util::display_path(Path::new(&path)),
                            "memoryType": r.get::<_, Option<String>>(1)?,
                        }))
                    })?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(v)
            })?)
        } else {
            Value::Null
        };
        Ok(json!({
            "runId": run_id,
            "adapter": row["adapter"],
            "focus": focus,
            "plan": plan,
            "agent": row["agentName"].as_str().map(|n| json!({ "id": row["agentId"], "name": n, "icon": row["agentIcon"] })),
            "knowledge": knowledge,
            "skills": skills,
            "instructions": instructions,
        }))
    }

    /// 最近の会話の量（測れたものだけ。最大の多い順）
    pub fn context_recent(&self, req: &Value) -> Result<Value> {
        let limit = req
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(10)
            .clamp(1, 100) as i64;
        let days = req
            .get("days")
            .and_then(Value::as_i64)
            .unwrap_or(30)
            .clamp(1, 365);
        let since = (crate::util::now() - chrono::Duration::days(days)).to_rfc3339();
        // ダッシュボードの絞り込み（プロジェクト・CLI）と同じ対象にする（DEC-20261213-dashboard-filters）
        let project = req.get("projectId").and_then(Value::as_str);
        let adapter = req.get("adapter").and_then(Value::as_str);
        let rows = self.db.with(|c| {
            super::query_json(
                c,
                "SELECT r.id AS run_id, r.adapter, r.started_at, r.ended_at, r.ctx_first_tokens, r.ctx_peak_tokens, r.ctx_compactions, r.ctx_estimate_json,
                        s.title AS session_title, t.title AS task_title, p.display_name AS project_name,
                        (SELECT value_json FROM run_gauges g WHERE g.run_id=r.id AND g.kind='cli_cost') AS cli_cost_json
                 FROM runs r JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 WHERE r.ctx_peak_tokens IS NOT NULL AND r.started_at >= ?1 AND p.kind <> 'assistant'
                   AND (?3 IS NULL OR t.project_id=?3) AND (?4 IS NULL OR r.adapter=?4)
                 ORDER BY r.ctx_peak_tokens DESC LIMIT ?2",
                rusqlite::params![since, limit, project, adapter],
            )
        })?;
        Ok(json!({ "days": days, "runs": rows }))
    }
}

// ---- 使っていないスキル（DEC-20261205-unused-skill-notice） ----

/// 使われ方を見る、エージェントの直近の起動の数
const USAGE_RECENT_RUNS: i64 = 20;
/// これ以上の起動で一度も呼ばれなければ「未使用」
pub(crate) const UNUSED_MIN_LAUNCHES: u64 = 3;

impl Core {
    /// エージェントのスキルと「必要なときだけ」の知識が、直近の起動で呼ばれた回数（読むだけ）。
    /// 起動時にそのスキル・知識を持っていた起動だけを数える（後から足したものを未使用にしない）
    pub fn agent_usage(&self, profile_id: &str) -> Result<Value> {
        let (_, _, cfg) = self.load_profile(profile_id)?;
        let runs: Vec<(String, Value)> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT r.id, s.profile_snapshot_json FROM runs r JOIN sessions s ON s.id=r.session_id
                 WHERE json_extract(s.profile_snapshot_json,'$.profileId')=?1 AND r.adapter='claude_code'
                 ORDER BY r.started_at DESC LIMIT ?2",
            )?;
            let v = st
                .query_map(params![profile_id, USAGE_RECENT_RUNS], |r| {
                    let snap: String = r.get(1)?;
                    Ok((r.get(0)?, serde_json::from_str(&snap).unwrap_or(Value::Null)))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let count = |run_ids: &[&String], names: &[String]| -> Result<(u64, Option<String>)> {
            if run_ids.is_empty() {
                return Ok((0, None));
            }
            self.db.with(|c| {
                let mut n = 0u64;
                let mut last: Option<String> = None;
                for rid in run_ids {
                    for name in names {
                        let (k, at): (i64, Option<String>) = c.query_row(
                            "SELECT count(*), max(observed_at) FROM skill_invocations WHERE run_id=?1 AND (skill_name=?2 OR skill_name=?3)",
                            params![rid, name, format!("{}:{name}", super::skills::SESSION_PLUGIN_NAME)],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )?;
                        n += k as u64;
                        if at > last {
                            last = at;
                        }
                    }
                }
                Ok((n, last))
            })
        };
        let mut skills = vec![];
        for sid in &cfg.skill_ids {
            let Ok(row) = self.skill_row(sid) else {
                continue;
            };
            let name = row["name"].as_str().unwrap_or("").to_string();
            let with: Vec<&String> = runs
                .iter()
                .filter(|(_, snap)| {
                    snap["skillRevisions"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|x| x[0] == json!(sid)))
                })
                .map(|(id, _)| id)
                .collect();
            let (n, last) = count(&with, std::slice::from_ref(&name))?;
            skills.push(json!({
                "id": sid, "name": name, "launches": with.len(), "invocations": n, "lastAt": last,
                "unused": with.len() as u64 >= UNUSED_MIN_LAUNCHES && n == 0,
            }));
        }
        let mut knowledge = vec![];
        for kid in &cfg.knowledge_ids {
            let Ok(item) = self.knowledge_get(kid) else {
                continue;
            };
            if item["delivery"] != crate::domain::knowledge_layers::DELIVERY_ON_DEMAND {
                continue;
            }
            let title = item["title"].as_str().unwrap_or("").to_string();
            let skill = crate::domain::knowledge_layers::skill_name(kid, &title);
            let with: Vec<&String> = runs
                .iter()
                .filter(|(_, snap)| {
                    snap["knowledgeLayers"].as_array().is_some_and(|a| {
                        a.iter().any(|x| {
                            x["id"] == json!(kid)
                                && x["delivery"]
                                    == crate::domain::knowledge_layers::DELIVERY_ON_DEMAND
                        })
                    })
                })
                .map(|(id, _)| id)
                .collect();
            let (n, last) = count(&with, std::slice::from_ref(&skill))?;
            knowledge.push(json!({
                "id": kid, "title": title, "skill": skill, "launches": with.len(), "invocations": n, "lastAt": last,
                "unused": with.len() as u64 >= UNUSED_MIN_LAUNCHES && n == 0,
            }));
        }
        Ok(
            json!({ "profileId": profile_id, "runs": runs.len(), "skills": skills, "knowledge": knowledge }),
        )
    }
}
