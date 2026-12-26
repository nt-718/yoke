//! 課題の取得（DEC-20261127-start-from-issue）。GitHubはユーザーが導入・認証した gh CLI、Backlogは API v2 を /usr/bin/curl で読む。
//! どちらも引数配列で起動し、シェルを介さない。BacklogのAPIキーは引数に出さず、curlの設定としてstdinで渡す。
//! 取得するだけで、課題の更新はしない。

use super::probe::{InputRun, run_with_input};
use crate::domain::issue_ref::{
    IssueComment, IssueDoc, valid_backlog_host, valid_backlog_key, valid_gh_name,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use yoke_i18n::{tr, trf};

const CURL: &str = "/usr/bin/curl";
const GH_FIELDS: &str = "number,title,body,state,labels,assignees,author,createdAt,url,comments";

/// gh の場所（既知の導入位置＋PATH）
pub fn find_gh(path_env: &str) -> Option<PathBuf> {
    std::env::split_paths(path_env)
        .map(|d| d.join("gh"))
        .find(|p| super::probe::is_executable(p))
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

/// `gh issue view --json …`（または `gh pr view`）の出力を課題にする
pub fn parse_gh_json(v: &Value, owner: &str, repo: &str, kind: &str) -> IssueDoc {
    let number = v.get("number").and_then(Value::as_u64).unwrap_or(0);
    let names = |k: &str, field: &str| -> Vec<String> {
        v.get(k)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| s(x, field)).collect())
            .unwrap_or_default()
    };
    let comments = v
        .get("comments")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|c| IssueComment {
                    author: c.get("author").and_then(|a| s(a, "login")),
                    at: s(c, "createdAt"),
                    body: s(c, "body").unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    IssueDoc {
        source: "github".into(),
        key: format!("{owner}/{repo}#{number}"),
        title: s(v, "title").unwrap_or_default(),
        url: s(v, "url")
            .unwrap_or_else(|| format!("https://github.com/{owner}/{repo}/issues/{number}")),
        state: s(v, "state"),
        kind: Some(kind.into()),
        labels: names("labels", "name"),
        assignees: names("assignees", "login"),
        author: v.get("author").and_then(|a| s(a, "login")),
        created_at: s(v, "createdAt"),
        due: None,
        body: s(v, "body").unwrap_or_default(),
        comments,
        repo_slug: Some(format!("{owner}/{repo}").to_ascii_lowercase()),
        backlog_key: None,
    }
}

/// GitHubのissue（見つからなければ同じ番号のPR）を読む
pub fn fetch_github(
    gh: &Path,
    path_env: &str,
    owner: &str,
    repo: &str,
    number: u64,
    timeout: Duration,
) -> Result<IssueDoc, String> {
    if !valid_gh_name(owner) || !valid_gh_name(repo) {
        return Err(tr!("リポジトリ名が不正です", "Invalid repository name").into());
    }
    let slug = format!("{owner}/{repo}");
    let env = vec![
        ("PATH".to_string(), path_env.to_string()),
        ("GH_PROMPT_DISABLED".to_string(), "1".to_string()),
        ("GH_NO_UPDATE_NOTIFIER".to_string(), "1".to_string()),
        ("GH_PAGER".to_string(), "cat".to_string()),
    ];
    let mut last_err = String::new();
    for (sub, kind) in [("issue", "issue"), ("pr", "pull request")] {
        let args: Vec<String> = [
            sub,
            "view",
            &number.to_string(),
            "--repo",
            &slug,
            "--json",
            GH_FIELDS,
        ]
        .iter()
        .map(|a| a.to_string())
        .collect();
        let out = run_with_input(&InputRun {
            exe: gh,
            args: &args,
            stdin: b"",
            cwd: None,
            env: &env,
            env_remove: &["GH_HOST"],
            timeout,
            cancel: None,
            max_stdout: 8 * 1024 * 1024,
        })
        .map_err(|e| trf!("gh を実行できませんでした: {e}", "Couldn't run gh: {e}"))?;
        if out.timed_out {
            return Err(trf!(
                "{slug}#{number} の取得がタイムアウトしました",
                "Timed out fetching {slug}#{number}"
            ));
        }
        if out.status == Some(0) {
            let v: Value = serde_json::from_str(out.stdout.trim()).map_err(|_| {
                tr!("gh の出力を読めませんでした", "Couldn't read gh's output").to_string()
            })?;
            return Ok(parse_gh_json(&v, owner, repo, kind));
        }
        last_err = out.stderr.lines().next().unwrap_or("").trim().to_string();
        if last_err.contains("auth login") || last_err.contains("not logged") {
            return Err(tr!(
                "gh が未認証です。ターミナルで `gh auth login` を実行してください",
                "gh is not authenticated. Run `gh auth login` in a terminal"
            )
            .into());
        }
    }
    Err(trf!(
        "{slug}#{number} を取得できませんでした（{}）",
        "Couldn't fetch {slug}#{number} ({})",
        crate::util::truncate(&last_err, 200)
    ))
}

/// BacklogのAPIキーに使える文字（curlの設定に引用符なしで安全に書ける範囲）
pub fn valid_api_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 200
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// curlの設定（stdinで渡す）。URLにAPIキーを含むためプロセス一覧や引数に出さない
pub fn curl_config(url: &str) -> String {
    format!("url = \"{url}\"\n")
}

fn curl_json(url: &str, timeout: Duration) -> Result<Value, String> {
    // -q は最初に置く（~/.curlrc を読まない）。プロキシの環境変数はユーザーの設定として引き継ぐ
    let args: Vec<String> = [
        "-q",
        "-sS",
        "--fail",
        "--proto",
        "=https",
        "--max-time",
        &timeout.as_secs().max(1).to_string(),
        "-H",
        "Accept: application/json",
        "--config",
        "-",
    ]
    .iter()
    .map(|a| a.to_string())
    .collect();
    let out = run_with_input(&InputRun {
        exe: Path::new(CURL),
        args: &args,
        stdin: curl_config(url).as_bytes(),
        cwd: None,
        env: &[],
        env_remove: &[],
        timeout: timeout + Duration::from_secs(5),
        cancel: None,
        max_stdout: 8 * 1024 * 1024,
    })
    .map_err(|e| trf!("curl を実行できませんでした: {e}", "Couldn't run curl: {e}"))?;
    if out.status == Some(0) {
        return serde_json::from_str(out.stdout.trim()).map_err(|_| {
            tr!(
                "Backlogの応答を読めませんでした",
                "Couldn't read Backlog's response"
            )
            .to_string()
        });
    }
    let err = out.stderr;
    Err(if err.contains("401") || err.contains("403") {
        tr!(
            "Backlogの認証に失敗しました（APIキーとスペースを確認してください）",
            "Backlog authentication failed (check the API key and space)"
        )
        .into()
    } else if err.contains("404") {
        backlog_not_found().into()
    } else if out.timed_out || out.status == Some(28) {
        tr!("Backlogから応答がありません", "No response from Backlog").into()
    } else if matches!(out.status, Some(6) | Some(7)) {
        tr!("Backlogに接続できません", "Can't connect to Backlog").into()
    } else {
        trf!(
            "Backlogから取得できませんでした（{}）",
            "Couldn't fetch from Backlog ({})",
            crate::util::truncate(err.lines().next().unwrap_or("").trim(), 120)
        )
    })
}

/// Backlogの課題とコメントの応答を課題にする
pub fn parse_backlog(issue: &Value, comments: &Value, host: &str) -> IssueDoc {
    let name = |k: &str| issue.get(k).and_then(|o| s(o, "name"));
    let key = s(issue, "issueKey").unwrap_or_default();
    let mut cs: Vec<IssueComment> = comments
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| IssueComment {
                    author: c.get("createdUser").and_then(|u| s(u, "name")),
                    at: s(c, "created"),
                    body: s(c, "content").unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    // 新しい順で取得するので古い順へ戻す
    cs.reverse();
    IssueDoc {
        source: "backlog".into(),
        key: key.clone(),
        title: s(issue, "summary").unwrap_or_default(),
        url: format!("https://{host}/view/{key}"),
        state: name("status"),
        kind: name("issueType"),
        labels: [name("priority").map(|p| trf!("優先度:{p}", "priority:{p}"))]
            .into_iter()
            .flatten()
            .chain(
                issue
                    .get("category")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|c| s(c, "name")).collect::<Vec<_>>())
                    .unwrap_or_default(),
            )
            .collect(),
        assignees: name("assignee").into_iter().collect(),
        author: name("createdUser"),
        created_at: s(issue, "created"),
        due: s(issue, "dueDate").map(|d| d.chars().take(10).collect()),
        body: s(issue, "description").unwrap_or_default(),
        comments: cs,
        repo_slug: None,
        backlog_key: (!key.is_empty()).then_some(key),
    }
}

