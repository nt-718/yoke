use super::*;

impl Conversation {
    /// サブエージェントの呼出・裏のコマンドの結果に CLI が書く記録（`toolUseResult`）を読む（DEC-20261210-show-subagents-and-background）
    fn claude_result_extra(&mut self, call_id: &str, r: &Value) {
        let Some(&i) = self.tools.get(call_id) else {
            return;
        };
        let Some(t) = self.items[i].tool.as_mut() else {
            return;
        };
        let text = |k: &str| {
            r.get(k)
                .and_then(Value::as_str)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
        };
        let num = |k: &str| r.get(k).and_then(Value::as_u64);
        let mut task_id = None;
        if let Some(a) = t.agent.as_mut() {
            a.agent_id = text("agentId").or(a.agent_id.take());
            a.agent_type = text("agentType").or(a.agent_type.take());
            a.model = text("resolvedModel").or(a.model.take());
            a.duration_ms = num("totalDurationMs").or(a.duration_ms);
            a.total_tokens = num("totalTokens").or(a.total_tokens);
            a.tool_uses = num("totalToolUseCount").or(a.tool_uses);
            let launched = r.get("isAsync").and_then(Value::as_bool) == Some(true)
                || r.get("status").and_then(Value::as_str) == Some("async_launched");
            if launched {
                task_id = Some(a.agent_id.clone());
            } else if t.background.as_ref().is_some_and(|b| b.status.is_none()) {
                // 裏で頼んだが、CLI が前面で動かして結果まで返した
                t.background = None;
            }
        }
        if let Some(id) = text("backgroundTaskId") {
            task_id = Some(Some(id));
        }
        if let Some(id) = task_id {
            let bg = t.background.get_or_insert_with(Background::default);
            if bg.task_id.is_none() {
                bg.task_id = id;
            }
        }
        self.rev += 1;
    }

    /// 裏の作業の終わりの知らせを、呼出の項目に付ける。同じ知らせは何度も出るので、変わったときだけ
    fn apply_task_note(&mut self, note: TaskNote, ts: Option<String>) {
        let Some(&i) = note.tool_use_id.as_ref().and_then(|id| self.tools.get(id)) else {
            return;
        };
        let Some(t) = self.items[i].tool.as_mut() else {
            return;
        };
        let Some(bg) = t.background.as_mut() else {
            return;
        };
        if bg.status == note.status && bg.summary == note.summary {
            return;
        }
        if bg.task_id.is_none() {
            bg.task_id = note.task_id;
        }
        bg.status = note.status;
        bg.summary = note.summary;
        bg.ended_ts = ts;
        self.rev += 1;
    }

    // ---- Claude Code ----

