//! Claude Codeアダプタ。既存設定の読取（置換しない）、セッション単位の連携計画（--settings＋env）、
//! hooks/status lineのpayload解釈、ネイティブの指示/メモリ/スキルの場所。

use crate::domain::activity::HookKind;
use crate::domain::profile::IntegrationSettings;
use crate::util::{sha256_hex, truncate};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

pub fn config_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| super::probe::home().join(".claude"))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsLayer {
    /// ユーザー設定（~/.claude/settings.json）
    #[serde(skip)]
    pub user: bool,
    pub label: String,
    pub path: String,
    pub exists: bool,
    #[serde(skip)]
    pub json: Option<Value>,
    pub error: Option<String>,
    pub hook_events: Vec<(String, usize)>,
    pub has_status_line: bool,
    /// OTel関連のenvキー名のみ（値は扱わない）
    pub otel_env_keys: Vec<String>,
}

fn read_layer(label: &str, path: PathBuf) -> SettingsLayer {
    let mut l = SettingsLayer {
        user: false,
        label: label.into(),
        path: crate::util::display_path(&path),
        exists: path.exists(),
        json: None,
        error: None,
        hook_events: vec![],
        has_status_line: false,
        otel_env_keys: vec![],
    };
    if !l.exists {
        return l;
    }
    match std::fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string()))
    {
        Ok(v) => {
            if let Some(h) = v.get("hooks").and_then(Value::as_object) {
                l.hook_events = h
                    .iter()
                    .map(|(k, v)| (k.clone(), v.as_array().map(|a| a.len()).unwrap_or(0)))
                    .collect();
            }
            l.has_status_line = v.get("statusLine").is_some();
            if let Some(env) = v.get("env").and_then(Value::as_object) {
                l.otel_env_keys = env.keys().filter(|k| is_otel_key(k)).cloned().collect();
            }
            l.json = Some(v);
        }
        Err(e) => {
            l.error = Some(trf!(
                "JSONを解釈できません: {}",
                "Couldn't parse JSON: {}",
                truncate(&e, 120)
            ))
        }
    }
    l
}

fn is_otel_key(k: &str) -> bool {
    k.starts_with("OTEL_") || k == "CLAUDE_CODE_ENABLE_TELEMETRY"
}

