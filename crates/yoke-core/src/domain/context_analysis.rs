//! 会話ログから、コンテキストの推移を分析する（DEC-20261212-context-trend-analysis）。純粋関数だけ（ファイルの読み込みは app::context）。
//!
//! - 実測：応答ごとの API の usage（入力＝キャッシュなし＋キャッシュ作成＋キャッシュ読込、出力）。Codex は token_count。
//! - 概算：応答と応答の間に会話へ入ったもの（ツールの結果・ツールへの入力・発言・応答の文・CLI が足した文）を
//!   文字数から数える（`estimate_tokens`）。考え（thinking）と画像は数えない（「その他」に残る）。
//! - 応答の量の差（実測）と、その間に入ったものの合計（概算）を並べる。ずれは CLI の分・数えられない分。
//!
//! 会話ログの形は CLI の内部形式で版により変わりうるため、知らない行は捨てる。

use super::context_estimate::{estimate_tokens, input_summary};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use yoke_i18n::{tr, trf};

/// 返す応答の数の上限（超えたら古いものを省く。集計はすべての応答から）
pub const MAX_STEPS: usize = 1000;
/// 応答ごとに返す「入ったもの」の数
const STEP_ADDS: usize = 3;
/// 依頼ごとに返す「入ったもの」の数
const REQUEST_ADDS: usize = 3;
/// 依頼の数の上限（古いものを省く）
const MAX_REQUESTS: usize = 300;
const LABEL_MAX: usize = 80;
const REQUEST_TEXT_MAX: usize = 100;
const REPEAT_TOP: usize = 5;
const SUB_TOP: usize = 10;
/// Claude Code がスキルの本文を読み込むときの書き出し
const SKILL_BODY_HEAD: &str = "Base directory for this skill:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AddKind {
    /// ツールの結果（Bash の出力・Read の中身など）
    ToolResult,
    /// ツールへの入力（Write で書いた中身・Edit の差分・コマンド）
    ToolInput,
    /// 利用者の発言
    User,
    /// 応答の文
    Assistant,
    /// CLI が足した文（編集されたファイルの差分・スキルの一覧・リマインダーなど）
    Cli,
}

const KINDS: [AddKind; 5] = [
    AddKind::ToolResult,
    AddKind::ToolInput,
    AddKind::User,
    AddKind::Assistant,
    AddKind::Cli,
];

fn kind_index(k: AddKind) -> usize {
    KINDS.iter().position(|x| *x == k).unwrap_or(0)
}

/// 会話に入ったもの1つ（概算）
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Add {
    pub kind: AddKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    pub label: String,
    pub tokens: u64,
}

/// 1回の応答（API の呼び出し1回）
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub ts: Option<String>,
    /// この応答を作ったときの入力の量（実測）
    pub tokens: u64,
    /// 前の応答からの増え方（実測）。最初の応答・圧縮の直後は None
    pub delta: Option<i64>,
    pub cache_read: u64,
    /// キャッシュ作成（Codex は分からないので 0）
    pub cache_write: u64,
    pub uncached: u64,
    pub output: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// どの依頼の中の応答か（`requests` の番号）
    pub request: Option<usize>,
    /// 圧縮の直後の応答
    pub after_compact: bool,
    /// 前の応答からこの応答までに入ったもの（大きい順、概算）
    pub adds: Vec<Add>,
    /// 前の応答からこの応答までに入ったものの合計（概算）
    pub added: u64,
    #[serde(skip)]
    by_kind: [u64; 5],
    #[serde(skip)]
    msg_id: Option<String>,
}

/// 利用者の依頼1つ分
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub ts: Option<String>,
    /// 依頼の1行目（短く）
    pub text: String,
    /// 依頼の前の量（前の応答の量。なければ依頼の最初の応答の量）
    pub start_tokens: Option<u64>,
    /// 依頼の最後の応答の量
    pub end_tokens: Option<u64>,
    /// 増えた量（実測）。圧縮があれば圧縮の後から
    pub delta: Option<i64>,
    pub steps: u32,
    pub tools: u32,
    pub output: u64,
    /// 依頼から最後の行までの時間
    pub duration_ms: Option<i64>,
    pub compacted: bool,
    /// この依頼で入った大きなもの（概算）
    pub top: Vec<Add>,
    #[serde(skip)]
    last_ts: Option<String>,
    #[serde(skip)]
    adds: Vec<Add>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compaction {
    pub ts: Option<String>,
    /// 圧縮の前の量（CLI の記録）
    pub pre_tokens: Option<u64>,
    /// 圧縮の後の最初の応答の量
    pub post_tokens: Option<u64>,
    pub request: Option<usize>,
}

/// 今の会話の中身の内訳（最後の圧縮の後。実測の量に合わせる）
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// start（最初から入っていた分・圧縮の後の要約）・toolResult・toolInput・user・assistant・cli・other（数えられない分）
    pub kind: String,
    pub tokens: u64,
}

/// 同じファイル・コマンドを何度も読んだ・動かした
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repeat {
    pub tool: String,
    pub label: String,
    pub count: u32,
    /// 結果の合計（概算）
    pub tokens: u64,
}

