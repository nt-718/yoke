use super::*;

// 起動前の文脈の見積もり（DEC-20261205-context-estimate-and-measure）。CLI 本体の指示・ツールの定義は含まない
pub(crate) fn context_line(c: &Value) -> String {
    if !c.is_object() {
        return "—".into();
    }
    let files = c["sources"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|x| x["load"] == "start" && x["path"].is_string())
                .count()
        })
        .unwrap_or(0);
    let mut out = trf!(
        "約{}トークン＋CLI本体（指示ファイル{}件・{}）",
        "about {} tokens + the CLI itself ({} instruction files, {})",
        s(&c["startTokens"]),
        files,
        s(&c["cliContext"])
    );
    if let Some(m) = c["measured"]["tokens"].as_i64() {
        out.push_str(&trf!("。前回の実測 {m}", ". Last measured {m}"));
    }
    out
}

// 使っていないスキル（DEC-20261205-unused-skill-notice）
pub(crate) fn print_agent_usage(v: &Value) {
    println!(
        "{}",
        trf!(
            "直近の起動 {} 回（Claude Code）",
            "{} recent launches (Claude Code)",
            s(&v["runs"])
        )
    );
    let mut rows: Vec<Vec<String>> = vec![];
    for (kind, key, label) in [
        (tr!("スキル", "Skill"), "skills", "name"),
        (tr!("知識", "Knowledge"), "knowledge", "title"),
    ] {
        for x in v[key].as_array().into_iter().flatten() {
            rows.push(vec![
                kind.to_string(),
                s(&x[label]),
                format!("{}/{}", s(&x["invocations"]), s(&x["launches"])),
                if x["unused"] == json!(true) {
                    tr!("未使用", "unused").into()
                } else {
                    String::new()
                },
            ]);
        }
    }
    table(
        &[
            tr!("種類", "Kind"),
            tr!("名前", "Name"),
            tr!("呼ばれた/起動", "Invoked/launches"),
            "",
        ],
        rows,
    );
}

