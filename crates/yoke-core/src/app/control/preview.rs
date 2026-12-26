use super::*;

impl Core {
    /// 確認の画面に出す内容：差分（エージェントの設定・ルール）と、権限に関わる引数の注意。
    pub(super) fn act_preview(
        &self,
        method: &str,
        caller: &Caller,
        p: &Value,
    ) -> Result<ActPreview> {
        let mut out = ActPreview::default();
        let (before, after) = match method {
            "agent_import" => {
                let a = self.agent_import_prepare(p)?;
                let check = self.profile_check(&a.cfg)?;
                if let Some(e) = check["issues"]
                    .as_array()
                    .and_then(|x| x.iter().find(|i| i["severity"] == "error"))
                {
                    return Err(AppError::validation(
                        e["message"]
                            .as_str()
                            .unwrap_or(tr!("検証エラー", "Validation error"))
                            .to_string(),
                    ));
                }
                out.warnings = permission_values(&a.cfg);
                let before = match &a.existing {
                    Some((id, rev, cfg)) => {
                        out.target = Some(format!("{id}:{rev}"));
                        agent_file::render(&self.agent_file_of(&a.file.name, cfg)?)
                    }
                    None => String::new(),
                };
                (
                    before,
                    agent_file::render(&self.agent_file_of(&a.file.name, &a.cfg)?),
                )
            }
            "agent_archive" => {
                let id = self.resolve_agent(p)?;
                let (rev, _, _) = self.load_profile(&id)?;
                out.target = Some(format!("{id}:{rev}"));
                return Ok(out);
            }
            // 戻すと起動できるようになるので、中身と権限に関わる引数を見せる（DEC-20261130-restore-archived-agents）
            "agent_restore" => {
                let id = self.resolve_archived_agent(p)?;
                let a = self.profile_get(&id)?;
                let cfg: ProfileConfig = serde_json::from_value(a["config"].clone())?;
                out.warnings = permission_values(&cfg);
                out.target = Some(format!("{id}:{}", a["revision"]));
                (
                    String::new(),
                    agent_file::render(
                        &self.agent_file_of(a["name"].as_str().unwrap_or(""), &cfg)?,
                    ),
                )
            }
            "knowledge_import" => {
                deny_memory_from_run(caller, p)?;
                (
                    String::new(),
                    p.get("body")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                )
            }
            "tool_register" => {
                let path = req_str(p, "path")?;
                let d = self.tool_prepare(
                    std::path::Path::new(path),
                    opt_str(p, "name"),
                    tool_text(p, "purpose"),
                    tool_text(p, "usage"),
                )?;
                // 登録するとエージェントの指示に入りうる文と、実行されうるファイルを見せる
                let real = std::fs::canonicalize(&d.path).unwrap_or_else(|_| d.path.clone());
                out.details = vec![
                    (tr!("ファイル", "File").into(), display_path(&d.path)),
                    (tr!("種類", "Kind").into(), d.kind.label().into()),
                    (tr!("名前", "Name").into(), d.name),
                    (tr!("用途", "Purpose").into(), d.purpose),
                    (tr!("呼び方", "Usage").into(), d.usage),
                    (
                        tr!("許可すると", "If you allow this").into(),
                        tr!("ツールの一覧に加わります。エージェントに持たせると、起動時にこの内容が渡ります。ファイルは変更しません", "It's added to the tool list. When an agent has it, this is passed at launch. The file isn't changed")
                            .into(),
                    ),
                ];
                if real != d.path {
                    out.details
                        .insert(1, (tr!("実体", "Actual file").into(), display_path(&real)));
                }
                out.details.retain(|(_, v)| !v.is_empty());
                return Ok(out);
            }
            "tool_update" => {
                let id = self.resolve_tool(req_str(p, "tool")?, false)?;
                let a = self.tool_update_prepare(&id, p)?;
                out.target = Some(format!("{id}:{}", a.revision));
                (a.before, a.after)
            }
            "tool_archive" | "tool_restore" => {
                let id = self.resolve_tool(req_str(p, "tool")?, method == "tool_restore")?;
                let t = self.tool_get(&id)?;
                out.target = Some(format!("{id}:{}", t["revision"]));
                out.details = vec![(
                    tr!("ファイル", "File").into(),
                    t["sourceDisplay"].as_str().unwrap_or("").to_string(),
                )];
                return Ok(out);
            }
            "main_test_start" | "main_test_end" => {
                let st = self.main_test_status(req_str(p, "target")?, opt_str(p, "repo"))?;
                let start = method == "main_test_start";
                let forget = p.get("forget").and_then(Value::as_bool).unwrap_or(false);
                let (ok, why) = if start {
                    (st["canStart"].as_bool() == Some(true), &st["startBlockers"])
                } else {
                    (
                        st["canEnd"].as_bool() == Some(true)
                            && (!st["moved"].as_bool().unwrap_or(false) || forget),
                        &st["endBlockers"],
                    )
                };
                if st["active"].is_null() && !start {
                    return Err(AppError::not_found(tr!(
                        "本線のクローンへ持ち込んだ記録がありません",
                        "There's no record of bringing work into the main clone"
                    )));
                }
                if !ok {
                    let lines: Vec<&str> = why
                        .as_array()
                        .map(|a| a.iter().filter_map(Value::as_str).collect())
                        .unwrap_or_default();
                    return Err(AppError::conflict(if lines.is_empty() {
                        tr!("本線のクローンが、持ち込んだ状態から別の所へ移っています（--forget で記録だけ消せます）", "The main clone has moved away from the state that was brought in (--forget clears only the record)").to_string()
                    } else {
                        lines.join("\n")
                    }));
                }
                let s = |v: &Value| v.as_str().unwrap_or("").to_string();
                let ret = if st["active"].is_null() {
                    s(&st["main"]["branch"])
                } else {
                    s(&st["active"]["returnBranch"])
                };
                let ret = if ret.is_empty() {
                    tr!(
                        "（持ち込む前のコミット）",
                        "(the commit before bringing work in)"
                    )
                    .to_string()
                } else {
                    ret
                };
                out.details = vec![(
                    tr!("本線のクローン", "Main clone").into(),
                    s(&st["main"]["display"]),
                )];
                if start {
                    out.details.push((
                        tr!("持ち込む作業フォルダ", "Working folder to bring in").into(),
                        trf!(
                            "{}（{}）",
                            "{} ({})",
                            s(&st["source"]["display"]),
                            s(&st["source"]["branch"])
                        ),
                    ));
                }
                out.details.push((tr!("戻す先", "Restores to").into(), ret));
                let agents: Vec<&str> = st["main"]["agents"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                if !agents.is_empty() {
                    out.details.push((
                        tr!(
                            "本線で動いているエージェント",
                            "Agents running in the main clone"
                        )
                        .into(),
                        agents.join("\n"),
                    ));
                }
                out.details.push((
                    tr!("許可すると", "If you allow this").into(),
                    if start {
                        tr!("本線のクローンのファイルを、この作業フォルダの今の状態（未コミット・未追跡を含む）に切り替えます（detached）。作業フォルダは変えません。本線に変更があれば何もしません", "Switches the main clone's files to this working folder's current state, including uncommitted and untracked changes (detached). The working folder isn't changed. Nothing happens if the main clone has changes")
                    } else if forget && st["moved"].as_bool() == Some(true) {
                        tr!("本線のクローンには触れず、持ち込んだ記録だけを消します", "Clears only the record without touching the main clone")
                    } else {
                        tr!("本線のクローンを、持ち込む前のブランチへ戻します。持ち込んだ後に本線で変更されたものがあれば何もしません", "Puts the main clone back on the branch it was on. Nothing happens if anything was changed in the main clone afterwards")
                    }
                    .into(),
                ));
                out.details.retain(|(_, v)| !v.is_empty());
                return Ok(out);
            }
            "project_add" => {
                let a = self.project_add_prepare(
                    req_str(p, "path")?,
                    opt_str(p, "name"),
                    &repo_names(p)?,
                )?;
                let repos = if a.repos.is_empty() {
                    tr!(
                        "なし（Gitのリポジトリではありません）",
                        "None (not a Git repository)"
                    )
                    .to_string()
                } else {
                    a.repos
                        .iter()
                        .map(|r| trf!("{}（{}）", "{} ({})", r.rel, display_path(&r.path)))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                out.details = vec![
                    (tr!("プロジェクト名", "Project name").into(), a.name),
                    (tr!("フォルダ", "Folder").into(), display_path(&a.folder)),
                    (tr!("リポジトリ", "Repository").into(), repos),
                    (
                        tr!("許可すると", "If you allow this").into(),
                        tr!("このフォルダの中のファイルの表示と、ここでのセッションの起動ができるようになります。ファイルは変更しません", "Files in this folder can be viewed and sessions can be started here. No files are changed")
                            .into(),
                    ),
                ];
                return Ok(out);
            }
            "project_add_repos" => {
                let id = req_str(p, "id")?;
                let repos =
                    self.project_add_repos_prepare(id, req_str(p, "path")?, &repo_names(p)?)?;
                out.details = vec![
                    (
                        tr!("プロジェクト", "Project").into(),
                        self.project_get(id)?["displayName"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                    ),
                    (
                        tr!("追加するリポジトリ", "Repositories to add").into(),
                        repos
                            .iter()
                            .map(|r| trf!("{}（{}）", "{} ({})", r.rel, display_path(&r.path)))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                    (
                        tr!("許可すると", "If you allow this").into(),
                        tr!("このリポジトリの中のファイルの表示と、ここでのセッションの起動ができるようになります。ファイルは変更しません", "Files in this repository can be viewed and sessions can be started here. No files are changed")
                            .into(),
                    ),
                ];
                return Ok(out);
            }
            "project_update" => {
                if let Some(a) = opt_str(p, "agent") {
                    let id = self.resolve_agent(&json!({ "name": a }))?;
                    let (rev, name, cfg) = self.load_profile(&id)?;
                    out.target = Some(format!("{id}:{rev}"));
                    out.details = vec![(tr!("既定のエージェント", "Default agent").into(), name)];
                    out.warnings = permission_values(&cfg);
                }
                return Ok(out);
            }
            "shell_open" => {
                let o = self.shell_open_prepare(p)?;
                out.details = vec![
                    (tr!("フォルダ", "Folder").into(), display_path(&o.base)),
                    (tr!("開くもの", "Opens").into(), o.program),
                    (
                        tr!("許可すると", "If you allow this").into(),
                        tr!("あなたのシェルを開きます（シェルの設定ファイルが読み込まれます）。コマンドは入力しません", "Opens your shell (its configuration files are loaded). No commands are typed")
                            .into(),
                    ),
                ];
                return Ok(out);
            }
            "editor_open" => {
                let o = self.editor_open_prepare(p)?;
                out.details = vec![
                    (tr!("フォルダ", "Folder").into(), display_path(&o.base)),
                    (tr!("開くもの", "Opens").into(), o.program),
                ];
                if let Some(f) = o.path {
                    out.details.push((tr!("ファイル", "File").into(), f));
                }
                return Ok(out);
            }
            "app_open" => {
                let (target, app, kind, path) = app_args(p)?;
                let (_, app, real) = self.plan_open_in_app(target, app, kind, path)?;
                out.details = vec![
                    (tr!("アプリ", "App").into(), app.label.into()),
                    (tr!("開く場所", "Opens at").into(), display_path(&real)),
                ];
                return Ok(out);
            }
            "session_launch" => {
                let cfg = opt_str(p, "planId")
                    .and_then(|id| self.launch_plan_json(id))
                    .and_then(|pl| serde_json::from_value(pl["config"].clone()).ok());
                if let Some(cfg) = cfg {
                    out.warnings = permission_values(&cfg);
                }
                return Ok(out);
            }
            "execution_delegate" => return self.delegate_preview(caller, p),
            _ => return Ok(out),
        };
        let diff = line_diff(&before, &after, CONFIRM_DIFF_LINES);
        if diff.truncated {
            return Err(AppError::validation(trf!(
                "大きすぎるため画面で確認できません（差分{CONFIRM_DIFF_LINES}行まで）。人が画面か端末から取り込んでください",
                "Too large to review on screen (up to {CONFIRM_DIFF_LINES} diff lines). A person must import it from the screen or a terminal"
            )));
        }
        out.diff = Some(diff);
        Ok(out)
    }
}
