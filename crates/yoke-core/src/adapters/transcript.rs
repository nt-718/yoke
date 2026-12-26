//! CLIの会話ログを表示用の会話項目へ正規化する（DEC-20261126-chat-view）。
//! - Claude Code：`<CLAUDE_CONFIG_DIR>/projects/<cwd>/<session_id>.jsonl`（hooksの `transcript_path` と同じファイル）
//! - Codex：`<CODEX_HOME>/sessions/YYYY/MM/DD/rollout-*.jsonl`（終了後は `.jsonl.zst` に圧縮されることがある）
//!
//! ここは純粋な変換だけを置く（ファイルの場所探し・読み込みは app::conversation）。
//! ログの形式はCLIの内部形式で版により変わりうるため、知らない行は捨て、表示できる範囲だけを出す。
//! 本文・コマンド出力は信頼しない表示データとして扱い、HTMLとして解釈しない（表示側でMarkdownのHTMLは無効）。

use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use yoke_i18n::{tr, trf};

/// 1項目の本文の上限（長い応答は末尾を省略する）
pub const MAX_TEXT: usize = 40_000;
/// ツールの入力・出力の上限（全文は端末表示・CLI側で見られる）
pub const MAX_TOOL_IO: usize = 6_000;
/// 差分の行数の上限
pub const MAX_DIFF_LINES: usize = 400;
/// 画像（DEC-20261128-chat-image-input）：表示のためにメモリに置く量の上限（base64の文字数）。超えたら古いものから捨てる
pub const MAX_IMAGE_STORE: usize = 32 * 1024 * 1024;
/// 1枚の上限（base64の文字数）。超える画像は「画像」とだけ出す
pub const MAX_IMAGE_ONE: usize = 12 * 1024 * 1024;
/// 応答ごとのコンテキストの量を覚える数（グラフ用。超えたら古いものから捨てる）
pub const MAX_CTX_POINTS: usize = 2_000;
/// Claude Code がスキルの本文を読み込むときの書き出し（スラッシュで呼んだのがスキルかを見分ける）
const SKILL_BODY_HEAD: &str = "Base directory for this skill:";
/// Claude Codeの承認画面で拒否したときのtool_resultの書き出し
const CLAUDE_REJECTED: &str = "The user doesn't want to proceed with this tool use";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Claude,
    Codex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    User,
    Assistant,
    Thinking,
    Tool,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    /// "+" "-" " " または "@"（ハンクの見出し）
    pub tag: String,
    pub text: String,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ToolCall {
    pub call_id: String,
    pub name: String,
    /// 1行の要約（コマンド・ファイル・検索語など）
    pub title: String,
    /// 呼出に AI が添えた目的の1行（Claude Code の Bash の `description`）。札の見出しに使う（DEC-20261215-group-tool-calls）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Bash 以外の呼出の「何をしたか」の1文（「src/a.ts を読む（10–50行）」）。CLI が目的を渡さない札の見出しに使う（DEC-20261218-tool-card-headings）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    pub input: Option<String>,
    pub output: Option<String>,
    pub is_error: bool,
    /// 結果が記録された（実行中・承認待ちの間は false）
    pub done: bool,
    /// 結果が記録された時刻（呼出の時刻との差を所要時間として表示する）
    pub done_ts: Option<String>,
    /// ユーザーが実行を拒否した（Claude Codeの承認画面で「No」）
    pub rejected: bool,
    pub path: Option<String>,
    pub diff: Option<Vec<DiffLine>>,
    pub additions: u32,
    pub deletions: u32,
    /// 結果の量の概算トークン（省略する前の全文から。文脈を食ったツールの目印。DEC-20261210-context-size-breakdown）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_tokens: Option<u64>,
    /// サブエージェントの呼出（Agent・Task。DEC-20261210-show-subagents-and-background）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentCall>,
    /// 裏で動かした作業（裏のサブエージェント・裏のコマンド。DEC-20261210-show-subagents-and-background）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
}

/// サブエージェントの呼出の情報。呼出の入力と、CLI が結果に書く記録（`toolUseResult`）から取る。分からない値は None
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AgentCall {
    /// CLI の付けたID（サブエージェントの会話ログ `agent-<id>.jsonl` の名前）。前面の呼出は終わるまで分からない
    pub agent_id: Option<String>,
    /// 種類（subagent_type。Explore・general-purpose・.claude/agents/ の名前など）
    pub agent_type: Option<String>,
    pub model: Option<String>,
    pub duration_ms: Option<u64>,
    /// サブエージェントが使ったトークンの合計（CLI の報告。メインの文脈には足さない）
    pub total_tokens: Option<u64>,
    pub tool_uses: Option<u64>,
}

/// 裏で動かした作業。終わると CLI が会話ログに `<task-notification>` を書く
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Background {
    pub task_id: Option<String>,
    /// 終わりの知らせの状態（completed・failed・killed など CLI の値）。まだ届いていなければ None
    pub status: Option<String>,
    /// 終わりの知らせの1行（CLI の文。信頼しない表示データ）
    pub summary: Option<String>,
    pub ended_ts: Option<String>,
}

/// 応答ごとに測ったコンテキストの量（DEC-20261210-context-size-breakdown）。API の usage の入力（input＋cache_creation＋cache_read）
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CtxPoint {
    pub ts: Option<String>,
    pub tokens: u64,
    /// 圧縮の境目（tokens は圧縮の前の量）
    pub compact: bool,
}

/// 裏の作業の終わりの知らせ（`<task-notification>`）
#[derive(Debug, Clone, PartialEq)]
pub struct TaskNote {
    pub task_id: Option<String>,
    pub tool_use_id: Option<String>,
    pub status: Option<String>,
    pub summary: Option<String>,
}

