use super::*;

impl Core {
    /// 起動計画を作る（副作用なし）。返すのは公開してよい情報だけ。
    /// `managed`（管理実行の親として始める。DEC-20261226-task-orchestration）は画面からだけ渡せる（ソケットの口は断る）
    pub fn session_plan_launch(&self, req: &Value) -> Result<Value> {
        if let Some(m) = req.get("managed").filter(|m| m.is_object()) {
            return self.plan_managed(req, m);
        }
        // 最初のメッセージを依頼文の代わりに渡す（新しいセッションで続ける。DEC-20261205-continue-in-new-session）
        match req.get("firstMessage") {
            Some(Value::String(m)) if !m.trim().is_empty() => {
                if m.chars().count() > crate::domain::handoff::MESSAGE_MAX {
                    return Err(AppError::validation(trf!(
                        "最初のメッセージは{}文字までです",
                        "The first message can be up to {} characters",
                        crate::domain::handoff::MESSAGE_MAX
                    )));
                }
                self.plan_launch(req, Some(m))
            }
            _ => self.plan_launch(req, None),
        }
    }

    /// 管理実行の親の計画。最初のメッセージは依頼文（なければタイトル）で、そのまま依頼の原文になる
    fn plan_managed(&self, req: &Value, m: &Value) -> Result<Value> {
        if req["resumeSessionId"].is_string() || req["forkSource"].is_object() {
            return Err(AppError::validation(tr!(
                "管理実行は、新しいセッションで始めてください",
                "Start a managed task in a new session"
            )));
        }
        let policy: crate::domain::execution::Policy = serde_json::from_value(m.clone())?;
        let task = self.task_get(req["taskId"].as_str().unwrap_or(""))?;
        let request = task["objective"]
            .as_str()
            .filter(|o| !o.trim().is_empty())
            .or(task["title"].as_str())
            .unwrap_or("")
            .to_string();
        self.plan_launch_as(req, Some(&request), Some(&Managed::Parent { policy }))
    }

    /// session_plan_launch の本体。prompt は最初のメッセージの本文（タスクの依頼文の代わり。アシスタントの起動だけが使う）。
    /// 本文は計画に残さず、起動まで手元（メモリ）に置く。
    pub(crate) fn plan_launch(&self, req: &Value, prompt: Option<&str>) -> Result<Value> {
        self.plan_launch_as(req, prompt, None)
    }

    /// managed：管理実行の親・担当として起動する計画（DEC-20261226-task-orchestration）。req の値からは決めない
    pub(crate) fn plan_launch_as(
        &self,
        req: &Value,
        prompt: Option<&str>,
        managed: Option<&Managed>,
    ) -> Result<Value> {
        if self.mode == Mode::Demo {
            return Err(AppError::unsupported(tr!(
                "デモモードではCLIを起動しません。設定から実データモードへ切り替えてください",
                "CLIs aren't started in demo mode. Switch to real data in Settings"
            )));
        }
        let task_id = req
            .get("taskId")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::validation(tr!("taskIdが必要です", "taskId is required")))?;
        let task = self.task_get(task_id)?;
        // 分岐は選んだ発言の写しを送る新規セッション。resumeや別タスクには結び付けない。
        let fork_source = if let Some(source) = req.get("forkSource").filter(|v| !v.is_null()) {
            let run_id = source["runId"].as_str().ok_or_else(|| {
                AppError::validation(tr!(
                    "分岐元のrunIdが必要です",
                    "A source runId is required for branching"
                ))
            })?;
            let item_id = source["itemId"].as_str().ok_or_else(|| {
                AppError::validation(tr!(
                    "分岐するitemIdが必要です",
                    "An itemId is required for branching"
                ))
            })?;
            if prompt.is_none() || req["resumeSessionId"].is_string() {
                return Err(AppError::validation(tr!(
                    "分岐には最初のメッセージが必要です。resumeとは併用できません",
                    "Branching requires a first message and cannot be combined with resume"
                )));
            }
            let draft = self.session_fork_draft(run_id, item_id)?;
            if draft["taskId"] != task_id {
                return Err(AppError::validation(tr!(
                    "分岐元と同じタスクを選んでください",
                    "Choose the same task as the source conversation"
                )));
            }
            Some(draft)
        } else {
            None
        };
        let project_id = task["projectId"].as_str().unwrap_or("").to_string();
        let project = self.project_get(&project_id)?;
        if project["archivedAt"].is_string() {
            return Err(AppError::validation(tr!(
                "アーカイブしたプロジェクトです。戻してから起動してください",
                "The project is archived. Restore it before starting"
            )));
        }