/// user → project → local（後ろほど優先）。managed設定は読まない（存在すれば最優先で適用される）。
pub fn settings_layers(project_dir: Option<&Path>) -> Vec<SettingsLayer> {
    let mut user = read_layer(
        tr!("ユーザー設定", "User settings"),
        config_dir().join("settings.json"),
    );
    user.user = true;
    let mut v = vec![user];
    if let Some(p) = project_dir {
        v.push(read_layer(
            tr!("プロジェクト設定", "Project settings"),
            p.join(".claude/settings.json"),
        ));
        v.push(read_layer(
            tr!("ローカル設定", "Local settings"),
            p.join(".claude/settings.local.json"),
        ));
    }
    v
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingStatusline {
    pub layer: String,
    #[serde(skip)]
    pub command: String,
    pub command_preview: String,
    pub padding: Option<i64>,
    pub refresh_interval: Option<i64>,
}

pub fn effective_statusline(layers: &[SettingsLayer]) -> Option<ExistingStatusline> {
    for l in layers.iter().rev() {
        let Some(sl) = l.json.as_ref().and_then(|j| j.get("statusLine")) else {
            continue;
        };
        let command = sl
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if command.is_empty() {
            continue;
        }
        return Some(ExistingStatusline {
            layer: l.label.clone(),
            command_preview: truncate(&command, 80),
            command,
            padding: sl.get("padding").and_then(Value::as_i64),
            refresh_interval: sl.get("refreshInterval").and_then(Value::as_i64),
        });
    }
    None
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationPlan {
    /// --settingsに渡す追加設定（hooks・statusLine）。既存設定ファイルは変更しない。
    pub settings: Option<Value>,
    /// プロセスへ追加するenv（公開してよいもの）
    pub env: Vec<(String, String)>,
    /// 秘密（run token）を含むenv。UIへ返さない。
    #[serde(skip)]
    pub secret_env: Vec<(String, String)>,
    pub hooks_registered: Vec<String>,
    /// 圧縮の後に最初の依頼を戻すフックを足した（DEC-20261205-reinject-first-request）
    pub recall_after_compact: bool,
    pub statusline_mode: String,
    pub telemetry: String,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

pub struct PlanInput<'a> {
    pub bridge: Option<&'a Path>,
    pub ingest_base: Option<&'a str>,
    pub run_id: &'a str,
    pub token: &'a str,
    pub settings: &'a IntegrationSettings,
    pub allow_otel_override: bool,
    pub layers: &'a [SettingsLayer],
    pub has_settings_flag: bool,
    pub cli_version: Option<&'a str>,
    pub supported_hooks: Option<&'a std::collections::BTreeSet<String>>,
    pub process_env_otel_keys: Vec<String>,
    /// 圧縮の後に戻す文のファイル（DEC-20261205-reinject-first-request）。SessionStart（compact）のフックで yoke-bridge が出力する
    pub recall_file: Option<&'a Path>,
}

pub fn plan_integration(p: &PlanInput) -> IntegrationPlan {
    let mut plan = IntegrationPlan {
        settings: None,
        env: vec![],
        secret_env: vec![],
        hooks_registered: vec![],
        recall_after_compact: false,
        statusline_mode: "off".into(),
        telemetry: "off".into(),
        notes: vec![],
        warnings: vec![],
    };
    let any = p.settings.activity_events || p.settings.statusline || p.settings.telemetry;
    if !any {
        plan.notes.push(
            tr!(
                "連携は無効です（端末の操作のみ）",
                "Integration is off (terminal only)"
            )
            .into(),
        );
        return plan;
    }
    let (Some(bridge), Some(base)) = (p.bridge, p.ingest_base) else {
        plan.warnings.push(
            tr!("bridgeまたはローカル受信口が使えないため、状態・トークンの連携なしで起動します", "Starting without status and token integration because the bridge or local receiver is unavailable").into(),
        );
        return plan;
    };
    for l in p.layers {
        if let Some(e) = &l.error {
            plan.warnings
                .push(trf!("{}（{}）: {e}", "{} ({}): {e}", l.label, l.path));
        }
    }
    plan.secret_env
        .push(("YOKE_RUN_TOKEN".into(), p.token.into()));
    plan.env.push(("YOKE_INGEST_URL".into(), base.into()));
    plan.env.push(("YOKE_RUN_ID".into(), p.run_id.into()));
    let bridge_cmd = sh_quote(&bridge.to_string_lossy());
    let mut settings = serde_json::Map::new();

    if (p.settings.activity_events || p.settings.statusline) && !p.has_settings_flag {
        plan.warnings.push(
            tr!("このCLIは--settingsに対応していないため、hooks/status line連携を行いません", "This CLI doesn't support --settings, so hooks and status line integration are skipped").into(),
        );
    }
    if p.settings.activity_events && p.has_settings_flag {
        let mut hooks = serde_json::Map::new();
        let answers = super::claude_permission::version_supported(p.cli_version);
        for ev in super::probe::CLAUDE_HOOK_EVENTS {
            let supported = p
                .supported_hooks
                .map(|s| s.contains(*ev))
                .unwrap_or(matches!(
                    *ev,
                    "SessionStart"
                        | "UserPromptSubmit"
                        | "PreToolUse"
                        | "PostToolUse"
                        | "Notification"
                        | "Stop"
                        | "SessionEnd"
                ));
            if !supported {
                continue;
            }
            // 承認要求だけは、チャットでの答えを待って返す（DEC-20261130-chat-approvals-questions）
            let (mode, timeout) = if *ev == "PermissionRequest" && answers {
                ("permission", super::claude_permission::HOOK_TIMEOUT_SECS)
            } else {
                ("hook", 10)
            };
            let mut entries = vec![
                json!({ "hooks": [{ "type": "command", "command": format!("{bridge_cmd} {mode}"), "timeout": timeout }] }),
            ];
            // 圧縮の後に最初の依頼を戻す（DEC-20261205-reinject-first-request）。SessionStart の stdout は会話に入る
            if *ev == "SessionStart"
                && let Some(f) = p.recall_file
            {
                entries.push(json!({ "matcher": "compact", "hooks": [{ "type": "command", "command": format!("{bridge_cmd} recall {}", sh_quote(&f.to_string_lossy())), "timeout": 10 }] }));
                plan.recall_after_compact = true;
            }
            hooks.insert(ev.to_string(), Value::Array(entries));
            plan.hooks_registered.push(ev.to_string());
        }
        settings.insert("hooks".into(), Value::Object(hooks));
        let existing: usize = p
            .layers
            .iter()
            .flat_map(|l| l.hook_events.iter().map(|(_, n)| *n))
            .sum();
        if existing > 0 {
            plan.notes.push(trf!("既存のhooks（{existing}件）はそのまま有効です。yokeのhooksはこのセッションにだけ追加されます", "Existing hooks ({existing}) stay active. yoke's hooks are added to this session only"));
        }
        if plan.recall_after_compact {
            plan.notes.push(
                tr!(
                    "会話が圧縮されたら、最初の依頼をもう一度会話に入れます",
                    "After the conversation is compacted, the first request is added to it again"
                )
                .into(),
            );
        }
        plan.notes.push(if plan.hooks_registered.iter().any(|h| h == "PermissionRequest") && answers {
            tr!("承認・質問には、チャットで押した答えだけを返します（端末でも答えられます）。ほかのhooksは観測専用です", "Only answers you press in chat are returned for approvals and questions (you can also answer in the terminal). Other hooks only observe").into()
        } else {
            tr!("hooksは観測専用です（承認/拒否の判断を返しません。stdoutへ何も出力しません）", "Hooks only observe (they never return an approval decision and write nothing to stdout)").into()
        });
    }
    if p.settings.statusline && p.has_settings_flag {
        match (
            effective_statusline(p.layers),
            p.settings.statusline_mode.as_str(),
        ) {
            (Some(ex), "skip") => {
                plan.statusline_mode = "skip".into();
                plan.notes.push(trf!("既存のstatus line（{}）を優先し、status line連携は行いません（コンテキスト使用率・利用枠は取得しません）", "The existing status line ({}) takes priority, so status line integration is skipped (no context usage or usage limits)", ex.layer));
            }
            (Some(ex), _) => {
                plan.statusline_mode = "wrap".into();
                let mut sl =
                    json!({ "type": "command", "command": format!("{bridge_cmd} statusline") });
                if let Some(pd) = ex.padding {
                    sl["padding"] = json!(pd);
                }
                if let Some(ri) = ex.refresh_interval {
                    sl["refreshInterval"] = json!(ri);
                }
                settings.insert("statusLine".into(), sl);
                plan.env
                    .push(("YOKE_STATUSLINE_COMMAND".into(), ex.command.clone()));
                plan.notes.push(trf!(
                    "既存のstatus line（{}: {}）は同じ入力で実行され、表示はそのまま保たれます", "The existing status line ({}: {}) runs with the same input and its display is kept",
                    ex.layer, ex.command_preview
                ));
            }
            (None, _) => {
                plan.statusline_mode = "new".into();
                settings.insert(
                    "statusLine".into(),
                    json!({ "type": "command", "command": format!("{bridge_cmd} statusline") }),
                );
                plan.notes.push(
                    tr!(
                        "status lineを受信用に追加します（表示は空のままです）",
                        "Adds a status line for receiving only (it displays nothing)"
                    )
                    .into(),
                );
            }
        }
    }
    if p.settings.telemetry {
        let mut existing: Vec<String> = p
            .layers
            .iter()
            .filter(|l| l.user)
            .flat_map(|l| l.otel_env_keys.clone())
            .collect();
        existing.extend(p.process_env_otel_keys.iter().cloned());
        existing.sort();
        existing.dedup();
        if !existing.is_empty() && !p.allow_otel_override {
            plan.telemetry = "blocked".into();
            plan.warnings.push(trf!(
                "既存のOpenTelemetry設定（{}）があるため、転送先を置き換えないようトークン計測を行いません。このセッションだけyokeへ送る場合は起動前に明示的に許可してください", "Token measurement is skipped so the existing OpenTelemetry settings ({}) aren't replaced. To send to yoke for this session only, allow it explicitly before launch",
                existing.join(", ")
            ));
        } else {
            if !existing.is_empty() {
                plan.warnings.push(trf!(
                    "既存のOpenTelemetry設定（{}）をこのセッションに限りyokeの受信口へ置き換えます。既存の転送先へは送られません", "For this session only, the existing OpenTelemetry settings ({}) are replaced with yoke's receiver. Nothing is sent to the existing destination",
                    existing.join(", ")
                ));
            }
            plan.telemetry = "on".into();
            let endpoint = format!("{base}/v1/metrics");
            plan.env.extend([
                ("CLAUDE_CODE_ENABLE_TELEMETRY".into(), "1".into()),
                ("OTEL_METRICS_EXPORTER".into(), "otlp".into()),
                (
                    "OTEL_EXPORTER_OTLP_METRICS_PROTOCOL".into(),
                    "http/protobuf".into(),
                ),
                ("OTEL_EXPORTER_OTLP_METRICS_ENDPOINT".into(), endpoint),
                (
                    "OTEL_EXPORTER_OTLP_METRICS_COMPRESSION".into(),
                    "none".into(),
                ),
                ("OTEL_METRIC_EXPORT_INTERVAL".into(), "10000".into()),
                // イベント（logs）：権限モードの変化を知るため（DEC-20261202-confirm-mode-switch）。yoke はモードの変化だけを読み、ほかは捨てる。
                // プロンプト本文・ツールの詳細を含める設定（OTEL_LOG_USER_PROMPTS など）は有効にしない
                ("OTEL_LOGS_EXPORTER".into(), "otlp".into()),
                (
                    "OTEL_EXPORTER_OTLP_LOGS_PROTOCOL".into(),
                    "http/protobuf".into(),
                ),
                (
                    "OTEL_EXPORTER_OTLP_LOGS_ENDPOINT".into(),
                    format!("{base}/v1/logs"),
                ),
                ("OTEL_EXPORTER_OTLP_LOGS_COMPRESSION".into(), "none".into()),
                ("OTEL_LOGS_EXPORT_INTERVAL".into(), "500".into()),
                (
                    "OTEL_RESOURCE_ATTRIBUTES".into(),
                    format!("yoke.run_id={}", p.run_id),
                ),
            ]);
            plan.secret_env.push((
                "OTEL_EXPORTER_OTLP_METRICS_HEADERS".into(),
                format!("x-yoke-token={}", p.token),
            ));
            plan.secret_env.push((
                "OTEL_EXPORTER_OTLP_LOGS_HEADERS".into(),
                format!("x-yoke-token={}", p.token),
            ));
            plan.notes.push(tr!("OpenTelemetryはmetricsと、権限モードの変化を知るためのイベントだけをyokeへ送ります（プロンプト本文・ツールの詳細は含めません。モードの変化以外のイベントは受け取って捨てます）", "OpenTelemetry sends only metrics, plus events used to detect permission mode changes, to yoke (no prompt text or tool details; events other than mode changes are discarded on receipt)").into());
        }
    }
    if !settings.is_empty() {
        plan.settings = Some(Value::Object(settings));
    }
    plan
}

/// 秘密値やenv全量を含まない、起動時に保存する公開用の連携記録。
pub fn public_summary(plan: &IntegrationPlan) -> Value {
    json!({
        "hooksRegistered": plan.hooks_registered,
        "recallAfterCompact": plan.recall_after_compact,
        "statuslineMode": plan.statusline_mode,
        "telemetry": plan.telemetry,
        "envKeys": plan.env.iter().map(|(k, _)| k.clone()).chain(plan.secret_env.iter().map(|(k, _)| k.clone())).collect::<Vec<_>>(),
        "notes": plan.notes,
        "warnings": plan.warnings,
    })
}

// ---- hooks payload ----

/// 実際に読み込まれた指示ファイル（InstructionsLoaded フック）
#[derive(Debug, Clone, PartialEq)]
pub struct InstructionLoad {
    pub file_path: String,
    pub memory_type: Option<String>,
    pub load_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HookObservation {
    pub event: String,
    pub native_session_id: Option<String>,
    pub prompt_id: Option<String>,
    pub kind: HookKind,
    /// Skillツールの呼出（スキル名, tool_use_id）
    pub skill_call: Option<(String, Option<String>)>,
    pub instruction_paths: Vec<String>,
    /// InstructionsLoaded の1件（file_path・memory_type・load_reason。DEC-20261205-context-estimate-and-measure）
    pub instruction_load: Option<InstructionLoad>,
    pub model: Option<String>,
    /// 権限モード（hookの共通フィールド `permission_mode`。全イベントにあるとは限らない）
    pub permission_mode: Option<String>,
    /// ツール名（ツールのイベントだけ）
    pub tool_name: Option<String>,
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_string)
}

/// tool_inputの安定hash（PermissionRequestとPreToolUseの照合用）。
pub fn input_digest(v: Option<&Value>) -> String {
    let canon = v.map(canonical_json).unwrap_or_default();
    sha256_hex(canon.as_bytes())[..16].to_string()
}

fn canonical_json(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let inner: Vec<String> = keys
                .iter()
                .map(|k| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(k).unwrap(),
                        canonical_json(&m[*k])
                    )
                })
                .collect();
            format!("{{{}}}", inner.join(","))
        }
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(canonical_json).collect::<Vec<_>>().join(",")
        ),
        other => other.to_string(),
    }
}

