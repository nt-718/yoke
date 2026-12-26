use super::*;

pub(super) fn git(c: GitCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        GitCmd::Status { target, repo } => (
            call("git_state", json!({ "target": target, "repo": repo }))?,
            print_pretty,
        ),
        GitCmd::Changes { target } => (
            call("git_changes", json!({ "target": target }))?,
            print_changes,
        ),
        GitCmd::Diff {
            target,
            path,
            repo,
            kind,
        } => (
            call(
                "git_diff",
                json!({ "target": target, "path": path, "repo": repo, "kind": kind.map(value_name) }),
            )?,
            print_git_diff,
        ),
        GitCmd::Log {
            target,
            repo,
            limit,
        } => (
            call(
                "git_log",
                json!({ "target": target, "repo": repo, "limit": limit }),
            )?,
            print_pretty,
        ),
        GitCmd::Branches { target, repo } => (
            call("git_branches", json!({ "target": target, "repo": repo }))?,
            print_pretty,
        ),
    })
}

pub(super) fn screen(c: ScreenCmd) -> Result<(Value, Printer), Fail> {
    let pane = |pane_id: String, op: &str| {
        call("screen_pane", json!({ "paneId": pane_id, "op": op }))
            .map(|v| (v, print_screen_done as Printer))
    };
    Ok(match c {
        ScreenCmd::Show => (call("screen_get", json!({}))?, print_screen),
        ScreenCmd::Open {
            screen,
            id,
            tab,
            place,
        } => (
            call(
                "screen_open",
                json!({ "screen": value_name(screen), "id": id, "tab": tab.map(value_name), "where": value_name(place) }),
            )?,
            print_screen_done,
        ),
        ScreenCmd::File { target, path } => (
            call("screen_file", json!({ "target": target, "path": path }))?,
            print_screen_done,
        ),
        ScreenCmd::Changes { target, place } => (
            call(
                "screen_changes",
                json!({ "target": target, "where": value_name(place) }),
            )?,
            print_screen_done,
        ),
        ScreenCmd::Issue { project, key } => (
            call("screen_issue", json!({ "projectId": project, "key": key }))?,
            print_screen_done,
        ),
        ScreenCmd::NewWork {
            project,
            title,
            objective: text,
            objective_file,
            branch,
            base,
            repo,
            issue,
        } => (
            call(
                "screen_new_work",
                json!({
                    "projectId": project, "title": title, "objective": objective(text, objective_file)?,
                    "branch": branch, "base": base, "repos": repo, "issues": issue,
                }),
            )?,
            print_screen_done,
        ),
        ScreenCmd::Launch {
            task,
            agent,
            workspace: ws,
        } => {
            let mut p = json!({ "taskId": task, "agent": agent });
            if let Some(w) = ws {
                p["workspace"] = workspace(&w)?;
            }
            (call("screen_launch", p)?, print_screen_done)
        }
        ScreenCmd::Focus { pane_id } => pane(pane_id, "focus")?,
        ScreenCmd::Zoom { pane_id, off } => pane(pane_id, if off { "unzoom" } else { "zoom" })?,
        ScreenCmd::Close { pane_id } => pane(pane_id, "close")?,
    })
}