        // resume
        let resume_session = req.get("resumeSessionId").and_then(Value::as_str);
        let mut resume_native: Option<String> = None;
        let mut snapshot_cfg: Option<ProfileConfig> = None;
        if let Some(sid) = resume_session {
            // 管理実行の続きは、状態と一緒に再開する（会話だけを開き直すと、判定の外で進んでしまう）
            if managed.is_none() && self.managed_session(sid)?.is_some() {
                return Err(AppError::conflict(tr!(
                    "管理実行の途中の会話です。タスクの管理実行から再開してください",
                    "This conversation belongs to an unfinished managed task. Resume it from the managed task"
                )));
            }
            let (adapter, native, snap): (String, Option<String>, String) = self.db.with(|c| {
                c.query_row("SELECT adapter, native_session_id, profile_snapshot_json FROM sessions WHERE id=?1 AND task_id=?2", params![sid, task_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .map_err(|_| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))
            })?;
            if adapter != "claude_code" {
                return Err(AppError::unsupported(tr!(
                    "Codexは特定会話のresumeに対応していません（native session IDを取得できないため）",
                    "Codex doesn't support resuming a specific conversation (its native session ID isn't available)"
                )));
            }
            resume_native = Some(native.ok_or_else(|| {
                AppError::unsupported(tr!(
                    "このセッションのnative session IDが未取得のため、正確なresumeができません",
                    "Can't resume exactly because this session's native session ID wasn't obtained"
                ))
            })?);
            let live: i64 = self.db.with(|c| Ok(c.query_row("SELECT count(*) FROM runs WHERE session_id=?1 AND process_state IN ('starting','running','stopping')", [sid], |r| r.get(0))?))?;
            if live > 0 {
                return Err(AppError::conflict(tr!(
                    "このセッションは稼働中です",
                    "This session is running"
                )));
            }
            if req.get("profilePolicy").and_then(Value::as_str) != Some("current") {
                let snap: Value = serde_json::from_str(&snap)?;
                snapshot_cfg = serde_json::from_value(snap["config"].clone()).ok();
            }
        }

        // タスクの起動の設定（DEC-20261205-task-agent-model-mode）：新しい作業で選んだエージェント・モデル・権限モード。再開（snapshot）には当てない
        let mut tl: TaskLaunch = serde_json::from_value(task["launch"].clone()).unwrap_or_default();
        // 工程でエージェントを決めている担当には、タスク（親）のモデル・effort を当てない
        if let Some(Managed::Worker { step, .. }) = managed
            && step.profile_id.is_some()
        {
            tl.model = None;
            tl.effort = None;
        }
        let profile_id = match req.get("profileId") {
            Some(v) => v.as_str().map(str::to_string),
            // 指定がなければタスクのエージェント（アーカイブ・削除されていれば使わない）
            None if resume_session.is_none() => tl
                .profile_id
                .clone()
                .filter(|id| self.load_profile(id).is_ok()),
            None => None,
        };
        let (profile_rev, profile_name, mut cfg) = match (&snapshot_cfg, &profile_id) {
            (Some(c), _) => (
                None,
                Some(tr!("起動時のsnapshot", "Snapshot at launch").to_string()),
                c.clone(),
            ),
            (None, Some(id)) => {
                let (r, n, c) = self.load_profile(id)?;
                (Some(r), Some(n), c)
            }
            (None, None) => {
                let a = req
                    .get("adapter")
                    .and_then(Value::as_str)
                    .and_then(Adapter::parse)
                    .or_else(|| project["defaultAdapter"].as_str().and_then(Adapter::parse))
                    .unwrap_or(Adapter::ClaudeCode);
                // エージェントなしの起動は設定の文脈で（DEC-20261212-agentless-repo-settings。既定は project）
                let mut c = self.default_profile_config(a);
                c.cli_context = self.agentless_cli_context();
                (None, None, c)
            }
        };
        if let Some(a) = req
            .get("adapter")
            .and_then(Value::as_str)
            .and_then(Adapter::parse)
        {
            if profile_id.is_none() && snapshot_cfg.is_none() {
                cfg.adapter = a;
            } else if a != cfg.adapter {
                return Err(AppError::validation(tr!(
                    "選択したCLIとエージェントのCLIが一致しません",
                    "The selected CLI doesn't match the agent's CLI"
                )));
            }
        }
        // モデルの上書き（アシスタントのモデル選択など。DEC-20261128-assistant-and-proposals）。空ならCLIの既定、キーなし・nullならエージェントの設定のまま
        let model_requested = matches!(req.get("model"), Some(Value::String(_)));
        match req.get("model") {
            None | Some(Value::Null) => {}
            Some(Value::String(m)) if m.trim().is_empty() => cfg.model = None,
            Some(Value::String(m)) if crate::domain::types::valid_model(m.trim()) => {
                cfg.model = Some(m.trim().to_string())
            }
            Some(_) => {
                return Err(AppError::validation(tr!(
                    "モデル名に使えない文字があります（例: sonnet、opus）",
                    "The model name has invalid characters (e.g. sonnet, opus)"
                )));
            }
        }
        // タスクのモデル（DEC-20261205-task-agent-model-mode）は、起動時の指定がないときにエージェントのモデルより先に使う
        // タスクのモデル欄は Claude Code 用（DEC-20261205-task-agent-model-mode）。CLIを切り替えても sonnet 等を Codex へ渡さない。
        let task_model =
            if !model_requested && snapshot_cfg.is_none() && cfg.adapter == Adapter::ClaudeCode {
                tl.model.clone()
            } else {
                None
            };
        if let Some(m) = &task_model {
            cfg.model = Some(m.clone());
        }
        // モデルの出どころ。起動時の指定 > タスク（DEC-20261205-task-agent-model-mode）> エージェント > 設定の既定（DEC-20261128-default-model）> CLIの既定。
        // 再開（起動時のsnapshot）は元のモデルのまま（設定の既定を後から当てない）
        let model_source = if model_requested {
            if cfg.model.is_some() {
                "request"
            } else {
                "cli"
            }
        } else if task_model.is_some() {
            "task"
        } else if cfg.model.is_some() {
            if snapshot_cfg.is_some() {
                "snapshot"
            } else {
                "agent"
            }
        } else if snapshot_cfg.is_none()
            && let Some(m) = self.default_model(cfg.adapter)
        {
            cfg.model = Some(m);
            "default"
        } else {
            "cli"
        };
        // 権限モード（DEC-20261205-task-agent-model-mode）：起動時の指定 > タスク。Claude Code の --permission-mode でエージェントの引数に入れる
        // 起動時に指定がなければタスクの設定（人が画面で選んだもの。DEC-20261218-auto-mode-without-confirm）
        let mode_from_task =
            !matches!(req.get("permissionMode"), Some(Value::String(m)) if !m.trim().is_empty());
        let mode = match req.get("permissionMode") {
            Some(Value::String(m)) if !m.trim().is_empty() => {
                task_launch::parse(&json!({ "permissionMode": m }))
                    .map_err(AppError::validation)?
                    .permission_mode
            }
            _ => tl.permission_mode.clone(),
        }
        .filter(|_| snapshot_cfg.is_none());
        let mut mode_note: Option<profile::ProfileIssue> = None;
        let mut permission_mode: Option<String> = None;
        if let Some(m) = mode {
            if cfg.adapter == Adapter::ClaudeCode {
                match task_launch::with_permission_mode(&cfg.extra_argv, &m) {
                    Ok(a) => {
                        cfg.extra_argv = a;
                        permission_mode = Some(m);
                    }
                    Err(e) => {
                        mode_note = Some(profile::ProfileIssue {
                            severity: "warning".into(),
                            message: e,
                            category: None,
                            origin: None,
                        })
                    }
                }
            } else {
                mode_note = Some(profile::ProfileIssue {
                    severity: "info".into(),
                    message: tr!(
                        "Codex ではタスクの権限モードを使いません",
                        "The task's permission mode isn't used with Codex"
                    )
                    .into(),
                    category: None,
                    origin: None,
                });
            }
        }
        // プレイブックの段で参照したスキルを、エージェントのスキルに足す（DEC-20261216-playbooks）。再開（snapshot）には足さない
        // 管理実行では、担当に自分の工程のスキルだけを足す（親・ほかの工程には渡さない）
        let step_skills = match managed {
            None => self.task_playbook(task_id).map(|pb| pb.skill_ids()),
            Some(Managed::Worker { step, .. }) => Some(step.skill_ids.clone()),
            Some(_) => None,
        };
        if snapshot_cfg.is_none() {
            for id in step_skills.unwrap_or_default() {
                if !cfg.skill_ids.contains(&id) {
                    cfg.skill_ids.push(id);
                }
            }
        }
        if let Some(i) = req.get("integration")
            && let Ok(over) = serde_json::from_value::<IntegrationSettings>(i.clone())
        {
            cfg.integration_settings = over;
        }
        let adapter = cfg.adapter;
        let want_prompt = prompt.is_some()
            || req
                .get("initialPrompt")
                .and_then(Value::as_bool)
                .unwrap_or(false);
        let (mut exe_id, mut exe, mut version, mut caps, mut flags) =
            self.selected_executable(adapter)?;
        // initialPromptを判定する前に診断した実行ファイルは、送る指定があれば診断し直す（help/--versionの読取のみ）
        if want_prompt
            && resume_native.is_none()
            && !caps.contains_key("initialPrompt")
            && probe::is_executable(&exe)
        {
            let _ = self.agent_probe(&exe_id);
            (exe_id, exe, version, caps, flags) = self.selected_executable(adapter)?;
        }
        if !probe::is_executable(&exe) {
            return Err(AppError::new(
                ErrorCode::Unsupported,
                trf!(
                    "{}の実行ファイルが見つかりません（{}）。CLI診断を実行してください",
                    "The {} executable was not found ({}). Run CLI diagnostics",
                    adapter.label(),
                    crate::util::display_path(&exe)
                ),
            ));
        }
        let known: std::collections::BTreeSet<String> = flags.into_iter().collect();
        if managed.is_some() {
            self.managed_supported(adapter, &known, &cfg.extra_argv)?;
        }
        let mut issues =
            profile::validate(&cfg, if known.is_empty() { None } else { Some(&known) });
        if let Some(e) = issues.iter().find(|i| i.severity == "error") {
            return Err(AppError::validation(e.message.clone()));
        }
        issues.extend(mode_note);
        // タスクで選んだ権限モード（auto など）の注意には出どころを付ける。「開始」はこれだけでは確認を挟まない（DEC-20261218-auto-mode-without-confirm）
        if let (Some(m), true) = (&permission_mode, mode_from_task) {
            let mut only = cfg.clone();
            only.extra_argv = vec!["--permission-mode".into(), m.clone()];
            let mine = profile::permission_issues(&only);
            for i in issues.iter_mut().filter(|i| mine.contains(i)) {
                i.origin = Some("task".into());
            }
        }
        // 推論の労力（DEC-20261218-reasoning-effort）：起動時の指定 > タスク。Claude Code の --effort。再開（snapshot）には当てない
        let effort_req = match req.get("effort") {
            Some(Value::String(e)) if !e.trim().is_empty() => {
                task_launch::parse(&json!({ "effort": e }))
                    .map_err(AppError::validation)?
                    .effort
            }
            // 保存時に確かめた値だが、引数に入れるので使える値だけにする
            _ => tl
                .effort
                .as_deref()
                .and_then(task_launch::normalize_effort)
                .map(str::to_string),
        }
        .filter(|_| snapshot_cfg.is_none());
        let mut effort: Option<String> = None;
        if let Some(e) = effort_req {
            let note = if cfg.adapter == Adapter::ClaudeCode {
                match task_launch::with_effort(&cfg.extra_argv, &e, &known) {
                    Ok(a) => {
                        cfg.extra_argv = a;
                        effort = Some(e);
                        None
                    }
                    Err(m) => Some(m),
                }
            } else {
                Some(
                    tr!(
                        "Codex ではタスクの effort を使いません",
                        "The task's effort isn't used with Codex"
                    )
                    .to_string(),
                )
            };
            if let Some(message) = note {
                issues.push(profile::ProfileIssue {
                    severity: "info".into(),
                    message,
                    category: None,
                    origin: None,
                });
            }
        }

        // 作業フォルダ
        // 指定がなければプロジェクトの既定の作業フォルダ（DEC-20261203-read-only-main-clone）、なければプロジェクト（本線のクローン・基準フォルダ）
        let ws = req
            .get("workspace")
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| match self.project_home_unit(&project_id) {
                Some(u) => json!({ "kind": "unit", "id": u }),
                None => json!({ "kind": "project" }),
            });
        let mut unit_id: Option<String> = None;
        let mut unit_repos: Option<Vec<Value>> = None;
        let (cwd, worktree_id, base_ref, base_commit, base_note) = match ws
            .get("kind")
            .and_then(Value::as_str)
        {
            Some("unit") => {
                let uid = ws.get("id").and_then(Value::as_str).ok_or_else(|| {
                    AppError::validation(tr!(
                        "作業フォルダを選択してください",
                        "Choose a working folder"
                    ))
                })?;
                let (path, repos) = self.unit_for_launch(uid, &project_id)?;
                unit_id = Some(uid.to_string());
                unit_repos = Some(repos);
                (
                    path,
                    None,
                    None,
                    None,
                    tr!("作業フォルダ: 各リポジトリの作業フォルダを作成したときの基準コミットとの差分を、リポジトリごとに表示します", "Working folder: shows each repository's diff from the base commit when the working folder was created").to_string(),
                )
            }
            Some("worktree") => {
                let wid = ws.get("id").and_then(Value::as_str).ok_or_else(|| {
                    AppError::validation(tr!("worktreeを選択してください", "Choose a worktree"))
                })?;
                let (path, branch, base_ref, base_commit, pid): (String, String, Option<String>, Option<String>, String) = self.db.with(|c| {
                    c.query_row("SELECT canonical_path, branch, base_ref, base_commit, project_id FROM worktrees WHERE id=?1 AND removed_at IS NULL", [wid], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                    })
                    .map_err(|_| AppError::not_found(tr!("worktreeが見つかりません", "Worktree not found")))
                })?;
                if pid != project_id {
                    return Err(AppError::validation(tr!(
                        "別プロジェクトのworktreeです",
                        "The worktree belongs to another project"
                    )));
                }
                (
                    PathBuf::from(path),
                    Some(wid.to_string()),
                    base_ref.or(Some(branch)),
                    base_commit,
                    tr!(
                        "新規worktree: 作成時の基準コミットとの差分を表示します",
                        "New worktree: shows the diff from its base commit at creation"
                    )
                    .to_string(),
                )
            }
            Some("repo") => {
                // プロジェクトのリポジトリ1つの本線のクローンでそのまま起動
                let label = ws.get("repo").and_then(Value::as_str).ok_or_else(|| {
                    AppError::validation(tr!("リポジトリを選択してください", "Choose a repository"))
                })?;
                let r = self
                    .project_repo_rows(&project_id)?
                    .into_iter()
                    .find(|r| r.label == label)
                    .ok_or_else(|| {
                        AppError::not_found(trf!(
                            "リポジトリ「{label}」はこのプロジェクトにありません",
                            "Repository “{label}” is not in this project"
                        ))
                    })?;
                let head = self.git.as_ref().and_then(|g| g.head(&r.path));
                (
                    r.path,
                    None,
                    Some("HEAD".to_string()),
                    head,
                    tr!(
                        "本線のクローン: 起動前からある未コミットの変更も差分に含まれます",
                        "Main clone: the diff includes changes uncommitted before launch"
                    )
                    .to_string(),
                )
            }
            _ => {
                let p = self.project_launch_dir(&project_id)?;
                let head = self.git.as_ref().and_then(|g| g.head(&p));
                (
                    p,
                    None,
                    Some("HEAD".to_string()),
                    head,
                    tr!(
                        "既存フォルダ: 起動前からある未コミットの変更も差分に含まれます",
                        "Existing folder: the diff includes changes uncommitted before launch"
                    )
                    .to_string(),
                )
            }
        };
        if !cwd.is_dir() {
            return Err(AppError::validation(tr!(
                "作業フォルダが存在しません",
                "The working folder doesn't exist"
            )));
        }
        if let Some(source) = &fork_source
            && Path::new(source["cwd"].as_str().unwrap_or("")) != cwd
        {
            return Err(AppError::validation(tr!(
                "分岐元と同じ作業フォルダを選んでください",
                "Choose the same working folder as the source conversation"
            )));
        }

        // 知識（起動時にそのセッションだけへ渡す。Claude: --append-system-prompt / Codex: -c developer_instructions。DEC-20261127-agent-role-instructions）
        // 知識の層（DEC-20261205-layered-knowledge）：「常に渡す」にした知識（yoke共通・プロジェクト・タスク）→ エージェントで選んだ知識。
        // 渡し方が「必要なときだけ」なら、Claude Code ではセッション専用のスキルにする（名前と説明だけが文脈に入る）
        let on_demand_ok =
            adapter == Adapter::ClaudeCode && known.contains(probe::CLAUDE_PLUGIN_DIR);
        let layered = crate::domain::knowledge_layers::combine(
            &self.auto_knowledge(&project_id, task_id)?,
            &cfg.knowledge_ids,
        );
        let mut knowledge = vec![];
        let mut pack_chars = 0;
        let mut knowledge_texts: Vec<(String, String)> = vec![];
        let mut knowledge_on_demand: Vec<(String, String)> = vec![];
        let mut on_demand_fallback = 0;
        // 管理実行：必要なときだけの知識は、どの CLI でも本文に切り替えず、目次だけを渡す
        let mut assets: Vec<Asset> = vec![];
        for (kid, layer) in &layered {
            let Ok(item) = self.knowledge_get(kid) else {
                continue;
            };
            let title = item["title"].as_str().unwrap_or("").to_string();
            let body = item["body"].as_str().unwrap_or("").trim().to_string();
            let wants_on_demand =
                item["delivery"] == crate::domain::knowledge_layers::DELIVERY_ON_DEMAND;
            if wants_on_demand && managed.is_some() {
                assets.push(knowledge_asset(&item, None));
                continue;
            }
            if wants_on_demand && !on_demand_ok {
                on_demand_fallback += 1;
            }
            let (delivery, skill) = if wants_on_demand && on_demand_ok {
                let name = crate::domain::knowledge_layers::skill_name(kid, &title);
                let desc =
                    crate::domain::knowledge_layers::description(&title, item["useWhen"].as_str());
                knowledge_on_demand.push((name.clone(), desc));
                (
                    crate::domain::knowledge_layers::DELIVERY_ON_DEMAND,
                    Some(name),
                )
            } else {
                pack_chars += body.chars().count();
                knowledge_texts.push((title.clone(), body));
                (crate::domain::knowledge_layers::DELIVERY_ALWAYS, None)
            };
            knowledge.push(json!({ "id": kid, "title": title, "revision": item["revision"], "hash": item["contentHash"], "layer": layer, "delivery": delivery, "skill": skill }));
        }
        if pack_chars > KNOWLEDGE_PACK_MAX {
            return Err(AppError::validation(trf!(
                "選択した知識が長すぎます（{pack_chars}文字）。{KNOWLEDGE_PACK_MAX}文字以内にしてください",
                "The selected knowledge is too long ({pack_chars} characters). Keep it within {KNOWLEDGE_PACK_MAX} characters"
            )));
        }
        if on_demand_fallback > 0 {
            issues.push(profile::ProfileIssue {
                severity: "info".into(),
                message: trf!(
                    "「必要なときだけ」の知識{on_demand_fallback}件は、この CLI ではセッション専用のスキルにできないため全文を渡します",
                    "{on_demand_fallback} “only when needed” knowledge items are passed in full, because this CLI can't load session-only skills"
                ),
                category: None,
                origin: None,
            });
        }

        if managed.is_some() {
            let plugin = adapter == Adapter::ClaudeCode && known.contains(probe::CLAUDE_PLUGIN_DIR);
            self.skill_assets(&cfg.skill_ids, &project_id, task_id, plugin, &mut assets)?;
        }
        let managed_guide = managed.map(|m| m.guide(&assets));
        let managed_args: Vec<String> = if managed.is_some()
            && adapter == Adapter::ClaudeCode
            && known.contains("--allowedTools")
        {
            vec![
                "--allowedTools".into(),
                crate::domain::execution_guide::ALLOWED_TOOL.into(),
            ]
        } else {
            vec![]
        };

        // ツール（名前・用途・呼び方・場所だけ。DEC-20261202-tools-and-library）
        let (tools, tool_notes) = self.tools_for_launch(&cfg.tool_ids)?;
        let (tools_text, _) = self.tools_text_for(&tools)?;
        let tools_chars = tools_text.chars().count();
        if tools_chars > TOOLS_TEXT_MAX {
            return Err(AppError::validation(trf!(
                "選択したツールの説明が長すぎます（{tools_chars}文字）。{TOOLS_TEXT_MAX}文字以内にしてください",
                "The descriptions of the selected tools are too long ({tools_chars} characters). Keep them within {TOOLS_TEXT_MAX} characters"
            )));
        }
        issues.extend(tool_notes.into_iter().map(|message| profile::ProfileIssue {
            severity: "warning".into(),
            message,
            category: None,
            origin: None,
        }));

        // 圧縮の後に戻す依頼（DEC-20261205-reinject-first-request）：最初のメッセージ、なければタスクの依頼文
        let recall_source = prompt
            .map(str::to_string)
            .unwrap_or_else(|| task["objective"].as_str().unwrap_or("").to_string());
        // 連携のプレビュー（実際のトークンは起動時に発行）
        let layers = claude::settings_layers(Some(&cwd));
        let allow_otel = req
            .get("allowOtelOverride")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let hook_events = self.hook_events_for(&exe_id);
        let integration = if adapter == Adapter::ClaudeCode {
            let p = claude::plan_integration(&claude::PlanInput {
                bridge: self.bridge_path.as_deref(),
                ingest_base: self.ingest_base().as_deref(),
                run_id: tr!("<起動時に発行>", "<issued at launch>"),
                token: tr!("<非表示>", "<hidden>"),
                settings: &cfg.integration_settings,
                allow_otel_override: allow_otel,
                layers: &layers,
                has_settings_flag: known.contains("--settings"),
                cli_version: version.as_deref(),
                supported_hooks: hook_events.as_ref(),
                process_env_otel_keys: process_otel_keys(),
                // 圧縮の後に戻す依頼（DEC-20261205-reinject-first-request）。ファイルは起動時に作る
                recall_file: (!recall_source.trim().is_empty())
                    .then_some(Path::new("<run>/after-compact.md")),
            });
            claude::public_summary(&p)
        } else {
            json!({ "telemetry": "off", "statuslineMode": "off", "hooksRegistered": [], "notes": [tr!("Codexは既存の画面（TUI）をそのまま端末で起動します。詳細な状態・トークンは取得しません（アカウント利用枠は別欄）", "Codex starts its own TUI in the terminal. Detailed status and tokens aren't retrieved (account usage limits are shown separately)")], "warnings": [] })
        };
        let mut resolved = profile::resolve_items(
            &cfg,
            &caps,
            self.bridge_path.is_some() && self.ingest_base().is_some(),
        );
        profile::mark_layered_knowledge(
            &mut resolved,
            knowledge.iter().filter(|k| k["layer"] != "agent").count(),
            knowledge.iter().filter(|k| k["layer"] == "agent").count(),
        );
        // 最初のメッセージ（依頼文を起動時の引数で渡す。DEC-20261126-request-as-first-message）。自動化の依頼（DEC-20261127-automations）はDBの自動化から読む
        let prompt_automation = req
            .get("promptAutomationId")
            .and_then(Value::as_str)
            .map(str::to_string);
        let prompt_source = match (prompt, &prompt_automation) {
            (Some(p), _) => p.to_string(),
            (None, Some(id)) => self.automation_prompt(id)?,
            (None, None) => task["objective"].as_str().unwrap_or("").to_string(),
        };
        let (prompt_text, prompt_reason) = match initial_prompt::decide(&initial_prompt::Input {
            requested: want_prompt,
            objective: &prompt_source,
            // 管理実行の再開は、続きを頼むメッセージを一緒に渡す
            resume: resume_native.is_some() && managed.is_none(),
            caps: &caps,
            extra_argv: &cfg.extra_argv,
        }) {
            initial_prompt::Decision::Send(t) => (Some(t), None),
            initial_prompt::Decision::Skip(r) => (None, r),
        };
        let prompt_chars = prompt_text.as_ref().map_or(0, |t| t.chars().count());
        // 自動で圧縮する量（DEC-20261205-auto-compact-threshold）：エージェント > 設定の既定。0 は CLI の既定（渡さない）
        let autocompact_setting = self
            .setting("autocompactTokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let (autocompact_tokens, autocompact_source) =
            profile::autocompact_for(&cfg, autocompact_setting);
        let (autocompact_args, autocompact_note) =
            profile::autocompact_args(adapter, autocompact_tokens, &known, &cfg.extra_argv);
        if let Some(n) = autocompact_note {
            issues.push(profile::ProfileIssue {
                severity: "info".into(),
                message: n,
                category: None,
                origin: None,
            });
        }
        if managed.is_some() && prompt_text.is_none() {
            return Err(AppError::unsupported(trf!(
                "管理実行は、最初のメッセージを起動時に渡せる CLI で使えます{}",
                "A managed task needs a CLI that accepts a first message at launch{}",
                prompt_reason
                    .as_ref()
                    .map(|r| trf!("（{r}）", " ({r})"))
                    .unwrap_or_default()
            )));
        }
        let launch_args: Vec<String> = autocompact_args
            .iter()
            .chain(&managed_args)
            .cloned()
            .collect();
        // 作業場所の案内（DEC-20261203-try-on-main-clone）。対象の run ID は起動時に決まるので、ここでは渡すかどうかだけ
        let guide_place = self.workspace_place(
            &project_id,
            &cwd,
            unit_id.as_deref(),
            worktree_id.as_deref(),
            "run:<ID>",
        );
        let argv_public = public_argv(
            adapter,
            &cfg,
            resume_native.as_deref(),
            integration["hooksRegistered"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
                || integration["statuslineMode"] == "wrap"
                || integration["statuslineMode"] == "new",
            instructions_chars(&cfg),
            pack_chars,
            tools.len(),
            adapter == Adapter::ClaudeCode
                && !profile::claude_context_args(&cfg.cli_context).is_empty()
                && known.contains("--setting-sources")
                && known.contains("--strict-mcp-config"),
            if adapter == Adapter::ClaudeCode && known.contains(probe::CLAUDE_PLUGIN_DIR) {
                cfg.skill_ids.len() + knowledge_on_demand.len()
            } else {
                0
            },
            prompt_chars,
            guide_place.is_some() || managed_guide.is_some(),
            &launch_args,
        );
        // 文脈の見積もり（DEC-20261205-context-estimate-and-measure）。CLI が自分で読む指示ファイル＋yoke が足す文
        let context_applied = adapter == Adapter::ClaudeCode
            && !profile::claude_context_args(&cfg.cli_context).is_empty()
            && known.contains("--setting-sources")
            && known.contains("--strict-mcp-config");
        let effective_context = if context_applied {
            cfg.cli_context.as_str()
        } else {
            profile::CLI_CONTEXT_ALL
        };
        let parts = crate::app::context::YokeParts {
            instructions: cfg.instructions_text().map(str::to_string),
            knowledge: knowledge_texts,
            knowledge_on_demand: knowledge_on_demand.clone(),
            tools_text: tools_text.clone(),
            tool_count: tools.len(),
            guide: guide_place.as_ref().map(workspace_guide::text),
            managed: managed_guide.clone(),
            prompt: prompt_text.clone(),
        };
        let context_estimate = self.context_estimate(
            adapter,
            &cwd,
            effective_context,
            &parts,
            &project_id,
            resume_native.is_some(),
        );
        let task_rev = task["revision"].as_i64().unwrap_or(1);
        // エージェント（セッション）の名前。任意。resumeでは指定があれば付け直す。
        // 指定がなく（キーなし/null）エージェント定義で新規に起動するときは、その名前を初期名にする（""は名前なし）
        let session_name = match req.get("sessionName") {
            Some(Value::String(n)) => normalize_session_name(n)?,
            None | Some(Value::Null) if resume_session.is_none() && profile_id.is_some() => {
                profile_name.as_deref().and_then(|n| {
                    let t: String = n.trim().chars().take(SESSION_NAME_MAX).collect();
                    normalize_session_name(&t).ok().flatten()
                })
            }
            _ => None,
        };
        let plan = json!({
            "taskId": task_id, "taskRevision": task_rev, "projectId": project_id, "adapter": adapter.as_str(),
            "executableId": exe_id, "executablePath": exe.to_string_lossy(), "executableVersion": version,
            "cwd": cwd.to_string_lossy(), "worktreeId": worktree_id, "unitId": unit_id, "baseRef": base_ref, "baseCommit": base_commit,
            "profileId": profile_id, "profileRevision": profile_rev, "profileName": profile_name, "config": cfg,
            "knowledge": knowledge, "tools": tools, "resumeNativeId": resume_native, "resumeSessionId": resume_session,
            "allowOtelOverride": allow_otel,
            "sessionName": session_name,
            "forkSource": fork_source.as_ref().map(|d| json!({ "runId": d["runId"], "itemId": d["itemId"] })),
            // 本文は計画に保存せず、起動時にDBから読み直してhashで計画後の変更を検出する
            "initialPromptHash": prompt_text.as_ref().map(|t| crate::util::sha256_hex(t.as_bytes())),
            "initialPromptAutomationId": prompt_automation,
            "initialPromptGiven": prompt.is_some() && prompt_text.is_some(),
            "contextEstimate": crate::app::context::estimate_summary(&context_estimate),
            "autocompactArgs": launch_args,
            "managed": managed.map(|m| m.json(&assets)),
            "rows": req.get("rows").and_then(Value::as_u64).unwrap_or(40).clamp(5, 500),
            "cols": req.get("cols").and_then(Value::as_u64).unwrap_or(120).clamp(20, 1000),
        });
        let plan_id = save_plan(self, "launch", &plan, 15)?;
        if prompt.is_some()
            && let (Some(t), Some(h)) = (&prompt_text, plan["initialPromptHash"].as_str())
        {
            self.pending_prompts.lock().insert(h.to_string(), t.clone());
        }
        Ok(json!({
            "planId": plan_id,
            "adapter": adapter.as_str(),
            "executable": { "path": crate::util::display_path(&exe), "version": version },
            "argvPublic": argv_public,
            "model": cfg.model,
            "modelSource": model_source,
            "permissionMode": permission_mode,
            "effort": effort,
            "cwd": cwd.to_string_lossy(),
            "cwdDisplay": crate::util::display_path(&cwd),
            "worktreeId": worktree_id,
            "unitId": unit_id,
            "unitRepos": unit_repos,
            "diffBase": { "ref": base_ref, "commit": base_commit, "note": base_note },
            "integration": integration,
            "resolved": resolved,
            "profileIssues": issues,
            "profileName": profile_name,
            "sessionName": session_name,
            "knowledge": knowledge,
            "tools": tools,
            "knowledgeChars": pack_chars,
            "instructionsChars": instructions_chars(&cfg),
            "resume": resume_native.is_some(),
            "initialPrompt": { "requested": want_prompt, "send": prompt_text.is_some(), "chars": prompt_chars, "reason": prompt_reason },
            "taskArchived": !task["archivedAt"].is_null(),
            "capabilities": caps,
            "context": context_estimate,
            "autocompact": { "tokens": autocompact_tokens, "source": autocompact_source, "applied": !autocompact_args.is_empty() },
            "managed": managed.map(|m| json!({ "role": m.role(), "assets": assets })),
        }))
    }
}