/// `<task-notification>` の本文を読む。なければ None
pub fn parse_task_notification(s: &str) -> Option<TaskNote> {
    let body = between(s, "<task-notification>", "</task-notification>")?;
    let get = |tag: &str| {
        between(&body, &format!("<{tag}>"), &format!("</{tag}>"))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    Some(TaskNote {
        task_id: get("task-id"),
        tool_use_id: get("tool-use-id"),
        status: get("status"),
        summary: get("summary").map(|v| one_line(&v, 300)),
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvItem {
    pub id: String,
    pub kind: ItemKind,
    pub ts: Option<String>,
    pub text: Option<String>,
    pub tool: Option<ToolCall>,
    /// ユーザーが添付した画像（本体は Conversation::image で取り出す）
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageRef>,
    /// この応答を作ったときのコンテキストの量（応答ごとに最初の項目にだけ付く。DEC-20261210-context-size-breakdown）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ctx: Option<u64>,
    /// スラッシュコマンド・スキルの呼出の行（`/名前`。DEC-20261210-show-subagents-and-background）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cmd: Option<String>,
    /// `cmd` の行がスキルの呼出だった（CLI がスキルの本文を続けて読み込んだ）
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub skill: bool,
    /// 会話を圧縮した境目の行（依頼ごとの増え方を、圧縮の後から数え直す。DEC-20261210-context-size-breakdown）
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub compact: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageRef {
    pub index: u32,
    pub media_type: Option<String>,
    /// 表示できる（本体を持っている）。大きすぎる・表示できない形式・古くて捨てたものは false
    pub stored: bool,
}

/// 利用者が応答を止めたときの行
fn interrupted_text() -> &'static str {
    tr!("中断しました", "Interrupted")
}

/// 利用者が応答を止めた行か。読み取った会話は言語の切替後も残るため、どちらの言語でも判定する
pub fn is_interrupted(text: &str) -> bool {
    text == "中断しました" || text == "Interrupted" // i18n-ignore
}

/// 会話ログから取り出した1枚の画像（MIMEとbase64の本体。表示できない形式ならデータなし）
pub struct RawImage {
    pub media_type: Option<String>,
    pub data: Option<String>,
}

/// 会話ログを1行ずつ読み込み、項目を組み立てる。ツールの結果は後の行で届くため、呼出の項目に後から付け足す。
pub struct Conversation {
    pub format: Format,
    pub items: Vec<ConvItem>,
    /// 変更のたびに増える（表示側は同じ値なら再取得しない）
    pub rev: u64,
    /// Claude Code の権限モード（会話ログの `permission-mode` 行の最後の値。起動時とモードを変えるたびに書かれる）。
    /// 依頼の行の `permissionMode` も使う（計画の承認でモードが変わっても `permission-mode` 行は書かれず、次の依頼の行に出る。DEC-20261202-plan-approval-in-chat）
    pub permission_mode: Option<String>,
    /// 権限モードを読んだ行の数（新しい行が来たかを見分ける。DEC-20261202-plan-approval-in-chat）
    pub permission_mode_rows: u64,
    /// サブエージェントの呼出の数（サブエージェントの会話ログを探すかどうかに使う。DEC-20261210-show-subagents-and-background）
    pub agent_calls: usize,
    /// 応答ごとのコンテキストの量（古い順。DEC-20261210-context-size-breakdown）。上限を超えたら古いものから捨てる
    pub ctx_points: VecDeque<CtxPoint>,
    /// サブエージェントの会話ログ（行がすべて `isSidechain`）を読む
    sidechain: bool,
    /// 直前に量を記録した応答のID（1つの応答は複数の行に分かれ、どの行にも同じ usage が付く）
    last_msg_id: Option<String>,
    /// 次に作る応答の項目に付ける量
    pending_ctx: Option<u64>,
    /// コンテキストの窓の大きさ（Codex の token_count が書く。Claude Code は status line から）
    pub ctx_window: Option<u64>,
    tools: HashMap<String, usize>,
    seq: u64,
    images: HashMap<String, (String, String)>,
    image_order: VecDeque<String>,
    image_chars: usize,
}

impl Conversation {
    pub fn new(format: Format) -> Self {
        Conversation {
            format,
            items: vec![],
            rev: 0,
            permission_mode: None,
            permission_mode_rows: 0,
            agent_calls: 0,
            ctx_points: VecDeque::new(),
            sidechain: false,
            last_msg_id: None,
            pending_ctx: None,
            ctx_window: None,
            tools: HashMap::new(),
            seq: 0,
            images: HashMap::new(),
            image_order: VecDeque::new(),
            image_chars: 0,
        }
    }

    /// 同じ読み方の、空の会話（会話ログが作り直されたときに読み直す）
    pub fn fresh(&self) -> Self {
        let mut c = Self::new(self.format);
        c.sidechain = self.sidechain;
        c
    }

    /// サブエージェントの会話ログ（DEC-20261210-show-subagents-and-background）。行がすべて `isSidechain` なので、それを捨てずに読む
    pub fn new_sidechain(format: Format) -> Self {
        let mut c = Self::new(format);
        c.sidechain = true;
        c
    }

    /// いちばん新しいコンテキストの量（測れていなければ None）
    pub fn last_ctx(&self) -> Option<u64> {
        self.ctx_points
            .iter()
            .rev()
            .find(|p| !p.compact)
            .map(|p| p.tokens)
    }

    /// 1行を読み込む。項目が増えた・変わったら true。
    pub fn feed_line(&mut self, line: &str) -> bool {
        let line = line.trim();
        if line.is_empty() {
            return false;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        let before = self.rev;
        match self.format {
            Format::Claude => self.feed_claude(&v),
            Format::Codex => self.feed_codex(&v),
        }
        self.rev != before
    }

    fn next_id(&mut self, prefix: &str) -> String {
        self.seq += 1;
        format!("{prefix}-{}", self.seq)
    }

    fn push(&mut self, mut item: ConvItem) {
        if let Some(t) = &item.tool {
            self.tools.insert(t.call_id.clone(), self.items.len());
            if t.agent.is_some() {
                self.agent_calls += 1;
            }
        }
        if matches!(
            item.kind,
            ItemKind::Assistant | ItemKind::Thinking | ItemKind::Tool
        ) && let Some(n) = self.pending_ctx.take()
        {
            item.ctx = Some(n);
        }
        self.items.push(item);
        self.rev += 1;
    }

    fn push_text(&mut self, kind: ItemKind, id: Option<String>, ts: Option<String>, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let id = id.unwrap_or_else(|| self.next_id("i"));
        self.push(ConvItem {
            id,
            kind,
            ts,
            text: Some(clip(text, MAX_TEXT)),
            tool: None,
            images: vec![],
            ctx: None,
            cmd: None,
            compact: false,
            skill: false,
        });
    }

    /// 表示用に保存した画像を取り出す（MIME, base64）。
    pub fn image(&self, item_id: &str, index: u32) -> Option<(&str, &str)> {
        self.images
            .get(&format!("{item_id}#{index}"))
            .map(|(m, d)| (m.as_str(), d.as_str()))
    }

    /// 画像をユーザーの項目に付ける。`start` 以降に今の行で作ったユーザーの項目があればそこへ、なければ新しく作る。
    fn attach_user_images(
        &mut self,
        start: usize,
        id: Option<String>,
        ts: Option<String>,
        imgs: Vec<RawImage>,
    ) {
        if imgs.is_empty() {
            return;
        }
        let idx = match (start..self.items.len()).find(|&i| self.items[i].kind == ItemKind::User) {
            Some(i) => i,
            None => {
                let id = id.unwrap_or_else(|| self.next_id("img"));
                self.push(ConvItem {
                    id,
                    kind: ItemKind::User,
                    ts,
                    text: None,
                    tool: None,
                    images: vec![],
                    ctx: None,
                    cmd: None,
                    compact: false,
                    skill: false,
                });
                self.items.len() - 1
            }
        };
        let item_id = self.items[idx].id.clone();
        let base = self.items[idx].images.len() as u32;
        for (k, img) in imgs.into_iter().enumerate() {
            let index = base + k as u32;
            let stored = match (&img.media_type, img.data) {
                (Some(m), Some(d))
                    if crate::domain::attachment::displayable_mime(m)
                        && d.len() <= MAX_IMAGE_ONE =>
                {
                    self.store_image(format!("{item_id}#{index}"), m.clone(), d);
                    true
                }
                _ => false,
            };
            self.items[idx].images.push(ImageRef {
                index,
                media_type: img.media_type,
                stored,
            });
        }
        self.rev += 1;
    }

    fn store_image(&mut self, key: String, mime: String, data: String) {
        self.image_chars += data.len();
        self.images.insert(key.clone(), (mime, data));
        self.image_order.push_back(key);
        while self.image_chars > MAX_IMAGE_STORE {
            let Some(old) = self.image_order.pop_front() else {
                break;
            };
            if let Some((_, d)) = self.images.remove(&old) {
                self.image_chars -= d.len();
                // 捨てた画像は表示できないことを項目にも反映する
                if let Some((item, idx)) = old.rsplit_once('#') {
                    let idx: u32 = idx.parse().unwrap_or(u32::MAX);
                    if let Some(it) = self.items.iter_mut().find(|it| it.id == item)
                        && let Some(r) = it.images.iter_mut().find(|r| r.index == idx)
                    {
                        r.stored = false;
                    }
                }
            }
        }
    }

    fn attach_result(
        &mut self,
        call_id: &str,
        ts: Option<String>,
        output: Option<String>,
        is_error: bool,
        diff: Option<Vec<DiffLine>>,
    ) {
        let Some(&i) = self.tools.get(call_id) else {
            return;
        };
        let Some(t) = self.items[i].tool.as_mut() else {
            return;
        };
        t.done = true;
        t.done_ts = ts;
        t.is_error = is_error;
        t.rejected = is_error
            && self.format == Format::Claude
            && output
                .as_deref()
                .is_some_and(|o| o.trim_start().starts_with(CLAUDE_REJECTED));
        if let Some(o) = output {
            let o = o.trim_end();
            if !o.is_empty() {
                t.out_tokens = Some(crate::domain::context_estimate::estimate_tokens(o));
                t.output = Some(clip(o, MAX_TOOL_IO));
            }
        }
        if let Some(d) = diff {
            let (a, r) = count_diff(&d);
            t.additions = a;
            t.deletions = r;
            t.diff = Some(d);
        }
        self.rev += 1;
    }

    /// 応答の usage から、その応答を作ったときのコンテキストの量を記録する（DEC-20261210-context-size-breakdown）。
    /// 1つの応答は内容ごとに複数の行へ分かれ、どの行にも同じ usage が付くため、応答のIDで1回にする
    fn note_claude_usage(&mut self, msg: &Value, ts: Option<String>) {
        let Some(u) = msg.get("usage").filter(|u| u.is_object()) else {
            return;
        };
        let id = msg.get("id").and_then(Value::as_str).map(str::to_string);
        if id.is_some() && id == self.last_msg_id {
            return;
        }
        let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
        let tokens =
            n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens");
        // CLI が作った応答（API を呼んでいない）は 0 になる
        if tokens == 0 {
            return;
        }
        self.last_msg_id = id;
        self.pending_ctx = Some(tokens);
        self.push_ctx(CtxPoint {
            ts,
            tokens,
            compact: false,
        });
    }

    /// 会話を圧縮した境目の行
    fn push_compact(&mut self, id: Option<String>, ts: Option<String>) {
        let before = self.items.len();
        self.push_text(
            ItemKind::System,
            id,
            ts,
            tr!("会話を圧縮しました", "Conversation compacted"),
        );
        if self.items.len() > before
            && let Some(it) = self.items.last_mut()
        {
            it.compact = true;
        }
    }

    /// スラッシュコマンドの直後に CLI がスキルの本文を読み込んだら、その行をスキルの呼出とする（DEC-20261210-show-subagents-and-background）
    fn note_skill_body(&mut self, text: &str) {
        if !text.trim_start().starts_with(SKILL_BODY_HEAD) {
            return;
        }
        if let Some(it) = self.items.last_mut()
            && it.cmd.is_some()
            && !it.skill
        {
            it.skill = true;
            self.rev += 1;
        }
    }

    fn push_ctx(&mut self, p: CtxPoint) {
        self.ctx_points.push_back(p);
        while self.ctx_points.len() > MAX_CTX_POINTS {
            self.ctx_points.pop_front();
        }
        self.rev += 1;
    }

    /// サブエージェントの呼出・裏のコマンドの結果に CLI が書く記録（`toolUseResult`）を読む（DEC-20261210-show-subagents-and-background）
    fn claude_result_extra(&mut self, call_id: &str, r: &Value) {
        let Some(&i) = self.tools.get(call_id) else {
            return;
        };
        let Some(t) = self.items[i].tool.as_mut() else {
            return;
        };
        let text = |k: &str| {
            r.get(k)
                .and_then(Value::as_str)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
        };
        let num = |k: &str| r.get(k).and_then(Value::as_u64);
        let mut task_id = None;
        if let Some(a) = t.agent.as_mut() {
            a.agent_id = text("agentId").or(a.agent_id.take());
            a.agent_type = text("agentType").or(a.agent_type.take());
            a.model = text("resolvedModel").or(a.model.take());
            a.duration_ms = num("totalDurationMs").or(a.duration_ms);
            a.total_tokens = num("totalTokens").or(a.total_tokens);
            a.tool_uses = num("totalToolUseCount").or(a.tool_uses);
            let launched = r.get("isAsync").and_then(Value::as_bool) == Some(true)
                || r.get("status").and_then(Value::as_str) == Some("async_launched");
            if launched {
                task_id = Some(a.agent_id.clone());
            } else if t.background.as_ref().is_some_and(|b| b.status.is_none()) {
                // 裏で頼んだが、CLI が前面で動かして結果まで返した
                t.background = None;
            }
        }
        if let Some(id) = text("backgroundTaskId") {
            task_id = Some(Some(id));
        }
        if let Some(id) = task_id {
            let bg = t.background.get_or_insert_with(Background::default);
            if bg.task_id.is_none() {
                bg.task_id = id;
            }
        }
        self.rev += 1;
    }

    /// 裏の作業の終わりの知らせを、呼出の項目に付ける。同じ知らせは何度も出るので、変わったときだけ
    fn apply_task_note(&mut self, note: TaskNote, ts: Option<String>) {
        let Some(&i) = note.tool_use_id.as_ref().and_then(|id| self.tools.get(id)) else {
            return;
        };
        let Some(t) = self.items[i].tool.as_mut() else {
            return;
        };
        let Some(bg) = t.background.as_mut() else {
            return;
        };
        if bg.status == note.status && bg.summary == note.summary {
            return;
        }
        if bg.task_id.is_none() {
            bg.task_id = note.task_id;
        }
        bg.status = note.status;
        bg.summary = note.summary;
        bg.ended_ts = ts;
        self.rev += 1;
    }

    // ---- Claude Code ----

    fn feed_claude(&mut self, v: &Value) {
        // 権限モードの記録（表示する項目ではないので rev は変えない）
        if v.get("type").and_then(Value::as_str) == Some("permission-mode") {
            if let Some(m) = v.get("permissionMode").and_then(Value::as_str) {
                self.permission_mode = Some(m.to_string());
                self.permission_mode_rows += 1;
            }
            return;
        }
        if !self.sidechain && v.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            return;
        }
        // 裏の作業の終わりの知らせ（DEC-20261210-show-subagents-and-background）。キューに入った時点の行と、会話に入った時点の行の両方に出る
        let queued = match v.get("type").and_then(Value::as_str) {
            Some("queue-operation") => v.get("content").and_then(Value::as_str),
            Some("attachment") => v["attachment"].get("prompt").and_then(Value::as_str),
            _ => None,
        };
        if let Some(text) = queued {
            if let Some(note) = parse_task_notification(text) {
                let ts = v
                    .get("timestamp")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.apply_task_note(note, ts);
            }
            return;
        }
        if v.get("type").and_then(Value::as_str) == Some("user")
            && let Some(m) = v.get("permissionMode").and_then(Value::as_str)
        {
            self.permission_mode = Some(m.to_string());
            self.permission_mode_rows += 1;
        }
        let ts = v
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string);
        let uuid = v.get("uuid").and_then(Value::as_str).map(str::to_string);
        let is_meta = v.get("isMeta").and_then(Value::as_bool) == Some(true);
        match v.get("type").and_then(Value::as_str) {
            Some("user") => {
                let content = &v["message"]["content"];
                if let Some(s) = content.as_str() {
                    if !is_meta {
                        self.claude_user_text(uuid, ts, s);
                    } else {
                        self.note_skill_body(s);
                    }
                    return;
                }
                let Some(blocks) = content.as_array() else {
                    return;
                };
                let start = self.items.len();
                let mut imgs = vec![];
                for (k, b) in blocks.iter().enumerate() {
                    match b.get("type").and_then(Value::as_str) {
                        Some("image") if !is_meta => {
                            let src = &b["source"];
                            let base64 = src.get("type").and_then(Value::as_str) == Some("base64");
                            imgs.push(RawImage {
                                media_type: src
                                    .get("media_type")
                                    .and_then(Value::as_str)
                                    .map(str::to_string),
                                data: src
                                    .get("data")
                                    .and_then(Value::as_str)
                                    .filter(|_| base64)
                                    .map(str::to_string),
                            });
                        }
                        Some("text") if is_meta => {
                            self.note_skill_body(
                                b.get("text").and_then(Value::as_str).unwrap_or(""),
                            );
                        }
                        Some("text") => {
                            let id = uuid.as_ref().map(|u| format!("{u}-{k}"));
                            self.claude_user_text(
                                id,
                                ts.clone(),
                                b.get("text").and_then(Value::as_str).unwrap_or(""),
                            );
                        }
                        Some("tool_result") => {
                            let call_id = b
                                .get("tool_use_id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let output = tool_result_text(&b["content"]);
                            let is_error =
                                b.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                            let diff = v
                                .get("toolUseResult")
                                .and_then(|r| r.get("structuredPatch"))
                                .and_then(structured_patch);
                            self.attach_result(&call_id, ts.clone(), output, is_error, diff);
                            if let Some(r) = v.get("toolUseResult").filter(|r| r.is_object()) {
                                self.claude_result_extra(&call_id, r);
                            }
                        }
                        _ => {}
                    }
                }
                let id = uuid.as_ref().map(|u| format!("{u}-img"));
                self.attach_user_images(start, id, ts, imgs);
            }
            Some("assistant") => {
                self.note_claude_usage(&v["message"], ts.clone());
                let Some(blocks) = v["message"]["content"].as_array() else {
                    return;
                };
                for (k, b) in blocks.iter().enumerate() {
                    let id = uuid.as_ref().map(|u| format!("{u}-{k}"));
                    match b.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            let t = b.get("text").and_then(Value::as_str).unwrap_or("");
                            if t.trim() != "(no content)" {
                                self.push_text(ItemKind::Assistant, id, ts.clone(), t);
                            }
                        }
                        Some("thinking") => {
                            self.push_text(
                                ItemKind::Thinking,
                                id,
                                ts.clone(),
                                b.get("thinking").and_then(Value::as_str).unwrap_or(""),
                            );
                        }
                        Some("tool_use") => {
                            let call_id = b
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            if call_id.is_empty() || self.tools.contains_key(&call_id) {
                                continue;
                            }
                            let name = b
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("tool")
                                .to_string();
                            let mut tool = claude_tool(call_id, name, &b["input"]);
                            tool.action = tool_action(
                                &tool.name,
                                &b["input"],
                                v.get("cwd").and_then(Value::as_str),
                            );
                            let id = id.unwrap_or_else(|| self.next_id("t"));
                            self.push(ConvItem {
                                id,
                                kind: ItemKind::Tool,
                                ts: ts.clone(),
                                text: None,
                                tool: Some(tool),
                                images: vec![],
                                ctx: None,
                                cmd: None,
                                compact: false,
                                skill: false,
                            });
                        }
                        _ => {}
                    }
                }
            }
            Some("system") => {
                let sub = v.get("subtype").and_then(Value::as_str).unwrap_or("");
                let level = v.get("level").and_then(Value::as_str).unwrap_or("");
                if sub == "compact_boundary" {
                    let pre = v
                        .get("compactMetadata")
                        .and_then(|m| m.get("preTokens"))
                        .and_then(Value::as_u64)
                        .or_else(|| self.last_ctx());
                    if let Some(tokens) = pre {
                        self.push_ctx(CtxPoint {
                            ts: ts.clone(),
                            tokens,
                            compact: true,
                        });
                    }
                    self.last_msg_id = None;
                    self.pending_ctx = None;
                    self.push_compact(uuid, ts);
                } else if level == "error" || sub == "api_error" {
                    let c = v
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or(tr!("エラー", "Error"));
                    self.push_text(ItemKind::System, uuid, ts, c);
                }
            }
            _ => {}
        }
    }

    fn claude_user_text(&mut self, id: Option<String>, ts: Option<String>, s: &str) {
        let s = s.trim();
        if s.is_empty() || s.starts_with("<system-reminder>") || s.starts_with("Caveat:") {
            return;
        }
        // 裏の作業の終わりの知らせが依頼として届いた行（DEC-20261210-show-subagents-and-background）。発言としては出さず、呼出の項目に付ける
        if s.starts_with("<task-notification>") {
            if let Some(note) = parse_task_notification(s) {
                self.apply_task_note(note, ts);
            }
            return;
        }
        if s.starts_with("[Request interrupted by user") {
            self.push_text(ItemKind::System, id, ts, interrupted_text());
            return;
        }
        // スラッシュコマンドの記録（/model 等）とその出力
        if let Some(name) = between(s, "<command-name>", "</command-name>") {
            let args = between(s, "<command-args>", "</command-args>").unwrap_or_default();
            let line = format!("{} {}", name.trim(), args.trim());
            let before = self.items.len();
            self.push_text(ItemKind::System, id, ts, line.trim());
            if self.items.len() > before
                && let Some(it) = self.items.last_mut()
            {
                it.cmd = Some(name.trim().to_string());
            }
            return;
        }
        if let Some(out) = between(s, "<local-command-stdout>", "</local-command-stdout>") {
            self.push_text(ItemKind::System, id, ts, &out);
            return;
        }
        if s.starts_with("<local-command-stderr>") || s.starts_with("<command-message>") {
            return;
        }
        self.push_text(ItemKind::User, id, ts, s);
    }

    // ---- Codex ----

    fn feed_codex(&mut self, v: &Value) {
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
                let role = p.get("role").and_then(Value::as_str).unwrap_or("");
                let kind = match role {
                    "user" => ItemKind::User,
                    "assistant" => ItemKind::Assistant,
                    _ => return,
                };
                let id = p.get("id").and_then(Value::as_str).map(str::to_string);
                let text: Vec<&str> = p["content"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|b| b.get("text").and_then(Value::as_str))
                            .collect()
                    })
                    .unwrap_or_default();
                let text = text.join("\n");
                // 環境情報・指示ファイルなど、CLIが自動で付ける入力は出さない
                if kind == ItemKind::User && is_codex_injected(&text) {
                    return;
                }
                let imgs: Vec<RawImage> = if kind == ItemKind::User {
                    p["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|b| b.get("type").and_then(Value::as_str) == Some("input_image"))
                        .map(|b| {
                            let url = b.get("image_url").and_then(Value::as_str).unwrap_or("");
                            match crate::domain::attachment::parse_data_url(url) {
                                Some((m, d)) => RawImage {
                                    media_type: Some(m.to_string()),
                                    data: Some(d.to_string()),
                                },
                                None => RawImage {
                                    media_type: None,
                                    data: None,
                                },
                            }
                        })
                        .collect()
                } else {
                    vec![]
                };
                let start = self.items.len();
                self.push_text(kind, id.clone(), ts.clone(), &text);
                self.attach_user_images(start, id.map(|i| format!("{i}-img")), ts, imgs);
            }
            (Some("response_item"), Some("reasoning")) => {
                let text: Vec<&str> = p["summary"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|b| b.get("text").and_then(Value::as_str))
                            .collect()
                    })
                    .unwrap_or_default();
                let id = p.get("id").and_then(Value::as_str).map(str::to_string);
                self.push_text(ItemKind::Thinking, id, ts, &text.join("\n\n"));
            }
            (
                Some("response_item"),
                Some(t @ ("function_call" | "custom_tool_call" | "local_shell_call")),
            ) => {
                let call_id = p
                    .get("call_id")
                    .or_else(|| p.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if call_id.is_empty() || self.tools.contains_key(&call_id) {
                    return;
                }
                let name = p
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(if t == "local_shell_call" {
                        "shell"
                    } else {
                        "tool"
                    })
                    .to_string();
                let args: Value = match t {
                    "function_call" => p
                        .get("arguments")
                        .and_then(Value::as_str)
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or(Value::Null),
                    "local_shell_call" => p["action"].clone(),
                    _ => Value::String(
                        p.get("input")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    ),
                };
                let tool = codex_tool(call_id, name, &args);
                let id = self.next_id("t");
                self.push(ConvItem {
                    id,
                    kind: ItemKind::Tool,
                    ts,
                    text: None,
                    tool: Some(tool),
                    images: vec![],
                    ctx: None,
                    cmd: None,
                    compact: false,
                    skill: false,
                });
            }
            (Some("response_item"), Some("function_call_output" | "custom_tool_call_output")) => {
                let call_id = p
                    .get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let raw = &p["output"];
                let (out, is_error) = codex_output(raw);
                self.attach_result(&call_id, ts.clone(), out, is_error, None);
            }
            (Some("event_msg"), Some("token_count")) => {
                // 直前の応答を作ったときの入力の量（キャッシュ分を含む）と窓の大きさ（DEC-20261210-context-size-breakdown）
                let info = &p["info"];
                if let Some(w) = info.get("model_context_window").and_then(Value::as_u64) {
                    self.ctx_window = Some(w);
                }
                let Some(tokens) = info["last_token_usage"]
                    .get("input_tokens")
                    .and_then(Value::as_u64)
                    .filter(|n| *n > 0)
                else {
                    return;
                };
                if self.last_ctx() == Some(tokens) {
                    return;
                }
                if let Some(last) = self.items.last_mut()
                    && last.kind != ItemKind::User
                    && last.ctx.is_none()
                {
                    last.ctx = Some(tokens);
                }
                self.push_ctx(CtxPoint {
                    ts,
                    tokens,
                    compact: false,
                });
            }
            (Some("event_msg"), Some("turn_aborted")) => {
                self.push_text(ItemKind::System, None, ts, interrupted_text())
            }
            (Some("event_msg"), Some("error")) => {
                let m = p
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or(tr!("エラー", "Error"));
                self.push_text(ItemKind::System, None, ts, m);
            }
            (Some("compacted"), _) => self.push_compact(None, ts),
            _ => {}
        }
    }
}

