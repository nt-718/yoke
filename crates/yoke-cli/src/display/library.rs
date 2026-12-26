use super::*;

pub(crate) fn print_skills(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| {
            vec![
                s(&k["id"]),
                if k["archivedAt"].is_null() {
                    s(&k["name"])
                } else {
                    trf!("{}（アーカイブ）", "{} (archived)", s(&k["name"]))
                },
                skill_kind_label(&k["sourceKind"]),
                format!(
                    "Claude {} / Codex {}",
                    k["deployedClaude"].as_i64().unwrap_or(0),
                    k["deployedCodex"].as_i64().unwrap_or(0)
                ),
                s(&k["description"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("種類", "Kind"),
            tr!("配置", "Deployed"),
            tr!("説明", "Description"),
        ],
        rows,
    );
}

// スキルの種類の表示名（画面と同じ。DEC-20261128-skill-kind-names）
fn skill_kind_label(v: &Value) -> String {
    match v.as_str() {
        Some("managed") => tr!("yokeで作成", "Created in yoke").into(),
        Some("native_reference") => tr!("既存のフォルダ", "Existing folder").into(),
        Some("vendor") => tr!("外部管理（編集不可）", "Managed externally (read-only)").into(),
        _ => s(v),
    }
}

pub(crate) fn print_skill(v: &Value) {
    kv(&[
        ("ID", s(&v["id"])),
        (tr!("名前", "Name"), s(&v["name"])),
        (tr!("説明", "Description"), s(&v["description"])),
        (tr!("種類", "Kind"), skill_kind_label(&v["sourceKind"])),
        (tr!("版", "Revision"), s(&v["revision"])),
        (tr!("フォルダ", "Folder"), s(&v["bundleDisplay"])),
        (
            tr!("ファイル", "Files"),
            trf!("{}件", "{}", v["files"].as_array().map_or(0, Vec::len)),
        ),
    ]);
    for (key, label) in [("claudeCode", "Claude Code"), ("codex", "Codex")] {
        let a = &v["availability"][key];
        println!(
            "{}",
            trf!(
                "{label}: {}（{}）",
                "{label}: {} ({})",
                s(&a["label"]),
                s(&a["state"])
            )
        );
    }
    print_diagnostics(&v["check"]["diagnostics"]);
    let deps: Vec<Vec<String>> = v["deployments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["state"] == "deployed")
        .map(|d| {
            vec![
                s(&d["id"]),
                s(&d["adapter"]),
                s(&d["effectiveState"]),
                s(&d["targetDisplay"]),
            ]
        })
        .collect();
    println!("{}", tr!("\n配置:", "\nDeployments:"));
    table(
        &[
            tr!("配置ID", "Deployment ID"),
            "CLI",
            tr!("状態", "Status"),
            tr!("配置先", "Target"),
        ],
        deps,
    );
    let dup = v["collisions"].as_array().map_or(0, Vec::len);
    if dup > 0 {
        println!(
            "{}",
            trf!(
                "注意: 同じ名前のスキルが他に{dup}件あります",
                "Note: {dup} other skills have the same name"
            )
        );
    }
}

fn print_diagnostics(d: &Value) {
    for x in d.as_array().into_iter().flatten() {
        let sev = match x["severity"].as_str() {
            Some("error") => tr!("エラー", "Error"),
            Some("warning") => tr!("警告", "Warning"),
            _ => tr!("情報", "Info"),
        };
        println!("{sev}: {}", s(&x["message"]));
    }
}

pub(crate) fn print_default_models(v: &Value) {
    let show = |x: &Value| {
        x.as_str().map_or(
            tr!("（CLIの既定）", "(CLI default)").to_string(),
            str::to_string,
        )
    };
    kv(&[
        ("Claude Code", show(&v["claudeCode"])),
        ("Codex", show(&v["codex"])),
    ]);
}

pub(crate) fn print_skill_saved(v: &Value) {
    println!(
        "{}",
        trf!(
            "保存しました: {}（{}・版{}）",
            "Saved: {} ({}, revision {})",
            s(&v["name"]),
            s(&v["id"]),
            s(&v["revision"])
        )
    );
    print_diagnostics(&v["check"]["diagnostics"]);
}

pub(crate) fn print_skill_check(v: &Value) {
    let n = v["diagnostics"].as_array().map_or(0, Vec::len);
    if n == 0 {
        println!(
            "{}",
            tr!(
                "問題はありません（スクリプトは実行していません）",
                "No problems (scripts weren't run)"
            )
        );
    } else {
        print_diagnostics(&v["diagnostics"]);
    }
}

pub(crate) fn print_scanned(v: &Value) {
    println!(
        "{}",
        trf!("読み直しました: {}件", "Rescanned: {}", s(&v["found"]))
    );
}

pub(crate) fn print_skill_sources(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            vec![
                s(&x["id"]),
                s(&x["label"]),
                s(&x["adapter"]),
                s(&x["skillCount"]),
                s(&x["displayPath"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            "CLI",
            tr!("スキル数", "Skills"),
            tr!("フォルダ", "Folder"),
        ],
        rows,
    );
}

pub(crate) fn print_skill_candidates(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            vec![
                s(&x["adapter"]),
                s(&x["label"]),
                if x["exists"] == json!(true) {
                    tr!("あり", "Yes")
                } else {
                    tr!("なし", "None")
                }
                .into(),
                if x["registeredId"].is_string() {
                    trf!("登録済み（{}）", "Registered ({})", s(&x["registeredId"]))
                } else {
                    tr!("未登録", "Not registered").into()
                },
                s(&x["path"]),
            ]
        })
        .collect();
    table(
        &[
            "CLI",
            tr!("名前", "Name"),
            tr!("フォルダ", "Folder"),
            tr!("登録", "Registered"),
            tr!("パス", "Path"),
        ],
        rows,
    );
    println!(
        "{}",
        tr!(
            "\n登録するには: yoke-cli skill source add <パス>",
            "\nTo register: yoke-cli skill source add <path>"
        )
    );
}

pub(crate) fn print_skill_source_added(v: &Value) {
    println!(
        "{}",
        trf!(
            "登録しました: {}（{}・スキル{}件）",
            "Registered: {} ({}, skills: {})",
            s(&v["displayPath"]),
            s(&v["id"]),
            s(&v["skillCount"])
        )
    );
}

pub(crate) fn print_skill_source_removed(_: &Value) {
    println!(
        "{}",
        tr!(
            "登録を解除しました（ファイルは削除していません）",
            "Unregistered (files weren't deleted)"
        )
    );
}

pub(crate) fn print_skill_file(v: &Value) {
    println!("# {}  hash={}", s(&v["path"]), s(&v["hash"]));
    if v["binary"] == json!(true) {
        println!(
            "{}",
            tr!("（バイナリのため表示しません）", "(not shown: binary)")
        );
    } else {
        print!("{}", v["text"].as_str().unwrap_or(""));
    }
}

fn print_diff(d: &Value) {
    for l in d["lines"].as_array().into_iter().flatten() {
        let tag = l["tag"].as_str().unwrap_or(" ");
        if tag != " " {
            println!("{tag}{}", l["text"].as_str().unwrap_or(""));
        }
    }
    if d["truncated"] == json!(true) {
        println!("{}", tr!("（差分が長いため途中まで）", "(diff truncated)"));
    }
}

pub(crate) fn print_deploy_plan(v: &Value) {
    kv(&[
        (tr!("計画ID", "Plan ID"), s(&v["planId"])),
        (tr!("配置先", "Target"), s(&v["destDisplay"])),
        (
            tr!("既存", "Existing"),
            if v["replace"] == json!(true) {
                tr!(
                    "yokeが配置したコピーを更新",
                    "updates the copy deployed by yoke"
                )
                .into()
            } else {
                tr!("なし（新規）", "none (new)").to_string()
            },
        ),
        (tr!("反映のタイミング", "Takes effect"), s(&v["timing"])),
    ]);
    println!("{}", tr!("\nコピーするファイル:", "\nFiles to copy:"));
    for f in v["files"].as_array().into_iter().flatten() {
        println!(
            "{}",
            trf!(
                "  {}（{}バイト）",
                "  {} ({} bytes)",
                s(&f["path"]),
                s(&f["size"])
            )
        );
    }
    for n in v["notes"].as_array().into_iter().flatten() {
        println!("{}", trf!("・{}", "- {}", s(n)));
    }
    println!(
        "{}",
        trf!(
            "\n配置するには: yoke-cli skill deploy --plan {}（15分有効）",
            "\nTo deploy: yoke-cli skill deploy --plan {} (valid for 15 minutes)",
            s(&v["planId"])
        )
    );
}

pub(crate) fn print_deployed(v: &Value) {
    println!(
        "{}",
        trf!(
            "配置しました: {}（配置ID {}）",
            "Deployed: {} (deployment ID {})",
            s(&v["dest"]),
            s(&v["deploymentId"])
        )
    );
}

pub(crate) fn print_undeployed(_: &Value) {
    println!(
        "{}",
        tr!(
            "配置を外しました（コピーは yoke の管理領域へ移しました。原本は残っています）",
            "Undeployed (the copy was moved to yoke's managed area; the original remains)"
        )
    );
}

pub(crate) fn print_toggle_plan(v: &Value) {
    kv(&[
        (tr!("計画ID", "Plan ID"), s(&v["planId"])),
        (tr!("変更するファイル", "File to change"), s(&v["target"])),
    ]);
    println!("{}", tr!("\n差分:", "\nDiff:"));
    print_diff(&v["diff"]);
    for n in v["notes"].as_array().into_iter().flatten() {
        println!("{}", trf!("・{}", "- {}", s(n)));
    }
    println!(
        "{}",
        trf!(
            "\n変更するには: yoke-cli skill toggle --plan {}（15分有効）",
            "\nTo change: yoke-cli skill toggle --plan {} (valid for 15 minutes)",
            s(&v["planId"])
        )
    );
}

pub(crate) fn print_toggled(v: &Value) {
    println!(
        "{}",
        trf!(
            "{}にしました",
            "Set to {}",
            if v["enabled"] == json!(true) {
                tr!("有効", "enabled")
            } else {
                tr!("無効", "disabled")
            }
        )
    );
}

pub(crate) fn print_skill_installed(v: &Value) {
    println!(
        "{}: {}",
        if v["created"].as_bool() == Some(true) {
            tr!("追加しました", "Added")
        } else {
            tr!("追加済みです", "Already added")
        },
        s(&v["id"])
    );
    println!(
        "{}",
        trf!(
            "CLI へ配置するには: yoke-cli skill deploy-plan {} --cli claude_code --to personal",
            "To deploy to a CLI: yoke-cli skill deploy-plan {} --cli claude_code --to personal",
            s(&v["id"])
        )
    );
}

fn tool_kind_label(v: &Value) -> String {
    match v.as_str() {
        Some("script") => tr!("スクリプト", "Script").into(),
        Some("openapi") => "OpenAPI".into(),
        Some("other") => tr!("ファイル", "File").into(),
        _ => s(v),
    }
}

fn tool_file_label(v: &Value) -> String {
    format!(
        "{}{}",
        s(&v["sourceDisplay"]),
        if v["fileExists"] == json!(false) {
            tr!("（ファイルなし）", " (file missing)")
        } else {
            ""
        }
    )
}

pub(crate) fn print_playbooks(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| {
            vec![
                s(&b["id"]),
                format!(
                    "{}{}",
                    s(&b["name"]),
                    if b["archivedAt"].is_null() {
                        ""
                    } else {
                        tr!("（アーカイブ済み）", " (archived)")
                    }
                ),
                s(&b["stepCount"]),
                s(&b["useWhen"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("工程", "Steps"),
            tr!("使う場面", "Use when"),
        ],
        rows,
    );
}

pub(crate) fn print_playbook(v: &Value) {
    kv(&[
        (tr!("名前", "Name"), s(&v["name"])),
        ("ID", s(&v["id"])),
        (tr!("使う場面", "Use when"), s(&v["useWhen"])),
        (tr!("エージェント", "Agent"), s(&v["profileName"])),
        (tr!("終わりの条件", "Done when"), s(&v["doneWhen"])),
        (tr!("版", "Revision"), s(&v["revision"])),
    ]);
    println!();
    for (i, st) in v["steps"].as_array().into_iter().flatten().enumerate() {
        let mut line = format!("{}. {}", i + 1, s(&st["text"]));
        if let Some(k) = st["skill"].as_str() {
            line.push_str(&format!(" [{}: {k}]", tr!("スキル", "skill")));
        }
        if let Some(d) = st["doneWhen"].as_str().filter(|d| !d.is_empty()) {
            line.push_str(&format!(" — {}: {d}", tr!("終わり", "done when")));
        }
        println!("{line}");
    }
    if let Some(r) = v["request"].as_str().filter(|r| !r.is_empty()) {
        println!("\n{}\n{r}", tr!("頼むことのひな形：", "Request template:"));
    }
}

pub(crate) fn print_tools(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            vec![
                s(&t["id"]),
                format!(
                    "{}{}",
                    s(&t["name"]),
                    if t["archivedAt"].is_null() {
                        ""
                    } else {
                        tr!("（アーカイブ済み）", " (archived)")
                    }
                ),
                tool_kind_label(&t["kind"]),
                s(&t["agentCount"]),
                s(&t["purpose"]),
                tool_file_label(t),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("種類", "Kind"),
            tr!("エージェント", "Agents"),
            tr!("用途", "Purpose"),
            tr!("ファイル", "File"),
        ],
        rows,
    );
}

pub(crate) fn print_tool(v: &Value) {
    let names = v["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| s(&a["name"]))
        .collect::<Vec<_>>()
        .join(tr!("、", ", "));
    kv(&[
        (tr!("名前", "Name"), s(&v["name"])),
        ("ID", s(&v["id"])),
        (tr!("種類", "Kind"), tool_kind_label(&v["kind"])),
        (tr!("用途", "Purpose"), s(&v["purpose"])),
        (tr!("呼び方", "Usage"), s(&v["usage"])),
        (tr!("ファイル", "File"), tool_file_label(v)),
        (tr!("エージェント", "Agents"), s(&json!(names))),
        (tr!("版", "Revision"), s(&v["revision"])),
    ]);
    if let Some(e) = v["apiError"].as_str() {
        println!("\n{e}");
    }
    let api = &v["api"];
    if api.is_object() {
        println!();
        kv(&[
            ("API", s(&api["title"])),
            (tr!("APIの版", "API version"), s(&api["version"])),
            (
                tr!("接続先", "Servers"),
                api["servers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(s)
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            (tr!("エンドポイント", "Endpoints"), s(&api["endpointCount"])),
        ]);
        println!();
        let rows = api["endpoints"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| vec![s(&e["method"]), s(&e["path"]), s(&e["summary"])])
            .collect();
        table(
            &[
                tr!("メソッド", "Method"),
                tr!("パス", "Path"),
                tr!("概要", "Summary"),
            ],
            rows,
        );
    }
}

pub(crate) fn print_tool_registered(v: &Value) {
    println!(
        "{}",
        if v["created"] == json!(true) {
            trf!(
                "登録しました: {}（{}・{}）",
                "Registered: {} ({}, {})",
                s(&v["name"]),
                s(&v["id"]),
                tool_kind_label(&v["kind"])
            )
        } else {
            trf!(
                "登録済みです（変更していません）: {}（{}）",
                "Already registered (nothing changed): {} ({})",
                s(&v["name"]),
                s(&v["id"])
            )
        }
    );
}

pub(crate) fn print_tool_restored(v: &Value) {
    println!("{}", trf!("戻しました: {}", "Restored: {}", s(&v["id"])));
}

pub(crate) fn print_knowledge_list(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| {
            vec![
                s(&k["id"]),
                s(&k["title"]),
                s(&k["kind"]),
                s(&k["scopeKind"]),
                time(&k["updatedAt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("タイトル", "Title"),
            tr!("種類", "Kind"),
            tr!("範囲", "Scope"),
            tr!("更新", "Updated"),
        ],
        rows,
    );
}

pub(crate) fn print_knowledge(v: &Value) {
    kv(&[
        (tr!("タイトル", "Title"), s(&v["title"])),
        ("ID", s(&v["id"])),
        (tr!("種類", "Kind"), s(&v["kind"])),
        (tr!("範囲", "Scope"), s(&v["scopeKind"])),
        (tr!("版", "Revision"), s(&v["revision"])),
    ]);
    if let Some(b) = v["body"].as_str() {
        println!("\n{b}");
    }
}

pub(crate) fn print_knowledge_saved(v: &Value) {
    println!(
        "{}",
        trf!(
            "登録しました: {}（{}）",
            "Registered: {} ({})",
            s(&v["title"]),
            s(&v["id"])
        )
    );
}
