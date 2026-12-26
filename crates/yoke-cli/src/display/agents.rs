use super::*;

pub(crate) fn print_agents(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            vec![
                s(&a["id"]),
                format!(
                    "{}{}",
                    agent_label(&a["config"]["icon"], &a["name"]),
                    if a["archivedAt"].is_null() {
                        ""
                    } else {
                        tr!("（アーカイブ済み）", " (archived)")
                    }
                ),
                s(&a["config"]["adapter"]),
                s(&a["runCount"]),
                time(&a["lastStartedAt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            "CLI",
            tr!("起動回数", "Launches"),
            tr!("最後の起動", "Last launched"),
        ],
        rows,
    );
}

pub(crate) fn print_agent(v: &Value) {
    let c = &v["config"];
    let st = &v["stats"];
    kv(&[
        (tr!("名前", "Name"), agent_label(&c["icon"], &v["name"])),
        ("ID", s(&v["id"])),
        (tr!("版", "Revision"), s(&v["revision"])),
        (tr!("概要", "Summary"), s(&c["summary"])),
        ("CLI", s(&c["adapter"])),
        (tr!("モデル", "Model"), s(&c["model"])),
        (
            tr!("役割の指示", "Role instructions"),
            trf!(
                "{}文字",
                "{} characters",
                c["instructions"].as_str().map_or(0, |t| t.chars().count())
            ),
        ),
        (tr!("起動回数", "Launches"), s(&st["runs"])),
        (tr!("稼働中", "Running"), s(&st["live"])),
        (
            tr!("最後の起動", "Last launched"),
            time(&st["lastStartedAt"]),
        ),
    ]);
}

pub(crate) fn print_imported(v: &Value) {
    println!(
        "{}",
        trf!(
            "{}: {}（{}・版{}）",
            "{}: {} ({}, revision {})",
            if v["created"] == json!(true) {
                tr!("作成しました", "Created")
            } else {
                tr!("更新しました", "Updated")
            },
            s(&v["name"]),
            s(&v["id"]),
            s(&v["revision"])
        )
    );
    let list = |key: &str| -> Vec<String> {
        v[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    let ignored = list("ignored");
    if !ignored.is_empty() {
        println!(
            "{}",
            trf!(
                "yokeにない項目は無視しました: {}",
                "Ignored fields not in yoke: {}",
                ignored.join(", ")
            )
        );
    }
    for n in list("notes").into_iter().chain(list("warnings")) {
        println!("{}", trf!("注意: {n}", "Note: {n}"));
    }
}

pub(crate) fn print_exported(v: &Value) {
    match v["writtenTo"].as_str() {
        Some(p) => println!("{}", trf!("書き出しました: {p}", "Exported: {p}")),
        None => print!("{}", v["content"].as_str().unwrap_or("")),
    }
}

pub(crate) fn print_restored(v: &Value) {
    println!(
        "{}",
        trf!(
            "戻しました: {}（{}）",
            "Restored: {} ({})",
            s(&v["name"]),
            s(&v["id"])
        )
    );
    if v["sameName"].as_i64().unwrap_or(0) > 0 {
        println!(
            "{}",
            tr!(
                "同じ名前のエージェントがあります。指定にはIDを使ってください",
                "Another agent has the same name. Use the ID to refer to it"
            )
        );
    }
}

pub(crate) fn print_archived(v: &Value) {
    println!(
        "{}",
        trf!("アーカイブしました: {}", "Archived: {}", s(&v["id"]))
    );
}
