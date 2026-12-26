//! セッション/runの起動計画・起動・入出力・停止・終了処理・再起動後の復旧。
//! 起動は実行ファイル＋引数配列。ユーザー入力をsh -cへ埋め込まない。

use super::executions::{Attach, Managed, knowledge_asset};
use super::{Core, Mode, TokenEntry, idempotent, query_json, query_one_json, save_plan, take_plan};
use crate::adapters::pty::{ExitInfo, LaunchSpec, StopMode, Supervisor};
use crate::adapters::{claude, probe, procinfo};
use crate::domain::activity::{self, RunActivity, Signal};
use crate::domain::event::{EventBuilder, EventScope, EventSource};
use crate::domain::execution_guide::Asset;
use crate::domain::initial_prompt;
use crate::domain::profile::{self, IntegrationSettings, ProfileConfig, ResolvedProfile};
use crate::domain::task_launch::{self, TaskLaunch};
use crate::domain::types::*;
use crate::domain::work_plan;
use crate::domain::workspace_guide::{self, Place};
use crate::error::{AppError, ErrorCode, Result};
use crate::util::{new_id, now, now_str, random_token};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

pub(crate) const KNOWLEDGE_PACK_MAX: usize = 60_000;
/// 起動時に渡すツールの説明の合計の上限（文字数）
const TOOLS_TEXT_MAX: usize = 20_000;
/// エージェント（セッション）名の上限（文字数）
pub const SESSION_NAME_MAX: usize = 40;

/// セッション名を整える：前後の空白と改行・制御文字を除き、空ならNone。長すぎる名前は拒否する。
pub fn normalize_session_name(raw: &str) -> Result<Option<String>> {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let t = cleaned.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if t.chars().count() > SESSION_NAME_MAX {
        return Err(AppError::validation(trf!(
            "名前は{SESSION_NAME_MAX}文字以内にしてください",
            "The name must be up to {SESSION_NAME_MAX} characters"
        )));
    }
    Ok(Some(t.to_string()))
}

/// 親のClaude Codeセッション固有の環境変数（子CLIへ渡すと別セッションの子として振る舞う可能性がある）。
pub const PARENT_SESSION_ENV: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_SSE_PORT",
    "CLAUDE_PID",
    "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDE_CODE_EMIT_STARTUP_TIMING",
    "CLAUDE_CODE_STARTUP_FAILURE_RESULTS",
    "CLAUDE_CODE_QUESTION_PREVIEW_FORMAT",
    "CLAUDE_CODE_ENABLE_SDK_FILE_CHECKPOINTING",
    "CLAUDE_EFFORT",
];

impl Core {
    pub(crate) fn default_profile_config(&self, adapter: Adapter) -> ProfileConfig {
        let integ: IntegrationSettings = self
            .setting("defaultIntegration")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        ProfileConfig {
            adapter,
            model: None,
            extra_argv: vec![],
            knowledge_ids: vec![],
            skill_ids: vec![],
            tool_ids: vec![],
            working_directory_policy: "ask".into(),
            integration_settings: integ,
            secret_references: vec![],
            notes: None,
            instructions: None,
            icon: None,
            summary: None,
            // エージェントのファイルの取り込みの土台。エージェントなしの起動は呼び出し側で設定の文脈に替える（DEC-20261212-agentless-repo-settings）
            cli_context: crate::domain::profile::CLI_CONTEXT_ALL.into(),
            autocompact_tokens: None,
        }
    }