// 振り返り（DEC-20261205-context-review）
pub(crate) fn print_session_context(v: &Value) {
    let start = if v["resumed"] == true {
        tr!("再開時", "At resume")
    } else {
        tr!("起動時", "At start")
    };
    kv(&[
        (start, s(&v["firstTokens"])),
        (
            tr!("見積もり", "Estimate"),
            s(&v["estimate"]["startTokens"]),
        ),
        (tr!("最大", "Peak"), s(&v["peakTokens"])),
        (tr!("今", "Now"), s(&v["current"]["usedTokens"])),
        (tr!("圧縮", "Compactions"), s(&v["compactions"])),
    ]);
    let loads: Vec<Vec<String>> = v["loads"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| vec![s(&l["chars"]), s(&l["loadReason"]), s(&l["path"])])
        .collect();
    if !loads.is_empty() {
        println!();
        table(
            &[
                tr!("文字", "Chars"),
                tr!("理由", "Reason"),
                tr!("読まれた指示ファイル", "Instruction files read"),
            ],
            loads,
        );
    }
    let heavy: Vec<Vec<String>> = v["heavyOutputs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| vec![s(&o["tokens"]), s(&o["tool"]), s(&o["summary"])])
        .collect();
    if !heavy.is_empty() {
        println!();
        table(
            &[
                tr!("トークン", "Tokens"),
                tr!("ツール", "Tool"),
                tr!("大きかった出力", "Largest outputs"),
            ],
            heavy,
        );
    }
}

// 内訳の種類の名前（DEC-20261212-context-trend-analysis）
fn ctx_part_label(kind: &str) -> String {
    match kind {
        "start" => tr!(
            "最初から（指示・CLI本体・要約）",
            "From the start (instructions, CLI, summary)"
        ),
        "toolResult" => tr!("ツールの結果", "Tool results"),
        "toolInput" => tr!("ツールへの入力", "Tool inputs"),
        "user" => tr!("発言", "Your messages"),
        "assistant" => tr!("応答の文", "Reply text"),
        "cli" => tr!("CLI が足した文", "Added by the CLI"),
        "other" => tr!("その他（考え・画像など）", "Other (thinking, images, ...)"),
        _ => kind,
    }
    .to_string()
}

pub(crate) fn print_context_analysis(v: &Value) {
    if v["available"] != true {
        println!("{}", s(&v["reason"]));
        return;
    }
    let c = &v["cache"];
    let input = c["read"].as_u64().unwrap_or(0)
        + c["write"].as_u64().unwrap_or(0)
        + c["uncached"].as_u64().unwrap_or(0);
    let hit = if input > 0 {
        format!(
            "{:.0}%",
            c["read"].as_u64().unwrap_or(0) as f64 * 100.0 / input as f64
        )
    } else {
        "-".into()
    };
    kv(&[
        (tr!("今", "Now"), s(&v["current"])),
        (
            tr!("会話の始まり", "Conversation start"),
            s(&v["firstTokens"]),
        ),
        (
            tr!(
                "CLI本体など（始まり−見積もり）",
                "CLI itself etc. (start - estimate)"
            ),
            s(&v["cliTokens"]),
        ),
        (tr!("応答", "Responses"), s(&c["steps"])),
        (tr!("キャッシュから読んだ割合", "Read from cache"), hit),
        (tr!("出力", "Output"), s(&c["output"])),
        (
            tr!("圧縮", "Compactions"),
            v["compactions"]
                .as_array()
                .map_or(0, |a| a.len())
                .to_string(),
        ),
    ]);
    let parts: Vec<Vec<String>> = v["breakdown"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            vec![
                s(&p["tokens"]),
                ctx_part_label(p["kind"].as_str().unwrap_or("")),
            ]
        })
        .collect();
    if !parts.is_empty() {
        println!();
        table(
            &[
                tr!("トークン", "Tokens"),
                tr!("今の中身（概算）", "What fills it now (estimate)"),
            ],
            parts,
        );
    }
    let reqs: Vec<Vec<String>> = v["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let top = r["top"]
                .as_array()
                .and_then(|a| a.first())
                .map(|a| {
                    let tool = a["tool"]
                        .as_str()
                        .map(|t| format!("{t} "))
                        .unwrap_or_default();
                    format!("{tool}{} ({})", s(&a["label"]), s(&a["tokens"]))
                })
                .unwrap_or_default();
            let secs = r["durationMs"]
                .as_i64()
                .map(|ms| format!("{}s", ms / 1000))
                .unwrap_or_else(|| "-".into());
            let delta = match r["delta"].as_i64() {
                Some(d) if d >= 0 => format!("+{d}"),
                Some(d) => d.to_string(),
                None => "-".into(),
            };
            vec![
                delta,
                s(&r["steps"]),
                s(&r["tools"]),
                secs,
                s(&r["text"]),
                top,
            ]
        })
        .collect();
    if !reqs.is_empty() {
        println!();
        table(
            &[
                tr!("増えた", "Growth"),
                tr!("応答", "Resp."),
                tr!("ツール", "Tools"),
                tr!("時間", "Time"),
                tr!("依頼", "Request"),
                tr!("いちばん大きく入ったもの", "Largest addition"),
            ],
            reqs,
        );
    }
    let comps: Vec<Vec<String>> = v["compactions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| vec![s(&c["ts"]), s(&c["preTokens"]), s(&c["postTokens"])])
        .collect();
    if !comps.is_empty() {
        println!();
        table(
            &[
                tr!("圧縮", "Compaction"),
                tr!("前", "Before"),
                tr!("後", "After"),
            ],
            comps,
        );
    }
    let reps: Vec<Vec<String>> = v["repeats"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            vec![
                s(&r["count"]),
                s(&r["tokens"]),
                s(&r["tool"]),
                s(&r["label"]),
            ]
        })
        .collect();
    if !reps.is_empty() {
        println!();
        table(
            &[
                tr!("回", "Times"),
                tr!("トークン", "Tokens"),
                tr!("ツール", "Tool"),
                tr!("繰り返し読んだ・動かしたもの", "Read or run repeatedly"),
            ],
            reps,
        );
    }
    let subs: Vec<Vec<String>> = v["subagents"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            vec![
                s(&a["used"]),
                s(&a["returned"]),
                s(&a["agentType"]),
                s(&a["label"]),
            ]
        })
        .collect();
    if !subs.is_empty() {
        println!();
        table(
            &[
                tr!("使った", "Used"),
                tr!("返した", "Returned"),
                tr!("種類", "Type"),
                tr!("サブエージェント", "Subagent"),
            ],
            subs,
        );
    }
}

