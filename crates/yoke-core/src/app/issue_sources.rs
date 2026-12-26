//! 課題の取得元（DEC-20261127-start-from-issue/DEC-20261127-issues-in-app）：GitHub（ユーザーの gh）・Backlog（API v2）から課題を読み、
//! 作業フォルダの config/docs/ に写しを置く（DEC-20261129-ai-entry-and-library）。読むだけで、課題は更新しない。DBには保存しない。
//! 課題からAIで作業を作るのはアシスタントの変更案（DEC-20261128-assistant-and-proposals）に一本化した（DEC-20261129-ai-entry-and-library）。

use super::Core;
use crate::adapters::{issues, probe};
use crate::domain::issue_ref::{self, IssueDoc, IssueRef};
use crate::domain::workspace_unit as wu;
use crate::error::{AppError, Result};
use crate::util::display_path;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use yoke_i18n::{tr, trf};

const FETCH_TIMEOUT: Duration = Duration::from_secs(20);
/// シェルの設定から読む変数（BacklogのAPIキー・スペース）
const SHELL_VARS: [&str; 2] = ["BACKLOG_API_KEY", "BACKLOG_SPACE"];

impl Core {
    pub(crate) fn env_or_shell(&self, key: &str) -> Option<(String, &'static str)> {
        if let Ok(v) = std::env::var(key)
            && !v.trim().is_empty()
        {
            return Some((v.trim().to_string(), "env"));
        }
        self.shell_env
            .lock()
            .get(key)
            .filter(|v| !v.trim().is_empty())
            .map(|v| (v.trim().to_string(), "shell"))
    }

    pub(crate) fn backlog_space(&self) -> Option<(String, &'static str)> {
        if let Some(h) = self
            .setting("backlogSpace")
            .and_then(|v| v.as_str().map(str::to_string))
            .and_then(|s| issue_ref::normalize_backlog_space(&s))
        {
            return Some((h, "settings"));
        }
        self.env_or_shell("BACKLOG_SPACE")
            .and_then(|(v, src)| issue_ref::normalize_backlog_space(&v).map(|h| (h, src)))
    }

    pub(crate) fn gh_path(&self) -> Option<PathBuf> {
        let path_env = probe::launch_path(Path::new("/usr/bin/true"), &self.extra_path_dirs());
        issues::find_gh(&path_env)
    }

    /// 使える取得元（値そのもの・APIキーは返さない）
    pub fn ai_work_sources(&self) -> Result<Value> {
        let gh = self.gh_path();
        let space = self.backlog_space();
        let key = self.env_or_shell("BACKLOG_API_KEY");
        Ok(json!({
            "demo": self.mode == super::Mode::Demo,
            "github": { "available": gh.is_some(), "path": gh.as_deref().map(display_path), "reason": if gh.is_none() { Some(tr!("gh が見つかりません（https://cli.github.com/ から導入し、gh auth login で認証してください）", "gh was not found (install it from https://cli.github.com/ and run gh auth login)")) } else { None } },
            "backlog": {
                "space": space.as_ref().map(|s| s.0.clone()), "spaceSource": space.as_ref().map(|s| s.1),
                "keyAvailable": key.is_some(), "keySource": key.as_ref().map(|k| k.1),
            },
        }))
    }

