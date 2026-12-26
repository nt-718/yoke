use super::display::*;
use super::*;

fn read_text(path: &Path) -> Result<String, Fail> {
    if path == Path::new("-") {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map_err(|e| {
            Fail::Local(trf!(
                "標準入力を読めませんでした: {e}",
                "Couldn't read stdin: {e}"
            ))
        })?;
        return Ok(s);
    }
    std::fs::read_to_string(path).map_err(|e| {
        Fail::Local(trf!(
            "{} を読めませんでした: {e}",
            "Couldn't read {}: {e}",
            path.display()
        ))
    })
}

fn objective(text: Option<String>, file: Option<PathBuf>) -> Result<Option<String>, Fail> {
    match (text, file) {
        (Some(t), _) => Ok(Some(t)),
        (None, Some(f)) => read_text(&f).map(Some),
        _ => Ok(None),
    }
}

fn workspace(spec: &str) -> Result<Value, Fail> {
    match spec.split_once(':') {
        None if spec == "project" => Ok(json!({ "kind": "project" })),
        Some(("repo", name)) if !name.is_empty() => Ok(json!({ "kind": "repo", "repo": name })),
        Some((kind @ ("worktree" | "unit"), id)) if !id.is_empty() => {
            Ok(json!({ "kind": kind, "id": id }))
        }
        _ => Err(Fail::Local(trf!(
            "--workspace は project・repo:<名前>・worktree:<ID>・unit:<ID> のどれかです（{spec}）",
            "--workspace must be project, repo:<name>, worktree:<ID>, or unit:<ID> ({spec})"
        ))),
    }
}

fn plan_params(a: &PlanArgs) -> Result<Value, Fail> {
    let task = a.task.as_deref().ok_or_else(|| {
        Fail::Local(
            tr!(
                "--task（タスクID）を指定してください",
                "Specify --task (task ID)"
            )
            .into(),
        )
    })?;
    let mut p = json!({ "taskId": task, "initialPrompt": a.prompt });
    if let Some(agent) = &a.agent {
        p["agent"] = json!(agent);
    }
    if let Some(c) = a.cli {
        p["adapter"] = json!(cli_name(c));
    }
    if let Some(w) = &a.workspace {
        p["workspace"] = workspace(w)?;
    }
    if let Some(n) = &a.name {
        p["sessionName"] = json!(n);
    }
    if let Some(m) = &a.model {
        p["model"] = json!(m);
    }
    if let Some(m) = &a.mode {
        p["permissionMode"] = json!(m);
    }
    if let Some(e) = &a.effort {
        p["effort"] = json!(e);
    }
    Ok(p)
}

// 知識のタイトル：最初の見出し、なければファイル名。
fn knowledge_title(body: &str, file: &Path) -> String {
    body.lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("# ").map(str::trim))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            file.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| tr!("無題", "Untitled").into())
        })
}

