use super::*;

pub(crate) fn print_screen(v: &Value) {
    println!(
        "{}",
        trf!("画面: {} {}", "Screen: {} {}", s(&v["screen"]), s(&v["id"]))
    );
    if let Some(d) = v["dialog"].as_str() {
        println!("{}", trf!("ダイアログ: {d}", "Dialog: {d}"));
    }
    for t in v["tabs"].as_array().into_iter().flatten() {
        let on = if t["active"] == true { "*" } else { " " };
        for p in t["panes"].as_array().into_iter().flatten() {
            let f = if p["focused"] == true { "*" } else { " " };
            println!(
                "{}",
                trf!(
                    "{on} タブ{} {f} {}  {}  {}",
                    "{on} tab {} {f} {}  {}  {}",
                    t["index"],
                    s(&p["id"]),
                    s(&p["kind"]),
                    s(&p["label"])
                )
            );
        }
    }
}

pub(crate) fn print_screen_done(v: &Value) {
    println!("{}", s(&v["done"]));
}

pub(crate) fn print_opened(v: &Value) {
    println!(
        "{}",
        trf!(
            "ワークスペースで開きました: {}",
            "Opened in the workspace: {}",
            s(&v["runId"])
        )
    );
}

pub(crate) fn print_arranged(v: &Value) {
    println!(
        "{}",
        trf!("並べ方を {} にしました", "Arranged as {}", s(&v["arrange"]))
    );
}

fn metric(card: &Value, unit: &str) -> String {
    let value = match card["value"].as_f64() {
        Some(x) if unit == "USD" => format!("${x:.2}"),
        Some(x) => format!("{}", x.round() as i64),
        None => tr!("未取得", "Not available").into(),
    };
    trf!(
        "{value}（{}・{}）",
        "{value} ({}, {})",
        s(&card["status"]),
        s(&card["coverage"])
    )
}

pub(crate) fn print_usage(v: &Value) {
    let k = &v["kpis"];
    kv(&[
        (
            tr!("期間", "Period"),
            trf!(
                "{}〜{}（{}）",
                "{} – {} ({})",
                s(&v["range"]["from"]),
                s(&v["range"]["to"]),
                s(&v["range"]["timezone"])
            ),
        ),
        (tr!("稼働中", "Running"), metric(&k["liveRuns"], "count")),
        (
            tr!("対応待ち", "Needs attention"),
            metric(&k["attention"], "count"),
        ),
        (
            tr!("トークン（実測）", "Tokens (measured)"),
            metric(&k["tokens"], "tokens"),
        ),
        (
            tr!("推定費用（CLI報告）", "Estimated cost (reported by CLI)"),
            metric(&k["cost"], "USD"),
        ),
    ]);
    println!(
        "{}",
        tr!(
            "※ 推定費用は確定請求ではありません。利用枠はアカウント全体の値です（--json で詳細）",
            "Note: the estimated cost is not a final bill. Usage limits are for the whole account (--json for details)"
        )
    );
}

pub(crate) fn print_issues(v: &Value) {
    let rows = v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            vec![
                s(&i["key"]),
                s(&i["title"]),
                s(&i["state"]),
                i["assignees"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default(),
                time(&i["updatedAt"]),
            ]
        })
        .collect();
    table(
        &[
            tr!("キー", "Key"),
            tr!("題名", "Title"),
            tr!("状態", "Status"),
            tr!("担当", "Assignee"),
            tr!("更新", "Updated"),
        ],
        rows,
    );
}

pub(crate) fn print_issue(v: &Value) {
    let i = &v["issue"];
    kv(&[
        (tr!("キー", "Key"), s(&i["key"])),
        (tr!("題名", "Title"), s(&i["title"])),
        (tr!("状態", "Status"), s(&i["state"])),
        ("URL", s(&i["url"])),
    ]);
    if let Some(b) = i["body"].as_str() {
        println!("\n{b}");
    }
}

fn proposal_status(v: &Value) -> String {
    match v.as_str().unwrap_or("") {
        "pending" => tr!("確認待ち", "Pending"),
        "applied" => tr!("反映済み", "Applied"),
        "rejected" => tr!("却下", "Rejected"),
        "handed_off" => tr!("画面で編集", "Edited on screen"),
        "failed" => tr!("失敗", "Failed"),
        "expired" => tr!("期限切れ", "Expired"),
        other => other,
    }
    .to_string()
}

pub(crate) fn print_proposals(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            vec![
                s(&p["id"]),
                proposal_status(&p["status"]),
                s(&p["title"]),
                time(&p["createdAt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("状態", "Status"),
            tr!("内容", "Content"),
            tr!("作成", "Created"),
        ],
        rows,
    );
}

pub(crate) fn print_proposal(v: &Value) {
    kv(&[
        ("ID", s(&v["id"])),
        (tr!("状態", "Status"), proposal_status(&v["status"])),
        (tr!("内容", "Content"), s(&v["title"])),
        (tr!("メッセージ", "Message"), s(&v["message"])),
    ]);
    if v["result"].is_object() {
        let r = &v["result"];
        kv(&[
            (tr!("タスク", "Task"), s(&r["taskId"])),
            (tr!("作業フォルダ", "Working folder"), s(&r["unitId"])),
            (tr!("セッション（run）", "Session (run)"), s(&r["runId"])),
            (tr!("メモリ", "Memory"), s(&r["knowledgeId"])),
        ]);
    }
    if v["status"] == "pending" {
        println!(
            "{}",
            tr!(
                "yoke の画面（アシスタントのパネル）で確認を待っています。",
                "Waiting for review on the yoke screen (the assistant panel)."
            )
        );
    }
    note(v);
}