    pub(crate) fn load_profile(&self, id: &str) -> Result<(i64, String, ProfileConfig)> {
        self.db.with(|c| {
            let (rev, name, cfg): (i64, String, String) = c
                .query_row("SELECT revision, name, config_json FROM profiles WHERE id=?1 AND archived_at IS NULL", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(|_| AppError::not_found(tr!("エージェントが見つかりません", "Agent not found")))?;
            Ok((rev, name, serde_json::from_str(&cfg)?))
        })
    }
}

mod attention;
mod io;
mod launch;
mod lifecycle;
mod plan;
mod queries;
mod recovery;

/// 端末へ貼り付ける文字列：前後の空白を除き、改行・タブ以外の制御文字（エスケープシーケンスの開始等）を取り除く。
pub fn paste_safe_text(s: &str) -> String {
    initial_prompt::clean_text(s)
}

fn process_otel_keys() -> Vec<String> {
    std::env::vars()
        .map(|(k, _)| k)
        .filter(|k| {
            k.starts_with("OTEL_EXPORTER")
                || k == "OTEL_METRICS_EXPORTER"
                || k == "OTEL_LOGS_EXPORTER"
                || k == "CLAUDE_CODE_ENABLE_TELEMETRY"
        })
        .collect()
}

/// 秘密値や長い本文を含まない、表示・保存用の引数。
fn instructions_chars(cfg: &ProfileConfig) -> usize {
    cfg.instructions_text().map_or(0, |t| t.chars().count())
}

fn public_argv(
    adapter: Adapter,
    cfg: &ProfileConfig,
    resume: Option<&str>,
    has_settings: bool,
    instr_chars: usize,
    pack_chars: usize,
    tools: usize,
    context_isolated: bool,
    skills: usize,
    prompt_chars: usize,
    guide: bool,
    launch_args: &[String],
) -> Vec<String> {
    let mut v = vec![probe::exe_name(adapter).to_string()];
    if let Some(m) = &cfg.model {
        v.push("--model".into());
        v.push(m.clone());
    }
    if let Some(r) = resume {
        v.push("--resume".into());
        v.push(r.into());
    }
    if has_settings {
        v.push("--settings".into());
        v.push(
            tr!(
                "<yoke連携の一時設定>",
                "<temporary yoke integration settings>"
            )
            .into(),
        );
    }
    if instr_chars > 0 || pack_chars > 0 || tools > 0 || guide {
        let mut parts = vec![];
        if instr_chars > 0 {
            parts.push(trf!(
                "役割の指示 {instr_chars}文字",
                "role instructions, {instr_chars} characters"
            ));
        }
        if pack_chars > 0 {
            parts.push(trf!(
                "選択した知識 {pack_chars}文字",
                "selected knowledge, {pack_chars} characters"
            ));
        }
        if tools > 0 {
            parts.push(trf!("ツール {tools}件", "tools: {tools}"));
        }
        if guide {
            parts.push(tr!("作業場所の案内", "working place guide").to_string());
        }
        let label = format!("<{}>", parts.join(tr!("・", ", ")));
        match adapter {
            Adapter::ClaudeCode => {
                v.push("--append-system-prompt".into());
                v.push(label);
            }
            Adapter::Codex => {
                v.push("-c".into());
                v.push(format!("developer_instructions={label}"));
            }
        }
    }
    if context_isolated {
        let a = profile::claude_context_args(&cfg.cli_context);
        v.extend(
            a.into_iter()
                .map(|x| if x.is_empty() { "\"\"".into() } else { x }),
        );
    }
    if skills > 0 {
        v.push(probe::CLAUDE_PLUGIN_DIR.into());
        v.push(trf!(
            "<エージェントのスキル {skills}件>",
            "<agent skills: {skills}>"
        ));
    }
    // yoke が足す起動の引数（自動で圧縮する量など。DEC-20261205-auto-compact-threshold）
    v.extend(launch_args.iter().cloned());
    v.extend(cfg.extra_argv.iter().cloned());
    if prompt_chars > 0 {
        v.push("--".into());
        v.push(initial_prompt::public_label(prompt_chars));
    }
    v
}

impl Core {
    /// 作業場所の案内の対象（DEC-20261203-try-on-main-clone）。設定でオフ・Gitのリポジトリがない場所では None。
    /// target は yoke-cli に渡す対象（起動時は `run:<ID>`）。
    /// 作業の計画の雛形を置く（DEC-20261212-live-work-plan。プレイブックの段は DEC-20261216-playbooks）。すでにあれば触らない（AI と人が書いたものを上書きしない）。
    /// 置けなくても起動は止めない（AI が自分で作れる）。
    fn ensure_work_plan(&self, root: &Path, task_id: &str) {
        let file = root.join(work_plan::file_rel(task_id));
        if file.exists() {
            return;
        }
        let (title, objective): (String, String) = self
            .db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT title, objective FROM tasks WHERE id=?1",
                    [task_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .unwrap_or_default())
            })
            .unwrap_or_default();
        // プレイブックを写したタスクは、段を Next に入れる（DEC-20261216-playbooks）
        let seed = self
            .task_playbook(task_id)
            .map(|p| crate::domain::playbook::plan_seed(&p));
        let text = work_plan::skeleton_with(&title, &objective, seed.as_ref());
        let ok = file
            .parent()
            .map(|d| std::fs::create_dir_all(d).is_ok())
            .unwrap_or(false)
            && crate::adapters::filesystem::atomic_write(
                &file,
                text.as_bytes(),
                &crate::adapters::filesystem::Expected::Absent,
            )
            .is_ok();
        if !ok {
            log::warn!(
                "work plan skeleton not written: {}",
                crate::util::display_path(&file)
            );
        }
    }

    pub(crate) fn workspace_place(
        &self,
        project_id: &str,
        cwd: &Path,
        unit_id: Option<&str>,
        worktree_id: Option<&str>,
        target: &str,
    ) -> Option<Place> {
        if !self.setting_bool("workspaceGuide", true) {
            return None;
        }
        let g = self.git.as_ref()?;
        let display = crate::util::display_path(cwd);
        if let Some(uid) = unit_id {
            let repos = self
                .unit_repo_rows(uid)
                .ok()?
                .into_iter()
                .map(|r| r.folder)
                .collect();
            return Some(Place::WorkFolder {
                display,
                target: target.into(),
                repos,
            });
        }
        if worktree_id.is_some() {
            return Some(Place::WorkFolder {
                display,
                target: target.into(),
                repos: vec![],
            });
        }
        let rows = self.project_repo_rows(project_id).unwrap_or_default();
        let label_of = |top: &Path| {
            let c = std::fs::canonicalize(top).unwrap_or_else(|_| top.to_path_buf());
            rows.iter()
                .find(|r| std::fs::canonicalize(&r.path).ok().as_deref() == Some(c.as_path()))
                .map(|r| r.label.clone())
        };
        match g.toplevel(cwd) {
            Some(top) => {
                let c = std::fs::canonicalize(&top).unwrap_or_else(|_| top.clone());
                let main = g
                    .main_worktree(&top)
                    .map(|m| std::fs::canonicalize(&m).unwrap_or(m));
                if main.is_some_and(|m| m != c) {
                    // プロジェクトとして登録した worktree など
                    return Some(Place::WorkFolder {
                        display,
                        target: target.into(),
                        repos: vec![],
                    });
                }
                Some(Place::MainClone {
                    display,
                    branch: g.branch(&top),
                    project_id: project_id.into(),
                    repos: label_of(&top).into_iter().collect(),
                })
            }
            // Gitではない基準フォルダ：中のリポジトリは本線のクローン
            None if !rows.is_empty() => Some(Place::MainClone {
                display,
                branch: None,
                project_id: project_id.into(),
                repos: rows.iter().map(|r| r.label.clone()).collect(),
            }),
            None => None,
        }
    }
}

#[cfg(test)]
mod paste_tests {
    use super::paste_safe_text;

    #[test]
    fn paste_text_keeps_newlines_and_drops_control_sequences() {
        assert_eq!(
            paste_safe_text("  修正して\r\n\x1b[201~テスト\t1\x07 "),
            "修正して\n[201~テスト\t1"
        );
        assert_eq!(paste_safe_text(" \n\t "), "");
    }
}