pub fn fetch_backlog(
    host: &str,
    key: &str,
    api_key: &str,
    timeout: Duration,
) -> Result<IssueDoc, String> {
    if !valid_backlog_host(host) {
        return Err(tr!(
            "Backlogのスペースが不正です（例: example.backlog.jp）",
            "Invalid Backlog space (e.g. example.backlog.jp)"
        )
        .into());
    }
    if !valid_backlog_key(key) {
        return Err(trf!(
            "課題キー「{key}」が不正です",
            "Invalid issue key “{key}”"
        ));
    }
    if !valid_api_key(api_key) {
        return Err(tr!(
            "BacklogのAPIキーの形式が不正です",
            "Invalid Backlog API key format"
        )
        .into());
    }
    let base = format!("https://{host}/api/v2/issues/{key}");
    let issue = curl_json(&format!("{base}?apiKey={api_key}"), timeout)
        .map_err(|e| format!("{key}: {e}"))?;
    let comments = curl_json(
        &format!("{base}/comments?apiKey={api_key}&order=desc&count=30"),
        timeout,
    )
    .unwrap_or(Value::Array(vec![]));
    Ok(parse_backlog(&issue, &comments, host))
}

// ---- 一覧（DEC-20261127-issues-in-app：課題をyoke内で読む。取得だけで更新はしない） ----