fn is_codex_injected(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("<environment_context>")
        || t.starts_with("<user_instructions>")
        || t.starts_with("<permissions")
        || t.starts_with("# AGENTS.md")
}

fn between(s: &str, open: &str, close: &str) -> Option<String> {
    let a = s.find(open)? + open.len();
    let b = s[a..].find(close)? + a;
    Some(s[a..b].to_string())
}

/// 文字数で切り詰める（UTF-8の境界を守る）
pub fn clip(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let kept: String = s.chars().take(max).collect();
    trf!(
        "{kept}\n…（{}文字を省略）",
        "{kept}\n… ({} characters omitted)",
        n - max
    )
}

fn one_line(s: &str, max: usize) -> String {
    let first = s
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let more = s.lines().filter(|l| !l.trim().is_empty()).count() > 1;
    let mut t: String = first.chars().take(max).collect();
    if first.chars().count() > max || more {
        t.push('…');
    }
    t
}

fn tool_result_text(c: &Value) -> Option<String> {
    if let Some(s) = c.as_str() {
        return Some(s.to_string());
    }
    let parts: Vec<String> = c
        .as_array()?
        .iter()
        .map(|b| match b.get("type").and_then(Value::as_str) {
            Some("text") => b
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            Some("image") => tr!("［画像］", "[image]").to_string(),
            _ => String::new(),
        })
        .filter(|s| !s.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn pretty(v: &Value) -> Option<String> {
    if v.is_null() || v.as_object().is_some_and(|o| o.is_empty()) {
        return None;
    }
    serde_json::to_string_pretty(v)
        .ok()
        .map(|s| clip(&s, MAX_TOOL_IO))
}

/// 作業フォルダの中のパスは相対にする（札に出す文を短くする）
fn rel_path<'a>(path: &'a str, cwd: Option<&str>) -> &'a str {
    cwd.map(|c| c.trim_end_matches('/'))
        .filter(|c| !c.is_empty())
        .and_then(|c| path.strip_prefix(c))
        .and_then(|r| r.strip_prefix('/'))
        .filter(|r| !r.is_empty())
        .unwrap_or(path)
}