pub(super) fn execute(cmd: Cmd) -> Result<(Value, Printer), Fail> {
    Ok(match cmd {
        Cmd::Status => (call("status", json!({}))?, print_status),
        Cmd::Agent(c) => match c {
            AgentCmd::List { archived } => (
                call("agent_list", json!({ "includeArchived": archived }))?,
                print_agents,
            ),
            AgentCmd::Get { agent } => (call("agent_get", json!({ "name": agent }))?, print_agent),
            AgentCmd::Usage { agent } => (
                call("agent_usage", json!({ "name": agent }))?,
                print_agent_usage,
            ),
            AgentCmd::Import { file, new } => {
                let content = read_text(&file)?;
                (
                    call("agent_import", json!({ "content": content, "new": new }))?,
                    print_imported,
                )
            }
            AgentCmd::Export {
                agent,
                output,
                force,
            } => {
                let mut v = call("agent_export", json!({ "name": agent }))?;
                if let Some(path) = output {
                    if path.exists() && !force {
                        return Err(Fail::Local(trf!(
                            "{} が既にあります（上書きするには --force）",
                            "{} already exists (--force to overwrite)",
                            path.display()
                        )));
                    }
                    std::fs::write(&path, v["content"].as_str().unwrap_or("")).map_err(|e| {
                        Fail::Local(trf!(
                            "{} に書き出せませんでした: {e}",
                            "Couldn't write to {}: {e}",
                            path.display()
                        ))
                    })?;
                    v["writtenTo"] = json!(path.to_string_lossy());
                }
                (v, print_exported)
            }
            AgentCmd::Archive { agent } => (
                call("agent_archive", json!({ "name": agent }))?,
                print_archived,
            ),
            AgentCmd::Restore { agent } => (
                call("agent_restore", json!({ "name": agent }))?,
                print_restored,
            ),
        },
        Cmd::Project(c) => match c {
            ProjectCmd::List => (call("project_list", json!({}))?, print_projects),
            ProjectCmd::Get { id } => (call("project_get", json!({ "id": id }))?, print_pretty),
            ProjectCmd::Places { id } => {
                (call("project_places", json!({ "id": id }))?, print_pretty)
            }
            ProjectCmd::Inspect { folder } => (
                call("project_inspect", json!({ "path": abs_folder(&folder)? }))?,
                print_project_inspect,
            ),
            ProjectCmd::Add { folder, name, repo } => (
                call(
                    "project_add",
                    json!({ "path": abs_folder(&folder)?, "name": name, "repos": repo }),
                )?,
                print_project_added,
            ),
            ProjectCmd::Update {
                id,
                name,
                agent,
                expected_revision,
            } => (
                call(
                    "project_update",
                    json!({ "id": id, "name": name, "agent": agent, "expectedRevision": expected_revision }),
                )?,
                print_project_saved,
            ),
            ProjectCmd::AddRepo { id, folder, repo } => (
                call(
                    "project_add_repos",
                    json!({ "id": id, "path": abs_folder(&folder)?, "repos": repo }),
                )?,
                print_project_saved,
            ),
        },
        Cmd::Task(c) => match c {
            TaskCmd::List {
                project,
                archived,
                all,
                awaiting,
            } => {
                let mut f = json!({});
                if let Some(p) = project {
                    f["projectId"] = json!(p);
                }
                if archived {
                    f["archived"] = json!(true);
                } else if all {
                    f["archived"] = json!("all");
                }
                if awaiting {
                    f["awaiting"] = json!(true);
                }
                (call("task_list", f)?, print_tasks)
            }
            TaskCmd::Get { id } => (call("task_get", json!({ "id": id }))?, print_task),
            TaskCmd::Create {
                project,
                title,
                objective: o,
                objective_file,
            } => {
                let o = objective(o, objective_file)?.unwrap_or_default();
                (
                    call(
                        "task_create",
                        json!({ "projectId": project, "title": title, "objective": o }),
                    )?,
                    print_task_saved,
                )
            }
            TaskCmd::Update {
                id,
                expected_revision,
                title,
                objective: o,
                objective_file,
                agent,
                model,
                mode,
                effort,
            } => {
                let mut patch = json!({});
                if let Some(t) = title {
                    patch["title"] = json!(t);
                }
                if let Some(o) = objective(o, objective_file)? {
                    patch["objective"] = json!(o);
                }
                // 起動の設定は指定した項目だけ変える（yoke 側で今の値と合わせる）
                let mut launch = json!({});
                if let Some(a) = agent {
                    launch["agent"] = json!(a);
                }
                if let Some(m) = model {
                    launch["model"] = json!(m);
                }
                if let Some(m) = mode {
                    launch["permissionMode"] = json!(m);
                }
                if let Some(x) = effort {
                    launch["effort"] = json!(x);
                }
                if launch.as_object().is_some_and(|m| !m.is_empty()) {
                    patch["launch"] = launch;
                }
                if patch.as_object().is_some_and(|m| m.is_empty()) {
                    return Err(Fail::Local(
                        tr!(
                            "変更する項目（--title・--objective・--agent・--model・--mode・--effort）を指定してください",
                            "Specify what to change (--title, --objective, --agent, --model, --mode, --effort)"
                        )
                        .into(),
                    ));
                }
                (
                    call(
                        "task_update",
                        json!({ "id": id, "expectedRevision": expected_revision, "patch": patch }),
                    )?,
                    print_task_saved,
                )
            }
            TaskCmd::Archive { id } => {
                (call("task_archive", json!({ "id": id }))?, print_task_saved)
            }
            TaskCmd::Favorite { id, off } => (
                call("task_set_favorite", json!({ "id": id, "on": !off }))?,
                print_task_saved,
            ),
        },
        Cmd::Knowledge(c) => match c {
            KnowledgeCmd::List {
                query,
                kind,
                project,
                archived,
            } => {
                let mut f = json!({ "includeArchived": archived });
                if let Some(q) = query {
                    f["q"] = json!(q);
                }
                if let Some(k) = kind {
                    f["kind"] = json!(knowledge_kind(k));
                }
                if let Some(p) = project {
                    f["scopeKind"] = json!("project");
                    f["scopeId"] = json!(p);
                }
                (call("knowledge_list", f)?, print_knowledge_list)
            }
            KnowledgeCmd::Get { id } => {
                (call("knowledge_get", json!({ "id": id }))?, print_knowledge)
            }
            KnowledgeCmd::Import {
                file,
                title,
                kind,
                project,
                task,
            } => {
                let body = read_text(&file)?;
                let title = title.unwrap_or_else(|| knowledge_title(&body, &file));
                let (scope, scope_id) = match (project, task) {
                    (Some(p), _) => ("project", Some(p)),
                    (None, Some(t)) => ("task", Some(t)),
                    _ => ("personal", None),
                };
                (
                    call(
                        "knowledge_import",
                        json!({ "title": title, "body": body, "kind": knowledge_kind(kind), "scopeKind": scope, "scopeId": scope_id }),
                    )?,
                    print_knowledge_saved,
                )
            }
        },
        Cmd::Session(c) => match c {
            SessionCmd::List {
                live,
                agent,
                task,
                project,
                limit,
            } => {
                let mut f = json!({ "liveOnly": live });
                if let Some(a) = agent {
                    f["agent"] = json!(a);
                }
                if let Some(t) = task {
                    f["taskId"] = json!(t);
                }
                if let Some(p) = project {
                    f["projectId"] = json!(p);
                }
                if let Some(l) = limit {
                    f["limit"] = json!(l);
                }
                (call("session_list", f)?, print_sessions)
            }
            SessionCmd::Get { session_id } => (
                call("session_get", json!({ "sessionId": session_id }))?,
                print_session,
            ),
            SessionCmd::Plan(a) => (call("session_plan", plan_params(&a)?)?, print_plan),
            SessionCmd::Launch { plan, spec, yes } => {
                let plan_id = match plan {
                    Some(p) => p,
                    None if yes => {
                        let preview = call("session_plan", plan_params(&spec)?)?;
                        preview["planId"]
                            .as_str()
                            .ok_or_else(|| {
                                Fail::Local(
                                    tr!("計画IDを取得できませんでした", "Couldn't get the plan ID")
                                        .into(),
                                )
                            })?
                            .to_string()
                    }
                    None => {
                        return Err(Fail::Local(
                            tr!("--plan <計画ID> を指定するか、plan と同じ指定に --yes を付けてください（先に yoke-cli session plan で内容を確認できます）", "Specify --plan <plan ID>, or add --yes to the same options as plan (review first with yoke-cli session plan)").into(),
                        ));
                    }
                };
                (
                    call("session_launch", json!({ "planId": plan_id }))?,
                    print_launched,
                )
            }
            SessionCmd::Resume {
                session_id: Some(session_id),
                ..
            } => (
                call("session_resume", json!({ "sessionId": session_id }))?,
                print_launched,
            ),
            SessionCmd::Resume {
                session_id: None, ..
            } => (
                call("session_resume_interrupted", json!({}))?,
                print_resumed,
            ),
            SessionCmd::Interrupted => (call("session_interrupted", json!({}))?, print_interrupted),
            SessionCmd::Context { run_id } => (
                call("session_context", json!({ "runId": run_id }))?,
                print_session_context,
            ),
            SessionCmd::Analyze { run_id } => (
                call("session_context_analysis", json!({ "runId": run_id }))?,
                print_context_analysis,
            ),
            SessionCmd::Continue {
                run_id,
                cli,
                message,
                keep,
                yes,
            } => {
                let draft = call("session_handoff_draft", json!({ "runId": run_id }))?;
                let text = match message.as_deref() {
                    Some("-") => read_text(Path::new("-"))?,
                    Some(t) => t.to_string(),
                    None => draft["text"].as_str().unwrap_or("").to_string(),
                };
                let adapter = cli
                    .map(cli_name)
                    .unwrap_or_else(|| draft["adapter"].as_str().unwrap_or("claude_code"));
                let mut req = json!({
                    "taskId": draft["taskId"], "adapter": adapter, "firstMessage": text,
                    "profileId": if draft["adapter"] == adapter { draft["profileId"].clone() } else { Value::Null },
                    "sessionName": draft["sessionName"],
                });
                if draft["workspace"].is_object() {
                    req["workspace"] = draft["workspace"].clone();
                }
                let preview = call("session_plan", req)?;
                if preview["initialPrompt"]["send"] != json!(true) {
                    return Err(Fail::Local(
                        tr!(
                            "引き継ぎメモを送れないため、起動しませんでした",
                            "Didn't launch because the handoff note can't be sent"
                        )
                        .into(),
                    ));
                }
                if !yes {
                    (
                        json!({ "handoff": text, "plan": preview }),
                        print_continue_plan,
                    )
                } else {
                    let mut launched =
                        call("session_launch", json!({ "planId": preview["planId"] }))?;
                    let stop = !keep && draft["live"] == json!(true);
                    if stop {
                        call(
                            "session_stop",
                            json!({ "runId": run_id, "mode": "graceful" }),
                        )?;
                    }
                    launched["stoppedRunId"] = if stop { json!(run_id) } else { Value::Null };
                    (launched, print_continued)
                }
            }
            SessionCmd::Rename { session_id, name } => (
                call(
                    "session_rename",
                    json!({ "sessionId": session_id, "name": name }),
                )?,
                print_renamed,
            ),
            SessionCmd::Send {
                run_id,
                text,
                wait,
                timeout,
            } => {
                let text = if text == "-" {
                    read_text(Path::new("-"))?
                } else {
                    text
                };
                let mut p = json!({ "runId": run_id, "text": text });
                let mut limit = CALL_TIMEOUT;
                if wait {
                    p["wait"] = json!({ "until": "response_finished", "timeoutSec": timeout });
                    limit += Duration::from_secs(timeout);
                }
                (client::call("session_send", p, limit)?, print_sent)
            }
            SessionCmd::Stop { run_id, mode } => {
                let mode = match mode {
                    StopKind::Interrupt => "interrupt",
                    StopKind::Graceful => "graceful",
                    StopKind::Force => "force",
                };
                (
                    call("session_stop", json!({ "runId": run_id, "mode": mode }))?,
                    print_stopped,
                )
            }
            SessionCmd::Wait {
                run_id,
                until,
                timeout,
            } => {
                let until = match until {
                    Until::ResponseFinished => "response_finished",
                    Until::Exited => "exited",
                };
                (
                    client::call(
                        "session_wait",
                        json!({ "runId": run_id, "until": until, "timeoutSec": timeout }),
                        Duration::from_secs(timeout + 60),
                    )?,
                    print_waited,
                )
            }
            SessionCmd::Tail { run_id, limit } => (
                call("session_tail", json!({ "runId": run_id, "limit": limit }))?,
                print_tail,
            ),
        },
        Cmd::Attention(AttentionCmd::List) => (call("attention_list", json!({}))?, print_attention),
        Cmd::Skill(c) => skill_cmd(c)?,
        Cmd::Tool(c) => tool_cmd(c)?,
        Cmd::Playbook(c) => playbook_cmd(c)?,
        Cmd::Bookmark(c) => bookmark_cmd(c)?,
        Cmd::Context(ContextCmd::Recent { days, limit }) => (
            call("context_recent", json!({ "days": days, "limit": limit }))?,
            print_context_recent,
        ),
        Cmd::Context(ContextCmd::Check { project, agent }) => (
            call(
                "context_check",
                json!({ "projectId": project, "agent": agent }),
            )?,
            print_context_check,
        ),
        Cmd::Context(ContextCmd::Fix {
            finding_id,
            project,
            agent,
            yes,
        }) => {
            let plan = call(
                "context_fix_plan",
                json!({ "projectId": project, "agent": agent, "findingId": finding_id }),
            )?;
            if yes {
                (
                    call("context_fix_apply", json!({ "planId": plan["planId"] }))?,
                    print_context_fixed,
                )
            } else {
                (plan, print_context_fix_plan)
            }
        }
        Cmd::Settings(SettingsCmd::DefaultModel { cli, model }) => match model {
            None => (call("default_model_get", json!({}))?, print_default_models),
            Some(m) => (
                call(
                    "default_model_set",
                    json!({ "adapter": cli_name(cli.unwrap_or(CliKind::ClaudeCode)), "model": m }),
                )?,
                print_default_models,
            ),
        },
        Cmd::Usage(UsageCmd::Summary { from, to, project }) => (
            call(
                "usage_summary",
                json!({ "from": from, "to": to, "projectId": project }),
            )?,
            print_usage,
        ),
        Cmd::Issue(c) => match c {
            IssueCmd::Sources { project } => (
                call("issue_sources", json!({ "projectId": project }))?,
                print_pretty,
            ),
            IssueCmd::List {
                project,
                source,
                repo,
                pr,
                backlog_project,
                state,
                mine,
                query,
            } => {
                let mut p = json!({
                    "projectId": project,
                    "source": match source { IssueSource::Github => "github", IssueSource::Backlog => "backlog" },
                    "pr": pr, "mine": mine,
                });
                if let Some(r) = repo {
                    p["repo"] = json!(r);
                }
                if let Some(b) = backlog_project {
                    p["project"] = json!(b);
                }
                if let Some(st) = state {
                    p["state"] = json!(match st {
                        IssueState::Open => "open",
                        IssueState::Closed => "closed",
                        IssueState::All => "all",
                    });
                }
                if let Some(q) = query {
                    p["query"] = json!(q);
                }
                (call("issue_list", p)?, print_issues)
            }
            IssueCmd::Get { project, key } => (
                call("issue_get", json!({ "projectId": project, "key": key }))?,
                print_issue,
            ),
        },
        Cmd::Propose(c) => {
            let (method, params, wait, timeout) = match c {
                ProposeCmd::Work {
                    project,
                    title,
                    branch,
                    at,
                    no_changes,
                    base,
                    repos,
                    objective: o,
                    objective_file,
                    agent,
                    issues,
                    no_launch,
                    reason,
                    wait,
                    timeout,
                } => (
                    "work_propose",
                    json!({
                        "projectId": project, "title": title, "branch": branch, "base": base, "repos": repos,
                        "at": at, "showChanges": !no_changes,
                        "objective": objective(o, objective_file)?.unwrap_or_default(), "agent": agent,
                        "issues": issues, "launch": !no_launch, "reason": reason,
                    }),
                    wait,
                    timeout,
                ),
                ProposeCmd::Launch {
                    task,
                    agent,
                    workspace: w,
                    prompt,
                    reason,
                    wait,
                    timeout,
                } => {
                    let mut p = json!({ "taskId": task, "agent": agent, "prompt": prompt, "reason": reason });
                    if let Some(w) = w {
                        p["workspace"] = workspace(&w)?;
                    }
                    ("launch_propose", p, wait, timeout)
                }
                ProposeCmd::Memory {
                    project,
                    title,
                    body,
                    body_file,
                    run,
                    reason,
                    wait,
                    timeout,
                } => (
                    "memory_propose",
                    json!({
                        "projectId": project, "title": title, "runId": run, "reason": reason,
                        "body": objective(body, body_file)?.unwrap_or_default(),
                    }),
                    wait,
                    timeout,
                ),
            };
            let v = call(method, params)?;
            if !wait {
                (v, print_proposal)
            } else {
                let id = v["id"].as_str().unwrap_or("").to_string();
                (wait_proposal(&id, timeout)?, print_proposal)
            }
        }
        Cmd::Execution(c) => (execution(c)?, print_pretty),
        Cmd::Proposal(c) => match c {
            ProposalCmd::List {
                status,
                mine,
                limit,
            } => {
                let st = match status {
                    ProposalStatus::Pending => "pending",
                    ProposalStatus::Applied => "applied",
                    ProposalStatus::Rejected => "rejected",
                    ProposalStatus::HandedOff => "handed_off",
                    ProposalStatus::Failed => "failed",
                    ProposalStatus::Expired => "expired",
                    ProposalStatus::All => "all",
                };
                (
                    call(
                        "proposal_list",
                        json!({ "status": st, "mine": mine, "limit": limit }),
                    )?,
                    print_proposals,
                )
            }
            ProposalCmd::Get { id } => (call("proposal_get", json!({ "id": id }))?, print_proposal),
            ProposalCmd::Wait { id, timeout } => (wait_proposal(&id, timeout)?, print_proposal),
        },
        Cmd::Screen(c) => screen(c)?,
        Cmd::Shell(ShellCmd::List) => (call("shell_list", json!({}))?, print_shells),
        Cmd::Shell(ShellCmd::Open { target, place }) => (
            call(
                "shell_open",
                json!({ "target": target, "where": value_name(place) }),
            )?,
            print_screen_done,
        ),
        Cmd::Editor(EditorCmd::Open {
            target,
            path,
            line,
            place,
        }) => (
            call(
                "editor_open",
                json!({ "target": target, "path": path, "line": line, "where": value_name(place) }),
            )?,
            print_screen_done,
        ),
        Cmd::App(AppCmd::List) => (call("app_list", json!({}))?, print_apps),
        Cmd::App(AppCmd::Open {
            target,
            path,
            app,
            kind,
        }) => (
            call(
                "app_open",
                json!({ "target": target, "path": path, "app": app, "kind": kind.map(value_name) }),
            )?,
            print_app_opened,
        ),
        Cmd::Git(c) => git(c)?,
        Cmd::MainTest(c) => (
            match c {
                MainTestCmd::Status { target, repo } => call(
                    "main_test_status",
                    json!({ "target": target, "repo": repo }),
                )?,
                MainTestCmd::Start { target, repo } => {
                    call("main_test_start", json!({ "target": target, "repo": repo }))?
                }
                MainTestCmd::End {
                    target,
                    repo,
                    forget,
                } => call(
                    "main_test_end",
                    json!({ "target": target, "repo": repo, "forget": forget }),
                )?,
            },
            print_main_test,
        ),
        Cmd::Unit(UnitCmd::List { project }) => (
            call("unit_list", json!({ "projectId": project }))?,
            print_units,
        ),
        Cmd::Unit(UnitCmd::Get { id }) => (call("unit_get", json!({ "id": id }))?, print_pretty),
        Cmd::Worktree(WorktreeCmd::List { project }) => (
            call("worktree_list", json!({ "projectId": project }))?,
            print_worktrees,
        ),
        Cmd::Workspace(c) => match c {
            WorkspaceCmd::Open { run_id } => (
                call("workspace_open", json!({ "runId": run_id }))?,
                print_opened,
            ),
            WorkspaceCmd::Arrange { arrange } => {
                let a = match arrange {
                    Arrange::Tab => "tab",
                    Arrange::Auto => "auto",
                    Arrange::Row => "row",
                    Arrange::Col => "col",
                };
                (
                    call("workspace_arrange", json!({ "arrange": a }))?,
                    print_arranged,
                )
            }
        },
    })
}