/// 承認待ちカードの要約（端末に出る内容と同等の範囲に限る）。
pub fn tool_summary(tool: &str, input: Option<&Value>) -> String {
    let i = input.cloned().unwrap_or(Value::Null);
    let detail = [
        "command",
        "file_path",
        "path",
        "url",
        "pattern",
        "skill",
        "description",
    ]
    .iter()
    .find_map(|k| i.get(*k).and_then(Value::as_str).map(str::to_string))
    .unwrap_or_default();
    if detail.is_empty() {
        tool.to_string()
    } else {
        format!(
            "{tool}: {}",
            truncate(detail.lines().next().unwrap_or(""), 160)
        )
    }
}

pub fn parse_hook(v: &Value) -> HookObservation {
    let event = s(v, "hook_event_name").unwrap_or_default();
    let tool_name = s(v, "tool_name").unwrap_or_default();
    let tool_use_id = s(v, "tool_use_id");
    let tool_input = v.get("tool_input");
    let kind = match event.as_str() {
        "SessionStart" => HookKind::SessionStart {
            source: s(v, "source"),
        },
        "UserPromptSubmit" => HookKind::UserPromptSubmit,
        "PreToolUse" => HookKind::PreToolUse {
            tool_use_id: tool_use_id.clone(),
            tool_name: tool_name.clone(),
            input_digest: input_digest(tool_input),
        },
        "PermissionRequest" => HookKind::PermissionRequest {
            tool_name: tool_name.clone(),
            input_digest: input_digest(tool_input),
            summary: tool_summary(&tool_name, tool_input),
        },
        "PostToolUse" => HookKind::PostToolUse {
            tool_use_id: tool_use_id.clone(),
        },
        "PostToolUseFailure" => HookKind::PostToolUseFailure {
            tool_use_id: tool_use_id.clone(),
        },
        "PermissionDenied" => HookKind::PermissionDenied {
            tool_use_id: tool_use_id.clone(),
        },
        "Notification" => HookKind::Notification {
            notification_type: s(v, "notification_type"),
            message: truncate(&s(v, "message").unwrap_or_default(), 300),
        },
        "Stop" => HookKind::Stop,
        "StopFailure" => HookKind::StopFailure {
            message: truncate(
                &s(v, "error")
                    .or_else(|| s(v, "error_message"))
                    .or_else(|| s(v, "message"))
                    .unwrap_or_default(),
                300,
            ),
        },
        "SessionEnd" => HookKind::SessionEnd {
            reason: s(v, "reason"),
        },
        other => HookKind::Other {
            name: other.to_string(),
        },
    };
    let skill_call =
        if tool_name == "Skill" && matches!(event.as_str(), "PostToolUse" | "PreToolUse") {
            tool_input
                .and_then(|i| {
                    ["skill", "command", "name"]
                        .iter()
                        .find_map(|k| i.get(*k).and_then(Value::as_str))
                })
                .map(|n| (n.trim_start_matches('/').to_string(), tool_use_id.clone()))
        } else {
            None
        };
    let mut instruction_paths = vec![];
    let mut instruction_load = None;
    if event == "InstructionsLoaded" {
        collect_paths(v, &mut instruction_paths);
        instruction_load = s(v, "file_path")
            .filter(|p| p.starts_with('/') && p.len() < 4096)
            .map(|file_path| InstructionLoad {
                file_path,
                memory_type: s(v, "memory_type"),
                load_reason: s(v, "load_reason"),
            });
    }
    HookObservation {
        event,
        native_session_id: s(v, "session_id"),
        prompt_id: s(v, "prompt_id"),
        kind,
        skill_call,
        instruction_paths,
        instruction_load,
        model: s(v, "model"),
        permission_mode: s(v, "permission_mode"),
        tool_name: (!tool_name.is_empty()).then_some(tool_name),
    }
}

