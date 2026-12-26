use super::*;

pub(super) fn print_pretty(v: &Value) {
    print_json(v);
}

fn note(v: &Value) {
    if let Some(n) = v["note"].as_str() {
        println!("{}", trf!("※ {n}", "Note: {n}"));
    }
}

pub(super) fn print_status(v: &Value) {
    let c = &v["caller"];
    let caller = match c["kind"].as_str() {
        Some("run") => trf!(
            "セッション {}（{}・エージェント {}）",
            "Session {} ({}, agent {})",
            s(&c["runId"]),
            s(&c["taskTitle"]),
            s(&c["agentName"])
        ),
        _ => tr!("人（端末）", "person (terminal)").into(),
    };
    kv(&[
        (tr!("版", "Version"), s(&v["version"])),
        (tr!("モード", "Mode"), s(&v["mode"])),
        (tr!("データフォルダ", "Data folder"), s(&v["dataDir"])),
        (tr!("ソケット", "Socket"), s(&v["socket"])),
        (
            tr!("稼働中のセッション", "Running sessions"),
            s(&v["liveRuns"]),
        ),
        (tr!("呼び出し元", "Caller"), caller),
    ]);
}

fn agent_label(icon: &Value, name: &Value) -> String {
    match icon.as_str().filter(|i| !i.is_empty()) {
        Some(i) => format!("{i} {}", s(name)),
        None => s(name),
    }
}

fn bookmark_role(v: &Value) -> &'static str {
    if v["role"] == "user" {
        tr!("自分", "You")
    } else {
        "AI"
    }
}

pub(super) fn print_bookmarks(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| {
            vec![
                s(&b["id"]),
                s(&b["runId"]),
                s(&b["itemId"]),
                bookmark_role(b).to_string(),
                s(&b["excerpt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            "run",
            tr!("項目", "Item"),
            tr!("発言", "From"),
            tr!("要約", "Excerpt"),
        ],
        rows,
    );
}

pub(super) fn print_bookmark_one(v: &Value) {
    println!("{} {} {}", s(&v["id"]), bookmark_role(v), s(&v["excerpt"]));
}

mod agents;
pub(super) use agents::*;

mod projects;
pub(super) use projects::*;

mod library;
pub(super) use library::*;

mod sessions;
pub(super) use sessions::*;

mod context;
pub(super) use context::*;

mod other;
pub(super) use other::*;
