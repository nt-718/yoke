//! Codexアダプタ。PTYで既存TUIを起動するほか、独立した読み取り専用app-serverで
//! アカウントの利用枠/履歴だけを取得する（PTYの会話を所有しない、別スレッドのusageを割り当てない）。
//! 許可するRPCは initialize / initialized / account/read / account/rateLimits/read / account/usage/read のみ。

use crate::util::{sha256_hex, truncate};
use serde::Serialize;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

pub const ALLOWED_METHODS: &[&str] = &[
    "initialize",
    "account/read",
    "account/rateLimits/read",
    "account/usage/read",
];

pub fn codex_home() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| super::probe::home().join(".codex"))
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RateWindow {
    pub limit_id: String,
    pub limit_name: Option<String>,
    /// primary / secondary
    pub slot: String,
    pub used_percent: Option<f64>,
    pub window_duration_mins: Option<i64>,
    /// UNIX秒
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexAccountInfo {
    /// chatgpt / apiKey / amazonBedrock / none / unknown
    pub kind: String,
    /// 識別用の不透明な値（メールアドレスのhash）。メール本体は保存しない。
    pub opaque_subject: Option<String>,
    pub display: String,
    pub plan_type: Option<String>,
    pub requires_openai_auth: Option<bool>,
    pub rate_limits: Vec<RateWindow>,
    pub rate_limits_error: Option<String>,
    /// (startDate, tokens)
    pub daily_usage: Vec<(String, i64)>,
    pub usage_error: Option<String>,
    pub server_version: Option<String>,
}

#[derive(Debug)]
pub enum RpcError {
    Spawn(String),
    Timeout(String),
    Disconnected,
    Remote { method: String, message: String },
    NotAllowed(String),
}

impl std::error::Error for RpcError {}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self {
            Self::Spawn(e) => {
                trf!(
                    "app-serverを起動できません: {e}",
                    "Can't start the app-server: {e}"
                )
            }
            Self::Timeout(m) => {
                trf!("{m}の応答がタイムアウトしました", "{m} timed out")
            }
            Self::Disconnected => tr!(
                "app-serverとの接続が切れました",
                "The connection to the app-server was lost"
            )
            .to_string(),
            Self::Remote { method, message } => {
                trf!(
                    "{method}が失敗しました: {message}",
                    "{method} failed: {message}"
                )
            }
            Self::NotAllowed(m) => {
                trf!("許可していないRPCです: {m}", "This RPC isn't allowed: {m}")
            }
        })
    }
}

struct Client {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    rx: mpsc::Receiver<Value>,
    next_id: i64,
}

