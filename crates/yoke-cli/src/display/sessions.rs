use super::*;

fn run_state(r: &Value) -> String {
    if r["openApprovals"].as_i64().unwrap_or(0) > 0 {
        return tr!("承認待ち", "Needs approval").into();
    }
    match r["processState"].as_str() {
        Some("running") => s(&r["activityState"]),
        _ => s(&r["processState"]),
    }
}

fn session_rows(v: &Value) -> Vec<Vec<String>> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let name = r["sessionTitle"]
                .as_str()
                .or(r["taskTitle"].as_str())
                .unwrap_or("");
            vec![
                s(&r["runId"]),
                s(&r["sessionId"]),
                agent_label(&r["agentIcon"], &json!(name)),
                s(&r["adapter"]),
                run_state(r),
                time(&r["startedAt"]),
            ]
        })
        .collect()
}

pub(crate) fn print_sessions(v: &Value) {
    table(
        &[
            "RUN",
            tr!("セッション", "Session"),
            tr!("名前", "Name"),
            "CLI",
            tr!("状態", "Status"),
            tr!("開始", "Started"),
        ],
        session_rows(v),
    );
}

pub(crate) fn print_session(v: &Value) {
    kv(&[
        (tr!("名前", "Name"), s(&v["title"])),
        ("ID", s(&v["id"])),
        (tr!("タスク", "Task"), s(&v["taskTitle"])),
        ("CLI", s(&v["adapter"])),
        (
            tr!("再開", "Resumable"),
            if v["canResume"] == json!(true) {
                tr!("できる", "yes")
            } else {
                tr!("できない", "no")
            }
            .into(),
        ),
    ]);
    println!();
    print_sessions(&v["runs"]);
}