    /// ユーザーが押したときだけ、ログインシェル（対話）の設定から BACKLOG_API_KEY・BACKLOG_SPACE を読む。
    /// 値はこのアプリの実行中だけメモリに置き、DB・ログには書かない
    pub fn ai_work_load_shell_env(&self) -> Result<Value> {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
        if !["/bin/zsh", "/bin/bash", "/opt/homebrew/bin/bash"].contains(&shell.as_str()) {
            return Err(AppError::unsupported(tr!(
                "このシェルからの読み込みには対応していません。設定でBacklogのスペースを指定し、yokeを環境変数付きで起動してください",
                "Loading from this shell isn't supported. Set the Backlog space in Settings and start yoke with the environment variable"
            )));
        }
        // rcが何か出力しても混ざらないよう、印の後ろだけを読む
        let script = "printf '\\n__YOKE_ENV__%s\\0%s\\0' \"$BACKLOG_API_KEY\" \"$BACKLOG_SPACE\"";
        let args: Vec<String> = ["-l", "-i", "-c", script]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let out = probe::run_with_input(&probe::InputRun {
            exe: Path::new(&shell),
            args: &args,
            stdin: b"",
            cwd: None,
            env: &[],
            env_remove: &[],
            timeout: Duration::from_secs(10),
            cancel: None,
            max_stdout: 256 * 1024,
        })
        .map_err(|e| AppError::process(e.to_string()))?;
        let tail = out
            .stdout
            .rsplit_once("__YOKE_ENV__")
            .map(|(_, t)| t.to_string())
            .ok_or_else(|| {
                AppError::process(tr!(
                    "シェルから読み込めませんでした",
                    "Couldn't load from the shell"
                ))
            })?;
        let vals: Vec<&str> = tail.split('\0').collect();
        let mut found = serde_json::Map::new();
        let mut env = self.shell_env.lock();
        for (i, k) in SHELL_VARS.iter().enumerate() {
            let v = vals.get(i).map(|s| s.trim()).unwrap_or("");
            if !v.is_empty() && !v.contains('\n') {
                env.insert(k.to_string(), v.to_string());
            }
            found.insert(k.to_string(), json!(!v.is_empty()));
        }
        Ok(json!({ "found": found, "shell": shell }))
    }

    /// 課題を1件読む。#123 は、プロジェクトのGitHubのリポジトリが1つに決まるときだけ補う
    pub(crate) fn fetch_issue(&self, r: &IssueRef, project_id: Option<&str>) -> Result<IssueDoc> {
        match r {
            IssueRef::Github {
                owner,
                repo,
                number,
            } => self.fetch_github(owner, repo, *number),
            IssueRef::GithubLocal { number } => {
                let mut slugs: Vec<String> = match project_id {
                    Some(id) => self
                        .unit_project(id)?
                        .1
                        .iter()
                        .filter_map(|r| self.git.as_ref()?.origin_url(&r.path))
                        .filter_map(|u| crate::domain::workspace_unit::github_slug(&u))
                        .collect(),
                    None => vec![],
                };
                slugs.sort();
                slugs.dedup();
                match slugs.as_slice() {
                    [one] => {
                        let (o, n) = one.split_once('/').unwrap_or((one, ""));
                        self.fetch_github(o, n, *number)
                    }
                    [] => Err(AppError::validation(trf!(
                        "#{number} のリポジトリを特定できません（GitHubのリポジトリがありません）。owner/repo#{number} の形で指定してください",
                        "Can't identify the repository of #{number} (no GitHub repository). Specify it as owner/repo#{number}"
                    ))),
                    _ => Err(AppError::validation(trf!(
                        "#{number} のリポジトリを特定できません（候補: {}）。owner/repo#{number} の形で指定してください",
                        "Can't identify the repository of #{number} (candidates: {}). Specify it as owner/repo#{number}",
                        slugs.join(", ")
                    ))),
                }
            }
            IssueRef::Backlog { host, key } => {
                let host = match host {
                    Some(h) => h.clone(),
                    None => self.backlog_space().map(|s| s.0).ok_or_else(|| {
                        AppError::validation(
                            tr!("Backlogのスペースが分かりません。課題のURLで指定するか、設定でスペースを指定してください", "The Backlog space is unknown. Use the issue's URL or set the space in Settings"),
                        )
                    })?,
                };
                let (api_key, _) = self.env_or_shell("BACKLOG_API_KEY").ok_or_else(|| {
                    AppError::new(
                        crate::error::ErrorCode::AuthRequired,
                        tr!("BacklogのAPIキー（BACKLOG_API_KEY）がありません。「シェルの設定から読み込む」を押すか、環境変数付きでyokeを起動してください", "There's no Backlog API key (BACKLOG_API_KEY). Press Load, or start yoke with the environment variable"),
                    )
                })?;
                issues::fetch_backlog(&host, key, &api_key, FETCH_TIMEOUT)
                    .map_err(AppError::process)
            }
        }
    }

    pub(crate) fn fetch_github(&self, owner: &str, repo: &str, number: u64) -> Result<IssueDoc> {
        let gh = self.gh_path().ok_or_else(|| {
            AppError::unsupported(
                tr!("gh が見つかりません（https://cli.github.com/ から導入し、gh auth login で認証してください）", "gh was not found (install it from https://cli.github.com/ and run gh auth login)"),
            )
        })?;
        let path_env = probe::launch_path(&gh, &self.extra_path_dirs());
        issues::fetch_github(&gh, &path_env, owner, repo, number, FETCH_TIMEOUT)
            .map_err(AppError::process)
    }

