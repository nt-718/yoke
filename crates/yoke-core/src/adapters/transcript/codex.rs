use super::*;

impl Conversation {
    pub(super) fn feed_codex(&mut self, v: &Value) {
        let ts = v
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string);
        let p = &v["payload"];
        match (
            v.get("type").and_then(Value::as_str),
            p.get("type").and_then(Value::as_str),
        ) {
            (Some("response_item"), Some("message")) => {
                let role = p.get("role").and_then(Value::as_str).unwrap_or("");
                let kind = match role {
                    "user" => ItemKind::User,
                    "assistant" => ItemKind::Assistant,
                    _ => return,
                };
                let id = p.get("id").and_then(Value::as_str).map(str::to_string);
                let text: Vec<&str> = p["content"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|b| b.get("text").and_then(Value::as_str))
                            .collect()
                    })
                    .unwrap_or_default();
                let text = text.join("\n");
                // 環境情報・指示ファイルなど、CLIが自動で付ける入力は出さない
                if kind == ItemKind::User && is_codex_injected(&text) {
                    return;
                }
                let imgs: Vec<RawImage> = if kind == ItemKind::User {
                    p["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|b| b.get("type").and_then(Value::as_str) == Some("input_image"))
                        .map(|b| {
                            let url = b.get("image_url").and_then(Value::as_str).unwrap_or("");
                            match crate::domain::attachment::parse_data_url(url) {
                                Some((m, d)) => RawImage {
                                    media_type: Some(m.to_string()),
                                    data: Some(d.to_string()),
                                },
                                None => RawImage {
                                    media_type: None,
                                    data: None,
                                },
                            }
                        })
                        .collect()
                } else {
                    vec![]
                };
                let start = self.items.len();
                self.push_text(kind, id.clone(), ts.clone(), &text);
                self.attach_user_images(start, id.map(|i| format!("{i}-img")), ts, imgs);
            }
            (Some("response_item"), Some("reasoning")) => {
                let text: Vec<&str> = p["summary"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|b| b.get("text").and_then(Value::as_str))
                            .collect()
                    })
                    .unwrap_or_default();
                let id = p.get("id").and_then(Value::as_str).map(str::to_string);
                self.push_text(ItemKind::Thinking, id, ts, &text.join("\n\n"));
            }
            (
                Some("response_item"),
                Some(t @ ("function_call" | "custom_tool_call" | "local_shell_call")),
            ) => {
                let call_id = p
                    .get("call_id")
                    .or_else(|| p.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if call_id.is_empty() || self.tools.contains_key(&call_id) {
                    return;
                }
                let name = p
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(if t == "local_shell_call" {
                        "shell"
                    } else {
                        "tool"
                    })
                    .to_string();
                let args: Value = match t {
                    "function_call" => p
                        .get("arguments")
                        .and_then(Value::as_str)
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or(Value::Null),
                    "local_shell_call" => p["action"].clone(),
                    _ => Value::String(
                        p.get("input")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    ),
                };
                let tool = codex_tool(call_id, name, &args);
                let id = self.next_id("t");
                self.push(ConvItem {
                    id,
                    kind: ItemKind::Tool,
                    ts,
                    text: None,
                    tool: Some(tool),
                    images: vec![],
                    ctx: None,
                    cmd: None,
                    compact: false,
                    skill: false,
                });
            }
            (Some("response_item"), Some("function_call_output" | "custom_tool_call_output")) => {
                let call_id = p
                    .get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let raw = &p["output"];
                let (out, is_error) = codex_output(raw);
                self.attach_result(&call_id, ts.clone(), out, is_error, None);
            }
            (Some("event_msg"), Some("token_count")) => {
                // 直前の応答を作ったときの入力の量（キャッシュ分を含む）と窓の大きさ（DEC-20261210-context-size-breakdown）
                let info = &p["info"];
                if let Some(w) = info.get("model_context_window").and_then(Value::as_u64) {
                    self.ctx_window = Some(w);
                }
                let Some(tokens) = info["last_token_usage"]
                    .get("input_tokens")
                    .and_then(Value::as_u64)
                    .filter(|n| *n > 0)
                else {
                    return;
                };
                if self.last_ctx() == Some(tokens) {
                    return;
                }
                if let Some(last) = self.items.last_mut()
                    && last.kind != ItemKind::User
                    && last.ctx.is_none()
                {
                    last.ctx = Some(tokens);
                }
                self.push_ctx(CtxPoint {
                    ts,
                    tokens,
                    compact: false,
                });
            }
            (Some("event_msg"), Some("turn_aborted")) => {
                self.push_text(ItemKind::System, None, ts, interrupted_text())
            }
            (Some("event_msg"), Some("error")) => {
                let m = p
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or(tr!("エラー", "Error"));
                self.push_text(ItemKind::System, None, ts, m);
            }
            (Some("compacted"), _) => self.push_compact(None, ts),
            _ => {}
        }
    }
}