/// サブエージェント（それぞれ別のコンテキスト）
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subagent {
    pub label: String,
    pub agent_type: Option<String>,
    /// サブエージェントが使ったトークン（CLI の報告）
    pub used: Option<u64>,
    /// 親の会話に返した結果（概算。親のコンテキストに入るのはこれだけ）
    pub returned: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cache {
    pub read: u64,
    pub write: u64,
    pub uncached: u64,
    pub output: u64,
    pub steps: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub steps: Vec<Step>,
    /// 古くて省いた応答の数
    pub steps_omitted: usize,
    pub requests: Vec<Request>,
    pub requests_omitted: usize,
    pub compactions: Vec<Compaction>,
    /// 今の量の内訳（最後の圧縮の後）
    pub breakdown: Vec<Part>,
    /// 最後の応答の量
    pub current: Option<u64>,
    /// 会話の最初の応答の量（CLI本体・指示ファイル・最初の依頼）
    pub first_tokens: Option<u64>,
    pub cache: Cache,
    pub repeats: Vec<Repeat>,
    pub subagents: Vec<Subagent>,
    /// 添付された画像の数（量は数えない）
    pub images: u32,
}

struct Call {
    tool: String,
    summary: String,
    /// 繰り返しを見る鍵（Read のファイル・Bash のコマンド）
    repeat_key: Option<String>,
    agent: Option<(String, Option<String>)>,
}

#[derive(Default)]
struct Builder {
    a: Analysis,
    /// 前の応答から入ったもの
    pending: Vec<Add>,
    calls: HashMap<String, Call>,
    compact_pending: bool,
    /// (ツール, 鍵) → (回数, 結果の合計)
    repeats: HashMap<(String, String), (u32, u64)>,
    subs: Vec<(String, Subagent)>,
}

fn clip_label(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    crate::util::truncate(&one, LABEL_MAX)
}

fn top_adds(adds: &[Add], n: usize) -> Vec<Add> {
    // 同じ種類・ツール・ラベルはまとめる
    let mut merged: Vec<Add> = vec![];
    for a in adds {
        match merged
            .iter_mut()
            .find(|m| m.kind == a.kind && m.tool == a.tool && m.label == a.label)
        {
            Some(m) => m.tokens += a.tokens,
            None => merged.push(a.clone()),
        }
    }
    merged.sort_by_key(|a| std::cmp::Reverse(a.tokens));
    merged.retain(|a| a.tokens > 0);
    merged.truncate(n);
    merged
}

impl Builder {
    fn add(&mut self, kind: AddKind, tool: Option<String>, label: String, tokens: u64) {
        if tokens == 0 {
            return;
        }
        let add = Add {
            kind,
            tool,
            label,
            tokens,
        };
        if let Some(r) = self.a.requests.last_mut() {
            r.adds.push(add.clone());
        }
        self.pending.push(add);
    }

    fn touch(&mut self, ts: &Option<String>) {
        if let (Some(r), Some(t)) = (self.a.requests.last_mut(), ts) {
            r.last_ts = Some(t.clone());
        }
    }

    fn request(&mut self, ts: Option<String>, text: &str) {
        let start = self.a.steps.last().map(|s| s.tokens);
        self.a.requests.push(Request {
            ts: ts.clone(),
            text: crate::util::truncate(
                text.lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or(""),
                REQUEST_TEXT_MAX,
            ),
            start_tokens: start,
            end_tokens: None,
            delta: None,
            steps: 0,
            tools: 0,
            output: 0,
            duration_ms: None,
            compacted: false,
            top: vec![],
            last_ts: ts,
            adds: vec![],
        });
    }

    /// 応答1回分。同じ応答（ID が同じ）の2行目以降は出力の量だけ更新する
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        ts: Option<String>,
        msg_id: Option<String>,
        uncached: u64,
        cache_write: u64,
        cache_read: u64,
        output: u64,
        model: Option<String>,
    ) {
        if let Some(last) = self.a.steps.last_mut()
            && msg_id.is_some()
            && last.msg_id == msg_id
        {
            if output > last.output {
                let add = output - last.output;
                self.a.cache.output += add;
                if let Some(r) = last.request.and_then(|i| self.a.requests.get_mut(i)) {
                    r.output += add;
                }
                last.output = output;
            }
            return;
        }
        let tokens = uncached + cache_write + cache_read;
        if tokens == 0 {
            // CLI が作った応答（API を呼んでいない）
            return;
        }
        let after_compact = std::mem::take(&mut self.compact_pending);
        let prev = self.a.steps.last().map(|s| s.tokens);
        let delta = if after_compact {
            None
        } else {
            prev.map(|p| tokens as i64 - p as i64)
        };
        let pending = std::mem::take(&mut self.pending);
        let mut by_kind = [0u64; 5];
        for a in &pending {
            by_kind[kind_index(a.kind)] += a.tokens;
        }
        let request = self.a.requests.len().checked_sub(1);
        if after_compact && let Some(c) = self.a.compactions.last_mut() {
            c.post_tokens = Some(tokens);
        }
        if let Some(r) = request.and_then(|i| self.a.requests.get_mut(i)) {
            r.steps += 1;
            r.output += output;
            if after_compact {
                r.compacted = true;
                r.start_tokens = Some(tokens);
            } else if r.start_tokens.is_none() {
                r.start_tokens = Some(tokens);
            }
            r.end_tokens = Some(tokens);
            r.delta = r.start_tokens.map(|s| tokens as i64 - s as i64);
            if let Some(t) = &ts {
                r.last_ts = Some(t.clone());
            }
        }
        self.a.cache.read += cache_read;
        self.a.cache.write += cache_write;
        self.a.cache.uncached += uncached;
        self.a.cache.output += output;
        self.a.cache.steps += 1;
        if self.a.first_tokens.is_none() {
            self.a.first_tokens = Some(tokens);
        }
        self.a.steps.push(Step {
            ts,
            tokens,
            delta,
            cache_read,
            cache_write,
            uncached,
            output,
            model,
            request,
            after_compact,
            adds: top_adds(&pending, STEP_ADDS),
            added: pending.iter().map(|a| a.tokens).sum(),
            by_kind,
            msg_id,
        });
    }

    fn compaction(&mut self, ts: Option<String>, pre: Option<u64>) {
        self.compact_pending = true;
        // 圧縮の前に入ったものは、圧縮の後の要約に置き換わる
        self.pending.clear();
        self.a.compactions.push(Compaction {
            ts,
            pre_tokens: pre.or_else(|| self.a.steps.last().map(|s| s.tokens)),
            post_tokens: None,
            request: self.a.requests.len().checked_sub(1),
        });
    }

    fn tool_call(&mut self, call_id: &str, tool: &str, input: &Value, input_tokens: u64) {
        let mut summary = input_summary(tool, input);
        if tool == "Bash" {
            summary = command_label(&summary);
        }
        let repeat_key = match tool {
            "Read" => input
                .get("file_path")
                .and_then(Value::as_str)
                .map(str::to_string),
            "Bash" => input
                .get("command")
                .and_then(Value::as_str)
                .map(command_label),
            "shell" | "exec_command" | "local_shell" => codex_command(input),
            _ => None,
        };
        let agent = matches!(tool, "Agent" | "Task").then(|| {
            (
                summary.clone(),
                input
                    .get("subagent_type")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            )
        });
        if let Some(r) = self.a.requests.last_mut() {
            r.tools += 1;
        }
        self.add(
            AddKind::ToolInput,
            Some(tool.to_string()),
            clip_label(&summary),
            input_tokens,
        );
        self.calls.insert(
            call_id.to_string(),
            Call {
                tool: tool.to_string(),
                summary,
                repeat_key,
                agent,
            },
        );
    }

    fn tool_result(&mut self, call_id: &str, tokens: u64, used: Option<u64>) {
        let (tool, label, key, agent) = match self.calls.get(call_id) {
            Some(c) => (
                c.tool.clone(),
                clip_label(&c.summary),
                c.repeat_key.clone(),
                c.agent.clone(),
            ),
            None => ("?".to_string(), String::new(), None, None),
        };
        if let Some(k) = key {
            let e = self.repeats.entry((tool.clone(), k)).or_insert((0, 0));
            e.0 += 1;
            e.1 += tokens;
        }
        if let Some((label, agent_type)) = agent {
            self.subs.push((
                call_id.to_string(),
                Subagent {
                    label: clip_label(&label),
                    agent_type,
                    used,
                    returned: tokens,
                },
            ));
        }
        self.add(AddKind::ToolResult, Some(tool), label, tokens);
    }

    fn finish(mut self) -> Analysis {
        let a = &mut self.a;
        // 依頼の時間と大きなもの
        for r in a.requests.iter_mut() {
            r.duration_ms = match (r.ts.as_deref(), r.last_ts.as_deref()) {
                (Some(s), Some(e)) => {
                    match (
                        chrono::DateTime::parse_from_rfc3339(s),
                        chrono::DateTime::parse_from_rfc3339(e),
                    ) {
                        (Ok(s), Ok(e)) => Some((e - s).num_milliseconds().max(0)),
                        _ => None,
                    }
                }
                _ => None,
            };
            r.top = top_adds(&r.adds, REQUEST_ADDS);
            r.adds.clear();
        }
        // 今の量の内訳（最後の圧縮の後、または最初から）
        let seg = a.steps.iter().rposition(|s| s.after_compact).unwrap_or(0);
        if let (Some(base), Some(last)) = (a.steps.get(seg), a.steps.last()) {
            a.current = Some(last.tokens);
            let mut sums = [0u64; 5];
            for s in &a.steps[seg + 1..] {
                for (i, v) in s.by_kind.iter().enumerate() {
                    sums[i] += v;
                }
            }
            let growth = last.tokens.saturating_sub(base.tokens);
            let est: u64 = sums.iter().sum();
            let mut parts = vec![Part {
                kind: "start".into(),
                tokens: base.tokens,
            }];
            // 概算が実測の増え方より多ければ、実測に合わせて縮める
            let scale = if est > growth && est > 0 {
                growth as f64 / est as f64
            } else {
                1.0
            };
            let mut used = 0u64;
            for (i, k) in KINDS.iter().enumerate() {
                let v = (sums[i] as f64 * scale).round() as u64;
                used += v;
                parts.push(Part {
                    kind: serde_json::to_value(k)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_default(),
                    tokens: v,
                });
            }
            parts.push(Part {
                kind: "other".into(),
                tokens: growth.saturating_sub(used),
            });
            parts.retain(|p| p.tokens > 0);
            a.breakdown = parts;
        }
        // 繰り返し
        let mut reps: Vec<Repeat> = self
            .repeats
            .into_iter()
            .filter(|(_, (n, t))| *n >= 2 && *t > 0)
            .map(|((tool, label), (count, tokens))| Repeat {
                tool,
                label: clip_label(&label),
                count,
                tokens,
            })
            .collect();
        reps.sort_by(|x, y| {
            y.tokens
                .cmp(&x.tokens)
                .then(y.count.cmp(&x.count))
                .then(x.label.cmp(&y.label))
        });
        reps.truncate(REPEAT_TOP);
        a.repeats = reps;
        // サブエージェント（新しい順）
        let n = self.subs.len();
        a.subagents = self
            .subs
            .into_iter()
            .skip(n.saturating_sub(SUB_TOP))
            .map(|(_, s)| s)
            .collect();
        // 省く（古いものから）
        if a.steps.len() > MAX_STEPS {
            let drop = a.steps.len() - MAX_STEPS;
            a.steps.drain(..drop);
            a.steps_omitted = drop;
        }
        if a.requests.len() > MAX_REQUESTS {
            let drop = a.requests.len() - MAX_REQUESTS;
            a.requests.drain(..drop);
            a.requests_omitted = drop;
            for s in a.steps.iter_mut() {
                s.request = s.request.and_then(|i| i.checked_sub(drop));
            }
            for c in a.compactions.iter_mut() {
                c.request = c.request.and_then(|i| i.checked_sub(drop));
            }
        }
        self.a
    }
}

