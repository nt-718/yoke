use super::*;

pub(super) fn git_state(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.git_repo_state(req_str(p, "target")?, opt_str(p, "repo"))
}

pub(super) fn main_test_status(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.main_test_status(req_str(p, "target")?, opt_str(p, "repo"))
}

pub(super) fn main_test_start(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.main_test_start(req_str(p, "target")?, opt_str(p, "repo"))
}

pub(super) fn main_test_end(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let forget = p.get("forget").and_then(Value::as_bool).unwrap_or(false);
    c.main_test_end(req_str(p, "target")?, opt_str(p, "repo"), forget)
}

pub(super) fn git_changes(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.git_changes(req_str(p, "target")?)
}

/// 変更一覧にあるファイルの差分。種類を指定しなければ今の状態から選ぶ。
pub(super) fn git_diff(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let (target, path, repo) = (
        req_str(p, "target")?,
        req_str(p, "path")?,
        opt_str(p, "repo"),
    );
    let kind = match opt_str(p, "kind") {
        Some(k) => k,
        None => c.git_diff_kind(target, path, repo)?,
    };
    c.git_diff(target, path, kind, repo)
}

pub(super) fn git_log(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(20);
    c.git_log(
        req_str(p, "target")?,
        opt_str(p, "repo"),
        limit.clamp(1, 300) as usize,
    )
}

pub(super) fn git_branches(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.git_branches(req_str(p, "target")?, opt_str(p, "repo"))
}

pub(super) fn shell_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    Ok(json!(c.shell_list(None)))
}

pub(super) fn shell_open(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_shell(caller, p)
}

pub(super) fn editor_open(c: &Core, caller: &Caller, p: &Value) -> Result<Value> {
    c.screen_editor(caller, p)
}

/// 開けるアプリ（HTMLを既定のアプリで開く操作は、スクリプトが動くため人だけ）。
pub(super) fn app_list(c: &Core, _: &Caller, _: &Value) -> Result<Value> {
    let mut v = c.external_apps()?;
    if let Some(a) = v["apps"].as_array_mut() {
        a.retain(|x| x["kind"] != "default");
    }
    Ok(v)
}

pub(super) fn app_args(p: &Value) -> Result<(&str, Option<&str>, Option<&str>, Option<&str>)> {
    let app = opt_str(p, "app");
    let kind = opt_str(p, "kind");
    if app == Some("default") {
        return Err(AppError::validation(tr!(
            "既定のアプリで開く操作は yoke-cli からはできません（画面で開いてください）",
            "Opening in the default app isn't available from yoke-cli (open it on screen)"
        )));
    }
    if kind.is_some_and(|k| !matches!(k, "editor" | "terminal" | "finder")) {
        return Err(AppError::validation(tr!(
            "kind は editor・terminal・finder のどれかです",
            "kind must be editor, terminal, or finder"
        )));
    }
    Ok((req_str(p, "target")?, app, kind, opt_str(p, "path")))
}

pub(super) fn app_open(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let (target, app, kind, path) = app_args(p)?;
    c.open_in_app(target, app, kind, path)
}