fn collect_paths(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(x) if x.starts_with('/') && x.ends_with(".md") => out.push(x.clone()),
        Value::Array(a) => a.iter().for_each(|x| collect_paths(x, out)),
        Value::Object(m) => m.values().for_each(|x| collect_paths(x, out)),
        _ => {}
    }
}

// ---- status line payload ----

#[derive(Debug, Clone, Default)]
pub struct StatuslineObservation {
    pub native_session_id: Option<String>,
    pub model_id: Option<String>,
    pub model_display: Option<String>,
    pub version: Option<String>,
    /// (used_percentage, context_window_size)。キー自体がない場合はNone。
    pub context: Option<(Option<f64>, Option<i64>)>,
    /// 今の会話が文脈に占めるトークン（current_usage の input＋cache_creation＋cache_read。DEC-20261205-context-estimate-and-measure）。
    /// まだ応答がない（current_usage が null）ならNone
    pub context_tokens: Option<i64>,
    /// CLI報告の推定費用（セッション累計のsnapshot）
    pub cost_usd: Option<f64>,
    /// (window_id, used_percentage, resets_at epoch秒, 窓長(分))
    pub rate_limits: Vec<(String, Option<f64>, Option<i64>, Option<i64>)>,
}

pub fn parse_statusline(v: &Value) -> StatuslineObservation {
    let mut o = StatuslineObservation {
        native_session_id: s(v, "session_id"),
        version: s(v, "version"),
        ..Default::default()
    };
    if let Some(m) = v.get("model") {
        o.model_id = s(m, "id");
        o.model_display = s(m, "display_name");
    }
    if let Some(cw) = v.get("context_window").filter(|c| c.is_object()) {
        let used = cw
            .get("used_percentage")
            .and_then(Value::as_f64)
            .filter(|x| (0.0..=100.0).contains(x));
        let size = cw
            .get("context_window_size")
            .and_then(Value::as_i64)
            .filter(|x| *x >= 0);
        o.context = Some((used, size));
        o.context_tokens = cw
            .get("current_usage")
            .filter(|u| u.is_object())
            .and_then(|u| {
                let f = |k: &str| u.get(k).and_then(Value::as_i64).filter(|x| *x >= 0);
                Some(
                    f("input_tokens")?
                        + f("cache_creation_input_tokens").unwrap_or(0)
                        + f("cache_read_input_tokens").unwrap_or(0),
                )
            });
    }
    o.cost_usd = v
        .get("cost")
        .and_then(|c| c.get("total_cost_usd"))
        .and_then(Value::as_f64)
        .filter(|x| *x >= 0.0);
    if let Some(rl) = v.get("rate_limits").and_then(Value::as_object) {
        for (k, w) in rl {
            if !w.is_object() {
                continue;
            }
            let used = w
                .get("used_percentage")
                .and_then(Value::as_f64)
                .filter(|x| (0.0..=100.0).contains(x));
            let reset = w
                .get("resets_at")
                .and_then(|r| r.as_i64().or_else(|| r.as_f64().map(|f| f as i64)));
            let dur = match k.as_str() {
                "five_hour" => Some(300),
                "seven_day" => Some(7 * 24 * 60),
                _ => None,
            };
            o.rate_limits.push((k.clone(), used, reset, dur));
        }
    }
    o
}

