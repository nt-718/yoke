use super::*;

pub(crate) fn print_projects(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            vec![
                s(&p["id"]),
                s(&p["displayName"]),
                s(&p["openTasks"]),
                s(&p["liveRuns"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("タスク", "Task"),
            tr!("稼働中", "Running"),
        ],
        rows,
    );
}

pub(crate) fn print_project_inspect(v: &Value) {
    println!(
        "{}",
        trf!(
            "{}（{}）",
            "{} ({})",
            s(&v["displayPath"]),
            if v["isRepo"] == json!(true) {
                tr!("Gitのリポジトリ", "Git repository")
            } else {
                tr!("Gitのリポジトリではありません", "not a Git repository")
            }
        )
    );
    for p in v["sameBase"].as_array().into_iter().flatten() {
        println!(
            "{}",
            trf!(
                "追加済み: {}（{}）",
                "Already added: {} ({})",
                s(&p["displayName"]),
                s(&p["id"])
            )
        );
    }
    let rows = v["repos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| vec![s(&r["repo"]), s(&r["branch"]), s(&r["displayPath"])])
        .collect();
    table(
        &[
            tr!("リポジトリ", "Repository"),
            tr!("ブランチ", "Branch"),
            tr!("場所", "Location"),
        ],
        rows,
    );
}

pub(crate) fn print_project_saved(v: &Value) {
    println!(
        "{}",
        trf!(
            "変更しました: {}（{}）",
            "Changed: {} ({})",
            s(&v["displayName"]),
            s(&v["id"])
        )
    );
}

pub(crate) fn rows(v: &Value, keys: &[&str]) -> Vec<Vec<String>> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|x| keys.iter().map(|k| s(&x[*k])).collect())
        .collect()
}

pub(crate) fn print_shells(v: &Value) {
    table(
        &[
            "ID",
            tr!("種類", "Kind"),
            tr!("場所", "Location"),
            tr!("稼働", "Live"),
            tr!("実行中", "Running"),
        ],
        v.as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                vec![
                    s(&x["id"]),
                    if x["tool"] == "editor" {
                        s(&x["editor"])
                    } else {
                        s(&x["shell"])
                    },
                    s(&x["cwd"]),
                    s(&x["live"]),
                    s(&x["foreground"]),
                ]
            })
            .collect(),
    );
}

pub(crate) fn print_apps(v: &Value) {
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("種類", "Kind"),
            tr!("使える", "Available"),
        ],
        rows(&v["apps"], &["id", "label", "kind", "available"]),
    );
}

pub(crate) fn print_app_opened(v: &Value) {
    println!(
        "{}",
        trf!(
            "{} で開きました: {}",
            "Opened in {}: {}",
            s(&v["label"]),
            s(&v["path"])
        )
    );
}

pub(crate) fn print_units(v: &Value) {
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("ブランチ", "Branch"),
            tr!("場所", "Location"),
            tr!("稼働中", "Running"),
        ],
        rows(
            &v["units"],
            &["id", "slug", "branchSummary", "displayPath", "liveRuns"],
        ),
    );
}

pub(crate) fn print_worktrees(v: &Value) {
    table(
        &[
            "ID",
            tr!("ブランチ", "Branch"),
            tr!("場所", "Location"),
            tr!("稼働中", "Running"),
        ],
        rows(v, &["id", "branch", "displayPath", "liveRuns"]),
    );
}

