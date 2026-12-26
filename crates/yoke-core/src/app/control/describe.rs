use super::*;

impl Core {
    /// 確認画面に出す操作の説明（依頼文は先頭だけ）。
    pub(crate) fn describe_act(&self, method: &str, p: &Value) -> String {
        let run_label = |key: &str| {
            opt_str(p, key)
                .map(|r| self.run_label(r))
                .unwrap_or_default()
        };
        let plan = || opt_str(p, "planId").and_then(|id| self.launch_plan_json(id));
        let skill_name = |id: Option<&str>| {
            id.and_then(|id| self.resolve_skill(id).ok())
                .and_then(|id| self.skill_list_name(&id))
                .unwrap_or_default()
        };
        match method {
            "agent_import" => match self.agent_import_prepare(p) {
                Ok(a) => match &a.existing {
                    Some((_, rev, _)) => trf!(
                        "エージェント「{}」を変更（今の版 r{rev}）",
                        "Change agent “{}” (current revision r{rev})",
                        truncate(&a.file.name, 80)
                    ),
                    None => trf!(
                        "エージェント「{}」を新しく登録",
                        "Add agent “{}”",
                        truncate(&a.file.name, 80)
                    ),
                },
                Err(_) => tr!("エージェントを登録", "Add an agent").into(),
            },
            "execution_delegate" => trf!(
                "任せた作業の工程 {} を担当のセッションで始める",
                "Start step {} of the handed-off work in a worker session",
                truncate(opt_str(p, "stepId").unwrap_or(""), 40)
            ),
            "agent_archive" => {
                let name = self
                    .resolve_agent(p)
                    .and_then(|id| self.load_profile(&id))
                    .map(|x| x.1)
                    .unwrap_or_default();
                trf!(
                    "エージェント「{name}」をアーカイブ（一覧から外す）",
                    "Archive agent “{name}” (removes it from the list)"
                )
            }
            "agent_restore" => {
                let name = self
                    .resolve_archived_agent(p)
                    .and_then(|id| self.profile_get(&id))
                    .map(|a| a["name"].as_str().unwrap_or("").to_string())
                    .unwrap_or_default();
                trf!(
                    "エージェント「{name}」のアーカイブを戻す",
                    "Restore archived agent “{name}”"
                )
            }
            "tool_register" => trf!(
                "ツールを登録：{}",
                "Register a tool: {}",
                display_path(std::path::Path::new(opt_str(p, "path").unwrap_or("")))
            ),
            "tool_update" | "tool_archive" | "tool_restore" => {
                let name = opt_str(p, "tool")
                    .and_then(|k| self.resolve_tool(k, method == "tool_restore").ok())
                    .and_then(|id| self.tool_get(&id).ok())
                    .map(|t| t["name"].as_str().unwrap_or("").to_string())
                    .unwrap_or_default();
                match method {
                    "tool_update" => {
                        trf!("ツール「{name}」を変更", "Change tool “{name}”")
                    }
                    "tool_archive" => trf!(
                        "ツール「{name}」をアーカイブ（一覧から外す）",
                        "Archive tool “{name}” (removes it from the list)"
                    ),
                    _ => trf!(
                        "ツール「{name}」のアーカイブを戻す",
                        "Restore archived tool “{name}”"
                    ),
                }
            }
            "project_add" => trf!(
                "フォルダ {} をプロジェクトとして追加",
                "Add folder {} as a project",
                self.project_add_prepare(
                    opt_str(p, "path").unwrap_or(""),
                    opt_str(p, "name"),
                    &repo_names(p).unwrap_or_default()
                )
                .map(|a| display_path(&a.folder))
                .unwrap_or_default()
            ),
            "project_add_repos" => tr!(
                "リポジトリをプロジェクトに追加",
                "Add repositories to the project"
            )
            .into(),
            "project_update" => tr!(
                "プロジェクトの既定のエージェントを変更",
                "Change the project's default agent"
            )
            .into(),
            "shell_open" | "editor_open" | "app_open" => {
                let target = opt_str(p, "target").unwrap_or("");
                let place = self
                    .open_base(target)
                    .map(|b| self.shell_label(target, &b).0)
                    .unwrap_or_default();
                match opt_str(p, "path") {
                    Some(f) => trf!("「{place}」の {f} を開く", "Open {f} in “{place}”"),
                    None => trf!("「{place}」を開く", "Open “{place}”"),
                }
            }
            "knowledge_import" => trf!(
                "ルール「{}」を保存（{}）",
                "Save rule “{}” ({})",
                truncate(opt_str(p, "title").unwrap_or(""), 200),
                match opt_str(p, "scopeKind") {
                    Some("personal") => tr!("範囲：個人", "scope: personal"),
                    Some("task") => tr!("範囲：タスク", "scope: task"),
                    _ => tr!("範囲：プロジェクト", "scope: project"),
                }
            ),
            "skill_deploy_apply" => match plan() {
                Some(pl) => trf!(
                    "スキル「{}」を{}へ配置：{}",
                    "Deploy skill “{}” to {}: {}",
                    skill_name(pl["skillId"].as_str()),
                    adapter_label(pl["adapter"].as_str()),
                    pl["dest"]
                        .as_str()
                        .map(|d| display_path(std::path::Path::new(d)))
                        .unwrap_or_default()
                ),
                None => tr!(
                    "スキルを配置（計画が見つかりません）",
                    "Deploy a skill (plan not found)"
                )
                .into(),
            },
            "skill_toggle_apply" => match plan() {
                Some(pl) => trf!(
                    "スキル「{}」を{}で{}にする：{}",
                    "Set skill “{}” in {} to {}: {}",
                    skill_name(pl["skillId"].as_str()),
                    adapter_label(pl["adapter"].as_str()),
                    if pl["enabled"] == json!(true) {
                        tr!("有効", "enabled")
                    } else {
                        tr!("無効", "disabled")
                    },
                    pl["target"]
                        .as_str()
                        .map(|d| display_path(std::path::Path::new(d)))
                        .unwrap_or_default()
                ),
                None => tr!(
                    "スキルの有効/無効を変更（計画が見つかりません）",
                    "Enable or disable a skill (plan not found)"
                )
                .into(),
            },
            "skill_undeploy" => {
                let target: Option<String> = opt_str(p, "deploymentId").and_then(|id| {
                    self.db
                        .with(|c| {
                            Ok(c.query_row(
                                "SELECT target_path FROM deployments WHERE id=?1",
                                [id],
                                |r| r.get::<_, String>(0),
                            )
                            .ok())
                        })
                        .ok()
                        .flatten()
                });
                trf!(
                    "スキルの配置を外す：{}",
                    "Undeploy a skill: {}",
                    target
                        .map(|t| display_path(std::path::Path::new(&t)))
                        .unwrap_or_default()
                )
            }
            "skill_archive" | "skill_restore" => {
                let restore = method == "skill_restore";
                let name = opt_str(p, "skill")
                    .and_then(|k| self.resolve_skill_in(k, restore).ok())
                    .and_then(|id| self.skill_list_name(&id))
                    .unwrap_or_default();
                if restore {
                    trf!(
                        "スキル「{name}」のアーカイブを戻す",
                        "Restore archived skill “{name}”"
                    )
                } else {
                    trf!(
                        "スキル「{name}」をアーカイブ（一覧から外す。ファイルは消さない）",
                        "Archive skill “{name}” (removes it from the list; files are kept)"
                    )
                }
            }
            "skill_save_file" => trf!(
                "スキル「{}」の {} を保存（{}文字）",
                "Save {1} of skill “{0}” ({2} characters)",
                skill_name(opt_str(p, "skill")),
                opt_str(p, "path").unwrap_or(""),
                p.get("content")
                    .and_then(Value::as_str)
                    .map(|c| c.chars().count())
                    .unwrap_or(0)
            ),
            "session_launch" => match plan() {
                Some(pl) => {
                    let task = pl["taskId"]
                        .as_str()
                        .and_then(|t| self.task_get(t).ok())
                        .and_then(|t| t["title"].as_str().map(str::to_string))
                        .unwrap_or_default();
                    trf!(
                        "セッションを起動：タスク「{task}」・エージェント「{}」・{}",
                        "Launch a session: task “{task}”, agent “{}”, {}",
                        pl["profileName"].as_str().unwrap_or(tr!("なし", "none")),
                        pl["cwd"]
                            .as_str()
                            .map(|c| display_path(std::path::Path::new(c)))
                            .unwrap_or_default()
                    )
                }
                None => tr!(
                    "セッションを起動（計画が見つかりません）",
                    "Launch a session (plan not found)"
                )
                .into(),
            },
            "session_resume" => {
                let title = opt_str(p, "sessionId")
                    .and_then(|s| self.session_get(s).ok())
                    .map(|s| {
                        s["title"]
                            .as_str()
                            .or(s["taskTitle"].as_str())
                            .unwrap_or("")
                            .to_string()
                    })
                    .unwrap_or_default();
                trf!("セッションを再開：{title}", "Resume a session: {title}")
            }
            "session_resume_interrupted" => {
                let names: Vec<String> = self
                    .interrupted_list()
                    .unwrap_or_default()
                    .iter()
                    .filter(|r| r["resumable"] == json!(true))
                    .map(|r| r["label"].as_str().unwrap_or("").to_string())
                    .collect();
                trf!(
                    "途切れたセッションを再開（{}件）：{}",
                    "Resume interrupted sessions ({}): {}",
                    names.len(),
                    truncate(&names.join(tr!("、", ", ")), 200)
                )
            }
            "session_send" => {
                let text = p.get("text").and_then(Value::as_str).unwrap_or("");
                trf!(
                    "{}へ依頼を送信（{}文字）：{}",
                    "Send a request to {} ({} characters): {}",
                    run_label("runId"),
                    text.chars().count(),
                    truncate(text.trim(), 200)
                )
            }
            "session_stop" => trf!(
                "{}を停止（{}）",
                "Stop {} ({})",
                run_label("runId"),
                opt_str(p, "mode").unwrap_or("graceful")
            ),
            "context_fix_apply" => match plan() {
                Some(pl) => trf!(
                    "指示ファイル {} を直す（{}）",
                    "Fix the instruction file {} ({})",
                    pl["label"].as_str().unwrap_or(""),
                    crate::domain::instruction_check::fix_label(pl["fix"].as_str().unwrap_or(""))
                ),
                None => tr!(
                    "指示ファイルを直す（計画が見つかりません）",
                    "Fix an instruction file (plan not found)"
                )
                .into(),
            },
            other => other.to_string(),
        }
    }
}
