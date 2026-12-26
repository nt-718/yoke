//! サブエージェントと裏の作業の表示（DEC-20261210-show-subagents-and-background）。
//! Claude Code はサブエージェントの会話を `<会話ログの名前>/subagents/agent-<id>.jsonl` に、
//! 属性（種類・呼出のID など）を `agent-<id>.meta.json` に書く。どちらも CLI の内部形式で版により変わりうるため、
//! 読めないものは捨て、分からない値は null にする。状態は会話ログの記録から domain::subagent で決める。
//! 会話はDBへ保存しない（メインの会話ログと同じく、run単位でメモリに持つ）。

use super::conversation::{feed_all, read_appended};
use super::{Core, Mode};
use crate::adapters::transcript::{ConvItem, Conversation, Format, ItemKind, ToolCall};
use crate::domain::now_step::{self as ns, Item, Kind, NowStep, ToolIn};
use crate::domain::subagent::{self as sa, WorkState};
use crate::domain::types::ActivityState;
use crate::error::{AppError, Result};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use yoke_i18n::tr;

/// サブエージェントの会話ログを探し直す間隔
const LIST_EVERY: Duration = Duration::from_secs(1);
/// 表示側へ返す項目数の上限（サブエージェントの会話）
const MAX_ITEMS: usize = 400;

#[derive(Default)]
pub(crate) struct SubAgents {
    logs: BTreeMap<String, SubLog>,
    listed_at: Option<Instant>,
    demo_loaded: bool,
}

struct SubLog {
    path: Option<PathBuf>,
    meta_path: Option<PathBuf>,
    offset: u64,
    pending: Vec<u8>,
    head_skipped: bool,
    conv: Conversation,
    meta: Option<Meta>,
}

/// 属性ファイルの中で使う値
#[derive(Default, Clone)]
struct Meta {
    tool_use_id: Option<String>,
    agent_type: Option<String>,
    model: Option<String>,
}

impl Meta {
    fn parse(v: &Value) -> Meta {
        let s = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
        };
        Meta {
            tool_use_id: s("toolUseId"),
            agent_type: s("agentType"),
            model: s("model"),
        }
    }
}

impl SubLog {
    fn new(path: Option<PathBuf>, meta_path: Option<PathBuf>) -> SubLog {
        SubLog {
            path,
            meta_path,
            offset: 0,
            pending: vec![],
            head_skipped: false,
            conv: Conversation::new_sidechain(Format::Claude),
            meta: None,
        }
    }

    fn read(&mut self) {
        let Some(p) = self.path.clone() else { return };
        let Ok(m) = std::fs::metadata(&p) else { return };
        // 読めない行・途中で切れた行は次の回に任せる（表示は前の値のまま）
        let _ = read_appended(
            &p,
            m.len(),
            &mut self.offset,
            &mut self.pending,
            &mut self.conv,
            &mut self.head_skipped,
        );
    }

    fn read_meta(&mut self) {
        let Some(p) = &self.meta_path else { return };
        if let Ok(text) = std::fs::read_to_string(p)
            && let Ok(v) = serde_json::from_str::<Value>(&text)
        {
            self.meta = Some(Meta::parse(&v));
        }
    }

    fn first_prompt(&self) -> Option<&str> {
        self.conv
            .items
            .iter()
            .find(|i| i.kind == ItemKind::User)
            .and_then(|i| i.text.as_deref())
    }

    fn last_ts(&self) -> Option<&str> {
        self.conv.items.iter().rev().find_map(|i| {
            i.tool
                .as_ref()
                .and_then(|t| t.done_ts.as_deref())
                .or(i.ts.as_deref())
        })
    }
}

/// `<dir>/<id>.jsonl` → `<dir>/<id>/subagents`
pub(crate) fn subagent_dir(main: &Path) -> PathBuf {
    main.with_extension("").join("subagents")
}

