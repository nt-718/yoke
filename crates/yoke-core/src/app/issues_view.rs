//! 課題をyoke内で読む（DEC-20261127-issues-in-app）。プロジェクトのGitHubリポジトリ（gh）と、設定したBacklogのプロジェクトの
//! 課題・PRの一覧と詳細。取得だけで課題の更新はしない。本文はDBに保存せず、表示のたびに取得する。
//! 「この課題で作業を始める」は「新しい作業」（DEC-20261127-start-from-issue）へ参照を渡すだけ。

use super::Core;
use crate::adapters::{issues, probe};
use crate::domain::issue_ref;
use crate::error::{AppError, ErrorCode, Result};
use serde_json::{Value, json};
use std::time::Duration;
use yoke_i18n::{tr, trf};

const LIST_TIMEOUT: Duration = Duration::from_secs(20);

impl Core {
    /// プロジェクトのGitHubリポジトリ（originがGitHubのもの）
    pub(crate) fn project_github_slugs(&self, project_id: &str) -> Result<Vec<String>> {
        let g = self.git.as_ref();
        let mut slugs: Vec<String> = self
            .project_repo_rows(project_id)?
            .iter()
            .filter_map(|r| {
                g.and_then(|g| g.origin_url(&r.path))
                    .and_then(|u| crate::domain::workspace_unit::github_slug(&u))
            })
            .collect();
        slugs.sort();
        slugs.dedup();
        Ok(slugs)
    }

    /// プロジェクトに設定したBacklogのプロジェクトキー（設定 `issueBacklogProjects`）
    fn project_backlog_keys(&self, project_id: &str) -> Vec<String> {
        self.setting("issueBacklogProjects")
            .and_then(|v| v.get(project_id).cloned())
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .filter(|k| issues::valid_backlog_project_key(k))
            .collect()
    }

    /// 課題の取得元（値そのもの・APIキーは返さない）
    pub fn issue_sources(&self, project_id: &str) -> Result<Value> {
        let gh = self.gh_path();
        let space = self.backlog_space();
        let key = self.env_or_shell("BACKLOG_API_KEY");
        Ok(json!({
            "demo": self.mode == super::Mode::Demo,
            "github": {
                "available": gh.is_some(), "repos": self.project_github_slugs(project_id)?,
                "reason": if gh.is_none() { Some(tr!("gh が見つかりません（https://cli.github.com/ から導入し、gh auth login で認証してください）", "gh was not found (install it from https://cli.github.com/ and run gh auth login)")) } else { None },
            },
            "backlog": {
                "space": space.as_ref().map(|s| s.0.clone()), "keyAvailable": key.is_some(),
                "projects": self.project_backlog_keys(project_id),
            },
        }))
    }

    /// プロジェクトのBacklogのプロジェクトキーを保存する
    pub fn issue_set_backlog_projects(&self, project_id: &str, keys: &[String]) -> Result<Value> {
        let mut map = self
            .setting("issueBacklogProjects")
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        let keys: Vec<String> = keys
            .iter()
            .map(|k| k.trim().to_ascii_uppercase())
            .filter(|k| !k.is_empty())
            .collect();
        if map.len() > 500 && !map.contains_key(project_id) {
            return Err(AppError::validation(tr!(
                "設定できるプロジェクトの数を超えました",
                "Too many projects set"
            )));
        }
        map.insert(project_id.to_string(), json!(keys));
        self.update_settings(&json!({ "issueBacklogProjects": map }))?;
        self.issue_sources(project_id)
    }

    fn backlog_id(&self, host: &str, api_key: &str, what: &str) -> Result<u64> {
        let cache_key = format!("{host}|{what}");
        if let Some(id) = self.backlog_ids.lock().get(&cache_key) {
            return Ok(*id);
        }
        let path = if what == "@me" {
            "users/myself".to_string()
        } else {
            format!("projects/{what}")
        };
        let v = issues::backlog_get(host, &path, api_key, LIST_TIMEOUT).map_err(|e| {
            if what != "@me" && e == issues::backlog_not_found() {
                AppError::not_found(trf!(
                    "Backlogのプロジェクト {what} が見つかりません",
                    "Backlog project {what} was not found"
                ))
            } else {
                AppError::process(e)
            }
        })?;
        let id = v.get("id").and_then(Value::as_u64).ok_or_else(|| {
            AppError::process(tr!(
                "Backlogの応答を読めませんでした",
                "Couldn't read Backlog's response"
            ))
        })?;
        self.backlog_ids.lock().insert(cache_key, id);
        Ok(id)
    }