fn codex_command(input: &Value) -> Option<String> {
    let c = input.get("command").or_else(|| input.get("cmd"))?;
    match c {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Array(a) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => None,
    }
}

fn value_tokens(v: &Value) -> u64 {
    match v {
        Value::Null => 0,
        Value::String(s) => estimate_tokens(s),
        other => estimate_tokens(&other.to_string()),
    }
}

/// ツールの結果の文字の量（画像は数えない）
fn result_tokens(content: &Value) -> u64 {
    match content {
        Value::String(s) => estimate_tokens(s),
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.get("text").and_then(Value::as_str))
            .map(estimate_tokens)
            .sum(),
        _ => 0,
    }
}

/// CLI が足した文（attachment の行）の見出しと量。中身のない記録の行は 0
fn attachment_add(a: &Value) -> Option<(String, u64)> {
    let kind = a.get("type").and_then(Value::as_str).unwrap_or("");
    let tokens: u64 = ["content", "snippet", "text"]
        .iter()
        .filter_map(|k| a.get(*k))
        .map(value_tokens)
        .sum();
    if tokens == 0 {
        return None;
    }
    let name = a
        .get("displayPath")
        .or_else(|| a.get("filename"))
        .and_then(Value::as_str)
        .map(|p| p.rsplit('/').next().unwrap_or(p).to_string());
    let label = match (kind, name) {
        ("edited_text_file", Some(n)) => trf!("編集されたファイル {n}", "Edited file {n}"),
        ("file", Some(n)) => trf!("ファイル {n}", "File {n}"),
        ("nested_memory", Some(n)) => trf!("指示ファイル {n}", "Instruction file {n}"),
        ("skill_listing", _) => tr!("スキルの一覧", "Skill list").to_string(),
        ("todo_reminder", _) => tr!("ToDo の一覧", "To-do list").to_string(),
        ("hook_success" | "hook_additional_context", _) => {
            tr!("フックの出力", "Hook output").to_string()
        }
        (k, _) => trf!("CLI の文（{k}）", "CLI text ({k})"),
    };
    Some((label, tokens))
}