/// Bash 以外の呼出の「何をしたか」の1文（DEC-20261218-tool-card-headings）。CLI は Read・Edit・Grep などに目的を添えないため、
/// 入力から動作を言い表す。目的（description）の代わりではなく、なければ見出しに使う。分からない呼出は None
pub fn tool_action(name: &str, input: &Value, cwd: Option<&str>) -> Option<String> {
    let f = |k: &str| str_field(input, k).trim();
    let short = |s: &str| one_line(s, 80);
    let path = rel_path(f("file_path"), cwd);
    let s = match name {
        "Read" | "NotebookRead" if !path.is_empty() => {
            let from = input.get("offset").and_then(Value::as_u64);
            let limit = input.get("limit").and_then(Value::as_u64);
            match (from, limit) {
                (Some(a), Some(n)) if n > 0 => {
                    let a = a.max(1);
                    let b = a + n - 1;
                    trf!("{path} を読む（{a}–{b}行）", "Read {path} (lines {a}–{b})")
                }
                (Some(a), None) => {
                    trf!("{path} を読む（{a}行から）", "Read {path} (from line {a})")
                }
                _ => trf!("{path} を読む", "Read {path}"),
            }
        }
        "Write" if !path.is_empty() => trf!("{path} を書く", "Write {path}"),
        "Edit" | "MultiEdit" | "NotebookEdit" if !path.is_empty() => {
            trf!("{path} を編集", "Edit {path}")
        }
        "Grep" if !f("pattern").is_empty() => {
            let pat = short(f("pattern"));
            let dir = rel_path(f("path"), cwd);
            if dir.is_empty() {
                trf!("「{pat}」を探す", "Search for “{pat}”")
            } else {
                trf!("「{pat}」を {dir} で探す", "Search {dir} for “{pat}”")
            }
        }
        "Glob" if !f("pattern").is_empty() => {
            let pat = short(f("pattern"));
            let dir = rel_path(f("path"), cwd);
            if dir.is_empty() {
                trf!("{pat} に合うファイルを探す", "Find files matching {pat}")
            } else {
                trf!(
                    "{pat} に合うファイルを {dir} で探す",
                    "Find files matching {pat} in {dir}"
                )
            }
        }
        "WebFetch" if !f("url").is_empty() => {
            let url = short(f("url"));
            trf!("{url} を読む", "Fetch {url}")
        }
        "WebSearch" if !f("query").is_empty() => {
            let q = short(f("query"));
            trf!("「{q}」をウェブで検索", "Search the web for “{q}”")
        }
        "TodoWrite" => {
            let n = input
                .get("todos")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            trf!("TODO を更新（{n}件）", "Update the to-do list ({n} items)")
        }
        _ => return None,
    };
    Some(s)
}