// 本線で試す（DEC-20261203-try-on-main-clone）の状態・結果
pub(crate) fn print_main_test(v: &Value) {
    let s = |x: &Value| x.as_str().unwrap_or("").to_string();
    if v.get("restored").is_some() {
        if v["restored"].as_bool() == Some(true) {
            println!(
                "{}",
                trf!(
                    "本線のクローン {} を {} へ戻しました",
                    "Put the main clone {} back on {}",
                    s(&v["main"]),
                    s(&v["branch"])
                )
            );
        } else {
            println!(
                "{}",
                trf!(
                    "本線のクローン {} には触れず、記録を消しました",
                    "Cleared the record without touching the main clone {}",
                    s(&v["main"])
                )
            );
        }
        return;
    }
    let main = &v["main"];
    println!(
        "{}",
        trf!(
            "本線のクローン: {}（{}）",
            "Main clone: {} ({})",
            s(&main["display"]),
            if main["branch"].is_string() {
                s(&main["branch"])
            } else {
                "detached".into()
            }
        )
    );
    if let Some(src) = v["source"].as_object() {
        println!(
            "{}",
            trf!(
                "作業フォルダ: {}（{}）",
                "Working folder: {} ({})",
                s(&src["display"]),
                s(&src["branch"])
            )
        );
    }
    match v["active"].as_object() {
        Some(a) => {
            println!(
                "{}",
                trf!(
                    "持ち込み中: {}（{}）・戻す先 {}",
                    "Brought in: {} ({}), restores to {}",
                    s(&a["sourceDisplay"]),
                    s(&a["sourceBranch"]),
                    s(&a["returnBranch"])
                )
            );
            if v["refreshed"].as_bool() == Some(true) {
                println!(
                    "{}",
                    tr!(
                        "前に持ち込んだものを、今の状態に置き換えました",
                        "Replaced what was brought in before with the current state"
                    )
                );
            }
        }
        None => println!("{}", tr!("持ち込んでいません", "Nothing is brought in")),
    }
    for (k, label) in [
        ("startBlockers", tr!("持ち込めない理由", "Can't bring in")),
        ("endBlockers", tr!("戻せない理由", "Can't restore")),
    ] {
        for w in v[k]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            println!("{label}: {w}");
        }
    }
    if v["moved"].as_bool() == Some(true) {
        println!(
            "{}",
            tr!(
                "本線が持ち込んだ状態から別の所へ移っています（end --forget で記録だけ消せます）",
                "The main clone has moved away from the brought-in state (end --forget clears only the record)"
            )
        );
    }
}

pub(crate) fn print_changes(v: &Value) {
    let one = |r: &Value| {
        println!("{} {}", s(&r["rootDisplay"]), s(&r["branch"]));
        for f in r["files"].as_array().into_iter().flatten() {
            let st = if f["untracked"] == true {
                "??".to_string()
            } else {
                format!("{}{}", s(&f["staged"]), s(&f["unstaged"]))
            };
            println!("  {st} {}", s(&f["path"]));
        }
    };
    match v["repos"].as_array() {
        Some(a) => a.iter().for_each(one),
        None => one(v),
    }
}

pub(crate) fn print_git_diff(v: &Value) {
    let d = &v["diff"];
    if d["binary"] == true {
        println!("{}", tr!("バイナリファイルです", "Binary file"));
    } else {
        print!("{}", d["text"].as_str().unwrap_or(""));
    }
    if d["truncated"] == true {
        println!(
            "{}",
            tr!(
                "\n※ 大きいため途中までです",
                "\nNote: truncated because it is large"
            )
        );
    }
}

pub(crate) fn print_project_added(v: &Value) {
    println!(
        "{}",
        trf!(
            "追加しました: {}（{}）",
            "Added: {} ({})",
            s(&v["displayName"]),
            s(&v["id"])
        )
    );
}

pub(crate) fn print_tasks(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            vec![
                s(&t["id"]),
                s(&t["title"]),
                s(&t["projectName"]),
                s(&t["revision"]),
                s(&t["liveRuns"]),
                time(&t["updatedAt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("タイトル", "Title"),
            tr!("プロジェクト", "Project"),
            tr!("版", "Revision"),
            tr!("稼働中", "Running"),
            tr!("更新", "Updated"),
        ],
        rows,
    );
}

pub(crate) fn print_task(v: &Value) {
    kv(&[
        (tr!("タイトル", "Title"), s(&v["title"])),
        ("ID", s(&v["id"])),
        (tr!("プロジェクト", "Project"), s(&v["projectName"])),
        (tr!("版", "Revision"), s(&v["revision"])),
        (tr!("アーカイブ", "Archived"), time(&v["archivedAt"])),
        (tr!("更新", "Updated"), time(&v["updatedAt"])),
    ]);
    if let Some(o) = v["objective"].as_str().filter(|o| !o.trim().is_empty()) {
        println!("\n{o}");
    }
}

pub(crate) fn print_task_saved(v: &Value) {
    let state = if v["archivedAt"].is_string() {
        tr!("・アーカイブ済み", ", archived")
    } else {
        ""
    };
    println!(
        "{}",
        trf!(
            "保存しました: {}（{}・版{}{state}）",
            "Saved: {} ({}, revision {}{state})",
            s(&v["title"]),
            s(&v["id"]),
            s(&v["revision"])
        )
    );
}