/// `<名前>` で始まる（名前は英小文字で始まり、英小文字・数字・`_`・`-`）
fn starts_with_tag(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('<') else {
        return false;
    };
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_' || *c == '-')
        .collect();
    name.starts_with(|c: char| c.is_ascii_lowercase()) && rest[name.len()..].starts_with(['>', ' '])
}

/// コマンドの見出し：先頭の `cd <場所> &&` は省く（どのコマンドかが見えるように）
fn command_label(cmd: &str) -> String {
    let mut s = cmd.trim();
    while let Some(rest) = s.strip_prefix("cd ") {
        let Some(i) = rest.find(['&', ';']) else {
            break;
        };
        let after = rest[i..].trim_start_matches(['&', ';']).trim_start();
        if after.is_empty() {
            break;
        }
        s = after;
    }
    s.to_string()
}

/// 依頼として数える利用者の文か（CLI の記録・中断・コマンドの出力は除く）。依頼なら表示する文
fn claude_request_text(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty()
        || s.starts_with("<system-reminder>")
        || s.starts_with("Caveat:")
        || s.starts_with("<task-notification>")
        || s.starts_with("[Request interrupted by user")
        || s.starts_with("<local-command-")
        || s.starts_with("<command-message>")
    {
        return None;
    }
    // IDE・拡張が付ける文（<ide_opened_file>・<ide_selection>・<browser_instruction> など）は依頼ではない
    if !s.contains("<command-name>") && starts_with_tag(s) {
        return None;
    }
    if let Some(i) = s.find("<command-name>") {
        let rest = &s[i + "<command-name>".len()..];
        let name = rest.split("</command-name>").next().unwrap_or("").trim();
        let args = s
            .split("<command-args>")
            .nth(1)
            .and_then(|x| x.split("</command-args>").next())
            .unwrap_or("")
            .trim();
        return Some(format!("{name} {args}").trim().to_string());
    }
    Some(s.to_string())
}