fn claude_tool(call_id: String, name: String, input: &Value) -> ToolCall {
    let mut t = ToolCall {
        call_id,
        name: name.clone(),
        title: String::new(),
        input: None,
        output: None,
        is_error: false,
        done: false,
        done_ts: None,
        rejected: false,
        path: None,
        diff: None,
        additions: 0,
        deletions: 0,
        ..Default::default()
    };
    match name.as_str() {
        "Bash" => {
            let cmd = str_field(input, "command");
            t.title = one_line(cmd, 160);
            let desc = one_line(str_field(input, "description"), 160);
            t.description = (!desc.is_empty()).then_some(desc);
            t.input = Some(clip(cmd, MAX_TOOL_IO));
            if input.get("run_in_background").and_then(Value::as_bool) == Some(true) {
                t.background = Some(Background::default());
            }
        }
        "Read" | "NotebookRead" => {
            t.path = Some(str_field(input, "file_path").to_string());
            t.title = str_field(input, "file_path").to_string();
        }
        "Write" => {
            let path = str_field(input, "file_path");
            t.path = Some(path.to_string());
            t.title = path.to_string();
            let content = str_field(input, "content");
            let d = whole_file_diff(content);
            let (a, r) = count_diff(&d);
            t.additions = a;
            t.deletions = r;
            t.diff = Some(d);
        }
        "Edit" | "MultiEdit" | "NotebookEdit" => {
            let path = str_field(input, "file_path");
            t.path = Some(path.to_string());
            t.title = path.to_string();
            let mut d = vec![];
            if let Some(edits) = input.get("edits").and_then(Value::as_array) {
                for e in edits {
                    d.extend(replace_diff(
                        str_field(e, "old_string"),
                        str_field(e, "new_string"),
                    ));
                }
            } else {
                d = replace_diff(
                    str_field(input, "old_string"),
                    str_field(input, "new_string"),
                );
            }
            let (a, r) = count_diff(&d);
            t.additions = a;
            t.deletions = r;
            t.diff = (!d.is_empty()).then_some(d);
        }
        "Glob" | "Grep" => {
            let path = str_field(input, "path");
            t.title = if path.is_empty() {
                str_field(input, "pattern").to_string()
            } else {
                format!("{}  ({path})", str_field(input, "pattern"))
            };
        }
        "WebFetch" => t.title = str_field(input, "url").to_string(),
        "WebSearch" => t.title = str_field(input, "query").to_string(),
        "Task" | "Agent" => {
            t.title = str_field(input, "description").to_string();
            t.input = Some(clip(str_field(input, "prompt"), MAX_TOOL_IO));
            let opt = |k: &str| {
                Some(str_field(input, k))
                    .filter(|x| !x.is_empty())
                    .map(str::to_string)
            };
            t.agent = Some(AgentCall {
                agent_type: opt("subagent_type"),
                model: opt("model"),
                ..Default::default()
            });
            if input.get("run_in_background").and_then(Value::as_bool) == Some(true) {
                t.background = Some(Background::default());
            }
        }
        // スキルの呼出（DEC-20261210-show-subagents-and-background）：名前を要約に、引数を入力に
        "Skill" => {
            t.title = ["skill", "command", "name"]
                .iter()
                .map(|k| str_field(input, k))
                .find(|x| !x.is_empty())
                .unwrap_or("")
                .trim_start_matches('/')
                .to_string();
            let args = str_field(input, "args").trim();
            t.input = (!args.is_empty()).then(|| clip(args, MAX_TOOL_IO));
        }
        "TodoWrite" => {
            let todos = input
                .get("todos")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            t.title = trf!("{}件", "{} items", todos.len());
            let list: Vec<String> = todos
                .iter()
                .map(|x| {
                    let mark = match str_field(x, "status") {
                        "completed" => "[x]",
                        "in_progress" => "[-]",
                        _ => "[ ]",
                    };
                    format!("{mark} {}", str_field(x, "content"))
                })
                .collect();
            t.input = Some(list.join("\n"));
        }
        _ => {
            t.title = input
                .as_object()
                .and_then(|o| o.values().find_map(Value::as_str))
                .map(|s| one_line(s, 120))
                .unwrap_or_default();
            t.input = pretty(input);
        }
    }
    t
}