impl SubAgents {
    /// サブエージェントの会話ログを探し、追記分を読む
    pub(crate) fn refresh(&mut self, main: &Path) {
        if self.listed_at.is_none_or(|t| t.elapsed() >= LIST_EVERY) {
            self.listed_at = Some(Instant::now());
            let dir = subagent_dir(main);
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    let Some(id) = name
                        .strip_prefix("agent-")
                        .and_then(|n| n.strip_suffix(".jsonl"))
                        .filter(|id| !id.is_empty() && !id.contains('/'))
                    else {
                        continue;
                    };
                    if !self.logs.contains_key(id) {
                        let meta = dir.join(format!("agent-{id}.meta.json"));
                        self.logs
                            .insert(id.to_string(), SubLog::new(Some(e.path()), Some(meta)));
                    }
                }
            }
            for l in self.logs.values_mut().filter(|l| l.meta.is_none()) {
                l.read_meta();
            }
        }
        for l in self.logs.values_mut() {
            l.read();
        }
    }

    /// デモ用の架空のサブエージェント（id, 属性のJSON, 会話ログ）
    fn load_demo(&mut self, logs: &[(&str, &str, &str)]) {
        if self.demo_loaded {
            return;
        }
        self.demo_loaded = true;
        for (id, meta, jsonl) in logs {
            let mut l = SubLog::new(None, None);
            feed_all(&mut l.conv, jsonl.as_bytes());
            l.meta = serde_json::from_str::<Value>(meta)
                .ok()
                .map(|v| Meta::parse(&v));
            self.logs.insert(id.to_string(), l);
        }
    }

    fn conv(&self, agent_id: &str) -> Option<(&Conversation, bool)> {
        self.logs.get(agent_id).map(|l| (&l.conv, l.head_skipped))
    }

    /// サブエージェントの呼出（入れ子は親の後ろに）と、裏で動かしたほかの作業
    pub(crate) fn views(&self, main: &Conversation, live: bool) -> (Vec<Value>, Vec<Value>) {
        let ids: Vec<&String> = self.logs.keys().collect();
        let logs: Vec<sa::LogRef> = self
            .logs
            .iter()
            .map(|(id, l)| sa::LogRef {
                agent_id: id,
                tool_use_id: l.meta.as_ref().and_then(|m| m.tool_use_id.as_deref()),
                first_prompt: l.first_prompt(),
            })
            .collect();
        // 呼出：（呼出のある会話。None はメイン, 項目）
        type Call<'a> = (Option<&'a str>, &'a ConvItem, &'a ToolCall);
        fn collect<'a>(owner: Option<&'a str>, conv: &'a Conversation, out: &mut Vec<Call<'a>>) {
            for it in &conv.items {
                if let Some(t) = it.tool.as_ref().filter(|t| t.agent.is_some()) {
                    out.push((owner, it, t));
                }
            }
        }
        let mut calls: Vec<Call> = vec![];
        collect(None, main, &mut calls);
        for (id, l) in &self.logs {
            collect(Some(id.as_str()), &l.conv, &mut calls);
        }
        let refs: Vec<sa::CallRef> = calls
            .iter()
            .map(|(_, _, t)| sa::CallRef {
                call_id: &t.call_id,
                agent_id: t.agent.as_ref().and_then(|a| a.agent_id.as_deref()),
                prompt: t.input.as_deref().unwrap_or(""),
            })
            .collect();
        let linked = sa::link(&refs, &logs);
        // 会話ログ → それを呼んだ呼出
        let mut caller: BTreeMap<&str, usize> = BTreeMap::new();
        for (ci, li) in linked.iter().enumerate() {
            if let Some(li) = li {
                caller.insert(ids[*li].as_str(), ci);
            }
        }
        // メインの呼出から順に、子を親の直後へ並べる
        let mut order: Vec<(usize, u32)> = vec![];
        let mut seen = vec![false; calls.len()];
        fn walk(
            ci: usize,
            depth: u32,
            calls: &[Call],
            linked: &[Option<usize>],
            ids: &[&String],
            seen: &mut Vec<bool>,
            order: &mut Vec<(usize, u32)>,
        ) {
            if seen[ci] || depth > 8 {
                return;
            }
            seen[ci] = true;
            order.push((ci, depth));
            if let Some(li) = linked[ci] {
                let me = ids[li].as_str();
                for (k, c) in calls.iter().enumerate() {
                    if c.0 == Some(me) {
                        walk(k, depth + 1, calls, linked, ids, seen, order);
                    }
                }
            }
        }
        for ci in 0..calls.len() {
            if calls[ci].0.is_none() {
                walk(ci, 1, &calls, &linked, &ids, &mut seen, &mut order);
            }
        }
        // 親の分からない入れ子（親の呼出が省略された古い部分にある）も最後に出す
        for ci in 0..calls.len() {
            if !seen[ci] {
                walk(ci, 2, &calls, &linked, &ids, &mut seen, &mut order);
            }
        }
        let agents = order
            .into_iter()
            .map(|(ci, depth)| {
                let (owner, it, t) = calls[ci];
                let log = linked[ci].map(|li| (ids[li].as_str(), &self.logs[ids[li].as_str()]));
                let a = t.agent.clone().unwrap_or_default();
                let meta = log.and_then(|(_, l)| l.meta.clone()).unwrap_or_default();
                let state = state_of(t, live);
                let step = (state == WorkState::Running)
                    .then(|| log.and_then(|(_, l)| step_of(&l.conv, ActivityState::Working)))
                    .flatten();
                json!({
                    "toolUseId": t.call_id,
                    "itemId": it.id,
                    "parentAgentId": owner,
                    "depth": depth,
                    "agentId": log.map(|(id, _)| id.to_string()).or(a.agent_id),
                    "description": t.title,
                    "agentType": a.agent_type.or(meta.agent_type),
                    "model": a.model.or(meta.model),
                    "background": t.background.is_some(),
                    "state": state,
                    "startedAt": it.ts,
                    "endedAt": ended_at(t),
                    "lastAt": log.and_then(|(_, l)| l.last_ts()),
                    "toolUses": log
                        .map(|(_, l)| l.conv.items.iter().filter(|i| i.kind == ItemKind::Tool).count() as u64)
                        .or(a.tool_uses),
                    "ctxTokens": log.and_then(|(_, l)| l.conv.last_ctx()),
                    "totalTokens": a.total_tokens,
                    "durationMs": a.duration_ms,
                    "summary": t.background.as_ref().and_then(|b| b.summary.clone()),
                    "hasLog": log.is_some(),
                    "step": step,
                })
            })
            .collect();
        (agents, background_views(main, live))
    }
}