/// Claude Code の会話ログ（jsonl）を分析する
pub fn analyze_claude<'a>(lines: impl Iterator<Item = &'a str>) -> Analysis {
    let mut b = Builder::default();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let ts = v
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string);
        let is_meta = v.get("isMeta").and_then(Value::as_bool) == Some(true);
        match v.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                let m = &v["message"];
                if let Some(u) = m.get("usage").filter(|u| u.is_object()) {
                    let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
                    b.step(
                        ts.clone(),
                        m.get("id").and_then(Value::as_str).map(str::to_string),
                        n("input_tokens"),
                        n("cache_creation_input_tokens"),
                        n("cache_read_input_tokens"),
                        n("output_tokens"),
                        m.get("model").and_then(Value::as_str).map(str::to_string),
                    );
                }
                b.touch(&ts);
                for c in m["content"].as_array().into_iter().flatten() {
                    match c.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            let t = c.get("text").and_then(Value::as_str).unwrap_or("");
                            b.add(
                                AddKind::Assistant,
                                None,
                                tr!("応答の文", "Reply text").to_string(),
                                estimate_tokens(t),
                            );
                        }
                        Some("tool_use") => {
                            let id = c.get("id").and_then(Value::as_str).unwrap_or("");
                            if id.is_empty() || b.calls.contains_key(id) {
                                continue;
                            }
                            let name = c.get("name").and_then(Value::as_str).unwrap_or("tool");
                            let input = c.get("input").cloned().unwrap_or(Value::Null);
                            let t = value_tokens(&input);
                            b.tool_call(id, name, &input, t);
                        }
                        _ => {}
                    }
                }
            }
            Some("user") => {
                let content = &v["message"]["content"];
                // 圧縮の後に CLI が入れる要約（依頼ではない）
                if v.get("isCompactSummary").and_then(Value::as_bool) == Some(true) {
                    let t = match content {
                        Value::String(s) => estimate_tokens(s),
                        other => result_tokens(other),
                    };
                    b.add(
                        AddKind::Cli,
                        None,
                        tr!("圧縮の要約", "Compaction summary").to_string(),
                        t,
                    );
                    continue;
                }
                if let Some(s) = content.as_str() {
                    user_text(&mut b, ts, s, is_meta);
                    continue;
                }
                for c in content.as_array().into_iter().flatten() {
                    match c.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            let s = c.get("text").and_then(Value::as_str).unwrap_or("");
                            user_text(&mut b, ts.clone(), s, is_meta);
                        }
                        Some("image") => b.a.images += 1,
                        Some("tool_result") => {
                            b.touch(&ts);
                            let id = c.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
                            let used = v
                                .get("toolUseResult")
                                .and_then(|r| r.get("totalTokens"))
                                .and_then(Value::as_u64);
                            b.tool_result(id, result_tokens(&c["content"]), used);
                        }
                        _ => {}
                    }
                }
            }
            Some("attachment") => {
                let a = &v["attachment"];
                if a.get("type").and_then(Value::as_str) == Some("queued_command") {
                    // 動いている間に送った依頼
                    if let Some(p) = a.get("prompt").and_then(Value::as_str)
                        && !p.trim_start().starts_with("<task-notification>")
                    {
                        b.add(AddKind::User, None, clip_label(p), estimate_tokens(p));
                    }
                    continue;
                }
                if let Some((label, t)) = attachment_add(a) {
                    b.add(AddKind::Cli, None, label, t);
                }
            }
            Some("system")
                if v.get("subtype").and_then(Value::as_str) == Some("compact_boundary") =>
            {
                let pre = v
                    .get("compactMetadata")
                    .and_then(|m| m.get("preTokens"))
                    .and_then(Value::as_u64);
                b.compaction(ts, pre);
            }
            _ => {}
        }
    }
    b.finish()
}

fn user_text(b: &mut Builder, ts: Option<String>, s: &str, is_meta: bool) {
    let t = estimate_tokens(s);
    if is_meta {
        let label = if s.trim_start().starts_with(SKILL_BODY_HEAD) {
            tr!("スキルの本文", "Skill body")
        } else {
            tr!("CLI の文", "CLI text")
        };
        b.add(AddKind::Cli, None, label.to_string(), t);
        return;
    }
    match claude_request_text(s) {
        Some(text) => {
            b.request(ts, &text);
            b.add(AddKind::User, None, clip_label(&text), t);
        }
        None => b.add(
            AddKind::Cli,
            None,
            tr!("CLI の文", "CLI text").to_string(),
            t,
        ),
    }
}