// ---- native locations ----

/// Claude Codeがauto memoryに使うプロジェクトフォルダ名（英数字以外を-に置換）。
pub fn encoded_project_dir(project: &Path) -> String {
    project
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeLocation {
    pub kind: String,
    pub scope: String,
    pub path: String,
    pub display_path: String,
    pub exists: bool,
    pub note: Option<String>,
    pub adapter: String,
}

fn loc(kind: &str, scope: &str, p: PathBuf, note: Option<&str>) -> NativeLocation {
    NativeLocation {
        kind: kind.into(),
        scope: scope.into(),
        display_path: crate::util::display_path(&p),
        exists: p.exists(),
        path: p.to_string_lossy().to_string(),
        note: note.map(str::to_string),
        adapter: "claude_code".into(),
    }
}

pub fn knowledge_locations(project: Option<&Path>) -> Vec<NativeLocation> {
    let c = config_dir();
    let mut v = vec![loc(
        "rule",
        "personal",
        c.join("CLAUDE.md"),
        Some(tr!(
            "すべてのプロジェクトで読み込まれるユーザー指示",
            "User instructions loaded in every project"
        )),
    )];
    if let Some(p) = project {
        v.push(loc(
            "rule",
            "project",
            p.join("CLAUDE.md"),
            Some(tr!(
                "プロジェクト指示（共有）",
                "Project instructions (shared)"
            )),
        ));
        v.push(loc(
            "rule",
            "project",
            p.join(".claude/CLAUDE.md"),
            Some(tr!(
                "プロジェクト指示（.claude配下）",
                "Project instructions (under .claude)"
            )),
        ));
        v.push(loc(
            "rule",
            "project",
            p.join("CLAUDE.local.md"),
            Some(tr!(
                "個人用のプロジェクト指示",
                "Personal project instructions"
            )),
        ));
        let mem = c
            .join("projects")
            .join(encoded_project_dir(p))
            .join("memory");
        if let Ok(rd) = std::fs::read_dir(&mem) {
            let mut files: Vec<PathBuf> = rd
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "md"))
                .collect();
            files.sort();
            for f in files.into_iter().take(200) {
                v.push(loc(
                    "native_auto_memory",
                    "project",
                    f,
                    Some(tr!("Claude Codeのauto memory", "Claude Code auto memory")),
                ));
            }
        }
    }
    v
}