pub(crate) fn print_context_recent(v: &Value) {
    let rows = v["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            vec![
                s(&r["runId"]),
                s(&r["ctxFirstTokens"]),
                s(&r["ctxPeakTokens"]),
                s(&r["ctxCompactions"]),
                format!(
                    "{} / {}",
                    s(&r["projectName"]),
                    r["sessionTitle"]
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| s(&r["taskTitle"]))
                ),
            ]
        })
        .collect();
    table(
        &[
            "RUN",
            tr!("起動時", "At start"),
            tr!("最大", "Peak"),
            tr!("圧縮", "Compactions"),
            tr!("セッション", "Session"),
        ],
        rows,
    );
}

// 指示ファイルの診断（DEC-20261205-instruction-file-diagnosis）
pub(crate) fn print_context_check(v: &Value) {
    println!(
        "{}",
        trf!(
            "{}（{}・{}）：起動時 約{}トークン、条件つき 約{}",
            "{} ({}, {}): about {} tokens at start, {} conditional",
            s(&v["cwd"]),
            s(&v["adapter"]),
            s(&v["cliContext"]),
            s(&v["startTokens"]),
            s(&v["conditionalTokens"])
        )
    );
    let rows = v["files"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            vec![
                s(&f["tokens"]),
                s(&f["load"]),
                s(&f["scope"]),
                if f["tracked"] == json!(true) {
                    "git".into()
                } else {
                    String::new()
                },
                s(&f["label"]),
            ]
        })
        .collect();
    table(
        &[
            tr!("トークン", "Tokens"),
            tr!("読み込み", "Load"),
            tr!("範囲", "Scope"),
            "",
            tr!("ファイル", "File"),
        ],
        rows,
    );
    println!();
    let rows = v["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            vec![
                s(&f["id"]),
                s(&f["kind"]),
                match f["line"].as_u64() {
                    Some(l) => format!("{}:{l}", s(&f["label"])),
                    None => s(&f["label"]),
                },
                s(&f["message"]),
                s(&f["fix"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("種類", "Kind"),
            tr!("場所", "Where"),
            tr!("内容", "Finding"),
            tr!("直し方", "Fix"),
        ],
        rows,
    );
}

pub(crate) fn print_context_fix_plan(v: &Value) {
    println!("{} — {}", s(&v["fixLabel"]), s(&v["path"]));
    for l in v["diff"]["lines"].as_array().into_iter().flatten() {
        if l["tag"] != " " {
            println!("{}{}", s(&l["tag"]), s(&l["text"]));
        }
    }
    for w in v["warnings"].as_array().into_iter().flatten() {
        println!("{}", trf!("注意: {}", "Note: {}", s(w)));
    }
    println!(
        "{}",
        tr!(
            "\n直すには同じ指定に --yes を付けてください",
            "\nTo fix, add --yes to the same command"
        )
    );
}

pub(crate) fn print_context_fixed(v: &Value) {
    println!(
        "{}",
        trf!(
            "{} を直しました（元の中身: {}）",
            "Fixed {} (original kept at {})",
            s(&v["path"]),
            s(&v["backup"])
        )
    );
    if v["knowledgeId"].is_string() {
        println!(
            "{}",
            trf!(
                "ライブラリに知識 {} を作りました（常に渡す・必要なときだけ）",
                "Created knowledge {} in the library (always pass, only when needed)",
                s(&v["knowledgeId"])
            )
        );
    }
}
