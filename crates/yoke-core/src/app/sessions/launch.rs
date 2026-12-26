use super::*;

impl Core {
    pub fn session_launch(&self, request_id: &str, plan_id: &str) -> Result<Value> {
        idempotent(
            self,
            request_id,
            "session_launch",
            &json!({ "planId": plan_id }),
            || self.launch_from_plan(request_id, plan_id, None),
        )
    }

    /// attach：管理実行の親・担当として記録する（DEC-20261226-task-orchestration）。
    /// 管理実行の計画は、その口（execution_start・delegate・resume）からだけ起動できる
    pub(crate) fn launch_from_plan(
        &self,
        request_id: &str,
        plan_id: &str,
        attach: Option<&Attach>,
    ) -> Result<Value> {
        let plan = take_plan(self, plan_id, "launch")?;
        if plan["managed"]["role"].as_str() != attach.map(Attach::role) {
            return Err(AppError::conflict(tr!(
                "この計画は「任せる」ためのものです。タスクの画面から始めてください",
                "This plan is for handing off work. Start it from the task screen"
            )));
        }
        let task_id = plan["taskId"].as_str().unwrap_or("").to_string();
        let adapter = Adapter::parse(plan["adapter"].as_str().unwrap_or(""))
            .ok_or_else(|| AppError::internal("adapter"))?;
        let cfg: ProfileConfig = serde_json::from_value(plan["config"].clone())?;
        if let Some(source) = plan.get("forkSource").filter(|v| v.is_object()) {
            let exists: bool = self.db.with(|c| Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM runs r JOIN sessions s ON s.id=r.session_id WHERE r.id=?1 AND s.task_id=?2)",
                params![source["runId"].as_str(), task_id], |r| r.get(0)
            )?))?;
            if !exists {
                return Err(AppError::conflict(tr!(
                    "分岐元の会話がなくなりました。もう一度選んでください",
                    "The source conversation no longer exists. Select it again"
                )));
            }
        }
        // 計画後に対象が変わっていれば再解決を求める
        if let (Some(pid), Some(rev)) =
            (plan["profileId"].as_str(), plan["profileRevision"].as_i64())
        {
            let (cur, _, _) = self.load_profile(pid)?;
            if cur != rev {
                return Err(AppError::conflict(tr!(
                    "計画後にエージェントの設定が変更されました。もう一度プレビューしてください",
                    "The agent's settings changed after planning. Preview again"
                )));
            }
        }
        let (exe_id, exe, version, caps, flags) = self.selected_executable(adapter)?;
        if exe.to_string_lossy() != plan["executablePath"].as_str().unwrap_or("")
            || version.as_deref() != plan["executableVersion"].as_str()
        {
            return Err(AppError::conflict(tr!(
                "計画後に実行ファイルが変わりました。もう一度プレビューしてください",
                "The executable changed after planning. Preview again"
            )));
        }
        let cwd = PathBuf::from(plan["cwd"].as_str().unwrap_or(""));
        if !cwd.is_dir() {
            return Err(AppError::validation(tr!(
                "作業フォルダが存在しません",
                "The working folder doesn't exist"
            )));
        }
        if let Some(uid) = plan["unitId"].as_str() {
            // 計画後に片付けられたテーマでは起動しない
            self.unit_for_launch(uid, plan["projectId"].as_str().unwrap_or(""))?;
        }
        let prompt_text: Option<String> = match plan["initialPromptHash"].as_str() {
            Some(h) => {
                let given = plan["initialPromptGiven"] == json!(true);
                let objective: String = match plan["initialPromptAutomationId"].as_str() {
                    _ if given => self.pending_prompts.lock().remove(plan_id).ok_or_else(|| {
                        AppError::conflict(tr!(
                            "最初のメッセージが見つかりません。もう一度送ってください",
                            "The first message was not found. Send it again"
                        ))
                    })?,
                    Some(aid) => self.automation_prompt(aid)?,
                    None => self.db.with(|c| {
                        c.query_row("SELECT objective FROM tasks WHERE id=?1", [&task_id], |r| {
                            r.get(0)
                        })
                        .map_err(|_| {
                            AppError::not_found(tr!("タスクが見つかりません", "Task not found"))
                        })
                    })?,
                };
                let text = initial_prompt::clean_text(&objective);
                if crate::util::sha256_hex(text.as_bytes()) != h {
                    return Err(AppError::conflict(tr!(
                        "計画後に依頼文が変更されました。もう一度プレビューしてください",
                        "The request changed after planning. Preview again"
                    )));
                }
                Some(text)
            }
            None => None,
        };
        let mut knowledge_revs = vec![];
        let mut knowledge_layers = vec![];
        let mut pack = String::new();
        // 必要なときだけ渡す知識（DEC-20261205-layered-knowledge）：（スキル名, SKILL.md）
        let mut knowledge_skills: Vec<(String, String)> = vec![];
        for k in plan["knowledge"].as_array().cloned().unwrap_or_default() {
            let id = k["id"].as_str().unwrap_or("");
            let item = self.knowledge_get(id)?;
            if item["contentHash"] != k["hash"] {
                return Err(AppError::conflict(tr!(
                    "計画後に選択した知識が更新されました。もう一度プレビューしてください",
                    "The selected knowledge was updated after planning. Preview again"
                )));
            }
            knowledge_revs.push((id.to_string(), item["revision"].as_i64().unwrap_or(1)));
            knowledge_layers
                .push(json!({ "id": id, "layer": k["layer"], "delivery": k["delivery"] }));
            let title = item["title"].as_str().unwrap_or("");
            let body = item["body"].as_str().unwrap_or("").trim();
            match k["skill"].as_str() {
                Some(name) => {
                    let desc = crate::domain::knowledge_layers::description(
                        title,
                        item["useWhen"].as_str(),
                    );
                    knowledge_skills.push((
                        name.to_string(),
                        crate::domain::knowledge_layers::skill_md(name, &desc, title, body),
                    ));
                }
                None => pack.push_str(&format!("## {title}\n\n{body}\n\n")),
            }
        }
        let planned_tools = plan["tools"].as_array().cloned().unwrap_or_default();
        let (tools_text, tool_revs) = self.tools_text_for(&planned_tools)?;
        let skill_revs: Vec<(String, i64)> = cfg
            .skill_ids
            .iter()
            .filter_map(|sid| {
                self.db
                    .with(|c| {
                        Ok(
                            c.query_row("SELECT revision FROM skills WHERE id=?1", [sid], |r| {
                                r.get::<_, i64>(0)
                            })
                            .ok(),
                        )
                    })
                    .ok()
                    .flatten()
                    .map(|r| (sid.clone(), r))
            })
            .collect();
        let resolved = ResolvedProfile {
            profile_id: plan["profileId"].as_str().map(str::to_string),
            profile_revision: plan["profileRevision"].as_i64(),
            config: cfg.clone(),
            items: {
                let mut items = profile::resolve_items(
                    &cfg,
                    &caps,
                    self.bridge_path.is_some() && self.ingest_base().is_some(),
                );
                profile::mark_layered_knowledge(
                    &mut items,
                    knowledge_layers
                        .iter()
                        .filter(|k| k["layer"] != "agent")
                        .count(),
                    knowledge_layers
                        .iter()
                        .filter(|k| k["layer"] == "agent")
                        .count(),
                );
                items
            },
            knowledge_revisions: knowledge_revs,
            skill_revisions: skill_revs,
            tool_revisions: tool_revs,
            knowledge_layers,
            resolved_at: now_str(),
        };

        let run_id = new_id("run");
        let now_s = now_str();
        let resume_sid = plan["resumeSessionId"].as_str().map(str::to_string);
        let session_id = resume_sid.clone().unwrap_or_else(|| new_id("ses"));
        let token = random_token();

        // 連携（Claude）
        let mut env_set: Vec<(String, String)> = vec![];
        let mut args: Vec<String> = vec![];
        let mut integration_public = json!({});
        let mut session_skills: Vec<String> = vec![];
        let mut context_isolated = false;
        // yoke自体がCLIのセッション内（ターミナル等）から起動された場合に、親セッション固有の変数を子へ渡さない。
        // CLAUDE_CODE_USE_BEDROCK等のユーザー設定は渡す。
        let mut env_remove: Vec<String> =
            PARENT_SESSION_ENV.iter().map(|s| s.to_string()).collect();
        env_remove.extend(
            [
                "YOKE_RUN_TOKEN",
                "YOKE_INGEST_URL",
                "YOKE_RUN_ID",
                "YOKE_STATUSLINE_COMMAND",
                "YOKE_CONTROL_TOKEN",
                "YOKE_CONTROL_SOCKET",
            ]
            .map(String::from),
        );
        // yoke-cli から「このrunからの操作」と分かるように、run専用のトークンと制御ソケットの場所を渡す
        if let Some(sock) = self.control_socket_path() {
            env_set.push((
                "YOKE_CONTROL_TOKEN".into(),
                self.control_issue_token(&run_id),
            ));
            env_set.push((
                "YOKE_CONTROL_SOCKET".into(),
                sock.to_string_lossy().to_string(),
            ));
        }
        if let Some(m) = &cfg.model {
            args.push("--model".into());
            args.push(m.clone());
        }
        // 役割の指示（エージェント定義のAGENT.md相当）と選択した知識。新規起動ではエージェント名を見出しに入れる
        let agent_name = if plan["resumeSessionId"].is_null() {
            plan["profileName"].as_str()
        } else {
            None
        };
        let sys_text = profile::system_text(&cfg, agent_name, &pack, &tools_text);
        // 作業場所の案内（DEC-20261203-try-on-main-clone）：役割の指示などの後ろに足す
        let guide = self
            .workspace_place(
                plan["projectId"].as_str().unwrap_or(""),
                &cwd,
                plan["unitId"].as_str(),
                plan["worktreeId"].as_str(),
                &format!("run:{run_id}"),
            )
            .map(|p| workspace_guide::text(&p));
        let sys_text = match (sys_text, &guide) {
            (Some(a), Some(g)) => Some(format!("{a}\n\n{g}")),
            (None, Some(g)) => Some(g.clone()),
            (a, None) => a,
        };
        // 管理実行の進め方。計画は DB で管理するので、作業フォルダの計画ファイルは作らない
        let assets: Vec<Asset> =
            serde_json::from_value(plan["managed"]["assets"].clone()).unwrap_or_default();
        let managed_guide = attach.map(|a| a.guide(&assets));
        // 作業の計画（DEC-20261212-dashboard-waiting-consistency）：作業フォルダで起動したら、タスクの計画の雛形を置き（なければ）、従い方を渡す
        let plan_guide = match plan["unitId"].as_str() {
            _ if managed_guide.is_some() => managed_guide.clone(),
            Some(_) if !task_id.is_empty() => {
                self.ensure_work_plan(&cwd, &task_id);
                Some(work_plan::instructions(&work_plan::file_rel(&task_id)))
            }
            _ => None,
        };
        let sys_text = match (sys_text, plan_guide) {
            (Some(a), Some(g)) => Some(format!("{a}\n\n{g}")),
            (None, Some(g)) => Some(g),
            (a, None) => a,
        };
        if adapter == Adapter::ClaudeCode {
            let layers = claude::settings_layers(Some(&cwd));
            let known: std::collections::BTreeSet<String> = flags.into_iter().collect();
            let hook_events = self.hook_events_for(&exe_id);
            // 圧縮の後に戻す依頼（DEC-20261205-reinject-first-request）。最初のメッセージ、なければタスクの依頼文
            let recall_request = match &prompt_text {
                Some(t) => t.clone(),
                None => self.db.with(|c| {
                    Ok(
                        c.query_row("SELECT objective FROM tasks WHERE id=?1", [&task_id], |r| {
                            r.get::<_, String>(0)
                        })
                        .unwrap_or_default(),
                    )
                })?,
            };
            let task_title: String = self.db.with(|c| {
                Ok(
                    c.query_row("SELECT title FROM tasks WHERE id=?1", [&task_id], |r| {
                        r.get(0)
                    })
                    .unwrap_or_default(),
                )
            })?;
            let recall_file = match initial_prompt::recall_text(&task_title, &recall_request) {
                Some(t) => {
                    let f = self.paths.runtime.join(&run_id).join("after-compact.md");
                    crate::adapters::filesystem::write_private(&f, t.as_bytes())?;
                    Some(f)
                }
                None => None,
            };
            let ip = claude::plan_integration(&claude::PlanInput {
                bridge: self.bridge_path.as_deref(),
                ingest_base: self.ingest_base().as_deref(),
                run_id: &run_id,
                token: &token,
                settings: &cfg.integration_settings,
                allow_otel_override: plan["allowOtelOverride"].as_bool().unwrap_or(false),
                layers: &layers,
                has_settings_flag: known.contains("--settings"),
                cli_version: version.as_deref(),
                supported_hooks: hook_events.as_ref(),
                process_env_otel_keys: process_otel_keys(),
                recall_file: recall_file.as_deref(),
            });
            if let Some(native) = plan["resumeNativeId"].as_str() {
                args.push("--resume".into());
                args.push(native.into());
            }
            if let Some(s) = &ip.settings {
                let dir = self.paths.runtime.join(&run_id);
                let f = dir.join("claude-settings.json");
                crate::adapters::filesystem::write_private(
                    &f,
                    serde_json::to_string_pretty(s)?.as_bytes(),
                )?;
                args.push("--settings".into());
                args.push(f.to_string_lossy().to_string());
            }
            if let Some(t) = &sys_text {
                args.push("--append-system-prompt".into());
                args.push(t.clone());
            }
            // CLIが自分で読み込む文脈を絞る（DEC-20261128-agent-only-knowledge）。yokeの --settings（hooks・status line）と --plugin-dir は残る
            let context_args = profile::claude_context_args(&cfg.cli_context);
            if !context_args.is_empty()
                && known.contains("--setting-sources")
                && known.contains("--strict-mcp-config")
            {
                args.extend(context_args);
                env_set.push((profile::CLAUDE_DISABLE_AUTO_MEMORY_ENV.into(), "1".into()));
                context_isolated = true;
            }
            // エージェントに紐づけたスキルを、このセッションだけのプラグインとして読み込む（DEC-20261128-agent-skills-per-session）
            if (!cfg.skill_ids.is_empty() || !knowledge_skills.is_empty())
                && known.contains(probe::CLAUDE_PLUGIN_DIR)
            {
                let dir = self.paths.runtime.join(&run_id).join("skills-plugin");
                session_skills = self.build_session_skill_plugin(
                    &dir,
                    &cfg.skill_ids,
                    &knowledge_skills,
                    plan["profileName"].as_str(),
                )?;
                if !session_skills.is_empty() {
                    args.push(probe::CLAUDE_PLUGIN_DIR.into());
                    args.push(dir.to_string_lossy().to_string());
                }
            }
            if ip.telemetry == "on" {
                env_remove.extend(
                    [
                        "OTEL_EXPORTER_OTLP_ENDPOINT",
                        "OTEL_EXPORTER_OTLP_HEADERS",
                        "OTEL_EXPORTER_OTLP_PROTOCOL",
                        // yoke へ送るイベントに本文・ツールの詳細を含めない（DEC-20261202-confirm-mode-switch）
                        "OTEL_LOG_USER_PROMPTS",
                        "OTEL_LOG_TOOL_DETAILS",
                    ]
                    .map(String::from),
                );
            }
            env_set.extend(ip.env.iter().cloned());
            env_set.extend(ip.secret_env.iter().cloned());
            integration_public = claude::public_summary(&ip);
            integration_public["sessionSkills"] = json!(session_skills);
            integration_public["cliContext"] = json!(if context_isolated {
                cfg.cli_context.as_str()
            } else {
                profile::CLI_CONTEXT_ALL
            });
        }
        if adapter == Adapter::Codex
            && let Some(t) = &sys_text
        {
            args.push("-c".into());
            args.push(profile::codex_instructions_arg(t));
        }
        // 自動で圧縮する量（DEC-20261205-auto-compact-threshold）。計画で決めた引数をそのまま使う
        let launch_args: Vec<String> = plan["autocompactArgs"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        args.extend(launch_args.iter().cloned());
        args.extend(cfg.extra_argv.iter().cloned());
        // 最初のメッセージは最後に `--` を挟んで渡す（`-` で始まる本文をオプションとして読ませない）
        if let Some(t) = &prompt_text {
            args.extend(initial_prompt::argv(t));
        }
        let extra_dirs = self.extra_path_dirs();
        let mut path_env = probe::launch_path(&exe, &extra_dirs);
        // 起動中のアプリの yoke-cli を先頭に置く（~/.local/bin のリンクがない・古い版を指していても、
        // run から同じ版の yoke-cli を呼べるように。DEC-20261128-assistant-and-proposals）。フォルダには yoke-cli のリンクだけがある
        if let Some(dir) = self
            .bundled_cli_dir()
            .filter(|_| self.control_socket_path().is_some())
        {
            path_env = format!("{}:{path_env}", dir.to_string_lossy());
        }
        env_set.push(("PATH".into(), path_env));
        env_set.push(("TERM".into(), "xterm-256color".into()));
        env_set.push(("COLORTERM".into(), "truecolor".into()));
        env_set.push(("TERM_PROGRAM".into(), "yoke".into()));
        let lang_ok = std::env::var("LANG")
            .map(|l| l.to_uppercase().contains("UTF-8") || l.to_uppercase().contains("UTF8"))
            .unwrap_or(false);
        if !lang_ok {
            env_set.push(("LANG".into(), "en_US.UTF-8".into()));
        }

        let argv_public = public_argv(
            adapter,
            &cfg,
            plan["resumeNativeId"].as_str(),
            integration_public["hooksRegistered"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
                || integration_public["statuslineMode"] == "wrap"
                || integration_public["statuslineMode"] == "new",
            instructions_chars(&cfg),
            pack.chars().count(),
            planned_tools.len(),
            context_isolated,
            session_skills.len(),
            prompt_text.as_ref().map_or(0, |t| t.chars().count()),
            guide.is_some() || managed_guide.is_some(),
            &launch_args,
        );
        let base_ref = plan["baseRef"].as_str().map(str::to_string);
        let base_commit = plan["baseCommit"].as_str().map(str::to_string);
        let mut managed_id: Option<String> = None;
        self.db.tx(|tx| {
            let name = plan["sessionName"].as_str();
            if resume_sid.is_none() {
                tx.execute(
                    "INSERT INTO sessions(id, task_id, adapter, profile_snapshot_json, title, created_at) VALUES(?1,?2,?3,?4,?5,?6)",
                    params![session_id, task_id, adapter.as_str(), serde_json::to_string(&resolved)?, name, now_s],
                )?;
            } else if name.is_some() {
                tx.execute("UPDATE sessions SET title=?2 WHERE id=?1", params![session_id, name])?;
            }
            if let Some(source) = plan.get("forkSource").filter(|v| v.is_object()) {
                tx.execute(
                    "INSERT INTO session_forks(session_id, source_run_id, source_item_id, created_at) VALUES(?1,?2,?3,?4)",
                    params![session_id, source["runId"].as_str(), source["itemId"].as_str(), now_s],
                )?;
            }
            tx.execute(
                "INSERT INTO runs(id, session_id, worktree_id, launch_request_id, adapter, executable_path, argv_public_json, cwd, base_ref, base_commit, process_state, started_at, capability_snapshot_json, integration_json, unit_id, ctx_estimate_json)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'starting',?11,?12,?13,?14,?15)",
                params![
                    run_id,
                    session_id,
                    plan["worktreeId"].as_str(),
                    request_id,
                    adapter.as_str(),
                    exe.to_string_lossy(),
                    serde_json::to_string(&argv_public)?,
                    cwd.to_string_lossy(),
                    base_ref,
                    base_commit,
                    now_s,
                    serde_json::to_string(&caps)?,
                    integration_public.to_string(),
                    plan["unitId"].as_str(),
                    plan.get("contextEstimate").filter(|v| v.is_object()).map(|v| v.to_string())
                ],
            )?;
            // 管理実行との対応は、子が最初の要求を送る前（プロセスの起動の前）に保存する
            if let Some(a) = attach {
                managed_id = Some(self.execution_bind(
                    tx,
                    a,
                    &task_id,
                    prompt_text.as_deref().unwrap_or(""),
                    &session_id,
                    &run_id,
                    &assets,
                )?);
            }
            // アーカイブしたタスクで起動したら、アーカイブを戻す（作業を再開したため。DEC-20261127-archive-instead-of-status）
            tx.execute(
                "UPDATE tasks SET archived_at=NULL, revision=revision+1, updated_at=?2 WHERE id=?1 AND archived_at IS NOT NULL",
                params![task_id, now_s],
            )?;
            Ok(())
        })?;
        self.tokens.lock().insert(
            token.clone(),
            TokenEntry {
                run_id: run_id.clone(),
                expires: None,
            },
        );
        self.activity
            .lock()
            .insert(run_id.clone(), RunActivity::default());

        let spec = LaunchSpec {
            run_id: run_id.clone(),
            program: exe.clone(),
            args,
            cwd: cwd.clone(),
            env_set,
            env_remove,
            rows: plan["rows"].as_u64().unwrap_or(40) as u16,
            cols: plan["cols"].as_u64().unwrap_or(120) as u16,
        };
        match self.supervisor.spawn(spec) {
            Ok(sp) => {
                let mut fx_state = self.activity.lock();
                let st = fx_state.entry(run_id.clone()).or_default();
                activity::reduce(st, Signal::ProcessRunning);
                let snapshot = serde_json::to_string(&*st)?;
                drop(fx_state);
                self.db.with(|c| {
                    c.execute(
                        "UPDATE runs SET pid=?2, process_group_id=?3, process_identity_json=?4, process_state='running', activity_json=?5 WHERE id=?1 AND process_state='starting'",
                        params![run_id, sp.pid, sp.pgid, serde_json::to_string(&sp.identity)?, snapshot],
                    )?;
                    Ok(())
                })?;
                self.record_process_event(&run_id, EventType::ProcessStarted, json!({ "pid": sp.pid, "executableName": crate::adapters::probe::exe_name(adapter), "cwdLabel": crate::util::display_path(&cwd) }));
            }
            Err(e) => {
                self.tokens.lock().remove(&token);
                self.control_revoke_tokens(&run_id);
                let msg = trf!("起動に失敗しました: {e}", "Failed to start: {e}");
                let mut fx_state = self.activity.lock();
                let st = fx_state.entry(run_id.clone()).or_default();
                let fx = activity::reduce(
                    st,
                    Signal::ProcessFailed {
                        message: msg.clone(),
                    },
                );
                drop(fx_state);
                self.db.tx(|tx| {
                    tx.execute("UPDATE runs SET process_state='failed', failure_message=?2, ended_at=?3 WHERE id=?1", params![run_id, msg, now_str()])?;
                    for a in &fx.opened {
                        tx.execute(
                            "INSERT OR IGNORE INTO attention_requests(id, run_id, native_request_id, kind, state, summary, created_at) VALUES(?1,?2,?3,?4,'open',?5,?6)",
                            params![new_id("att"), run_id, a.request_id, a.kind.as_str(), a.summary, now_str()],
                        )?;
                    }
                    Ok(())
                })?;
                let _ = std::fs::remove_dir_all(self.paths.runtime.join(&run_id));
                self.emit("runs", Some(&run_id));
                if attach.is_some()
                    && let Err(e) = self.execution_run_failed(&run_id)
                {
                    log::warn!("managed run failure not recorded: {e:?}");
                }
                return Err(AppError::process(msg));
            }
        }
        self.emit("sessions", Some(&session_id));
        self.emit("runs", Some(&run_id));
        self.emit("tasks", Some(&task_id));
        if let Some(id) = &managed_id {
            self.exec_changed(id, &task_id);
        }
        let mut out = json!({ "sessionId": session_id, "runId": run_id });
        if let Some(id) = managed_id {
            out["executionId"] = json!(id);
        }
        Ok(out)
    }
}