/// プロジェクトのフォルダの直下にある、CLIが読む指示・設定（DEC-20261129-project-files-tab）。
pub struct ProjectFile {
    pub adapter: &'static str,
    pub label: &'static str,
    pub path: PathBuf,
    /// 主な指示ファイル（無いことも示す）
    pub main: bool,
}

impl ProjectFile {
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    }
}

pub fn project_files(dir: &Path) -> Vec<ProjectFile> {
    [
        ("CLAUDE.md", tr!("指示", "Instructions"), true),
        (
            ".claude/CLAUDE.md",
            tr!("指示（.claude）", "Instructions (.claude)"),
            false,
        ),
        (
            "CLAUDE.local.md",
            tr!("指示（個人用）", "Instructions (personal)"),
            false,
        ),
        (".claude/rules", tr!("ルール", "Rules"), false),
        (".claude/skills", tr!("スキル", "Skills"), false),
        (".claude/commands", tr!("コマンド", "Commands"), false),
        (
            ".claude/agents",
            tr!("サブエージェント", "Subagents"),
            false,
        ),
        (".claude/settings.json", tr!("設定", "Settings"), false),
        (
            ".claude/settings.local.json",
            tr!("設定（個人用）", "Settings (personal)"),
            false,
        ),
        (".mcp.json", "MCP", false),
    ]
    .into_iter()
    .map(|(p, label, main)| ProjectFile {
        adapter: "claude_code",
        label,
        path: dir.join(p),
        main,
    })
    .collect()
}