impl Client {
    fn start(exe: &Path, path_env: &str) -> Result<Self, RpcError> {
        let mut child = Command::new(exe)
            .arg("app-server")
            .env("PATH", path_env)
            .env("NO_COLOR", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| RpcError::Spawn(e.to_string()))?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                if line.len() > 4 * 1024 * 1024 {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<Value>(&line)
                    && tx.send(v).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            rx,
            next_id: 1,
        })
    }

    fn send(&mut self, msg: &Value) -> Result<(), RpcError> {
        let mut line = serde_json::to_vec(msg).unwrap();
        line.push(b'\n');
        self.stdin
            .write_all(&line)
            .map_err(|_| RpcError::Disconnected)?;
        self.stdin.flush().map_err(|_| RpcError::Disconnected)
    }

    fn request(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, RpcError> {
        if !ALLOWED_METHODS.contains(&method) {
            return Err(RpcError::NotAllowed(method.into()));
        }
        let id = self.next_id;
        self.next_id += 1;
        let mut msg = json!({ "id": id, "method": method });
        if !params.is_null() {
            msg["params"] = params;
        }
        self.send(&msg)?;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(RpcError::Timeout(method.into()));
            }
            match self.rx.recv_timeout(left) {
                Ok(v) => {
                    // サーバーからの要求（承認依頼等）には応答しない。通知は無視する。
                    if v.get("id").and_then(Value::as_i64) == Some(id) && v.get("method").is_none()
                    {
                        if let Some(err) = v.get("error") {
                            return Err(RpcError::Remote {
                                method: method.into(),
                                message: truncate(
                                    err.get("message")
                                        .and_then(Value::as_str)
                                        .unwrap_or("error"),
                                    200,
                                ),
                            });
                        }
                        return Ok(v.get("result").cloned().unwrap_or(Value::Null));
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(RpcError::Timeout(method.into()));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(RpcError::Disconnected),
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn mask_email(e: &str) -> String {
    match e.split_once('@') {
        Some((u, d)) => {
            let first: String = u.chars().take(1).collect();
            format!("{first}***@{d}")
        }
        None => "***".into(),
    }
}

/// 読み取り専用でアカウント情報を取得する。
pub fn read_account(
    exe: &Path,
    path_env: &str,
    app_version: &str,
) -> Result<CodexAccountInfo, RpcError> {
    let mut c = Client::start(exe, path_env)?;
    let t = Duration::from_secs(20);
    let init = c.request(
        "initialize",
        json!({ "clientInfo": { "name": "yoke", "title": "yoke", "version": app_version } }),
        t,
    )?;
    c.send(&json!({ "method": "initialized" }))?;
    let mut info = CodexAccountInfo {
        server_version: init
            .get("userAgent")
            .and_then(Value::as_str)
            .map(str::to_string),
        ..Default::default()
    };
    let acct = c.request("account/read", json!({ "refreshToken": false }), t)?;
    info.requires_openai_auth = acct.get("requiresOpenaiAuth").and_then(Value::as_bool);
    match acct.get("account") {
        Some(a) if a.is_object() => {
            info.kind = a
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            info.plan_type = a
                .get("planType")
                .and_then(Value::as_str)
                .map(str::to_string);
            match a.get("email").and_then(Value::as_str) {
                Some(e) => {
                    info.opaque_subject =
                        Some(sha256_hex(e.trim().to_lowercase().as_bytes())[..24].to_string());
                    info.display = trf!(
                        "{}（{}）",
                        "{} ({})",
                        mask_email(e),
                        info.plan_type
                            .as_deref()
                            .unwrap_or(tr!("plan不明", "unknown plan"))
                    );
                }
                None => {
                    info.opaque_subject = Some(format!("{}-default", info.kind));
                    info.display = match info.kind.as_str() {
                        "apiKey" => tr!("APIキー認証", "API key").into(),
                        "amazonBedrock" => "Amazon Bedrock".into(),
                        k => k.to_string(),
                    };
                }
            }
        }
        _ => {
            info.kind = "none".into();
            info.display = tr!("未ログイン", "Not logged in").into();
            return Ok(info);
        }
    }
    if info.kind != "chatgpt" {
        info.rate_limits_error = Some(
            tr!(
                "このアカウント種別ではプランの利用枠を提供しません",
                "This account type doesn't provide plan usage limits"
            )
            .into(),
        );
        info.usage_error = Some(
            tr!(
                "このアカウント種別ではアカウント利用履歴を提供しません",
                "This account type doesn't provide account usage history"
            )
            .into(),
        );
        return Ok(info);
    }
    match c.request("account/rateLimits/read", Value::Null, t) {
        Ok(r) => info.rate_limits = parse_rate_limits(&r),
        Err(e) => info.rate_limits_error = Some(e.to_string()),
    }
    match c.request("account/usage/read", Value::Null, t) {
        Ok(r) => {
            info.daily_usage = r
                .get("dailyUsageBuckets")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|b| {
                            Some((
                                b.get("startDate")?.as_str()?.to_string(),
                                b.get("tokens")?.as_i64()?,
                            ))
                        })
                        .filter(|(_, t)| *t >= 0)
                        .collect()
                })
                .unwrap_or_default();
            if r.get("dailyUsageBuckets")
                .map(Value::is_null)
                .unwrap_or(true)
            {
                info.usage_error = Some(
                    tr!(
                        "日別の利用履歴は提供されませんでした",
                        "No daily usage history was provided"
                    )
                    .into(),
                );
            }
        }
        Err(e) => info.usage_error = Some(e.to_string()),
    }
    Ok(info)
}

pub fn parse_rate_limits(r: &Value) -> Vec<RateWindow> {
    let mut out = vec![];
    let mut push_snapshot = |limit_key: &str, snap: &Value| {
        let limit_id = snap
            .get("limitId")
            .and_then(Value::as_str)
            .unwrap_or(limit_key)
            .to_string();
        let limit_name = snap
            .get("limitName")
            .and_then(Value::as_str)
            .map(str::to_string);
        for slot in ["primary", "secondary"] {
            let Some(w) = snap.get(slot).filter(|w| w.is_object()) else {
                continue;
            };
            let rw = RateWindow {
                limit_id: limit_id.clone(),
                limit_name: limit_name.clone(),
                slot: slot.into(),
                used_percent: w
                    .get("usedPercent")
                    .and_then(Value::as_f64)
                    .filter(|x| (0.0..=100.0).contains(x)),
                window_duration_mins: w.get("windowDurationMins").and_then(Value::as_i64),
                resets_at: w.get("resetsAt").and_then(Value::as_i64),
            };
            if !out
                .iter()
                .any(|o: &RateWindow| o.limit_id == rw.limit_id && o.slot == rw.slot)
            {
                out.push(rw);
            }
        }
    };
    if let Some(m) = r.get("rateLimitsByLimitId").and_then(Value::as_object) {
        for (k, v) in m {
            push_snapshot(k, v);
        }
    }
    if let Some(v) = r.get("rateLimits") {
        push_snapshot("codex", v);
    }
    out
}

pub fn knowledge_locations(project: Option<&Path>) -> Vec<super::claude::NativeLocation> {
    let h = codex_home();
    let mk = |kind: &str, scope: &str, p: PathBuf, note: &str| super::claude::NativeLocation {
        kind: kind.into(),
        scope: scope.into(),
        display_path: crate::util::display_path(&p),
        exists: p.exists(),
        path: p.to_string_lossy().to_string(),
        note: Some(note.into()),
        adapter: "codex".into(),
    };
    let mut v = vec![
        mk(
            "rule",
            "personal",
            h.join("AGENTS.md"),
            tr!(
                "Codexのグローバル指示（AGENTS.override.mdがあればそちらが優先）",
                "Codex global instructions (AGENTS.override.md takes priority if present)"
            ),
        ),
        mk(
            "rule",
            "personal",
            h.join("AGENTS.override.md"),
            tr!(
                "Codexのグローバル上書き指示",
                "Codex global override instructions"
            ),
        ),
    ];
    if let Some(p) = project {
        v.push(mk(
            "rule",
            "project",
            p.join("AGENTS.md"),
            tr!(
                "プロジェクト指示（ルートからcwdまで連結、既定32KiBまで）",
                "Project instructions (concatenated from the root to cwd, 32 KiB by default)"
            ),
        ));
        v.push(mk(
            "rule",
            "project",
            p.join("AGENTS.override.md"),
            tr!("プロジェクトの上書き指示", "Project override instructions"),
        ));
    }
    v
}

/// プロジェクトのフォルダの直下にある、CLIが読む指示・設定（DEC-20261129-project-files-tab）。
pub fn project_files(dir: &Path) -> Vec<super::claude::ProjectFile> {
    [
        ("AGENTS.md", tr!("指示", "Instructions"), true),
        (
            "AGENTS.override.md",
            tr!("指示（上書き）", "Instructions (override)"),
            false,
        ),
        (".agents/skills", tr!("スキル", "Skills"), false),
        (".codex/config.toml", tr!("設定", "Settings"), false),
    ]
    .into_iter()
    .map(|(p, label, main)| super::claude::ProjectFile {
        adapter: "codex",
        label,
        path: dir.join(p),
        main,
    })
    .collect()
}

pub fn skill_dirs(project: Option<&Path>) -> Vec<(String, PathBuf, &'static str, bool)> {
    let home = super::probe::home();
    let mut v = vec![(
        tr!("Codex 個人スキル", "Codex personal skills").to_string(),
        home.join(".agents/skills"),
        "native_reference",
        false,
    )];
    let legacy = codex_home().join("skills");
    if legacy.exists() {
        v.push((
            tr!(
                "Codex ~/.codex/skills（公式文書に記載のない場所・実在を検出）",
                "Codex ~/.codex/skills (undocumented location, found on disk)"
            )
            .into(),
            legacy,
            "native_reference",
            false,
        ));
    }
    v.push((
        tr!(
            "Codex 管理者スキル（読取専用）",
            "Codex admin skills (read-only)"
        )
        .into(),
        PathBuf::from("/etc/codex/skills"),
        "vendor",
        true,
    ));
    if let Some(p) = project {
        v.push((
            tr!("Codex プロジェクトスキル", "Codex project skills").into(),
            p.join(".agents/skills"),
            "native_reference",
            false,
        ));
    }
    v
}

/// ~/.codex/config.toml に [[skills.config]] path=... enabled=... を追加/更新した全文を返す。
/// 既存の書式・コメントは保持する。
pub fn config_with_skill_enabled(
    original: &str,
    skill_md_path: &str,
    enabled: bool,
) -> Result<String, String> {
    use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};
    let mut doc: DocumentMut = original.parse().map_err(|e: toml_edit::TomlError| {
        trf!(
            "config.tomlを解釈できません: {}",
            "Couldn't parse config.toml: {}",
            truncate(&e.to_string(), 200)
        )
    })?;
    let skills = doc.entry("skills").or_insert(Item::Table(Table::new()));
    let Some(skills_tbl) = skills.as_table_mut() else {
        return Err(tr!("skillsがテーブルではありません", "skills is not a table").into());
    };
    skills_tbl.set_implicit(true);
    let cfg = skills_tbl
        .entry("config")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()));
    let Some(arr) = cfg.as_array_of_tables_mut() else {
        return Err(tr!(
            "skills.configが配列テーブルではありません",
            "skills.config is not an array of tables"
        )
        .into());
    };
    let mut found = false;
    for t in arr.iter_mut() {
        if t.get("path").and_then(|p| p.as_str()) == Some(skill_md_path) {
            t["enabled"] = value(enabled);
            found = true;
        }
    }
    if !found {
        let mut t = Table::new();
        t["path"] = value(skill_md_path);
        t["enabled"] = value(enabled);
        arr.push(t);
    }
    Ok(doc.to_string())
}