fn cli_name(k: CliKind) -> &'static str {
    match k {
        CliKind::ClaudeCode => "claude_code",
        CliKind::Codex => "codex",
    }
}

// 引用符で囲んだ「~/…」も使えるようにして、絶対パスにする
fn abs_folder(p: &std::path::Path) -> Result<String, Fail> {
    let p = match (p.strip_prefix("~"), std::env::var_os("HOME")) {
        (Ok(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => p.to_path_buf(),
    };
    std::path::absolute(&p)
        .map(|a| a.to_string_lossy().to_string())
        .map_err(|e| {
            Fail::Local(trf!(
                "{} を解決できません: {e}",
                "Can't resolve {}: {e}",
                p.display()
            ))
        })
}

fn deploy_params(skill: &str, cli: CliKind, to: DeployTo, project: Option<String>) -> Value {
    json!({
        "skill": skill, "adapter": cli_name(cli),
        "target": match to { DeployTo::Personal => "personal", DeployTo::Project => "project" },
        "projectId": project,
    })
}

fn toggle_params(skill: &str, cli: CliKind, enable: bool, project: Option<String>) -> Value {
    json!({ "skill": skill, "adapter": cli_name(cli), "enabled": enable, "projectId": project })
}

// plan → apply の2段。--plan があればそれを、なければ --yes のときだけその場で計画して適用する。
fn plan_then_apply(
    plan: Option<String>,
    yes: bool,
    preview: impl FnOnce() -> Result<(&'static str, Value), Fail>,
    hint: &str,
) -> Result<String, Fail> {
    match plan {
        Some(p) => Ok(p),
        None if yes => {
            let (method, params) = preview()?;
            let v = call(method, params)?;
            v["planId"].as_str().map(str::to_string).ok_or_else(|| {
                Fail::Local(tr!("計画IDを取得できませんでした", "Couldn't get the plan ID").into())
            })
        }
        None => Err(Fail::Local(hint.into())),
    }
}

fn abs_path(path: &Path) -> Result<String, Fail> {
    std::path::absolute(path)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| {
            Fail::Local(trf!(
                "{} を解決できません: {e}",
                "Can't resolve {}: {e}",
                path.display()
            ))
        })
}

fn bookmark_cmd(c: BookmarkCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        BookmarkCmd::List { task, run } => (
            call("bookmark_list", json!({ "taskId": task, "runId": run }))?,
            print_bookmarks,
        ),
        BookmarkCmd::Add { run, item } => (
            call("bookmark_add", json!({ "runId": run, "itemId": item }))?,
            print_bookmark_one,
        ),
        BookmarkCmd::Remove { id } => (call("bookmark_remove", json!({ "id": id }))?, print_json),
    })
}