    /// 課題を読み、写しを作業フォルダの config/docs/ に置く（DEC-20261129-ai-entry-and-library）。
    /// 読めない課題は注意として返し、作業フォルダの作成・起動は止めない
    pub fn unit_attach_issues(
        &self,
        project_id: &str,
        unit_id: &str,
        keys: &[String],
    ) -> Result<Value> {
        if self.mode == super::Mode::Demo {
            return Err(AppError::unsupported(tr!(
                "デモモードでは課題を取得しません",
                "Issues aren't fetched in demo mode"
            )));
        }
        if keys.len() > wu::MAX_ISSUES {
            return Err(AppError::validation(trf!(
                "課題は{}件までです",
                "Up to {} issues",
                wu::MAX_ISSUES
            )));
        }
        let fetched_at = chrono::Utc::now()
            .with_timezone(&self.timezone())
            .format("%Y-%m-%d %H:%M")
            .to_string();
        let mut files: Vec<(String, String)> = vec![];
        let mut warnings: Vec<String> = vec![];
        for key in keys {
            let (refs, unknown) = issue_ref::parse_refs(key);
            let r = match (refs.as_slice(), unknown.is_empty()) {
                ([one], true) => self.fetch_issue(one, Some(project_id)),
                _ => Err(AppError::validation(tr!(
                    "課題として読めません",
                    "Can't be read as an issue"
                ))),
            };
            match r {
                Ok(d) => files.push((
                    issue_ref::doc_file_name(&d),
                    issue_ref::issue_markdown(&d, &fetched_at),
                )),
                Err(e) => warnings.push(trf!(
                    "課題 {key} の写しを付けられませんでした：{}",
                    "Couldn't attach a copy of issue {key}: {}",
                    e.message
                )),
            }
        }
        let mut r = self.write_issue_docs(unit_id, &files)?;
        if let Some(a) = r["warnings"].as_array_mut() {
            a.splice(0..0, warnings.into_iter().map(Value::String));
        }
        Ok(r)
    }

    /// 課題の写しを作業フォルダの config/docs/ に書き、毎回渡るルールの「仕様」に載せる
    pub(crate) fn write_issue_docs(
        &self,
        unit_id: &str,
        files: &[(String, String)],
    ) -> Result<Value> {
        let (slug, root): (String, String) = self.db.with(|c| {
            c.query_row(
                "SELECT slug, canonical_path FROM workspace_units WHERE id=?1 AND removed_at IS NULL",
                [unit_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| AppError::not_found(tr!("作業フォルダが見つかりません", "Working folder not found")))
        })?;
        if files.is_empty() {
            return Ok(json!({ "copied": [], "warnings": [] }));
        }
        let root = PathBuf::from(root);
        let docs_dir = root.join("config").join("docs");
        std::fs::create_dir_all(&docs_dir)?;
        let mut copied = vec![];
        let mut warnings = vec![];
        for (name, body) in files {
            // 共有する作業フォルダ（DEC-20261127-second-task-same-branch）に同じ課題の写しがあれば、増やさない
            if docs_dir.join(name).exists() {
                continue;
            }
            let dest = super::workdocs::unique_name(&docs_dir, name);
            match crate::adapters::filesystem::atomic_write(
                &dest,
                body.as_bytes(),
                &crate::adapters::filesystem::Expected::Absent,
            ) {
                Ok(_) => copied.push(format!(
                    "config/docs/{}",
                    dest.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                )),
                Err(e) => warnings.push(trf!(
                    "{name} を書けませんでした: {e:?}",
                    "Couldn't write {name}: {e:?}"
                )),
            }
        }
        if !copied.is_empty() {
            let rule = root.join(format!("config/.cursor/rules/workspace/{slug}.mdc"));
            if let Err(e) = super::workdocs::add_docs_to_rule(&rule, &copied) {
                warnings.push(trf!(
                    "ルールに資料を載せられませんでした（config/docs/ には書き込み済み）: {e}",
                    "Couldn't list the documents in the rule (already written to config/docs/): {e}"
                ));
            }
        }
        Ok(json!({ "copied": copied, "warnings": warnings }))
    }
}