pub(crate) fn print_plan(v: &Value) {
    let ip = &v["initialPrompt"];
    let prompt = if ip["send"] == json!(true) {
        trf!(
            "送る（{}文字）",
            "will be sent ({} characters)",
            s(&ip["chars"])
        )
    } else if ip["requested"] == json!(true) {
        trf!("送れない（{}）", "can't be sent ({})", s(&ip["reason"]))
    } else {
        tr!("送らない", "not sent").into()
    };
    kv(&[
        (tr!("計画ID", "Plan ID"), s(&v["planId"])),
        ("CLI", s(&v["adapter"])),
        (tr!("エージェント", "Agent"), s(&v["profileName"])),
        (tr!("名前", "Name"), s(&v["sessionName"])),
        (tr!("作業フォルダ", "Working folder"), s(&v["cwdDisplay"])),
        (tr!("最初のメッセージ", "First message"), prompt),
        (tr!("文脈", "Context"), context_line(&v["context"])),
    ]);
    let warnings = v["profileIssues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["severity"] == "warning")
        .filter_map(|i| i["message"].as_str())
        .chain(
            v["integration"]["warnings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        );
    for w in warnings {
        println!("{}", trf!("注意: {w}", "Note: {w}"));
    }
    println!(
        "{}",
        trf!(
            "\n起動するには: yoke-cli session launch --plan {}（15分有効）",
            "\nTo launch: yoke-cli session launch --plan {} (valid for 15 minutes)",
            s(&v["planId"])
        )
    );
    note(v);
}

// 新しいセッションで続ける（DEC-20261205-continue-in-new-session）：引き継ぎメモと計画
pub(crate) fn print_continue_plan(v: &Value) {
    println!("{}", s(&v["handoff"]));
    println!("---");
    print_plan(&v["plan"]);
}

pub(crate) fn print_continued(v: &Value) {
    print_launched(v);
    if let Some(r) = v["stoppedRunId"].as_str() {
        println!(
            "{}",
            trf!(
                "元のセッション {r} に終了を送りました",
                "Sent quit to the original session {r}"
            )
        );
    }
}

pub(crate) fn print_launched(v: &Value) {
    println!(
        "{}",
        trf!(
            "起動しました: run {}（セッション {}）",
            "Launched: run {} (session {})",
            s(&v["runId"]),
            s(&v["sessionId"])
        )
    );
    note(v);
}

pub(crate) fn print_interrupted(v: &Value) {
    table(
        &[
            "RUN",
            tr!("セッション", "Session"),
            tr!("名前", "Name"),
            "CLI",
            tr!("再開", "Resumable"),
        ],
        v.as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                vec![
                    s(&r["runId"]),
                    s(&r["sessionId"]),
                    s(&r["label"]),
                    s(&r["adapter"]),
                    match r["reason"].as_str() {
                        Some(why) => why.to_string(),
                        None => tr!("できる", "yes").into(),
                    },
                ]
            })
            .collect(),
    );
}

pub(crate) fn print_resumed(v: &Value) {
    for r in v["resumed"].as_array().into_iter().flatten() {
        println!(
            "{}",
            trf!(
                "再開しました: {}（run {}）",
                "Resumed: {} (run {})",
                s(&r["label"]),
                s(&r["runId"])
            )
        );
    }
    for r in v["skipped"].as_array().into_iter().flatten() {
        println!(
            "{}",
            trf!(
                "再開していません: {}（{}）",
                "Not resumed: {} ({})",
                s(&r["label"]),
                s(&r["reason"])
            )
        );
    }
    note(v);
}

pub(crate) fn print_renamed(v: &Value) {
    match v["title"].as_str() {
        Some(t) => println!("{}", trf!("名前を「{t}」にしました", "Renamed to “{t}”")),
        None => println!("{}", tr!("名前を外しました", "Removed the name")),
    }
}

pub(crate) fn print_sent(v: &Value) {
    println!(
        "{}",
        trf!(
            "送信しました（{}文字）",
            "Sent ({} characters)",
            s(&v["chars"])
        )
    );
    if v["wait"].is_object() {
        print_waited(&v["wait"]);
    }
    note(v);
}

pub(crate) fn print_stopped(v: &Value) {
    println!(
        "{}",
        trf!(
            "停止を指示しました: {}（{}）",
            "Stop requested: {} ({})",
            s(&v["runId"]),
            s(&v["mode"])
        )
    );
}

pub(crate) fn print_waited(v: &Value) {
    let what = match v["reached"].as_str() {
        Some("exited") => tr!("終了", "Exited"),
        _ => tr!("応答終了", "Response finished"),
    };
    println!(
        "{}",
        trf!(
            "{what}になりました（{:.1}秒）",
            "{what} ({:.1}s)",
            v["waitedSec"].as_f64().unwrap_or(0.0)
        )
    );
}

pub(crate) fn print_tail(v: &Value) {
    if v["available"] != json!(true) {
        println!(
            "{}",
            trf!(
                "会話ログを読めません: {}",
                "Can't read the conversation log: {}",
                s(&v["reason"])
            )
        );
        return;
    }
    if v["omitted"].as_u64().unwrap_or(0) > 0 {
        println!(
            "{}",
            trf!(
                "（前の{}件を省略）",
                "({} earlier items omitted)",
                s(&v["omitted"])
            )
        );
    }
    for i in v["items"].as_array().into_iter().flatten() {
        let label = match i["kind"].as_str() {
            Some("user") => tr!("依頼", "Request"),
            Some("assistant") => tr!("応答", "Response"),
            Some("tool") => tr!("ツール", "Tool"),
            _ => tr!("システム", "System"),
        };
        println!("[{label}] {}", i["text"].as_str().unwrap_or(""));
    }
}

pub(crate) fn print_attention(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            vec![
                s(&a["id"]),
                s(&a["runId"]),
                s(&a["kind"]),
                s(&a["summary"]),
                s(&a["taskTitle"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            "RUN",
            tr!("種類", "Kind"),
            tr!("内容", "Content"),
            tr!("タスク", "Task"),
        ],
        rows,
    );
}