fn wait_proposal(id: &str, timeout: u64) -> Result<Value, Fail> {
    if !(1..=300).contains(&timeout) {
        return Err(Fail::Local(
            tr!(
                "--timeout は1〜300秒で指定してください",
                "--timeout must be 1–300 seconds"
            )
            .into(),
        ));
    }
    Ok(client::call(
        "proposal_wait",
        json!({ "id": id, "timeoutSec": timeout }),
        Duration::from_secs(timeout + 30),
    )?)
}

fn knowledge_kind(k: KnowledgeKind) -> &'static str {
    match k {
        KnowledgeKind::Memory => "memory",
        KnowledgeKind::Rule => "rule",
    }
}

mod workspace;
use workspace::*;

mod library;
use library::*;

fn json_body(b: ExecutionBody) -> Result<Value, Fail> {
    let text = match (b.body, b.file) {
        (Some(t), _) => t,
        (None, Some(f)) => read_text(&f)?,
        _ => String::new(),
    };
    serde_json::from_str::<Value>(&text)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| {
            Fail::Local(
                tr!(
                    "内容は JSON のオブジェクトで書いてください",
                    "The content must be a JSON object"
                )
                .into(),
            )
        })
}

/// 更新の要求。request を省くと操作と版から作る（1つの版で通る更新は1つなので、再実行は同じ要求になる）
fn execution_write(op: &str, w: ExecutionWrite, mut p: Value) -> Value {
    p["requestId"] = json!(
        w.request
            .unwrap_or_else(|| format!("cli-{op}-r{}", w.revision))
    );
    p["expectedRevision"] = json!(w.revision);
    if let Some(id) = w.id {
        p["executionId"] = json!(id);
    }
    p
}