pub fn skill_enabled_in_config(text: &str, skill_md_path: &str) -> Option<bool> {
    let doc: toml_edit::DocumentMut = text.parse().ok()?;
    let arr = doc.get("skills")?.get("config")?.as_array_of_tables()?;
    let mut last = None;
    for t in arr.iter() {
        if t.get("path").and_then(|p| p.as_str()) == Some(skill_md_path) {
            last = t.get("enabled").and_then(|e| e.as_bool());
        }
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limits_by_limit_id_and_legacy_are_merged() {
        let r = json!({
            "rateLimits": {"limitId":"codex","primary":{"usedPercent":12,"windowDurationMins":300,"resetsAt":1795600000},"secondary":null},
            "rateLimitsByLimitId": {"codex": {"limitId":"codex","primary":{"usedPercent":12,"windowDurationMins":300,"resetsAt":1795600000},
                "secondary":{"usedPercent":40,"windowDurationMins":10080,"resetsAt":1796000000}}}
        });
        let w = parse_rate_limits(&r);
        assert_eq!(w.len(), 2);
        assert!(
            w.iter()
                .any(|x| x.slot == "secondary" && x.window_duration_mins == Some(10080))
        );
    }

    #[test]
    fn disallowed_methods_are_never_sent() {
        assert!(!ALLOWED_METHODS.contains(&"turn/start"));
        assert!(!ALLOWED_METHODS.contains(&"account/login/start"));
        assert!(!ALLOWED_METHODS.contains(&"account/rateLimitResetCredit/consume"));
    }

    #[test]
    fn config_toml_edit_preserves_comments() {
        let orig = "# my config\nmodel = \"x\" # keep\n\n[profiles.a]\nk = 1\n";
        let out = config_with_skill_enabled(orig, "/h/.agents/skills/a/SKILL.md", false).unwrap();
        assert!(
            out.contains("# my config") && out.contains("# keep") && out.contains("[profiles.a]")
        );
        assert!(out.contains("[[skills.config]]"));
        assert_eq!(
            skill_enabled_in_config(&out, "/h/.agents/skills/a/SKILL.md"),
            Some(false)
        );
        let out2 = config_with_skill_enabled(&out, "/h/.agents/skills/a/SKILL.md", true).unwrap();
        assert_eq!(out2.matches("[[skills.config]]").count(), 1);
        assert_eq!(
            skill_enabled_in_config(&out2, "/h/.agents/skills/a/SKILL.md"),
            Some(true)
        );
        assert!(config_with_skill_enabled("bad = = toml", "/x", false).is_err());
    }
}
