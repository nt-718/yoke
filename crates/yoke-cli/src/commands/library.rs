use super::*;

pub(super) fn playbook_cmd(c: PlaybookCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        PlaybookCmd::List { query, archived } => (
            call(
                "playbook_list",
                json!({ "q": query, "includeArchived": archived }),
            )?,
            print_playbooks,
        ),
        PlaybookCmd::Get { playbook } => (
            call("playbook_get", json!({ "playbook": playbook }))?,
            print_playbook,
        ),
    })
}

pub(super) fn tool_cmd(c: ToolCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        ToolCmd::List {
            query,
            kind,
            archived,
        } => (
            call(
                "tool_list",
                json!({ "q": query, "kind": kind.map(value_name), "includeArchived": archived }),
            )?,
            print_tools,
        ),
        ToolCmd::Get { tool } => (call("tool_get", json!({ "tool": tool }))?, print_tool),
        ToolCmd::Register {
            file,
            name,
            purpose,
            usage,
        } => (
            call(
                "tool_register",
                json!({ "path": abs_path(&file)?, "name": name, "purpose": purpose, "usage": usage }),
            )?,
            print_tool_registered,
        ),
        ToolCmd::Update {
            tool,
            name,
            purpose,
            usage,
            file,
        } => {
            let path = file.as_deref().map(abs_path).transpose()?;
            (
                call(
                    "tool_update",
                    json!({ "tool": tool, "name": name, "purpose": purpose, "usage": usage, "path": path }),
                )?,
                print_tool,
            )
        }
        ToolCmd::Archive { tool } => (
            call("tool_archive", json!({ "tool": tool }))?,
            print_archived,
        ),
        ToolCmd::Restore { tool } => (
            call("tool_restore", json!({ "tool": tool }))?,
            print_tool_restored,
        ),
    })
}

pub(super) fn skill_cmd(c: SkillCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        SkillCmd::List {
            query,
            kind,
            archived,
        } => {
            let kind = kind.map(|k| match k {
                SkillKindArg::Managed => "managed",
                SkillKindArg::Native => "native_reference",
                SkillKindArg::Vendor => "vendor",
            });
            (
                call(
                    "skill_list",
                    json!({ "q": query, "sourceKind": kind, "includeArchived": archived }),
                )?,
                print_skills,
            )
        }
        SkillCmd::Get { skill } => (call("skill_get", json!({ "skill": skill }))?, print_skill),
        SkillCmd::Create {
            name,
            description,
            body,
            body_file,
        } => {
            let body = objective(body, body_file)?.unwrap_or_default();
            (
                call(
                    "skill_create",
                    json!({ "name": name, "description": description, "body": body }),
                )?,
                print_skill_saved,
            )
        }
        SkillCmd::Duplicate { skill } => (
            call("skill_duplicate", json!({ "skill": skill }))?,
            print_skill_saved,
        ),
        SkillCmd::Check { skill } => (
            call("skill_validate", json!({ "skill": skill }))?,
            print_skill_check,
        ),
        SkillCmd::Scan => (call("skill_scan", json!({}))?, print_scanned),
        SkillCmd::InstallBundled => (
            call("skill_install_bundled", json!({}))?,
            print_skill_installed,
        ),
        SkillCmd::Source(c) => match c {
            SkillSourceCmd::List => (call("skill_source_list", json!({}))?, print_skill_sources),
            SkillSourceCmd::Candidates { project } => (
                call("skill_source_candidates", json!({ "projectId": project }))?,
                print_skill_candidates,
            ),
            SkillSourceCmd::Add { path, project } => (
                call(
                    "skill_source_add",
                    json!({ "path": abs_path(&path)?, "projectId": project }),
                )?,
                print_skill_source_added,
            ),
            SkillSourceCmd::Remove { id } => (
                call("skill_source_remove", json!({ "id": id }))?,
                print_skill_source_removed,
            ),
        },
        SkillCmd::File(c) => match c {
            SkillFileCmd::Get { skill, path } => (
                call("skill_file_read", json!({ "skill": skill, "path": path }))?,
                print_skill_file,
            ),
            SkillFileCmd::Put {
                skill,
                path,
                from,
                expected_hash,
            } => {
                let content = read_text(&from)?;
                (
                    call(
                        "skill_save_file",
                        json!({ "skill": skill, "path": path, "content": content, "expectedHash": expected_hash }),
                    )?,
                    print_skill_saved,
                )
            }
        },
        SkillCmd::DeployPlan(a) => (
            call(
                "skill_deploy_plan",
                deploy_params(&a.skill, a.cli, a.to, a.project),
            )?,
            print_deploy_plan,
        ),
        SkillCmd::Deploy { plan, spec, yes } => {
            let plan_id = plan_then_apply(
                plan,
                yes,
                || match (spec.skill, spec.cli, spec.to) {
                    (Some(skill), Some(cli), Some(to)) => Ok((
                        "skill_deploy_plan",
                        deploy_params(&skill, cli, to, spec.project),
                    )),
                    _ => Err(Fail::Local(
                        tr!(
                            "--yes のときは <スキル> --cli --to を指定してください",
                            "With --yes, specify <skill> --cli --to"
                        )
                        .into(),
                    )),
                },
                tr!(
                    "--plan <計画ID> を指定するか、deploy-plan と同じ指定に --yes を付けてください（先に yoke-cli skill deploy-plan で配置先と内容を確認できます）",
                    "Specify --plan <plan ID>, or add --yes to the same options as deploy-plan (review the target and contents first with yoke-cli skill deploy-plan)"
                ),
            )?;
            (
                call("skill_deploy_apply", json!({ "planId": plan_id }))?,
                print_deployed,
            )
        }
        SkillCmd::Undeploy { deployment_id } => (
            call("skill_undeploy", json!({ "deploymentId": deployment_id }))?,
            print_undeployed,
        ),
        SkillCmd::Archive { skill } => (
            call("skill_archive", json!({ "skill": skill }))?,
            print_archived,
        ),
        SkillCmd::Restore { skill } => (
            call("skill_restore", json!({ "skill": skill }))?,
            print_tool_restored,
        ),
        SkillCmd::TogglePlan(a) => (
            call(
                "skill_toggle_plan",
                toggle_params(&a.skill, a.cli, a.enable, a.project),
            )?,
            print_toggle_plan,
        ),
        SkillCmd::Toggle { plan, spec, yes } => {
            let plan_id = plan_then_apply(
                plan,
                yes,
                || {
                    match (spec.skill, spec.cli, spec.enable || spec.disable) {
                    (Some(skill), Some(cli), true) => Ok((
                        "skill_toggle_plan",
                        toggle_params(&skill, cli, spec.enable, spec.project),
                    )),
                    _ => Err(Fail::Local(
                        tr!("--yes のときは <スキル> --cli と --enable か --disable を指定してください", "With --yes, specify <skill> --cli and --enable or --disable")
                            .into(),
                    )),
                }
                },
                tr!(
                    "--plan <計画ID> を指定するか、toggle-plan と同じ指定に --yes を付けてください（先に yoke-cli skill toggle-plan で差分を確認できます）",
                    "Specify --plan <plan ID>, or add --yes to the same options as toggle-plan (review the diff first with yoke-cli skill toggle-plan)"
                ),
            )?;
            (
                call("skill_toggle_apply", json!({ "planId": plan_id }))?,
                print_toggled,
            )
        }
    })
}