fn execution(c: ExecutionCmd) -> Result<Value, Fail> {
    match c {
        ExecutionCmd::Get { id } => call("execution_get", json!({ "executionId": id })),
        ExecutionCmd::Wait { after, timeout, id } => {
            let timeout = timeout.clamp(1, 600);
            Ok(client::call(
                "execution_wait",
                json!({ "executionId": id, "afterSeq": after, "timeoutSec": timeout }),
                Duration::from_secs(timeout + 15),
            )?)
        }
        ExecutionCmd::Read {
            asset,
            artifact,
            version,
            id,
        } => call(
            "execution_read",
            json!({ "executionId": id, "assetId": asset, "artifactId": artifact, "version": version }),
        ),
        ExecutionCmd::Propose { w, body } => {
            let b = json_body(body)?;
            let p = json!({ "spec": b["spec"], "plan": b["plan"], "reason": b["reason"] });
            call("execution_propose", execution_write("propose", w, p))
        }
        ExecutionCmd::Delegate {
            w,
            plan,
            step,
            then,
        } => call(
            "execution_delegate",
            execution_write(
                "delegate",
                w,
                json!({ "planVersion": plan, "stepId": step, "then": then }),
            ),
        ),
        ExecutionCmd::Skip {
            w,
            plan,
            step,
            reason,
            reuse,
            version,
        } => call(
            "execution_skip",
            execution_write(
                "skip",
                w,
                json!({ "planVersion": plan, "stepId": step, "reason": reason, "reuse": reuse, "version": version }),
            ),
        ),
        ExecutionCmd::Complete {
            w,
            plan,
            summary,
            limitations,
        } => call(
            "execution_request_completion",
            execution_write(
                "complete",
                w,
                json!({ "planVersion": plan, "summary": summary, "limitations": limitations }),
            ),
        ),
        ExecutionCmd::Submit {
            w,
            plan,
            step,
            attempt,
            body,
        } => {
            let b = json_body(body)?;
            let p = json!({
                "planVersion": plan, "stepId": step, "attemptId": attempt,
                "artifact": b["artifact"], "summary": b["summary"], "reviews": b["reviews"], "ask": b["ask"],
                "handoff": b["handoff"]
            });
            call("execution_submit", execution_write("submit", w, p))
        }
    }
}