/// 裏で動かした、サブエージェント以外の作業（裏のコマンドなど）
fn background_views(main: &Conversation, live: bool) -> Vec<Value> {
    main.items
        .iter()
        .filter_map(|it| {
            let t = it.tool.as_ref()?;
            let bg = t.background.as_ref()?;
            if t.agent.is_some() {
                return None;
            }
            Some(json!({
                "toolUseId": t.call_id,
                "itemId": it.id,
                "name": t.name,
                "title": t.title,
                "state": state_of(t, live),
                "startedAt": it.ts,
                "endedAt": bg.ended_ts,
                "summary": bg.summary,
            }))
        })
        .collect()
}

fn state_of(t: &ToolCall, live: bool) -> WorkState {
    sa::work_state(
        &sa::CallIn {
            done: t.done,
            is_error: t.is_error,
            rejected: t.rejected,
            background: t.background.is_some(),
            bg_status: t.background.as_ref().and_then(|b| b.status.as_deref()),
        },
        live,
    )
}

fn ended_at(t: &ToolCall) -> Option<String> {
    match &t.background {
        Some(b) => b.ended_ts.clone(),
        None => t.done_ts.clone(),
    }
}

/// 会話の今していること（DEC-20261202-live-activity-in-overview と同じ作り方）
pub(crate) fn step_of(conv: &Conversation, activity: ActivityState) -> Option<NowStep> {
    let items: Vec<Item> = conv
        .items
        .iter()
        .map(|i| Item {
            kind: match i.kind {
                ItemKind::User => Kind::User,
                ItemKind::Assistant => Kind::Assistant,
                ItemKind::Thinking => Kind::Thinking,
                ItemKind::Tool => Kind::Tool,
                ItemKind::System => Kind::System,
            },
            ts: i.ts.as_deref(),
            tool: i.tool.as_ref().map(|t| ToolIn {
                name: &t.name,
                title: &t.title,
                done: t.done,
                done_ts: t.done_ts.as_deref(),
            }),
        })
        .collect();
    ns::now_step(&items, activity)
}