/// Codex の会話ログ（rollout）を分析する。キャッシュ作成は分からない（0）
pub fn analyze_codex<'a>(lines: impl Iterator<Item = &'a str>) -> Analysis {
    let mut b = Builder::default();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let ts = v
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string);
        let p = &v["payload"];
        match (
            v.get("type").and_then(Value::as_str),
            p.get("type").and_then(Value::as_str),
        ) {
            (Some("response_item"), Some("message")) => {
                let text: Vec<&str> = p["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| c.get("text").and_then(Value::as_str))
                    .collect();
                let text = text.join("\n");
                let t = estimate_tokens(&text);
                match p.get("role").and_then(Value::as_str) {
                    Some("user") => {
                        let s = text.trim_start();
                        if s.starts_with("<environment_context>")
                            || s.starts_with("<user_instructions>")
                            || s.starts_with("<permissions")
                            || s.starts_with("# AGENTS.md")
                        {
                            b.add(
                                AddKind::Cli,
                                None,
                                tr!("CLI の文", "CLI text").to_string(),
                                t,
                            );
                        } else if !s.is_empty() {
                            b.request(ts, s);
                            b.add(AddKind::User, None, clip_label(s), t);
                        }
                    }
                    Some("assistant") => {
                        b.touch(&ts);
                        b.add(
                            AddKind::Assistant,
                            None,
                            tr!("応答の文", "Reply text").to_string(),
                            t,
                        );
                    }
                    _ => {}
                }
            }
            (
                Some("response_item"),
                Some(kind @ ("function_call" | "custom_tool_call" | "local_shell_call")),
            ) => {
                b.touch(&ts);
                let id = p
                    .get("call_id")
                    .or_else(|| p.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if id.is_empty() || b.calls.contains_key(id) {
                    continue;
                }
                let name = p.get("name").and_then(Value::as_str).unwrap_or(
                    if kind == "local_shell_call" {
                        "local_shell"
                    } else {
                        "tool"
                    },
                );
                let (input, raw) = match kind {
                    "function_call" => {
                        let raw = p.get("arguments").and_then(Value::as_str).unwrap_or("");
                        (
                            serde_json::from_str(raw).unwrap_or(Value::Null),
                            estimate_tokens(raw),
                        )
                    }
                    "local_shell_call" => (p["action"].clone(), value_tokens(&p["action"])),
                    _ => {
                        let raw = p.get("input").and_then(Value::as_str).unwrap_or("");
                        (Value::String(raw.to_string()), estimate_tokens(raw))
                    }
                };
                b.tool_call(id, name, &input, raw);
            }
            (Some("response_item"), Some("function_call_output" | "custom_tool_call_output")) => {
                b.touch(&ts);
                let id = p.get("call_id").and_then(Value::as_str).unwrap_or("");
                let out = &p["output"];
                let t = match out {
                    Value::Object(o) => o.get("content").map(value_tokens).unwrap_or(0),
                    other => value_tokens(other),
                };
                b.tool_result(id, t, None);
            }
            (Some("event_msg"), Some("token_count")) => {
                let u = &p["info"]["last_token_usage"];
                let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
                let input = n("input_tokens");
                let cached = n("cached_input_tokens").min(input);
                if input == 0 {
                    continue;
                }
                // 同じ値が続けて書かれる（応答がないまま）ことがある
                if b.pending.is_empty()
                    && !b.compact_pending
                    && b.a.steps.last().is_some_and(|s| s.tokens == input)
                {
                    continue;
                }
                b.step(
                    ts.clone(),
                    None,
                    input - cached,
                    0,
                    cached,
                    n("output_tokens"),
                    None,
                );
                b.touch(&ts);
            }
            (Some("compacted"), _) => b.compaction(ts, None),
            _ => {}
        }
    }
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(v: &[Value]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn usage(input: u64, write: u64, read: u64, out: u64) -> Value {
        json!({"input_tokens":input,"cache_creation_input_tokens":write,"cache_read_input_tokens":read,"output_tokens":out})
    }

    #[test]
    fn claude_steps_requests_and_adds() {
        let big = "x".repeat(4000); // 1000 トークン
        let l = lines(&[
            json!({"type":"user","timestamp":"2026-12-12T00:00:00Z","message":{"content":"直して"}}),
            json!({"type":"assistant","timestamp":"2026-12-12T00:00:02Z","message":{"id":"m1","model":"claude-x","usage":usage(10,9000,1000,50),"content":[{"type":"thinking","thinking":"考え"}]}}),
            // 同じ応答の2行目（出力の量が増えた）
            json!({"type":"assistant","timestamp":"2026-12-12T00:00:03Z","message":{"id":"m1","usage":usage(10,9000,1000,80),"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}]}}),
            json!({"type":"user","timestamp":"2026-12-12T00:00:10Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":big}]}}),
            json!({"type":"attachment","attachment":{"type":"edited_text_file","filename":"/a/b/main.rs","snippet":"abcdefgh"}}),
            json!({"type":"attachment","attachment":{"type":"deferred_tools_record","entries":[1,2,3]}}),
            json!({"type":"assistant","timestamp":"2026-12-12T00:00:12Z","message":{"id":"m2","usage":usage(5,1100,10010,20),"content":[{"type":"text","text":"終わりました"}]}}),
            // サブエージェントの行は数えない
            json!({"type":"assistant","isSidechain":true,"message":{"id":"s1","usage":usage(1,1,99999,1),"content":[]}}),
            json!({"type":"user","timestamp":"2026-12-12T00:01:00Z","message":{"content":"<command-name>/model</command-name><command-args>opus</command-args>"}}),
        ]);
        let a = analyze_claude(l.iter().map(String::as_str));
        assert_eq!(a.steps.len(), 2);
        assert_eq!(a.steps[0].tokens, 10_010);
        assert_eq!(a.steps[0].output, 80, "同じ応答の出力は最後の量");
        assert_eq!(a.steps[0].delta, None);
        assert_eq!(a.steps[1].tokens, 11_115);
        assert_eq!(a.steps[1].delta, Some(1105));
        // 2つ目の応答までに入ったもの：Bash の結果が一番大きい
        let top = &a.steps[1].adds[0];
        assert_eq!(top.kind, AddKind::ToolResult);
        assert_eq!(top.tool.as_deref(), Some("Bash"));
        assert_eq!(top.label, "cargo test");
        assert_eq!(top.tokens, 1000);
        assert!(
            a.steps[1]
                .adds
                .iter()
                .any(|x| x.kind == AddKind::Cli && x.label.contains("main.rs"))
        );
        // 依頼
        assert_eq!(a.requests.len(), 2);
        let r = &a.requests[0];
        assert_eq!(r.text, "直して");
        assert_eq!(
            (r.start_tokens, r.end_tokens, r.delta),
            (Some(10_010), Some(11_115), Some(1105))
        );
        assert_eq!((r.steps, r.tools, r.output), (2, 1, 100));
        assert_eq!(r.duration_ms, Some(12_000));
        assert_eq!(a.requests[1].text, "/model opus");
        assert_eq!(a.requests[1].start_tokens, Some(11_115));
        assert_eq!(a.requests[1].delta, None);
        // キャッシュ・最初の量・内訳（合計は今の量）
        assert_eq!(a.cache.read, 11_010);
        assert_eq!(a.cache.write, 10_100);
        assert_eq!(a.cache.uncached, 15);
        assert_eq!(a.first_tokens, Some(10_010));
        assert_eq!(a.current, Some(11_115));
        let sum: u64 = a.breakdown.iter().map(|p| p.tokens).sum();
        assert_eq!(sum, 11_115);
        assert_eq!(a.breakdown[0].kind, "start");
    }

    #[test]
    fn breakdown_fills_the_rest_as_other() {
        let l = lines(&[
            json!({"type":"user","message":{"content":"a"}}),
            json!({"type":"assistant","message":{"id":"m1","usage":usage(0,0,1000,1),"content":[]}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"x","content":"y".repeat(400)}]}}),
            json!({"type":"assistant","message":{"id":"m2","usage":usage(0,0,3000,1),"content":[]}}),
        ]);
        let a = analyze_claude(l.iter().map(String::as_str));
        let get = |k: &str| a.breakdown.iter().find(|p| p.kind == k).map(|p| p.tokens);
        assert_eq!(get("start"), Some(1000));
        assert_eq!(get("toolResult"), Some(100));
        assert_eq!(get("other"), Some(1900));
    }

    #[test]
    fn breakdown_scales_down_overestimates() {
        let l = lines(&[
            json!({"type":"user","message":{"content":"a"}}),
            json!({"type":"assistant","message":{"id":"m1","usage":usage(0,0,1000,1),"content":[]}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"x","content":"y".repeat(4000)}]}}),
            json!({"type":"assistant","message":{"id":"m2","usage":usage(0,0,1500,1),"content":[]}}),
        ]);
        let a = analyze_claude(l.iter().map(String::as_str));
        let sum: u64 = a.breakdown.iter().map(|p| p.tokens).sum();
        assert_eq!(sum, 1500);
        assert!(!a.breakdown.iter().any(|p| p.kind == "other"));
    }

    #[test]
    fn compaction_restarts_the_count() {
        let l = lines(&[
            json!({"type":"user","message":{"content":"a"}}),
            json!({"type":"assistant","message":{"id":"m1","usage":usage(0,0,50_000,1),"content":[]}}),
            json!({"type":"system","subtype":"compact_boundary","compactMetadata":{"preTokens":52_000}}),
            json!({"type":"user","isCompactSummary":true,"message":{"content":"This session is being continued"}}),
            json!({"type":"assistant","message":{"id":"m2","usage":usage(0,0,8_000,1),"content":[]}}),
            json!({"type":"assistant","message":{"id":"m3","usage":usage(0,0,9_000,1),"content":[]}}),
        ]);
        let a = analyze_claude(l.iter().map(String::as_str));
        assert_eq!(a.compactions.len(), 1);
        assert_eq!(a.compactions[0].pre_tokens, Some(52_000));
        assert_eq!(a.compactions[0].post_tokens, Some(8_000));
        let s = &a.steps[1];
        assert!(s.after_compact);
        assert_eq!(s.delta, None);
        assert_eq!(a.steps[2].delta, Some(1000));
        assert_eq!(a.requests.len(), 1, "圧縮の要約は依頼ではない");
        assert_eq!(a.steps[1].adds[0].kind, AddKind::Cli);
        // 内訳は圧縮の後から
        assert_eq!(a.breakdown[0].tokens, 8_000);
    }

    #[test]
    fn compaction_inside_a_request_counts_from_after() {
        let l = lines(&[
            json!({"type":"user","message":{"content":"a"}}),
            json!({"type":"assistant","message":{"id":"m1","usage":usage(0,0,50_000,1),"content":[]}}),
            json!({"type":"system","subtype":"compact_boundary"}),
            json!({"type":"assistant","message":{"id":"m2","usage":usage(0,0,8_000,1),"content":[]}}),
            json!({"type":"assistant","message":{"id":"m3","usage":usage(0,0,9_500,1),"content":[]}}),
        ]);
        let a = analyze_claude(l.iter().map(String::as_str));
        let r = &a.requests[0];
        assert!(r.compacted);
        assert_eq!(r.delta, Some(1500));
        assert_eq!(a.compactions[0].pre_tokens, Some(50_000));
    }

    #[test]
    fn repeats_and_subagents() {
        let read = |id: &str| json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":id,"name":"Read","input":{"file_path":"/r/src/big.rs"}}]}});
        let res = |id: &str| json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":id,"content":"z".repeat(800)}]}});
        let l = lines(&[
            json!({"type":"user","message":{"content":"a"}}),
            read("r1"),
            res("r1"),
            read("r2"),
            res("r2"),
            json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"g1","name":"Agent","input":{"description":"調査","prompt":"p","subagent_type":"Explore"}}]}}),
            json!({"type":"user","toolUseResult":{"totalTokens":42_000},"message":{"content":[{"type":"tool_result","tool_use_id":"g1","content":[{"type":"text","text":"報告です"}]}]}}),
        ]);
        let a = analyze_claude(l.iter().map(String::as_str));
        assert_eq!(a.repeats.len(), 1);
        assert_eq!((a.repeats[0].count, a.repeats[0].tokens), (2, 400));
        assert_eq!(a.repeats[0].label, "/r/src/big.rs");
        assert_eq!(a.subagents.len(), 1);
        let s = &a.subagents[0];
        assert_eq!((s.used, s.returned), (Some(42_000), 4));
        assert_eq!(s.agent_type.as_deref(), Some("Explore"));
    }

    #[test]
    fn meta_and_reminders_are_cli_text_not_requests() {
        let l = lines(&[
            json!({"type":"user","message":{"content":"<system-reminder>注意</system-reminder>"}}),
            json!({"type":"user","isMeta":true,"message":{"content":[{"type":"text","text":"Base directory for this skill: /x\n本文"}]}}),
            json!({"type":"user","message":{"content":"<local-command-stdout>ok</local-command-stdout>"}}),
            json!({"type":"assistant","message":{"id":"m1","usage":usage(0,0,100,1),"content":[]}}),
        ]);
        let a = analyze_claude(l.iter().map(String::as_str));
        assert!(a.requests.is_empty());
        assert!(a.steps[0].adds.iter().all(|x| x.kind == AddKind::Cli));
    }

    #[test]
    fn ide_context_is_not_a_request() {
        let l = lines(&[
            json!({"type":"user","message":{"content":[
                {"type":"text","text":"<ide_opened_file>The user opened a.rs</ide_opened_file>"},
                {"type":"text","text":"<browser_instruction>x</browser_instruction>"},
                {"type":"text","text":"直して"}
            ]}}),
            json!({"type":"assistant","message":{"id":"m1","usage":usage(0,0,100,1),"content":[]}}),
        ]);
        let a = analyze_claude(l.iter().map(String::as_str));
        assert_eq!(a.requests.len(), 1);
        assert_eq!(a.requests[0].text, "直して");
        assert!(starts_with_tag("<ide_selection>x"));
        assert!(!starts_with_tag("<3 これは依頼"));
        assert!(!starts_with_tag("a<b>"));
    }

    #[test]
    fn command_label_skips_cd() {
        assert_eq!(command_label("cd /a/b && cargo test"), "cargo test");
        assert_eq!(command_label("cd /a; cd b && ls -la"), "ls -la");
        assert_eq!(command_label("cd /a"), "cd /a");
        assert_eq!(command_label("git status"), "git status");
    }

    #[test]
    fn codex_rollout() {
        let tc = |input: u64, cached: u64| json!({"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":input,"cached_input_tokens":cached,"output_tokens":7}}}});
        let l = lines(&[
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>cwd</environment_context>"}]}}),
            json!({"type":"response_item","timestamp":"2026-12-12T00:00:00Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"テストを直して"}]}}),
            tc(12_000, 0),
            json!({"type":"response_item","payload":{"type":"function_call","name":"shell","call_id":"c1","arguments":"{\"command\":[\"bash\",\"-lc\",\"ls\"]}"}}),
            json!({"type":"response_item","payload":{"type":"function_call_output","call_id":"c1","output":"a".repeat(400)}}),
            tc(12_500, 12_000),
            tc(12_500, 12_000),
        ]);
        let a = analyze_codex(l.iter().map(String::as_str));
        assert_eq!(a.steps.len(), 2, "同じ値の繰り返しは1回");
        assert_eq!(a.steps[1].delta, Some(500));
        assert_eq!(a.steps[1].cache_read, 12_000);
        assert_eq!(a.steps[1].uncached, 500);
        assert_eq!(a.requests.len(), 1);
        assert_eq!(a.requests[0].text, "テストを直して");
        assert_eq!(a.requests[0].tools, 1);
        let top = &a.steps[1].adds[0];
        assert_eq!((top.tool.as_deref(), top.tokens), (Some("shell"), 100));
    }

    #[test]
    fn old_steps_are_omitted_but_counted() {
        let mut v = vec![json!({"type":"user","message":{"content":"a"}})];
        for i in 0..(MAX_STEPS + 5) {
            v.push(json!({"type":"assistant","message":{"id":format!("m{i}"),"usage":usage(0,0,1000 + i as u64,1),"content":[]}}));
        }
        let l = lines(&v);
        let a = analyze_claude(l.iter().map(String::as_str));
        assert_eq!(a.steps.len(), MAX_STEPS);
        assert_eq!(a.steps_omitted, 5);
        assert_eq!(a.cache.steps, (MAX_STEPS + 5) as u64);
        assert_eq!(a.first_tokens, Some(1000));
    }
}