    pub(super) fn feed_claude(&mut self, v: &Value) {
        // 権限モードの記録（表示する項目ではないので rev は変えない）
        if v.get("type").and_then(Value::as_str) == Some("permission-mode") {
            if let Some(m) = v.get("permissionMode").and_then(Value::as_str) {
                self.permission_mode = Some(m.to_string());
                self.permission_mode_rows += 1;
            }
            return;
        }
        if !self.sidechain && v.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            return;
        }
        // 裏の作業の終わりの知らせ（DEC-20261210-show-subagents-and-background）。キューに入った時点の行と、会話に入った時点の行の両方に出る
        let queued = match v.get("type").and_then(Value::as_str) {
            Some("queue-operation") => v.get("content").and_then(Value::as_str),
            Some("attachment") => v["attachment"].get("prompt").and_then(Value::as_str),
            _ => None,
        };
        if let Some(text) = queued {
            if let Some(note) = parse_task_notification(text) {
                let ts = v
                    .get("timestamp")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.apply_task_note(note, ts);
            }
            return;
        }
        if v.get("type").and_then(Value::as_str) == Some("user")
            && let Some(m) = v.get("permissionMode").and_then(Value::as_str)
        {
            self.permission_mode = Some(m.to_string());
            self.permission_mode_rows += 1;
        }
        let ts = v
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string);
        let uuid = v.get("uuid").and_then(Value::as_str).map(str::to_string);
        let is_meta = v.get("isMeta").and_then(Value::as_bool) == Some(true);
        match v.get("type").and_then(Value::as_str) {
            Some("user") => {
                let content = &v["message"]["content"];
                if let Some(s) = content.as_str() {
                    if !is_meta {
                        self.claude_user_text(uuid, ts, s);
                    } else {
                        self.note_skill_body(s);
                    }
                    return;
                }
                let Some(blocks) = content.as_array() else {
                    return;
                };
                let start = self.items.len();
                let mut imgs = vec![];
                for (k, b) in blocks.iter().enumerate() {
                    match b.get("type").and_then(Value::as_str) {
                        Some("image") if !is_meta => {
                            let src = &b["source"];
                            let base64 = src.get("type").and_then(Value::as_str) == Some("base64");
                            imgs.push(RawImage {
                                media_type: src
                                    .get("media_type")
                                    .and_then(Value::as_str)
                                    .map(str::to_string),
                                data: src
                                    .get("data")
                                    .and_then(Value::as_str)
                                    .filter(|_| base64)
                                    .map(str::to_string),
                            });
                        }
                        Some("text") if is_meta => {
                            self.note_skill_body(
                                b.get("text").and_then(Value::as_str).unwrap_or(""),
                            );
                        }
                        Some("text") => {
                            let id = uuid.as_ref().map(|u| format!("{u}-{k}"));
                            self.claude_user_text(
                                id,
                                ts.clone(),
                                b.get("text").and_then(Value::as_str).unwrap_or(""),
                            );
                        }
                        Some("tool_result") => {
                            let call_id = b
                                .get("tool_use_id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let output = tool_result_text(&b["content"]);
                            let is_error =
                                b.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                            let diff = v
                                .get("toolUseResult")
                                .and_then(|r| r.get("structuredPatch"))
                                .and_then(structured_patch);
                            self.attach_result(&call_id, ts.clone(), output, is_error, diff);
                            if let Some(r) = v.get("toolUseResult").filter(|r| r.is_object()) {
                                self.claude_result_extra(&call_id, r);
                            }
                        }
                        _ => {}
                    }
                }
                let id = uuid.as_ref().map(|u| format!("{u}-img"));
                self.attach_user_images(start, id, ts, imgs);
            }
            Some("assistant") => {
                self.note_claude_usage(&v["message"], ts.clone());
                let Some(blocks) = v["message"]["content"].as_array() else {
                    return;
                };
                for (k, b) in blocks.iter().enumerate() {
                    let id = uuid.as_ref().map(|u| format!("{u}-{k}"));
                    match b.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            let t = b.get("text").and_then(Value::as_str).unwrap_or("");
                            if t.trim() != "(no content)" {
                                self.push_text(ItemKind::Assistant, id, ts.clone(), t);
                            }
                        }
                        Some("thinking") => {
                            self.push_text(
                                ItemKind::Thinking,
                                id,
                                ts.clone(),
                                b.get("thinking").and_then(Value::as_str).unwrap_or(""),
                            );
                        }
                        Some("tool_use") => {
                            let call_id = b
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            if call_id.is_empty() || self.tools.contains_key(&call_id) {
                                continue;
                            }
                            let name = b
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("tool")
                                .to_string();
                            let mut tool = claude_tool(call_id, name, &b["input"]);
                            tool.action = tool_action(
                                &tool.name,
                                &b["input"],
                                v.get("cwd").and_then(Value::as_str),
                            );
                            let id = id.unwrap_or_else(|| self.next_id("t"));
                            self.push(ConvItem {
                                id,
                                kind: ItemKind::Tool,
                                ts: ts.clone(),
                                text: None,
                                tool: Some(tool),
                                images: vec![],
                                ctx: None,
                                cmd: None,
                                compact: false,
                                skill: false,
                            });
                        }
                        _ => {}
                    }
                }
            }
            Some("system") => {
                let sub = v.get("subtype").and_then(Value::as_str).unwrap_or("");
                let level = v.get("level").and_then(Value::as_str).unwrap_or("");
                if sub == "compact_boundary" {
                    let pre = v
                        .get("compactMetadata")
                        .and_then(|m| m.get("preTokens"))
                        .and_then(Value::as_u64)
                        .or_else(|| self.last_ctx());
                    if let Some(tokens) = pre {
                        self.push_ctx(CtxPoint {
                            ts: ts.clone(),
                            tokens,
                            compact: true,
                        });
                    }
                    self.last_msg_id = None;
                    self.pending_ctx = None;
                    self.push_compact(uuid, ts);
                } else if level == "error" || sub == "api_error" {
                    let c = v
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or(tr!("エラー", "Error"));
                    self.push_text(ItemKind::System, uuid, ts, c);
                }
            }
            _ => {}
        }
    }

    fn claude_user_text(&mut self, id: Option<String>, ts: Option<String>, s: &str) {
        let s = s.trim();
        if s.is_empty() || s.starts_with("<system-reminder>") || s.starts_with("Caveat:") {
            return;
        }
        // 裏の作業の終わりの知らせが依頼として届いた行（DEC-20261210-show-subagents-and-background）。発言としては出さず、呼出の項目に付ける
        if s.starts_with("<task-notification>") {
            if let Some(note) = parse_task_notification(s) {
                self.apply_task_note(note, ts);
            }
            return;
        }
        if s.starts_with("[Request interrupted by user") {
            self.push_text(ItemKind::System, id, ts, interrupted_text());
            return;
        }
        // スラッシュコマンドの記録（/model 等）とその出力
        if let Some(name) = between(s, "<command-name>", "</command-name>") {
            let args = between(s, "<command-args>", "</command-args>").unwrap_or_default();
            let line = format!("{} {}", name.trim(), args.trim());
            let before = self.items.len();
            self.push_text(ItemKind::System, id, ts, line.trim());
            if self.items.len() > before
                && let Some(it) = self.items.last_mut()
            {
                it.cmd = Some(name.trim().to_string());
            }
            return;
        }
        if let Some(out) = between(s, "<local-command-stdout>", "</local-command-stdout>") {
            self.push_text(ItemKind::System, id, ts, &out);
            return;
        }
        if s.starts_with("<local-command-stderr>") || s.starts_with("<command-message>") {
            return;
        }
        self.push_text(ItemKind::User, id, ts, s);
    }

    // ---- Codex ----
}