    /// 課題・PRの一覧。req: source（github/backlog）、repo（owner/name）・pr（GitHub）、project（Backlogのキー）、
    /// state（open/closed/all）、mine（自分の担当）、query（検索語）
    pub fn issue_list(&self, project_id: &str, req: &Value) -> Result<Value> {
        if self.mode == super::Mode::Demo {
            return Err(AppError::unsupported(tr!(
                "デモモードでは課題を取得しません",
                "Issues aren't fetched in demo mode"
            )));
        }
        let get = |k: &str| {
            req.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let state = get("state");
        let mine = req.get("mine").and_then(Value::as_bool).unwrap_or(false);
        let query = get("query");
        if query.chars().count() > 200 || query.contains('\n') {
            return Err(AppError::validation(tr!(
                "検索語は1行（200文字以内）にしてください",
                "The search text must be one line (up to 200 characters)"
            )));
        }
        let items: Vec<issues::IssueItem> = match get("source").as_str() {
            "github" => {
                let slug = get("repo");
                if !self.project_github_slugs(project_id)?.contains(&slug) {
                    return Err(AppError::not_found(tr!(
                        "このリポジトリはプロジェクトにありません",
                        "This repository is not in the project"
                    )));
                }
                let gh = self.gh_path().ok_or_else(|| AppError::unsupported(tr!("gh が見つかりません（https://cli.github.com/ から導入し、gh auth login で認証してください）", "gh was not found (install it from https://cli.github.com/ and run gh auth login)")))?;
                let path_env = probe::launch_path(&gh, &self.extra_path_dirs());
                let pr = req.get("pr").and_then(Value::as_bool).unwrap_or(false);
                issues::list_github(
                    &gh,
                    &path_env,
                    &slug,
                    pr,
                    &state,
                    mine,
                    &query,
                    LIST_TIMEOUT,
                )
                .map_err(AppError::process)?
            }
            "backlog" => {
                let key = get("project");
                if !self.project_backlog_keys(project_id).contains(&key) {
                    return Err(AppError::not_found(tr!(
                        "このBacklogのプロジェクトはプロジェクトに設定されていません",
                        "This Backlog project isn't set for the project"
                    )));
                }
                let host = self.backlog_space().map(|s| s.0).ok_or_else(|| {
                    AppError::validation(tr!("Backlogのスペースが分かりません。設定 → 表示・通知・連携 でスペースを指定してください", "The Backlog space is unknown. Set it in Settings → General"))
                })?;
                let (api_key, _) = self.env_or_shell("BACKLOG_API_KEY").ok_or_else(|| {
                    AppError::new(ErrorCode::AuthRequired, tr!("BacklogのAPIキー（BACKLOG_API_KEY）がありません。「シェルの設定から読み込む」を押すか、環境変数付きでyokeを起動してください", "There's no Backlog API key (BACKLOG_API_KEY). Press Load, or start yoke with the environment variable"))
                })?;
                let pid = self.backlog_id(&host, &api_key, &key)?;
                let mut q = format!("issues?projectId[]={pid}&count=100&sort=updated&order=desc");
                if state == "closed" {
                    q.push_str(&format!("&statusId[]={}", issues::BACKLOG_DONE));
                }
                if mine {
                    let me = self.backlog_id(&host, &api_key, "@me")?;
                    q.push_str(&format!("&assigneeId[]={me}"));
                }
                if !query.is_empty() {
                    q.push_str(&format!("&keyword={}", issues::pct(&query)));
                }
                let v = issues::backlog_get(&host, &q, &api_key, LIST_TIMEOUT)
                    .map_err(AppError::process)?;
                let mut items = issues::parse_backlog_list(&v, &host);
                if state.is_empty() || state == "open" {
                    // 完了以外（状態はプロジェクトごとに追加できるので、名前の「完了」と既定のIDで除く）
                    let done_keys: Vec<String> = v
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter(|x| {
                                    let st = x.get("status");
                                    st.and_then(|s| s.get("id")).and_then(Value::as_u64)
                                        == Some(issues::BACKLOG_DONE)
                                        || st.and_then(|s| s.get("name")).and_then(Value::as_str)
                                            == Some(tr!("完了", "Done"))
                                })
                                .filter_map(|x| {
                                    x.get("issueKey")
                                        .and_then(Value::as_str)
                                        .map(str::to_string)
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    items.retain(|i| !done_keys.contains(&i.key));
                }
                items.truncate(50);
                items
            }
            _ => {
                return Err(AppError::validation(tr!(
                    "取得元は github か backlog を指定してください",
                    "The source must be github or backlog"
                )));
            }
        };
        let related = self.issue_related(
            project_id,
            &items
                .iter()
                .map(|i| (i.key.clone(), i.url.clone()))
                .collect::<Vec<_>>(),
        )?;
        Ok(json!({ "items": items, "related": related }))
    }

    /// 課題の詳細（本文・コメント）と、関連するタスク・作業フォルダ
    pub fn issue_get(&self, project_id: &str, key: &str) -> Result<Value> {
        if self.mode == super::Mode::Demo {
            return Err(AppError::unsupported(tr!(
                "デモモードでは課題を取得しません",
                "Issues aren't fetched in demo mode"
            )));
        }
        let (refs, unknown) = issue_ref::parse_refs(key);
        let r = match (refs.as_slice(), unknown.is_empty()) {
            ([one], true) => one.clone(),
            _ => {
                return Err(AppError::validation(tr!(
                    "課題の指定が不正です",
                    "Invalid issue"
                )));
            }
        };
        let doc = self.fetch_issue(&r, Some(project_id))?;
        let related = self.issue_related(project_id, &[(doc.key.clone(), doc.url.clone())])?;
        Ok(
            json!({ "issue": doc, "related": related.get(&doc.key).cloned().unwrap_or(json!({ "tasks": [], "units": [] })) }),
        )
    }

    /// 課題ごとの関連：タスク名・依頼文に課題のキーかURLを含むタスク、TASK.mdの課題キーに含む作業フォルダ
    fn issue_related(&self, project_id: &str, keys: &[(String, String)]) -> Result<Value> {
        let tasks: Vec<(String, String, String, String)> = self.db.with(|c| {
            let mut st = c.prepare("SELECT id, title, objective, status FROM tasks WHERE project_id=?1 ORDER BY updated_at DESC LIMIT 500")?;
            let v = st
                .query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?.unwrap_or_default(), r.get(3)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let units: Vec<(String, String, Vec<String>)> = self
            .unit_list(project_id)
            .ok()
            .and_then(|v| v["units"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|u| {
                let path = u["path"].as_str()?;
                let meta =
                    std::fs::read_to_string(std::path::Path::new(path).join("config/theme.json"))
                        .ok()
                        .and_then(|t| crate::domain::workspace_unit::parse_theme_json(&t))?;
                Some((
                    u["id"].as_str()?.to_string(),
                    u["slug"].as_str()?.to_string(),
                    meta.issues,
                ))
            })
            .collect();
        let mut out = serde_json::Map::new();
        for (key, url) in keys {
            let hit =
                |t: &str| t.contains(key.as_str()) || (!url.is_empty() && t.contains(url.as_str()));
            let ts: Vec<Value> = tasks
                .iter()
                .filter(|(_, title, obj, _)| hit(title) || hit(obj))
                .take(10)
                .map(|(id, title, _, status)| json!({ "id": id, "title": title, "status": status }))
                .collect();
            let us: Vec<Value> = units
                .iter()
                .filter(|(_, _, iss)| iss.iter().any(|i| i == key))
                .map(|(id, slug, _)| json!({ "id": id, "slug": slug }))
                .collect();
            if !ts.is_empty() || !us.is_empty() {
                out.insert(key.clone(), json!({ "tasks": ts, "units": us }));
            }
        }
        Ok(Value::Object(out))
    }
}