#[cfg(test)]
mod sample {
    /// 実機の会話ログで確かめる（手元でだけ：YOKE_SAMPLE_CLAUDE にパス）
    #[test]
    #[ignore]
    fn real_claude_log() {
        let Ok(p) = std::env::var("YOKE_SAMPLE_CLAUDE") else {
            return;
        };
        let text = std::fs::read_to_string(p).unwrap();
        let t = std::time::Instant::now();
        let a = super::analyze_claude(text.lines());
        eprintln!("elapsed {:?}", t.elapsed());
        eprintln!(
            "steps {} requests {} compactions {:?} first {:?} current {:?}",
            a.steps.len(),
            a.requests.len(),
            a.compactions,
            a.first_tokens,
            a.current
        );
        eprintln!("cache {:?}", a.cache);
        eprintln!("breakdown {:?}", a.breakdown);
        for r in a.requests.iter().take(12) {
            eprintln!(
                "req {:?} d={:?} steps={} tools={} out={} ms={:?} top={:?}",
                crate::util::truncate(&r.text, 30),
                r.delta,
                r.steps,
                r.tools,
                r.output,
                r.duration_ms,
                r.top
                    .iter()
                    .map(|x| (
                        x.tool.clone(),
                        crate::util::truncate(&x.label, 30),
                        x.tokens
                    ))
                    .collect::<Vec<_>>()
            );
        }
        eprintln!("repeats {:?}", a.repeats);
        eprintln!("subs {:?}", a.subagents);
        let json = serde_json::to_string(&a).unwrap();
        eprintln!("json bytes {}", json.len());
    }
}