fn claude_tool(call_id: String, name: String, input: &Value) -> ToolCall {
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
    match name.as_str() {
        "Bash" => {
            let cmd = str_field(input, "command");
            t.title = one_line(cmd, 160);
            let desc = one_line(str_field(input, "description"), 160);
            t.description = (!desc.is_empty()).then_some(desc);
            t.input = Some(clip(cmd, MAX_TOOL_IO));
            if input.get("run_in_background").and_then(Value::as_bool) == Some(true) {
                t.background = Some(Background::default());
            }
        }
        "Read" | "NotebookRead" => {
            t.path = Some(str_field(input, "file_path").to_string());
            t.title = str_field(input, "file_path").to_string();
        }
        "Write" => {
            let path = str_field(input, "file_path");
            t.path = Some(path.to_string());
            t.title = path.to_string();
            let content = str_field(input, "content");
            let d = whole_file_diff(content);
            let (a, r) = count_diff(&d);
            t.additions = a;
            t.deletions = r;
            t.diff = Some(d);
        }
        "Edit" | "MultiEdit" | "NotebookEdit" => {
            let path = str_field(input, "file_path");
            t.path = Some(path.to_string());
            t.title = path.to_string();
            let mut d = vec![];
            if let Some(edits) = input.get("edits").and_then(Value::as_array) {
                for e in edits {
                    d.extend(replace_diff(
                        str_field(e, "old_string"),
                        str_field(e, "new_string"),
                    ));
                }
            } else {
                d = replace_diff(
                    str_field(input, "old_string"),
                    str_field(input, "new_string"),
                );
            }
            let (a, r) = count_diff(&d);
            t.additions = a;
            t.deletions = r;
            t.diff = (!d.is_empty()).then_some(d);
        }
        "Glob" | "Grep" => {
            let path = str_field(input, "path");
            t.title = if path.is_empty() {
                str_field(input, "pattern").to_string()
            } else {
                format!("{}  ({path})", str_field(input, "pattern"))
            };
        }
        "WebFetch" => t.title = str_field(input, "url").to_string(),
        "WebSearch" => t.title = str_field(input, "query").to_string(),
        "Task" | "Agent" => {
            t.title = str_field(input, "description").to_string();
            t.input = Some(clip(str_field(input, "prompt"), MAX_TOOL_IO));
            let opt = |k: &str| {
                Some(str_field(input, k))
                    .filter(|x| !x.is_empty())
                    .map(str::to_string)
            };
            t.agent = Some(AgentCall {
                agent_type: opt("subagent_type"),
                model: opt("model"),
                ..Default::default()
            });
            if input.get("run_in_background").and_then(Value::as_bool) == Some(true) {
                t.background = Some(Background::default());
            }
        }
        // スキルの呼出（DEC-20261210-show-subagents-and-background）：名前を要約に、引数を入力に
        "Skill" => {
            t.title = ["skill", "command", "name"]
                .iter()
                .map(|k| str_field(input, k))
                .find(|x| !x.is_empty())
                .unwrap_or("")
                .trim_start_matches('/')
                .to_string();
            let args = str_field(input, "args").trim();
            t.input = (!args.is_empty()).then(|| clip(args, MAX_TOOL_IO));
        }
        "TodoWrite" => {
            let todos = input
                .get("todos")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            t.title = trf!("{}件", "{} items", todos.len());
            let list: Vec<String> = todos
                .iter()
                .map(|x| {
                    let mark = match str_field(x, "status") {
                        "completed" => "[x]",
                        "in_progress" => "[-]",
                        _ => "[ ]",
                    };
                    format!("{mark} {}", str_field(x, "content"))
                })
                .collect();
            t.input = Some(list.join("\n"));
        }
        _ => {
            t.title = input
                .as_object()
                .and_then(|o| o.values().find_map(Value::as_str))
                .map(|s| one_line(s, 120))
                .unwrap_or_default();
            t.input = pretty(input);
        }
    }
    t
}