fn is_codex_injected(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("<environment_context>")
        || t.starts_with("<user_instructions>")
        || t.starts_with("<permissions")
        || t.starts_with("# AGENTS.md")
}

fn codex_tool(call_id: String, name: String, args: &Value) -> ToolCall {
    let mut t = ToolCall {
        call_id,
        name: name.clone(),
        title: String::new(),
        input: None,
        output: None,
        is_error: false,
        done: false,
        done_ts: None,
        rejected: false,
        path: None,
        diff: None,
        additions: 0,
        deletions: 0,
        ..Default::default()
    };
    if name == "apply_patch" {
        let patch = args
            .as_str()
            .map(str::to_string)
            .or_else(|| {
                args.get("input")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let (path, d) = codex_patch_diff(&patch);
        let (a, r) = count_diff(&d);
        t.title = path.clone().unwrap_or_else(|| "apply_patch".into());
        t.path = path;
        t.additions = a;
        t.deletions = r;
        t.diff = (!d.is_empty()).then_some(d);
        return t;
    }
    let cmd = args.get("command").or_else(|| args.get("cmd"));
    if let Some(cmd) = cmd {
        let line = match cmd {
            Value::Array(a) => {
                let parts: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
                // ["bash","-lc","…"] は実際のコマンドだけを出す
                if parts.len() == 3 && (parts[1] == "-lc" || parts[1] == "-c") {
                    parts[2].to_string()
                } else {
                    parts.join(" ")
                }
            }
            Value::String(s) => s.clone(),
            _ => String::new(),
        };
        t.title = one_line(&line, 160);
        t.input = Some(clip(&line, MAX_TOOL_IO));
        t.name = if name == "tool" || name == "local_shell_call" {
            "shell".into()
        } else {
            name
        };
        return t;
    }
    if let Some(s) = args.as_str() {
        t.title = one_line(s, 120);
        t.input = Some(clip(s, MAX_TOOL_IO));
    } else {
        t.title = args
            .as_object()
            .and_then(|o| o.values().find_map(Value::as_str))
            .map(|s| one_line(s, 120))
            .unwrap_or_default();
        t.input = pretty(args);
    }
    t
}

fn codex_output(raw: &Value) -> (Option<String>, bool) {
    // 出力は文字列、またはJSON文字列（{"output": "...", "metadata": {"exit_code": n}}）
    let s = match raw {
        Value::String(s) => s.clone(),
        Value::Null => return (None, false),
        other => other.to_string(),
    };
    if let Ok(v) = serde_json::from_str::<Value>(&s)
        && let Some(o) = v.get("output").and_then(Value::as_str)
    {
        let code = v["metadata"]["exit_code"].as_i64().unwrap_or(0);
        return (Some(o.to_string()), code != 0);
    }
    (Some(s), false)
}

fn codex_patch_diff(patch: &str) -> (Option<String>, Vec<DiffLine>) {
    let mut path = None;
    let mut out = vec![];
    for line in patch.lines() {
        if let Some(p) = line
            .strip_prefix("*** Update File: ")
            .or_else(|| line.strip_prefix("*** Add File: "))
            .or_else(|| line.strip_prefix("*** Delete File: "))
        {
            if path.is_none() {
                path = Some(p.trim().to_string());
            } else {
                out.push(DiffLine {
                    tag: "@".into(),
                    text: p.trim().to_string(),
                    old_no: None,
                    new_no: None,
                });
            }
            continue;
        }
        if line.starts_with("***") {
            continue;
        }
        if line.starts_with("@@") {
            out.push(DiffLine {
                tag: "@".into(),
                text: line.to_string(),
                old_no: None,
                new_no: None,
            });
            continue;
        }
        let (tag, text) = match line.chars().next() {
            Some('+') => ("+", &line[1..]),
            Some('-') => ("-", &line[1..]),
            Some(' ') => (" ", &line[1..]),
            _ => (" ", line),
        };
        out.push(DiffLine {
            tag: tag.into(),
            text: text.to_string(),
            old_no: None,
            new_no: None,
        });
        if out.len() >= MAX_DIFF_LINES {
            break;
        }
    }
    (path, out)
}