pub fn skill_dirs(project: Option<&Path>) -> Vec<(String, PathBuf, &'static str, bool)> {
    // (label, dir, source_kind, read_only)
    let c = config_dir();
    let mut v = vec![(
        tr!("Claude 個人スキル", "Claude personal skills").to_string(),
        c.join("skills"),
        "native_reference",
        false,
    )];
    v.push((
        tr!(
            "Claude claude.ai同期スキル（読取専用）",
            "Claude skills synced from claude.ai (read-only)"
        )
        .into(),
        c.join("skills/synced"),
        "vendor",
        true,
    ));
    if let Some(p) = project {
        v.push((
            tr!("Claude プロジェクトスキル", "Claude project skills").into(),
            p.join(".claude/skills"),
            "native_reference",
            false,
        ));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers_with(statusline: Option<&str>, otel: bool) -> Vec<SettingsLayer> {
        let mut j = json!({"hooks": {"Stop": [{"hooks": []}]}});
        if let Some(c) = statusline {
            j["statusLine"] = json!({"type": "command", "command": c, "padding": 1});
        }
        if otel {
            j["env"] = json!({"OTEL_METRICS_EXPORTER": "otlp"});
        }
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        std::fs::write(&p, serde_json::to_vec(&j).unwrap()).unwrap();
        let mut user = read_layer("ユーザー設定", p);
        user.user = true;
        vec![user]
    }

    fn input<'a>(layers: &'a [SettingsLayer], settings: &'a IntegrationSettings) -> PlanInput<'a> {
        PlanInput {
            bridge: Some(Path::new("/Applications/yoke app/bridge")),
            ingest_base: Some("http://127.0.0.1:5555"),
            run_id: "run_1",
            token: "tok",
            settings,
            allow_otel_override: false,
            layers,
            has_settings_flag: true,
            cli_version: Some("2.1.332 (Claude Code)"),
            supported_hooks: None,
            process_env_otel_keys: vec![],
            recall_file: None,
        }
    }

    #[test]
    fn recall_hook_is_added_for_compact_only() {
        let layers = layers_with(None, false);
        let st = IntegrationSettings::default();
        let f = Path::new("/data/runtime/run_1/after-compact.md");
        let mut i = input(&layers, &st);
        i.recall_file = Some(f);
        let plan = plan_integration(&i);
        assert!(plan.recall_after_compact);
        let ss = &plan.settings.clone().unwrap()["hooks"]["SessionStart"];
        assert_eq!(ss.as_array().unwrap().len(), 2);
        assert!(ss[0].get("matcher").is_none());
        assert_eq!(ss[1]["matcher"], "compact");
        assert_eq!(
            ss[1]["hooks"][0]["command"],
            "'/Applications/yoke app/bridge' recall '/data/runtime/run_1/after-compact.md'"
        );
        // hooks を使わない設定では足さない
        let off = IntegrationSettings {
            activity_events: false,
            ..IntegrationSettings::default()
        };
        let mut i = input(&layers, &off);
        i.recall_file = Some(f);
        assert!(!plan_integration(&i).recall_after_compact);
    }

    #[test]
    fn plan_wraps_existing_statusline_and_keeps_hooks() {
        let layers = layers_with(Some("~/bin/my status.sh"), false);
        let st = IntegrationSettings::default();
        let plan = plan_integration(&input(&layers, &st));
        assert_eq!(plan.statusline_mode, "wrap");
        let settings = plan.settings.clone().unwrap();
        assert_eq!(settings["statusLine"]["padding"], 1);
        assert!(
            settings["statusLine"]["command"]
                .as_str()
                .unwrap()
                .starts_with("'/Applications/yoke app/bridge'")
        );
        assert!(
            plan.env
                .iter()
                .any(|(k, v)| k == "YOKE_STATUSLINE_COMMAND" && v == "~/bin/my status.sh")
        );
        assert!(plan.notes.iter().any(|n| n.contains("既存のhooks")));
        // tokenは公開envに含めない
        assert!(
            !plan
                .env
                .iter()
                .any(|(_, v)| v.contains("tok") && !v.contains("token"))
        );
        assert!(!public_summary(&plan).to_string().contains("\"tok\""));
    }

    /// トークン計測と一緒に、権限モードの変化を知るためのイベント（logs）も yoke へ送る（DEC-20261202-confirm-mode-switch）
    #[test]
    fn telemetry_also_sends_mode_change_events_to_yoke() {
        let layers = layers_with(None, false);
        let st = IntegrationSettings::default();
        let plan = plan_integration(&input(&layers, &st));
        assert_eq!(plan.telemetry, "on");
        let env = |k: &str| {
            plan.env
                .iter()
                .find(|(x, _)| x == k)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(env("OTEL_LOGS_EXPORTER").as_deref(), Some("otlp"));
        assert!(
            env("OTEL_EXPORTER_OTLP_LOGS_ENDPOINT")
                .unwrap()
                .ends_with("/v1/logs")
        );
        assert_eq!(
            env("OTEL_EXPORTER_OTLP_LOGS_PROTOCOL").as_deref(),
            Some("http/protobuf")
        );
        // 本文・ツールの詳細を含める設定は入れない
        assert!(env("OTEL_LOG_USER_PROMPTS").is_none() && env("OTEL_LOG_TOOL_DETAILS").is_none());
        // トークンは公開しない env だけに入れる
        assert!(
            plan.secret_env
                .iter()
                .any(|(k, v)| k == "OTEL_EXPORTER_OTLP_LOGS_HEADERS"
                    && v.starts_with("x-yoke-token="))
        );
        assert!(
            public_summary(&plan)["envKeys"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k == "OTEL_LOGS_EXPORTER")
        );
    }

    #[test]
    fn existing_otel_blocks_telemetry_unless_allowed() {
        let layers = layers_with(None, true);
        let st = IntegrationSettings::default();
        let plan = plan_integration(&input(&layers, &st));
        assert_eq!(plan.telemetry, "blocked");
        assert!(!plan.env.iter().any(|(k, _)| k == "OTEL_METRICS_EXPORTER"));
        assert!(!plan.env.iter().any(|(k, _)| k == "OTEL_LOGS_EXPORTER"));
        let mut i = input(&layers, &st);
        i.allow_otel_override = true;
        let plan = plan_integration(&i);
        assert_eq!(plan.telemetry, "on");
    }

    #[test]
    fn hook_parsing_links_permission_to_pre_tool_use() {
        let pre = json!({"hook_event_name":"PreToolUse","session_id":"s1","prompt_id":"p1","tool_name":"Bash","tool_input":{"command":"npm test","description":"x"},"tool_use_id":"toolu_1"});
        let perm = json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{"description":"x","command":"npm test"}});
        let a = parse_hook(&pre);
        let b = parse_hook(&perm);
        let (
            HookKind::PreToolUse {
                input_digest: d1, ..
            },
            HookKind::PermissionRequest {
                input_digest: d2,
                summary,
                ..
            },
        ) = (a.kind, b.kind)
        else {
            panic!()
        };
        assert_eq!(d1, d2);
        assert_eq!(summary, "Bash: npm test");
        let skill = parse_hook(
            &json!({"hook_event_name":"PostToolUse","tool_name":"Skill","tool_input":{"skill":"project-review"},"tool_use_id":"t9"}),
        );
        assert_eq!(
            skill.skill_call,
            Some(("project-review".into(), Some("t9".into())))
        );
    }

    #[test]
    fn statusline_parsing_keeps_nulls_as_unknown() {
        let v = json!({"session_id":"s","model":{"id":"m","display_name":"M"},"cost":{"total_cost_usd":0.12},
            "context_window":{"used_percentage":null,"context_window_size":200000},
            "rate_limits":{"five_hour":{"used_percentage":42.5,"resets_at":1795600000}}});
        let o = parse_statusline(&v);
        assert_eq!(o.context, Some((None, Some(200000))));
        assert_eq!(o.context_tokens, None);
        assert_eq!(o.cost_usd, Some(0.12));
        // 今の会話の量は current_usage の入力の合計（出力は含めない）
        let v = json!({"context_window":{"used_percentage":12.0,"context_window_size":200000,"total_input_tokens":999,
            "current_usage":{"input_tokens":10,"output_tokens":50,"cache_creation_input_tokens":200,"cache_read_input_tokens":23790}}});
        assert_eq!(parse_statusline(&v).context_tokens, Some(24000));
        let v = json!({"context_window":{"used_percentage":null,"current_usage":null}});
        assert_eq!(parse_statusline(&v).context_tokens, None);
        assert_eq!(
            o.rate_limits,
            vec![(
                "five_hour".to_string(),
                Some(42.5),
                Some(1795600000),
                Some(300)
            )]
        );
        let none = parse_statusline(&json!({"session_id":"s"}));
        assert!(none.context.is_none() && none.rate_limits.is_empty() && none.cost_usd.is_none());
    }

    #[test]
    fn encoded_dir_matches_claude_convention() {
        assert_eq!(
            encoded_project_dir(Path::new("/Users/a/dev/x.y")),
            "-Users-a-dev-x-y"
        );
    }
}