impl Core {
    /// メインのプロセスが動いているか
    pub(crate) fn run_live(&self, run_id: &str) -> bool {
        self.db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT process_state IN ('starting','running','stopping') FROM runs WHERE id=?1",
                    [run_id],
                    |r| r.get::<_, bool>(0),
                )
                .unwrap_or(false))
            })
            .unwrap_or(false)
    }

    /// サブエージェントの会話ログを最新にする（呼出があるときだけ探す）
    pub(crate) fn refresh_subagents(
        &self,
        cache: &mut super::conversation::ConvCache,
        run_id: &str,
    ) {
        if cache.conv.agent_calls == 0 {
            return;
        }
        if self.mode == Mode::Demo {
            cache.agents.load_demo(&demo_subagents(run_id));
        } else if let Some(p) = cache.path.clone()
            && !cache.compressed
        {
            cache.agents.refresh(&p);
        }
    }

    /// サブエージェントの呼出と裏の作業の一覧（DEC-20261210-show-subagents-and-background）
    pub fn conversation_agents(&self, run_id: &str) -> Result<Value> {
        let live = self.run_live(run_id);
        let mut all = self.conversations.lock();
        let Some(cache) = self.refresh_conversation(&mut all, run_id)? else {
            return Ok(json!({ "available": false, "agents": [], "background": [] }));
        };
        self.refresh_subagents(cache, run_id);
        let (agents, background) = cache.agents.views(&cache.conv, live);
        Ok(json!({ "available": true, "agents": agents, "background": background }))
    }

    /// サブエージェント1つの会話（DEC-20261210-show-subagents-and-background）。known_rev が今の版と同じなら項目を省く
    pub fn conversation_agent_read(
        &self,
        run_id: &str,
        agent_id: &str,
        known_rev: Option<u64>,
    ) -> Result<Value> {
        let mut all = self.conversations.lock();
        let Some(cache) = self.refresh_conversation(&mut all, run_id)? else {
            return Err(AppError::not_found(tr!(
                "このCLIの会話ログには対応していません",
                "Conversation logs of this CLI aren't supported"
            )));
        };
        self.refresh_subagents(cache, run_id);
        let Some((conv, skipped)) = cache.agents.conv(agent_id) else {
            return Ok(json!({
                "available": false,
                "reason": tr!(
                    "サブエージェントの会話ログが見つかりません（この版の CLI は書かないか、まだ作られていません）",
                    "No subagent conversation log (this CLI version doesn't write one, or it isn't created yet)"
                ),
            }));
        };
        let mut out = json!({ "available": true, "rev": conv.rev, "olderSkipped": skipped });
        if known_rev == Some(conv.rev) {
            out["unchanged"] = json!(true);
            return Ok(out);
        }
        let skip = conv.items.len().saturating_sub(MAX_ITEMS);
        out["omitted"] = json!(skip);
        out["items"] = serde_json::to_value(&conv.items[skip..]).unwrap_or(Value::Null);
        Ok(out)
    }
}