/// 一覧の1件（GitHub・Backlog共通。rendererへそのまま渡す）
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct IssueItem {
    pub source: String,
    /// 詳細の取得・作業を始めるときの参照（owner/repo#12、PROJ-12）
    pub key: String,
    pub title: String,
    pub url: String,
    pub state: Option<String>,
    /// issue / pull request / Backlogの種別
    pub kind: Option<String>,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub author: Option<String>,
    pub updated_at: Option<String>,
    pub due: Option<String>,
    pub draft: bool,
    /// PRのブランチ（作業を始めるときの候補）
    pub branch: Option<String>,
}

const GH_LIST_FIELDS: &str = "number,title,state,labels,assignees,author,updatedAt,url";

/// `gh issue list`／`gh pr list` の出力
pub fn parse_gh_list(v: &Value, slug: &str, kind: &str) -> Vec<IssueItem> {
    let names = |x: &Value, k: &str, field: &str| -> Vec<String> {
        x.get(k)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|y| s(y, field)).collect())
            .unwrap_or_default()
    };
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let n = x.get("number").and_then(Value::as_u64)?;
                    Some(IssueItem {
                        source: "github".into(),
                        key: format!("{slug}#{n}"),
                        title: s(x, "title").unwrap_or_default(),
                        url: s(x, "url")
                            .unwrap_or_else(|| format!("https://github.com/{slug}/issues/{n}")),
                        state: s(x, "state"),
                        kind: Some(kind.into()),
                        labels: names(x, "labels", "name"),
                        assignees: names(x, "assignees", "login"),
                        author: x.get("author").and_then(|a| s(a, "login")),
                        updated_at: s(x, "updatedAt"),
                        due: None,
                        draft: x.get("isDraft").and_then(Value::as_bool).unwrap_or(false),
                        branch: s(x, "headRefName"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// GitHubのissue／PRの一覧。state: open/closed/all、mine: 自分の担当、query: 検索語（ghの検索構文。1つの引数として渡す）
#[allow(clippy::too_many_arguments)]
pub fn list_github(
    gh: &Path,
    path_env: &str,
    slug: &str,
    pr: bool,
    state: &str,
    mine: bool,
    query: &str,
    timeout: Duration,
) -> Result<Vec<IssueItem>, String> {
    let (owner, name) = slug.split_once('/').unwrap_or(("", ""));
    if !valid_gh_name(owner) || !valid_gh_name(name) {
        return Err(tr!("リポジトリ名が不正です", "Invalid repository name").into());
    }
    let state = match state {
        "closed" | "all" => state,
        _ => "open",
    };
    let fields = if pr {
        format!("{GH_LIST_FIELDS},isDraft,headRefName")
    } else {
        GH_LIST_FIELDS.to_string()
    };
    let mut args: Vec<String> = [
        if pr { "pr" } else { "issue" },
        "list",
        "--repo",
        slug,
        "--state",
        state,
        "--limit",
        "50",
        "--json",
        &fields,
    ]
    .iter()
    .map(|a| a.to_string())
    .collect();
    if mine {
        args.extend(["--assignee".into(), "@me".into()]);
    }
    let q = query.trim();
    if !q.is_empty() {
        if q.len() > 200 || q.contains('\n') {
            return Err(tr!(
                "検索語は1行（200文字以内）にしてください",
                "The search text must be one line (up to 200 characters)"
            )
            .into());
        }
        args.extend(["--search".into(), q.to_string()]);
    }
    let env = vec![
        ("PATH".to_string(), path_env.to_string()),
        ("GH_PROMPT_DISABLED".to_string(), "1".to_string()),
        ("GH_NO_UPDATE_NOTIFIER".to_string(), "1".to_string()),
        ("GH_PAGER".to_string(), "cat".to_string()),
    ];
    let out = run_with_input(&InputRun {
        exe: gh,
        args: &args,
        stdin: b"",
        cwd: None,
        env: &env,
        env_remove: &["GH_HOST"],
        timeout,
        cancel: None,
        max_stdout: 8 * 1024 * 1024,
    })
    .map_err(|e| trf!("gh を実行できませんでした: {e}", "Couldn't run gh: {e}"))?;
    if out.timed_out {
        return Err(trf!(
            "{slug} の一覧の取得がタイムアウトしました",
            "Timed out fetching the list for {slug}"
        ));
    }
    if out.status != Some(0) {
        let e = out.stderr.lines().next().unwrap_or("").trim().to_string();
        if e.contains("auth login") || e.contains("not logged") {
            return Err(tr!(
                "gh が未認証です。ターミナルで `gh auth login` を実行してください",
                "gh is not authenticated. Run `gh auth login` in a terminal"
            )
            .into());
        }
        return Err(trf!(
            "{slug} の一覧を取得できませんでした（{}）",
            "Couldn't fetch the list for {slug} ({})",
            crate::util::truncate(&e, 200)
        ));
    }
    let v: Value = serde_json::from_str(out.stdout.trim())
        .map_err(|_| tr!("gh の出力を読めませんでした", "Couldn't read gh's output").to_string())?;
    Ok(parse_gh_list(
        &v,
        slug,
        if pr { "pull request" } else { "issue" },
    ))
}

const GH_SEARCH_FIELDS: &str = "number,title,url,repository,author,isDraft";

/// `gh search prs --json …` の出力。下書きと、リポジトリ名が読めないものは除く（DEC-20261208-scheduled-tasks-and-pr-checks）
pub fn parse_gh_search(v: &Value) -> Vec<crate::domain::automation::WatchItem> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter(|x| !x.get("isDraft").and_then(Value::as_bool).unwrap_or(false))
                .filter_map(|x| {
                    let n = x.get("number").and_then(Value::as_u64)?;
                    let slug = x.get("repository").and_then(|r| s(r, "nameWithOwner"))?;
                    let (o, r) = slug.split_once('/')?;
                    if !valid_gh_name(o) || !valid_gh_name(r) {
                        return None;
                    }
                    Some(crate::domain::automation::WatchItem {
                        key: format!("{}#{n}", slug.to_ascii_lowercase()),
                        url: s(x, "url")
                            .filter(|u| u.starts_with("https://"))
                            .unwrap_or_else(|| format!("https://github.com/{slug}/pull/{n}")),
                        title: s(x, "title").unwrap_or_default(),
                        author: x.get("author").and_then(|a| s(a, "login")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 自分にレビュー依頼が来ている、開いた PR（`gh search prs --review-requested=@me`）。
/// repos が空ならすべてのリポジトリ。取得するだけで、PR には何も書かない。
pub fn search_review_requested(
    gh: &Path,
    path_env: &str,
    repos: &[String],
    timeout: Duration,
) -> Result<Vec<crate::domain::automation::WatchItem>, String> {
    let mut args: Vec<String> = [
        "search",
        "prs",
        "--review-requested",
        "@me",
        "--state",
        "open",
        "--limit",
        "100",
        "--json",
        GH_SEARCH_FIELDS,
    ]
    .iter()
    .map(|a| a.to_string())
    .collect();
    for r in repos {
        let (o, n) = r.split_once('/').unwrap_or(("", ""));
        if !valid_gh_name(o) || !valid_gh_name(n) {
            return Err(tr!("リポジトリ名が不正です", "Invalid repository name").into());
        }
        args.extend(["--repo".into(), r.clone()]);
    }
    let env = vec![
        ("PATH".to_string(), path_env.to_string()),
        ("GH_PROMPT_DISABLED".to_string(), "1".to_string()),
        ("GH_NO_UPDATE_NOTIFIER".to_string(), "1".to_string()),
        ("GH_PAGER".to_string(), "cat".to_string()),
    ];
    let out = run_with_input(&InputRun {
        exe: gh,
        args: &args,
        stdin: b"",
        cwd: None,
        env: &env,
        env_remove: &["GH_HOST"],
        timeout,
        cancel: None,
        max_stdout: 8 * 1024 * 1024,
    })
    .map_err(|e| trf!("gh を実行できませんでした: {e}", "Couldn't run gh: {e}"))?;
    if out.timed_out {
        return Err(tr!(
            "レビュー依頼の確認がタイムアウトしました",
            "Timed out checking review requests"
        )
        .into());
    }
    if out.status != Some(0) {
        let e = out.stderr.lines().next().unwrap_or("").trim().to_string();
        if e.contains("auth login") || e.contains("not logged") {
            return Err(tr!(
                "gh が未認証です。ターミナルで `gh auth login` を実行してください",
                "gh is not authenticated. Run `gh auth login` in a terminal"
            )
            .into());
        }
        return Err(trf!(
            "レビュー依頼を確認できませんでした（{}）",
            "Couldn't check review requests ({})",
            crate::util::truncate(&e, 200)
        ));
    }
    let v: Value = serde_json::from_str(out.stdout.trim())
        .map_err(|_| tr!("gh の出力を読めませんでした", "Couldn't read gh's output").to_string())?;
    Ok(parse_gh_search(&v))
}

/// URLのクエリの値（英数字と -_.~ 以外をパーセント符号化）
pub fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Backlogの完了の状態（既定の状態ID）
pub const BACKLOG_DONE: u64 = 4;

/// Backlogの課題一覧の応答
pub fn parse_backlog_list(v: &Value, host: &str) -> Vec<IssueItem> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let key = s(x, "issueKey")?;
                    let name = |k: &str| x.get(k).and_then(|o| s(o, "name"));
                    Some(IssueItem {
                        source: "backlog".into(),
                        url: format!("https://{host}/view/{key}"),
                        key,
                        title: s(x, "summary").unwrap_or_default(),
                        state: name("status"),
                        kind: name("issueType"),
                        labels: name("priority")
                            .map(|p| vec![trf!("優先度:{p}", "priority:{p}")])
                            .unwrap_or_default(),
                        assignees: name("assignee").into_iter().collect(),
                        author: name("createdUser"),
                        updated_at: s(x, "updated"),
                        due: s(x, "dueDate").map(|d| d.chars().take(10).collect()),
                        draft: false,
                        branch: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Backlog APIのGET（パスとクエリはyokeが組み立てたもの。APIキーはcurlの設定としてstdinで渡す）
/// 対象がないときのエラー（HTTP 404）
pub fn backlog_not_found() -> &'static str {
    tr!(
        "課題が見つかりません（キーとスペースを確認してください）",
        "Issue not found (check the key and space)"
    )
}

pub fn backlog_get(
    host: &str,
    path_query: &str,
    api_key: &str,
    timeout: Duration,
) -> Result<Value, String> {
    if !valid_backlog_host(host) {
        return Err(tr!(
            "Backlogのスペースが不正です（例: example.backlog.jp）",
            "Invalid Backlog space (e.g. example.backlog.jp)"
        )
        .into());
    }
    if !valid_api_key(api_key) {
        return Err(tr!(
            "BacklogのAPIキーの形式が不正です",
            "Invalid Backlog API key format"
        )
        .into());
    }
    let sep = if path_query.contains('?') { '&' } else { '?' };
    curl_json(
        &format!("https://{host}/api/v2/{path_query}{sep}apiKey={api_key}"),
        timeout,
    )
}

/// Backlogのプロジェクトキーとして使える形（英大文字で始まり、英大文字・数字・_）
pub fn valid_backlog_project_key(k: &str) -> bool {
    let mut c = k.chars();
    k.len() <= 40
        && c.next().is_some_and(|x| x.is_ascii_uppercase())
        && c.all(|x| x.is_ascii_uppercase() || x.is_ascii_digit() || x == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_gh_issue_json() {
        let v = json!({ "number": 12, "title": "ログインできない", "body": "手順", "state": "OPEN",
            "labels": [{ "name": "bug" }], "assignees": [{ "login": "alice" }], "author": { "login": "bob" },
            "url": "https://github.com/Acme/Web/issues/12", "createdAt": "2026-11-01T00:00:00Z",
            "comments": [{ "author": { "login": "carol" }, "body": "再現", "createdAt": "2026-11-02T00:00:00Z" }] });
        let d = parse_gh_json(&v, "Acme", "Web", "issue");
        assert_eq!(d.key, "Acme/Web#12");
        assert_eq!(d.repo_slug.as_deref(), Some("acme/web"));
        assert_eq!(d.labels, vec!["bug"]);
        assert_eq!(d.assignees, vec!["alice"]);
        assert_eq!(d.comments[0].author.as_deref(), Some("carol"));
        assert_eq!(d.backlog_key, None);
    }

    #[test]
    fn parses_backlog_json_and_reorders_comments() {
        let issue = json!({ "issueKey": "WEB-3", "summary": "CSV出力", "description": "詳細", "status": { "name": "処理中" },
            "issueType": { "name": "タスク" }, "priority": { "name": "高" }, "assignee": null, "createdUser": { "name": "山田" },
            "category": [{ "name": "管理画面" }], "dueDate": "2026-12-01T00:00:00Z" });
        let comments = json!([{ "content": "新", "createdUser": { "name": "B" } }, { "content": null }, { "content": "古", "createdUser": { "name": "A" } }]);
        let d = parse_backlog(&issue, &comments, "acme.backlog.jp");
        assert_eq!(d.url, "https://acme.backlog.jp/view/WEB-3");
        assert_eq!(d.labels, vec!["優先度:高", "管理画面"]);
        assert!(d.assignees.is_empty());
        assert_eq!(d.due.as_deref(), Some("2026-12-01"));
        assert_eq!(d.comments.first().unwrap().body, "古");
        assert_eq!(d.backlog_key.as_deref(), Some("WEB-3"));
    }

    #[test]
    fn parses_issue_lists() {
        let v = json!([
            { "number": 3, "title": "PR", "state": "OPEN", "labels": [{ "name": "bug" }], "assignees": [{ "login": "me" }], "author": { "login": "a" }, "updatedAt": "2026-11-27T00:00:00Z", "url": "https://github.com/o/r/pull/3", "isDraft": true, "headRefName": "fix/x" },
            { "title": "番号なしは読み飛ばす" }
        ]);
        let items = parse_gh_list(&v, "o/r", "pull request");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].key, "o/r#3");
        assert!(items[0].draft);
        assert_eq!(items[0].branch.as_deref(), Some("fix/x"));
        assert_eq!(items[0].labels, vec!["bug"]);
        let b = json!([{ "issueKey": "CC-12", "summary": "直す", "status": { "id": 2, "name": "処理中" }, "issueType": { "name": "バグ" }, "priority": { "name": "高" }, "assignee": { "name": "山田" }, "updated": "2026-11-27T01:00:00Z", "dueDate": "2026-12-01T00:00:00Z" }]);
        let items = parse_backlog_list(&b, "x.backlog.jp");
        assert_eq!(items[0].url, "https://x.backlog.jp/view/CC-12");
        assert_eq!(items[0].due.as_deref(), Some("2026-12-01"));
        assert_eq!(items[0].state.as_deref(), Some("処理中"));
        assert_eq!(pct("ログ in&a=b"), "%E3%83%AD%E3%82%B0%20in%26a%3Db");
        assert!(valid_backlog_project_key("CC_2"));
        for bad in ["", "cc", "C-C", "1C", &"A".repeat(41)] {
            assert!(!valid_backlog_project_key(bad), "{bad}");
        }
    }

    #[test]
    fn api_key_is_only_in_stdin_config() {
        assert!(valid_api_key("abcDEF123_-"));
        assert!(!valid_api_key("a\"b"));
        assert!(!valid_api_key("a\nurl = \"https://evil\""));
        assert_eq!(
            curl_config("https://a.backlog.jp/api/v2/issues/A-1?apiKey=k"),
            "url = \"https://a.backlog.jp/api/v2/issues/A-1?apiKey=k\"\n"
        );
        // 検証で弾く（ホスト・キー・APIキー）。通信はしない
        assert!(fetch_backlog("evil.com", "A-1", "k", Duration::from_secs(1)).is_err());
        assert!(fetch_backlog("a.backlog.jp", "a-1", "k", Duration::from_secs(1)).is_err());
        assert!(fetch_backlog("a.backlog.jp", "A-1", "k\"", Duration::from_secs(1)).is_err());
    }

    #[test]
    fn gh_search_skips_drafts_and_bad_repos() {
        let v: Value = serde_json::from_str(
            r#"[
              {"number":13,"title":"直す","url":"https://github.com/Acme/web/pull/13","repository":{"name":"web","nameWithOwner":"Acme/web"},"author":{"login":"b"},"isDraft":false},
              {"number":14,"title":"下書き","url":"https://github.com/acme/web/pull/14","repository":{"nameWithOwner":"acme/web"},"isDraft":true},
              {"number":15,"title":"x","url":"javascript:alert(1)","repository":{"nameWithOwner":"acme/w eb"}},
              {"number":16,"title":"y","url":"javascript:alert(1)","repository":{"nameWithOwner":"acme/api"}}
            ]"#,
        )
        .unwrap();
        let items = parse_gh_search(&v);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].key, "acme/web#13");
        assert_eq!(items[0].author.as_deref(), Some("b"));
        assert_eq!(items[1].url, "https://github.com/acme/api/pull/16");
        assert!(
            search_review_requested(
                Path::new("/nonexistent/gh"),
                "",
                &["a b/c".into()],
                Duration::from_secs(1)
            )
            .is_err()
        );
    }
}