fn codex_tool(call_id: String, name: String, args: &Value) -> ToolCall {
    let mut t = ToolCall {
        call_id,
        name: name.clone(),
        title: String::new(),
        input: None,
        output: None,
        is_error: false,
        done: false,
        done_ts: None,
        rejected: false,
        path: None,
        diff: None,
        additions: 0,
        deletions: 0,
        ..Default::default()
    };
    if name == "apply_patch" {
        let patch = args
            .as_str()
            .map(str::to_string)
            .or_else(|| {
                args.get("input")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let (path, d) = codex_patch_diff(&patch);
        let (a, r) = count_diff(&d);
        t.title = path.clone().unwrap_or_else(|| "apply_patch".into());
        t.path = path;
        t.additions = a;
        t.deletions = r;
        t.diff = (!d.is_empty()).then_some(d);
        return t;
    }
    let cmd = args.get("command").or_else(|| args.get("cmd"));
    if let Some(cmd) = cmd {
        let line = match cmd {
            Value::Array(a) => {
                let parts: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
                // ["bash","-lc","…"] は実際のコマンドだけを出す
                if parts.len() == 3 && (parts[1] == "-lc" || parts[1] == "-c") {
                    parts[2].to_string()
                } else {
                    parts.join(" ")
                }
            }
            Value::String(s) => s.clone(),
            _ => String::new(),
        };
        t.title = one_line(&line, 160);
        t.input = Some(clip(&line, MAX_TOOL_IO));
        t.name = if name == "tool" || name == "local_shell_call" {
            "shell".into()
        } else {
            name
        };
        return t;
    }
    if let Some(s) = args.as_str() {
        t.title = one_line(s, 120);
        t.input = Some(clip(s, MAX_TOOL_IO));
    } else {
        t.title = args
            .as_object()
            .and_then(|o| o.values().find_map(Value::as_str))
            .map(|s| one_line(s, 120))
            .unwrap_or_default();
        t.input = pretty(args);
    }
    t
}

fn codex_output(raw: &Value) -> (Option<String>, bool) {
    // 出力は文字列、またはJSON文字列（{"output": "...", "metadata": {"exit_code": n}}）
    let s = match raw {
        Value::String(s) => s.clone(),
        Value::Null => return (None, false),
        other => other.to_string(),
    };
    if let Ok(v) = serde_json::from_str::<Value>(&s)
        && let Some(o) = v.get("output").and_then(Value::as_str)
    {
        let code = v["metadata"]["exit_code"].as_i64().unwrap_or(0);
        return (Some(o.to_string()), code != 0);
    }
    (Some(s), false)
}

fn codex_patch_diff(patch: &str) -> (Option<String>, Vec<DiffLine>) {
    let mut path = None;
    let mut out = vec![];
    for line in patch.lines() {
        if let Some(p) = line
            .strip_prefix("*** Update File: ")
            .or_else(|| line.strip_prefix("*** Add File: "))
            .or_else(|| line.strip_prefix("*** Delete File: "))
        {
            if path.is_none() {
                path = Some(p.trim().to_string());
            } else {
                out.push(DiffLine {
                    tag: "@".into(),
                    text: p.trim().to_string(),
                    old_no: None,
                    new_no: None,
                });
            }
            continue;
        }
        if line.starts_with("***") {
            continue;
        }
        if line.starts_with("@@") {
            out.push(DiffLine {
                tag: "@".into(),
                text: line.to_string(),
                old_no: None,
                new_no: None,
            });
            continue;
        }
        let (tag, text) = match line.chars().next() {
            Some('+') => ("+", &line[1..]),
            Some('-') => ("-", &line[1..]),
            Some(' ') => (" ", &line[1..]),
            _ => (" ", line),
        };
        out.push(DiffLine {
            tag: tag.into(),
            text: text.to_string(),
            old_no: None,
            new_no: None,
        });
        if out.len() >= MAX_DIFF_LINES {
            break;
        }
    }
    (path, out)
}

/// Claude Code の structuredPatch（unified diff のハンク）を行に展開する
pub fn structured_patch(v: &Value) -> Option<Vec<DiffLine>> {
    let hunks = v.as_array()?;
    if hunks.is_empty() {
        return None;
    }
    let mut out = vec![];
    for h in hunks {
        let mut old_no = h.get("oldStart").and_then(Value::as_u64).unwrap_or(1) as u32;
        let mut new_no = h.get("newStart").and_then(Value::as_u64).unwrap_or(1) as u32;
        out.push(DiffLine {
            tag: "@".into(),
            text: format!(
                "@@ -{},{} +{},{} @@",
                old_no,
                h.get("oldLines").and_then(Value::as_u64).unwrap_or(0),
                new_no,
                h.get("newLines").and_then(Value::as_u64).unwrap_or(0)
            ),
            old_no: None,
            new_no: None,
        });
        for l in h
            .get("lines")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let l = l.as_str().unwrap_or("");
            let (tag, text) = match l.chars().next() {
                Some('+') => ("+", &l[1..]),
                Some('-') => ("-", &l[1..]),
                Some(' ') => (" ", &l[1..]),
                _ => (" ", l),
            };
            let (o, n) = match tag {
                "+" => {
                    new_no += 1;
                    (None, Some(new_no - 1))
                }
                "-" => {
                    old_no += 1;
                    (Some(old_no - 1), None)
                }
                _ => {
                    old_no += 1;
                    new_no += 1;
                    (Some(old_no - 1), Some(new_no - 1))
                }
            };
            out.push(DiffLine {
                tag: tag.into(),
                text: text.to_string(),
                old_no: o,
                new_no: n,
            });
            if out.len() >= MAX_DIFF_LINES {
                return Some(out);
            }
        }
    }
    Some(out)
}

fn replace_diff(old: &str, new: &str) -> Vec<DiffLine> {
    let mut out = vec![];
    for l in old.lines() {
        out.push(DiffLine {
            tag: "-".into(),
            text: l.to_string(),
            old_no: None,
            new_no: None,
        });
    }
    for l in new.lines() {
        out.push(DiffLine {
            tag: "+".into(),
            text: l.to_string(),
            old_no: None,
            new_no: None,
        });
    }
    out.truncate(MAX_DIFF_LINES);
    out
}

fn whole_file_diff(content: &str) -> Vec<DiffLine> {
    content
        .lines()
        .take(MAX_DIFF_LINES)
        .enumerate()
        .map(|(i, l)| DiffLine {
            tag: "+".into(),
            text: l.to_string(),
            old_no: None,
            new_no: Some(i as u32 + 1),
        })
        .collect()
}

fn count_diff(d: &[DiffLine]) -> (u32, u32) {
    d.iter().fold((0, 0), |(a, r), l| match l.tag.as_str() {
        "+" => (a + 1, r),
        "-" => (a, r + 1),
        _ => (a, r),
    })
}

/// Claude Code がプロジェクトごとのログを置くフォルダ名（英数字以外を - に置き換える）
pub fn claude_project_dir_name(cwd: &str) -> String {
    cwd.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interruption_is_recognized_in_either_language() {
        for w in [yoke_i18n::Lang::Ja, yoke_i18n::Lang::En] {
            let s = yoke_i18n::with_lang(w, interrupted_text);
            assert!(is_interrupted(s), "{s}");
        }
        assert!(!is_interrupted("API Error"));
    }
    use serde_json::json;

    #[test]
    fn claude_permission_mode_rows_are_tracked_without_adding_items() {
        let mut c = Conversation::new(Format::Claude);
        assert_eq!(c.permission_mode, None);
        let changed = feed(
            &mut c,
            json!({"type":"permission-mode","permissionMode":"plan","sessionId":"s"}),
        );
        assert!(!changed && c.items.is_empty());
        assert_eq!(c.permission_mode.as_deref(), Some("plan"));
        feed(
            &mut c,
            json!({"type":"permission-mode","permissionMode":"auto"}),
        );
        assert_eq!(c.permission_mode.as_deref(), Some("auto"));
        // 値のない行は前の値を消さない
        feed(&mut c, json!({"type":"permission-mode"}));
        assert_eq!(c.permission_mode.as_deref(), Some("auto"));
        assert_eq!(c.permission_mode_rows, 2);
        // 依頼の行のモードも使う（計画の承認のあとは、ここに初めて出る。DEC-20261202-plan-approval-in-chat）
        feed(
            &mut c,
            json!({"type":"user","permissionMode":"acceptEdits","uuid":"u1","message":{"role":"user","content":"next"}}),
        );
        assert_eq!(c.permission_mode.as_deref(), Some("acceptEdits"));
        assert_eq!((c.permission_mode_rows, c.items.len()), (3, 1));
        // サブエージェントの行は使わない
        feed(
            &mut c,
            json!({"type":"user","isSidechain":true,"permissionMode":"plan","message":{"role":"user","content":"x"}}),
        );
        assert_eq!(c.permission_mode.as_deref(), Some("acceptEdits"));
    }

    fn feed(c: &mut Conversation, v: Value) -> bool {
        c.feed_line(&v.to_string())
    }

    #[test]
    fn claude_text_tool_and_result_with_patch() {
        let mut c = Conversation::new(Format::Claude);
        assert!(feed(
            &mut c,
            json!({"type":"user","uuid":"u1","timestamp":"t","message":{"role":"user","content":"ログインを直して"}})
        ));
        feed(
            &mut c,
            json!({"type":"assistant","uuid":"a1","message":{"content":[{"type":"thinking","thinking":"調べる"}]}}),
        );
        feed(
            &mut c,
            json!({"type":"assistant","uuid":"a2","message":{"content":[{"type":"text","text":"## 方針\n修正します"}]}}),
        );
        feed(
            &mut c,
            json!({"type":"assistant","uuid":"a3","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Edit","input":{"file_path":"/r/src/a.ts","old_string":"x = 1","new_string":"x = 2"}}]}}),
        );
        let rev = c.rev;
        assert!(!c.items[3].tool.as_ref().unwrap().done);
        // 結果が届くと同じ項目に付け足す（項目は増えない）
        feed(
            &mut c,
            json!({"type":"user","uuid":"u2","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"ok"}]},
                   "toolUseResult":{"structuredPatch":[{"oldStart":3,"oldLines":1,"newStart":3,"newLines":1,"lines":["-x = 1","+x = 2"]}]}}),
        );
        assert!(c.rev > rev);
        assert_eq!(c.items.len(), 4);
        let kinds: Vec<ItemKind> = c.items.iter().map(|i| i.kind).collect();
        assert_eq!(
            kinds,
            vec![
                ItemKind::User,
                ItemKind::Thinking,
                ItemKind::Assistant,
                ItemKind::Tool
            ]
        );
        let t = c.items[3].tool.as_ref().unwrap();
        assert!(t.done);
        assert_eq!(t.title, "/r/src/a.ts");
        assert_eq!((t.additions, t.deletions), (1, 1));
        let d = t.diff.as_ref().unwrap();
        assert_eq!(d[0].tag, "@");
        assert_eq!(
            (d[1].tag.as_str(), d[1].old_no, d[1].new_no),
            ("-", Some(3), None)
        );
        assert_eq!(
            (d[2].tag.as_str(), d[2].old_no, d[2].new_no),
            ("+", None, Some(3))
        );
    }

    #[test]
    fn claude_agent_and_background_calls() {
        let mut c = Conversation::new(Format::Claude);
        feed(
            &mut c,
            json!({"type":"assistant","uuid":"a","message":{"content":[
                {"type":"tool_use","id":"t1","name":"Agent","input":{"description":"調査","prompt":"調べて","subagent_type":"Explore"}},
                {"type":"tool_use","id":"t2","name":"Agent","input":{"description":"裏","prompt":"p","run_in_background":true}},
                {"type":"tool_use","id":"t3","name":"Skill","input":{"skill":"review","args":"--fast"}}
            ]}}),
        );
        assert_eq!(c.agent_calls, 2);
        let t1 = c.items[0].tool.as_ref().unwrap();
        assert_eq!(
            t1.agent.as_ref().unwrap().agent_type.as_deref(),
            Some("Explore")
        );
        assert!(t1.background.is_none());
        assert!(c.items[1].tool.as_ref().unwrap().background.is_some());
        let sk = c.items[2].tool.as_ref().unwrap();
        assert_eq!(
            (sk.title.as_str(), sk.input.as_deref()),
            ("review", Some("--fast"))
        );
        // 前面の結果：所要時間・トークン・ツールの数
        feed(
            &mut c,
            json!({"type":"user","uuid":"r1","timestamp":"T1","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"報告"}]},
                "toolUseResult":{"status":"completed","agentId":"a1","agentType":"Explore","resolvedModel":"m1","totalDurationMs":1200,"totalTokens":5000,"totalToolUseCount":3}}),
        );
        let a = c.items[0].tool.as_ref().unwrap().agent.clone().unwrap();
        assert_eq!(a.agent_id.as_deref(), Some("a1"));
        assert_eq!(
            (a.duration_ms, a.total_tokens, a.tool_uses),
            (Some(1200), Some(5000), Some(3))
        );
        assert_eq!(c.items[0].tool.as_ref().unwrap().out_tokens, Some(2));
        // 裏：始めたという結果のあと、終わりの知らせ（キューの行と依頼の行の両方に出る）
        feed(
            &mut c,
            json!({"type":"user","uuid":"r2","message":{"content":[{"type":"tool_result","tool_use_id":"t2","content":"launched"}]},
                "toolUseResult":{"isAsync":true,"status":"async_launched","agentId":"a2"}}),
        );
        let bg = c.items[1]
            .tool
            .as_ref()
            .unwrap()
            .background
            .clone()
            .unwrap();
        assert_eq!(
            (bg.task_id.as_deref(), bg.status.as_deref()),
            (Some("a2"), None)
        );
        let note = "<task-notification>\n<task-id>a2</task-id>\n<tool-use-id>t2</tool-use-id>\n<status>completed</status>\n<summary>Agent \"裏\" finished</summary>\n</task-notification>";
        let n = c.items.len();
        feed(
            &mut c,
            json!({"type":"queue-operation","operation":"enqueue","timestamp":"T9","content":note}),
        );
        let rev = c.rev;
        feed(
            &mut c,
            json!({"type":"user","uuid":"n","timestamp":"T10","message":{"content":note}}),
        );
        // 同じ知らせで版は進まず、発言としても出さない
        assert_eq!((c.rev, c.items.len()), (rev, n));
        let bg = c.items[1]
            .tool
            .as_ref()
            .unwrap()
            .background
            .clone()
            .unwrap();
        assert_eq!(bg.status.as_deref(), Some("completed"));
        assert_eq!(bg.ended_ts.as_deref(), Some("T9"));
        assert_eq!(bg.summary.as_deref(), Some("Agent \"裏\" finished"));
    }

    #[test]
    fn claude_context_points_per_response() {
        let mut c = Conversation::new(Format::Claude);
        let usage = json!({"input_tokens":10,"cache_creation_input_tokens":90,"cache_read_input_tokens":900,"output_tokens":5});
        // 1つの応答が2行に分かれても、量は1回だけ記録し、最初の項目に付ける
        feed(
            &mut c,
            json!({"type":"assistant","uuid":"a1","timestamp":"T1","message":{"id":"m1","usage":usage,"content":[{"type":"thinking","thinking":"考え"}]}}),
        );
        feed(
            &mut c,
            json!({"type":"assistant","uuid":"a2","timestamp":"T1","message":{"id":"m1","usage":usage,"content":[{"type":"text","text":"答え"}]}}),
        );
        assert_eq!(c.ctx_points.len(), 1);
        assert_eq!(c.items[0].ctx, Some(1000));
        assert_eq!(c.items[1].ctx, None);
        // CLI が作った応答（usage が 0）は数えない
        feed(
            &mut c,
            json!({"type":"assistant","uuid":"a3","message":{"id":"m2","usage":{"input_tokens":0},"content":[{"type":"text","text":"x"}]}}),
        );
        assert_eq!(c.ctx_points.len(), 1);
        // 圧縮の境目は圧縮前の量で記録する
        feed(
            &mut c,
            json!({"type":"system","subtype":"compact_boundary","uuid":"s1","timestamp":"T2","compactMetadata":{"preTokens":150000}}),
        );
        assert_eq!(
            c.ctx_points.back().map(|p| (p.tokens, p.compact)),
            Some((150000, true))
        );
        assert_eq!(c.last_ctx(), Some(1000));
        assert!(c.items.last().unwrap().compact);
        // スラッシュコマンドの行は名前を持つ
        feed(
            &mut c,
            json!({"type":"user","uuid":"u1","message":{"content":"<command-name>/review</command-name><command-args>x</command-args>"}}),
        );
        assert_eq!(c.items.last().unwrap().cmd.as_deref(), Some("/review"));
        assert!(!c.items.last().unwrap().skill);
        feed(
            &mut c,
            json!({"type":"user","uuid":"u2","isMeta":true,"message":{"content":[{"type":"text","text":"Base directory for this skill: /x\n\n# Review"}]}}),
        );
        assert!(c.items.last().unwrap().skill);
    }

    #[test]
    fn sidechain_log_is_read_for_subagents() {
        let line = json!({"type":"assistant","isSidechain":true,"uuid":"a","message":{"content":[{"type":"text","text":"sub"}]}});
        let mut main = Conversation::new(Format::Claude);
        feed(&mut main, line.clone());
        assert!(main.items.is_empty());
        let mut sub = Conversation::new_sidechain(Format::Claude);
        feed(&mut sub, line);
        assert_eq!(sub.items.len(), 1);
        assert!(sub.fresh().sidechain);
    }

    #[test]
    fn codex_token_count_gives_context() {
        let mut c = Conversation::new(Format::Codex);
        feed(
            &mut c,
            json!({"type":"response_item","timestamp":"T","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"hi"}]}}),
        );
        feed(
            &mut c,
            json!({"type":"event_msg","timestamp":"T","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":20455,"cached_input_tokens":19456},"model_context_window":475000}}}),
        );
        assert_eq!(c.ctx_window, Some(475000));
        assert_eq!(c.last_ctx(), Some(20455));
        assert_eq!(c.items[0].ctx, Some(20455));
        // 同じ量の知らせは重ねない
        feed(
            &mut c,
            json!({"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":20455}}}}),
        );
        assert_eq!(c.ctx_points.len(), 1);
    }

    #[test]
    fn claude_skips_meta_sidechain_and_unknown_lines() {
        let mut c = Conversation::new(Format::Claude);
        assert!(!feed(
            &mut c,
            json!({"type":"user","isMeta":true,"message":{"content":"<system-reminder>x</system-reminder>"}})
        ));
        assert!(!feed(
            &mut c,
            json!({"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"sub"}]}})
        ));
        assert!(!feed(&mut c, json!({"type":"api-request","x":1})));
        assert!(!c.feed_line("not json"));
        assert!(c.items.is_empty());
    }

    #[test]
    fn claude_commands_and_interrupts_become_system_notes() {
        let mut c = Conversation::new(Format::Claude);
        feed(
            &mut c,
            json!({"type":"user","message":{"content":"<command-name>/model</command-name>\n<command-args>opus</command-args>"}}),
        );
        feed(
            &mut c,
            json!({"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}),
        );
        feed(
            &mut c,
            json!({"type":"system","subtype":"compact_boundary"}),
        );
        let texts: Vec<&str> = c.items.iter().map(|i| i.text.as_deref().unwrap()).collect();
        assert_eq!(
            texts,
            vec!["/model opus", "中断しました", "会話を圧縮しました"]
        );
        assert!(c.items.iter().all(|i| i.kind == ItemKind::System));
    }

    #[test]
    fn claude_bash_error_and_duplicate_tool_use() {
        let mut c = Conversation::new(Format::Claude);
        let tu = json!({"type":"assistant","uuid":"a1","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"npm test\n--watch=false"}}]}});
        feed(&mut c, tu.clone());
        // 同じtool_useの行が重複しても項目を増やさない
        assert!(!feed(&mut c, tu));
        feed(
            &mut c,
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":[{"type":"text","text":"FAIL"}]}]}}),
        );
        let t = c.items[0].tool.as_ref().unwrap();
        assert_eq!(t.title, "npm test…");
        assert_eq!(t.description, None, "description がない呼出は None");
        assert!(t.is_error && t.done);
        assert!(!t.rejected, "失敗は拒否ではない");
        assert_eq!(t.output.as_deref(), Some("FAIL"));
    }

    #[test]
    fn tool_action_describes_what_non_bash_tools_did() {
        let a = |n: &str, i: Value| {
            yoke_i18n::with_lang(yoke_i18n::Lang::Ja, || tool_action(n, &i, Some("/r")))
        };
        assert_eq!(
            a(
                "Read",
                json!({"file_path": "/r/src/a.ts", "offset": 10, "limit": 41})
            )
            .as_deref(),
            Some("src/a.ts を読む（10–50行）")
        );
        assert_eq!(
            a("Read", json!({"file_path": "/other/b.ts"})).as_deref(),
            Some("/other/b.ts を読む"),
            "作業フォルダの外はそのまま"
        );
        assert_eq!(
            a("Grep", json!({"pattern": "loadConfig", "path": "/r/src"})).as_deref(),
            Some("「loadConfig」を src で探す")
        );
        assert_eq!(
            a("Edit", json!({"file_path": "/r/x.rs"})).as_deref(),
            Some("x.rs を編集")
        );
        let en = yoke_i18n::with_lang(yoke_i18n::Lang::En, || {
            tool_action("Glob", &json!({"pattern": "**/*.ts"}), None)
        });
        assert_eq!(en.as_deref(), Some("Find files matching **/*.ts"));
        assert_eq!(
            a("Bash", json!({"command": "ls"})),
            None,
            "Bash は description を使う"
        );
        assert_eq!(a("Read", json!({})), None);
        assert_eq!(a("mcp__x__y", json!({})), None);
    }

    #[test]
    fn claude_bash_description_is_kept_for_the_headline() {
        let mut c = Conversation::new(Format::Claude);
        feed(
            &mut c,
            json!({"type":"assistant","uuid":"a1","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cd /r; git status","description":"Show working tree\nstatus"}}]}}),
        );
        let t = c.items[0].tool.as_ref().unwrap();
        assert_eq!(t.title, "cd /r; git status");
        assert_eq!(t.description.as_deref(), Some("Show working tree…"));
    }

    #[test]
    fn claude_rejected_tool_and_result_time() {
        let mut c = Conversation::new(Format::Claude);
        feed(
            &mut c,
            json!({"type":"assistant","uuid":"a1","timestamp":"2026-11-26T13:27:12.000Z","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"git push"}}]}}),
        );
        // 実CLIの承認画面で「No」を選んだときの記録（2.1.248の会話ログと同じ書き出し）
        feed(
            &mut c,
            json!({"type":"user","timestamp":"2026-11-26T13:27:20.000Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). STOP what you are doing and wait for the user to tell you how to proceed."}]}}),
        );
        let t = c.items[0].tool.as_ref().unwrap();
        assert!(t.done && t.is_error && t.rejected);
        assert_eq!(t.done_ts.as_deref(), Some("2026-11-26T13:27:20.000Z"));
    }

    #[test]
    fn codex_messages_tools_and_injected_context() {
        let mut c = Conversation::new(Format::Codex);
        feed(
            &mut c,
            json!({"type":"session_meta","payload":{"cwd":"/r"}}),
        );
        feed(
            &mut c,
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>cwd</environment_context>"}]}}),
        );
        feed(
            &mut c,
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"検索APIを追加"}]}}),
        );
        feed(
            &mut c,
            json!({"type":"response_item","payload":{"type":"reasoning","summary":[{"type":"summary_text","text":"**調査**"}]}}),
        );
        feed(
            &mut c,
            json!({"type":"response_item","payload":{"type":"function_call","name":"shell","call_id":"c1","arguments":"{\"command\":[\"bash\",\"-lc\",\"rg search\"]}"}}),
        );
        feed(
            &mut c,
            json!({"type":"response_item","payload":{"type":"function_call_output","call_id":"c1","output":"{\"output\":\"src/a.ts\",\"metadata\":{\"exit_code\":1}}"}}),
        );
        feed(
            &mut c,
            json!({"type":"response_item","payload":{"type":"custom_tool_call","name":"apply_patch","call_id":"c2","input":"*** Begin Patch\n*** Update File: src/a.ts\n@@\n-old\n+new\n*** End Patch"}}),
        );
        feed(
            &mut c,
            json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"完了しました"}]}}),
        );
        let kinds: Vec<ItemKind> = c.items.iter().map(|i| i.kind).collect();
        assert_eq!(
            kinds,
            vec![
                ItemKind::User,
                ItemKind::Thinking,
                ItemKind::Tool,
                ItemKind::Tool,
                ItemKind::Assistant
            ]
        );
        let sh = c.items[2].tool.as_ref().unwrap();
        assert_eq!(
            (
                sh.title.as_str(),
                sh.output.as_deref(),
                sh.is_error,
                sh.done
            ),
            ("rg search", Some("src/a.ts"), true, true)
        );
        let p = c.items[3].tool.as_ref().unwrap();
        assert_eq!(
            (p.title.as_str(), p.additions, p.deletions),
            ("src/a.ts", 1, 1)
        );
    }

    #[test]
    fn clip_keeps_utf8_boundaries() {
        assert_eq!(clip("あいう", 5), "あいう");
        assert_eq!(clip("あいうえお", 2), "あい\n…（3文字を省略）");
    }

    #[test]
    fn project_dir_name_matches_claude() {
        assert_eq!(
            claude_project_dir_name("/Users/a/dev/yoke"),
            "-Users-a-dev-yoke"
        );
        assert_eq!(
            claude_project_dir_name("/Users/a/my app.v2"),
            "-Users-a-my-app-v2"
        );
    }

    #[test]
    fn user_images_are_attached_and_stored_for_display() {
        let mut c = Conversation::new(Format::Claude);
        feed(
            &mut c,
            json!({"type":"user","uuid":"u1","message":{"content":[
                {"type":"text","text":"[Image #1] この画面の不具合"},
                {"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw0KGgo="}},
                {"type":"image","source":{"type":"base64","media_type":"image/svg+xml","data":"PHN2Zz4="}}
            ]}}),
        );
        assert_eq!(c.items.len(), 1);
        let it = &c.items[0];
        assert_eq!(it.kind, ItemKind::User);
        assert_eq!(it.text.as_deref(), Some("[Image #1] この画面の不具合"));
        assert_eq!(it.images.len(), 2);
        assert!(it.images[0].stored);
        assert!(!it.images[1].stored, "SVGは表示しない");
        assert_eq!(c.image(&it.id, 0), Some(("image/png", "iVBORw0KGgo=")));
        assert_eq!(c.image(&it.id, 1), None);
        // 画像だけのメッセージ
        feed(
            &mut c,
            json!({"type":"user","uuid":"u2","message":{"content":[
                {"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":"/9j/"}}
            ]}}),
        );
        assert_eq!(c.items[1].id, "u2-img");
        assert_eq!(c.items[1].text, None);
        assert_eq!(c.image("u2-img", 0), Some(("image/jpeg", "/9j/")));
        // ツールの結果の画像はユーザーの画像にしない
        feed(
            &mut c,
            json!({"type":"user","uuid":"u3","message":{"content":[{"type":"tool_result","tool_use_id":"x","content":[
                {"type":"image","source":{"type":"base64","media_type":"image/png","data":"AA=="}}]}]}}),
        );
        assert_eq!(c.items.len(), 2);
        let v = serde_json::to_value(&c.items[0]).unwrap();
        assert_eq!(v["images"][0]["mediaType"], "image/png");
        assert!(
            v["images"][0].get("data").is_none(),
            "一覧には本体を入れない"
        );
        assert!(serde_json::to_value(&c.items[1]).unwrap()["tool"].is_null());
    }

    #[test]
    fn codex_input_images_and_store_limit() {
        let mut c = Conversation::new(Format::Codex);
        feed(
            &mut c,
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[
                {"type":"input_text","text":"何色？"},
                {"type":"input_image","image_url":"data:image/png;base64,AAAA"},
                {"type":"input_image","image_url":"https://example.com/x.png"}
            ]}}),
        );
        assert_eq!(c.items.len(), 1);
        let it = &c.items[0];
        assert_eq!(it.text.as_deref(), Some("何色？"));
        assert_eq!(it.images.len(), 2);
        assert!(it.images[0].stored && !it.images[1].stored);
        assert_eq!(c.image(&it.id, 0), Some(("image/png", "AAAA")));
        // 上限を超えたら古い画像から捨て、項目も表示できない印にする
        let big = "A".repeat(MAX_IMAGE_ONE);
        for _ in 0..3 {
            feed(
                &mut c,
                json!({"type":"response_item","payload":{"type":"message","role":"user","content":[
                    {"type":"input_image","image_url": format!("data:image/png;base64,{big}")}]}}),
            );
        }
        assert!(!c.items[0].images[0].stored);
        assert_eq!(c.image(&c.items[0].id, 0), None);
        assert!(!c.items[1].images[0].stored);
        assert!(c.items[3].images[0].stored);
        assert!(c.image_chars <= MAX_IMAGE_STORE);
    }
}