/// デモ用の架空のサブエージェント（実際の会話ログと同じ形式で書いたものをパーサーに通す）
fn demo_subagents(run_id: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let en = yoke_i18n::lang() == yoke_i18n::Lang::En;
    match (run_id, en) {
        ("run-demo-3", false) => vec![(
            "ademo1",
            r#"{"agentType":"Explore","toolUseId":"toolu_demo_agent"}"#,
            include_str!("demo_conversations/claude_add_tests.agent.jsonl"),
        )],
        ("run-demo-3", true) => vec![(
            "ademo1",
            r#"{"agentType":"Explore","toolUseId":"toolu_demo_agent"}"#,
            include_str!("demo_conversations/claude_add_tests.agent.en.jsonl"),
        )],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(c: &mut Conversation, lines: &[Value]) {
        for l in lines {
            c.feed_line(&l.to_string());
        }
    }

    #[test]
    fn subagent_dir_is_next_to_the_log() {
        assert_eq!(
            subagent_dir(Path::new("/p/x/abc.jsonl")),
            PathBuf::from("/p/x/abc/subagents")
        );
    }

    #[test]
    fn views_link_nested_agents_and_background_work() {
        let mut main = Conversation::new(Format::Claude);
        feed(
            &mut main,
            &[
                json!({"type":"user","uuid":"u1","timestamp":"2026-12-10T00:00:00Z","message":{"content":"調べて"}}),
                json!({"type":"assistant","uuid":"a1","timestamp":"2026-12-10T00:00:01Z","message":{"content":[
                    {"type":"tool_use","id":"t1","name":"Agent","input":{"description":"前面","prompt":"前面の依頼","subagent_type":"Explore"}},
                    {"type":"tool_use","id":"t2","name":"Agent","input":{"description":"裏","prompt":"裏の依頼","run_in_background":true}},
                    {"type":"tool_use","id":"t3","name":"Bash","input":{"command":"npm test","run_in_background":true}}
                ]}}),
                json!({"type":"user","uuid":"r2","timestamp":"2026-12-10T00:00:02Z","message":{"content":[{"type":"tool_result","tool_use_id":"t2","content":"launched"}]},
                    "toolUseResult":{"isAsync":true,"status":"async_launched","agentId":"bg1","resolvedModel":"m"}}),
                json!({"type":"user","uuid":"r3","timestamp":"2026-12-10T00:00:02Z","message":{"content":[{"type":"tool_result","tool_use_id":"t3","content":"started"}]},
                    "toolUseResult":{"backgroundTaskId":"b1"}}),
                json!({"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-10T00:00:09Z",
                    "content":"<task-notification>\n<task-id>b1</task-id>\n<tool-use-id>t3</tool-use-id>\n<status>failed</status>\n<summary>Background command \"npm test\" failed</summary>\n</task-notification>"}),
            ],
        );
        let mut subs = SubAgents::default();
        // 前面のサブエージェント：属性の呼出IDで対応。その中でさらにサブエージェントを呼んでいる
        let mut fg = SubLog::new(None, None);
        feed(
            &mut fg.conv,
            &[
                json!({"type":"user","isSidechain":true,"uuid":"s1","timestamp":"2026-12-10T00:00:01Z","message":{"content":"前面の依頼"}}),
                json!({"type":"assistant","isSidechain":true,"uuid":"s2","timestamp":"2026-12-10T00:00:03Z","message":{"id":"m1","usage":{"input_tokens":10,"cache_read_input_tokens":990},"content":[
                    {"type":"tool_use","id":"n1","name":"Agent","input":{"description":"孫","prompt":"孫の依頼"}},
                    {"type":"tool_use","id":"g1","name":"Grep","input":{"pattern":"login"}}
                ]}}),
            ],
        );
        fg.meta = Some(Meta {
            tool_use_id: Some("t1".into()),
            ..Default::default()
        });
        subs.logs.insert("fg1".into(), fg);
        // 孫：依頼文の一致で対応
        let mut gc = SubLog::new(None, None);
        feed(
            &mut gc.conv,
            &[
                json!({"type":"user","isSidechain":true,"uuid":"x1","message":{"content":"孫の依頼"}}),
            ],
        );
        subs.logs.insert("gc1".into(), gc);
        // 裏：結果のIDで対応
        let bg = SubLog::new(None, None);
        subs.logs.insert("bg1".into(), bg);

        let (agents, background) = subs.views(&main, true);
        let ids: Vec<(&str, u64)> = agents
            .iter()
            .map(|a| {
                (
                    a["toolUseId"].as_str().unwrap(),
                    a["depth"].as_u64().unwrap(),
                )
            })
            .collect();
        assert_eq!(ids, vec![("t1", 1), ("n1", 2), ("t2", 1)]);
        assert_eq!(agents[0]["agentId"], "fg1");
        assert_eq!(agents[0]["state"], "running");
        assert_eq!(agents[0]["agentType"], "Explore");
        assert_eq!(agents[0]["ctxTokens"], 1000);
        assert_eq!(agents[0]["toolUses"], 2);
        // 前面のサブエージェントの今していること（結果のないツール）
        assert_eq!(agents[0]["step"]["kind"], "tool");
        assert_eq!(agents[1]["parentAgentId"], "fg1");
        assert_eq!(agents[1]["agentId"], "gc1");
        assert_eq!(agents[2]["agentId"], "bg1");
        assert_eq!(agents[2]["background"], true);
        assert_eq!(agents[2]["state"], "running");
        assert_eq!(agents[2]["model"], "m");
        // 裏のコマンドは終わりの知らせで失敗
        assert_eq!(background.len(), 1);
        assert_eq!(background[0]["state"], "failed");
        assert_eq!(background[0]["endedAt"], "2026-12-10T00:00:09Z");
        // メインが終わると、知らせのない裏の作業は不明、結果のない前面は止まったもの
        let (agents, _) = subs.views(&main, false);
        assert_eq!(agents[0]["state"], "stopped");
        assert_eq!(agents[2]["state"], "unknown");
    }
}
