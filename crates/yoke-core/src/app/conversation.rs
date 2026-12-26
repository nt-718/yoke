//! 会話表示（DEC-20261126-chat-view）：CLIが保存する会話ログを探して読み、正規化した項目を返す。入力はPTYへ送る。
//! CLIは今までどおりPTYで動かし（承認・/コマンド・resumeはCLI本来の画面）、ここは表示と入力の補助だけを担う。
//! 会話ログはDBへ保存しない。ファイルの追記分だけを読み、run単位でメモリに保持する。

use super::{Core, Mode};
use crate::adapters::transcript::{self, Conversation, Format};
use crate::adapters::{claude, codex};
use crate::error::{AppError, Result};
use crate::util::display_path;
use serde_json::{Value, json};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use yoke_i18n::{tr, trf};

/// 表示側へ返す項目数の上限（古い項目は省略数だけを返す）
const MAX_ITEMS: usize = 400;
/// 1回に読む追記分の上限（大きなログでも1回の応答を重くしない）
const MAX_READ: u64 = 16 * 1024 * 1024;
/// 表示側へ返すコンテキストの量の点の上限（グラフ用）
const CTX_POINTS_OUT: usize = 160;
/// 見つからないときに探し直す間隔
const RELOCATE_EVERY: Duration = Duration::from_secs(3);

/// どの程度確かにログを特定できたか
#[derive(Clone, Copy, PartialEq, Eq)]
enum Located {
    /// CLIのセッションIDで特定した
    Exact,
    /// 作業フォルダと開始時刻から推定した
    Estimated,
    /// デモ用の架空の会話
    Demo,
}

impl Located {
    fn as_str(self) -> &'static str {
        match self {
            Located::Exact => "exact",
            Located::Estimated => "estimated",
            Located::Demo => "demo",
        }
    }
}

pub(crate) struct ConvCache {
    pub(crate) path: Option<PathBuf>,
    pub(crate) compressed: bool,
    located: Located,
    offset: u64,
    pending: Vec<u8>,
    mtime: Option<SystemTime>,
    pub(crate) conv: Conversation,
    last_locate: Option<Instant>,
    reason: String,
    /// 大きなログの初回は末尾から読み、古い部分を省いた
    head_skipped: bool,
    /// サブエージェントの会話ログ（DEC-20261210-show-subagents-and-background）
    pub(crate) agents: super::subagents::SubAgents,
}

impl ConvCache {
    /// 活動履歴用：会話ログを読めたか、特定の確かさ、読めないときの理由、会話。
    pub(crate) fn view(&self) -> (bool, &'static str, &str, &Conversation) {
        (
            self.located == Located::Demo || self.path.is_some(),
            self.located.as_str(),
            &self.reason,
            &self.conv,
        )
    }
}

struct RunRef {
    adapter: String,
    cwd: String,
    started_at: String,
    native_session_id: Option<String>,
}

impl Core {
    /// 選んだ発言までのテキストを読み、別セッションの起動前に編集する下書きを返す。
    /// ツールの結果は後の行で過去の項目へ付くため、分岐では発言だけを使う。
    pub fn session_fork_draft(&self, run_id: &str, item_id: &str) -> Result<Value> {
        use crate::adapters::transcript::ItemKind;
        use crate::domain::conversation_fork::{self, Message};
        let row = self
            .session_list(&json!({ "runId": run_id }))?
            .into_iter()
            .next()
            .ok_or_else(|| {
                AppError::not_found(tr!("セッションが見つかりません", "Session not found"))
            })?;
        let (draft, images, older_skipped, located) = {
            let mut all = self.conversations.lock();
            let cache = self
                .refresh_conversation(&mut all, run_id)?
                .filter(|c| c.path.is_some() || c.located == Located::Demo)
                .ok_or_else(|| {
                    AppError::unsupported(tr!(
                        "会話ログが読めないため分岐できません",
                        "Can't branch because the conversation log is unavailable"
                    ))
                })?;
            let at = cache
                .conv
                .items
                .iter()
                .position(|i| i.id == item_id)
                .ok_or_else(|| {
                    AppError::not_found(tr!(
                        "分岐する発言が見つかりません。チャットを読み直してください",
                        "Branch message not found. Reload the chat"
                    ))
                })?;
            if !matches!(
                cache.conv.items[at].kind,
                ItemKind::User | ItemKind::Assistant
            ) {
                return Err(AppError::validation(tr!(
                    "ユーザーの発言か返答を選んでください",
                    "Choose a user message or an assistant reply"
                )));
            }
            let prefix = &cache.conv.items[..=at];
            let messages: Vec<_> = prefix
                .iter()
                .filter(|i| matches!(i.kind, ItemKind::User | ItemKind::Assistant))
                .map(|i| Message {
                    from_user: i.kind == ItemKind::User,
                    text: i.text.as_deref().unwrap_or(""),
                })
                .collect();
            (
                conversation_fork::draft(&messages),
                prefix.iter().map(|i| i.images.len()).sum::<usize>(),
                cache.head_skipped,
                cache.located.as_str(),
            )
        };
        let profile_id = row["agentId"]
            .as_str()
            .filter(|id| self.load_profile(id).is_ok());
        let workspace = self.workspace_of_session(row["sessionId"].as_str().unwrap_or(""))?;
        Ok(json!({
            "runId": run_id, "itemId": item_id, "taskId": row["taskId"], "adapter": row["adapter"],
            "profileId": profile_id, "sessionName": tr!("分岐", "Branch"), "workspace": workspace, "cwd": row["cwd"],
            "text": draft.text, "omittedMessages": draft.omitted_messages,
            "truncatedMessages": draft.truncated_messages, "imagesOmitted": images,
            "olderSkipped": older_skipped, "located": located,
        }))
    }

    fn conversation_run(&self, run_id: &str) -> Result<RunRef> {
        self.db.with(|c| {
            c.query_row(
                "SELECT r.adapter, r.cwd, r.started_at, s.native_session_id FROM runs r JOIN sessions s ON s.id=r.session_id WHERE r.id=?1",
                [run_id],
                |r| {
                    Ok(RunRef {
                        adapter: r.get(0)?,
                        cwd: r.get(1)?,
                        started_at: r.get(2)?,
                        native_session_id: r.get(3)?,
                    })
                },
            )
            .map_err(|_| AppError::not_found(tr!("セッションが見つかりません", "Session not found")))
        })
    }

    /// Claude Code の今の権限モード（会話ログの最後の `permission-mode` 行・依頼の行）と、モードを読んだ行の数。ログがなければNone
    pub(crate) fn transcript_permission_mode(&self, run_id: &str) -> Option<(Option<String>, u64)> {
        let mut all = self.conversations.lock();
        let Ok(Some(cache)) = self.refresh_conversation(&mut all, run_id) else {
            return None;
        };
        Some((
            cache.conv.permission_mode.clone(),
            cache.conv.permission_mode_rows,
        ))
    }

    /// 次の指示の候補の材料：会話の末尾のユーザー／アシスタントの発言（古い順）。ツール・思考は含めない
    pub(crate) fn recent_dialogue(
        &self,
        run_id: &str,
        n: usize,
    ) -> Vec<crate::adapters::suggest::Turn> {
        use crate::adapters::transcript::ItemKind;
        let mut all = self.conversations.lock();
        let Ok(Some(cache)) = self.refresh_conversation(&mut all, run_id) else {
            return vec![];
        };
        let mut out: Vec<_> = cache
            .conv
            .items
            .iter()
            .rev()
            .filter_map(|i| {
                let from_user = match i.kind {
                    ItemKind::User => true,
                    ItemKind::Assistant => false,
                    _ => return None,
                };
                let text = i.text.as_deref()?.trim();
                (!text.is_empty()).then(|| crate::adapters::suggest::Turn {
                    from_user,
                    text: text.to_string(),
                })
            })
            .take(n)
            .collect();
        out.reverse();
        out
    }

    /// いまの動き（DEC-20261202-live-activity-in-overview）：稼働中のrunごとに、今していること（実行中のツール・考え中）と会話ログの版を返す。
    /// 版はチャットの表示が、追記に合わせてすぐ読み直すために使う。会話ログに対応しないCLIは含めない。
    pub fn session_now(&self) -> Result<Value> {
        use crate::domain::types::ActivityState;
        let rows: Vec<(String, String)> = self.db.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT id, activity_state FROM runs WHERE process_state IN ('starting','running','stopping')",
            )?;
            let v = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let mut out = serde_json::Map::new();
        let mut all = self.conversations.lock();
        for (run_id, activity) in rows {
            let Ok(Some(cache)) = self.refresh_conversation(&mut all, &run_id) else {
                continue;
            };
            let (ok, _, _, conv) = cache.view();
            if !ok {
                out.insert(run_id, json!({ "rev": null, "step": null }));
                continue;
            }
            let activity = ActivityState::parse(&activity).unwrap_or(ActivityState::Unknown);
            let step = super::subagents::step_of(conv, activity);
            let rev = conv.rev;
            // 動いているサブエージェント・裏の作業（DEC-20261210-show-subagents-and-background）。応答が終わっても裏で動き続けるものを出す
            self.refresh_subagents(cache, &run_id);
            let (agents, background) = cache.agents.views(&cache.conv, true);
            let running = |v: Vec<Value>| -> Vec<Value> {
                v.into_iter().filter(|a| a["state"] == "running").collect()
            };
            out.insert(
                run_id,
                json!({ "rev": rev, "step": step, "agents": running(agents), "background": running(background) }),
            );
        }
        Ok(Value::Object(out))
    }

    /// 会話の項目を返す。known_rev が今の版と同じなら項目を省く（表示側の再描画を減らす）。
    pub fn conversation_read(&self, run_id: &str, known_rev: Option<u64>) -> Result<Value> {
        let mut all = self.conversations.lock();
        let Some(cache) = self.refresh_conversation(&mut all, run_id)? else {
            return Ok(
                json!({ "available": false, "reason": tr!("このCLIの会話ログには対応していません", "Conversation logs of this CLI aren't supported") }),
            );
        };
        let available = cache.located == Located::Demo || cache.path.is_some();
        let mut out = json!({
            "available": available,
            "rev": cache.conv.rev,
            "located": cache.located.as_str(),
            "file": cache.path.as_deref().map(display_path),
            "olderSkipped": cache.head_skipped,
        });
        if !available {
            out["reason"] = json!(cache.reason);
            return Ok(out);
        }
        if known_rev == Some(cache.conv.rev) {
            out["unchanged"] = json!(true);
            return Ok(out);
        }
        let items = &cache.conv.items;
        let skip = items.len().saturating_sub(MAX_ITEMS);
        out["omitted"] = json!(skip);
        out["items"] = serde_json::to_value(&items[skip..]).unwrap_or(Value::Null);
        // 応答ごとのコンテキストの量（DEC-20261210-context-size-breakdown。グラフ用に間引く）と窓の大きさ（Codex）
        let pts = &cache.conv.ctx_points;
        let keep: Vec<bool> = pts.iter().map(|p| p.compact).collect();
        let thin: Vec<_> = crate::domain::context_estimate::thin_indices(&keep, CTX_POINTS_OUT)
            .into_iter()
            .filter_map(|i| pts.get(i))
            .collect();
        out["ctxPoints"] = serde_json::to_value(thin).unwrap_or(Value::Null);
        out["ctxWindow"] = json!(cache.conv.ctx_window);
        Ok(out)
    }

    /// 会話ログを探して追記分を読み、runのキャッシュを最新にする。会話ログに対応しないCLIならNone。
    /// 活動履歴（DEC-20261126-activity-history-per-request）も同じキャッシュを使う。
    pub(crate) fn refresh_conversation<'a>(
        &self,
        all: &'a mut std::collections::HashMap<String, ConvCache>,
        run_id: &str,
    ) -> Result<Option<&'a mut ConvCache>> {
        let run = self.conversation_run(run_id)?;
        let format = match run.adapter.as_str() {
            "claude_code" => Format::Claude,
            "codex" => Format::Codex,
            _ => return Ok(None),
        };
        let cache = all.entry(run_id.to_string()).or_insert_with(|| ConvCache {
            path: None,
            compressed: false,
            located: Located::Estimated,
            offset: 0,
            pending: vec![],
            mtime: None,
            conv: Conversation::new(format),
            last_locate: None,
            reason: String::new(),
            head_skipped: false,
            agents: Default::default(),
        });

        if self.mode == Mode::Demo {
            if cache.conv.items.is_empty() {
                feed_all(
                    &mut cache.conv,
                    demo_conversation(run_id, format).as_bytes(),
                );
                cache.located = Located::Demo;
            }
        } else {
            // まだ見つかっていない、または推定で見つけたものはCLIのセッションIDが分かった時点で探し直す
            let relocate = cache.path.is_none()
                || (cache.located == Located::Estimated && run.native_session_id.is_some());
            if relocate
                && cache
                    .last_locate
                    .is_none_or(|t| t.elapsed() >= RELOCATE_EVERY)
            {
                cache.last_locate = Some(Instant::now());
                let found = match format {
                    Format::Claude => locate_claude(&run),
                    Format::Codex => locate_codex(&run),
                };
                match found {
                    Some((path, located)) if cache.path.as_ref() != Some(&path) => {
                        cache.compressed = path.extension().is_some_and(|e| e == "zst");
                        cache.path = Some(path);
                        cache.located = located;
                        cache.offset = 0;
                        cache.pending.clear();
                        cache.mtime = None;
                        cache.head_skipped = false;
                        cache.conv = Conversation::new(format);
                        cache.agents = Default::default();
                    }
                    Some((_, located)) => cache.located = located,
                    None => {
                        cache.reason = match format {
                            Format::Claude => tr!(
                                "会話ログがまだ見つかりません（最初の入力のあとに作られます）",
                                "No conversation log yet (created after the first input)"
                            )
                            .into(),
                            Format::Codex => {
                                tr!("会話ログがまだ見つかりません", "No conversation log yet")
                                    .into()
                            }
                        }
                    }
                }
            }
            if let Some(path) = cache.path.clone()
                && let Err(e) = read_new(cache, &path)
            {
                cache.reason = trf!(
                    "会話ログを読めませんでした: {e}",
                    "Couldn't read the conversation log: {e}"
                );
            }
        }
        Ok(Some(cache))
    }

    /// 入力欄から送る：貼り付けとして送り、少し待ってからEnterを送る（CLIの入力欄と同じ扱い）。
    /// 会話に添付された画像の本体（DEC-20261128-chat-image-input）。表示できる形式（PNG・JPEG・GIF・WebP）で、メモリに残っているものだけ。
    pub fn conversation_image(&self, run_id: &str, item_id: &str, index: u32) -> Result<Value> {
        let all = self.conversations.lock();
        let (mime, data) = all
            .get(run_id)
            .and_then(|c| c.conv.image(item_id, index))
            .ok_or_else(|| {
                AppError::not_found(tr!(
                    "この画像は表示できません（大きすぎる・古い画像は表示しません）",
                    "This image can't be shown (large or old images aren't)"
                ))
            })?;
        Ok(json!({ "mediaType": mime, "data": data }))
    }

    pub fn session_send_prompt(&self, run_id: &str, text: &str) -> Result<Value> {
        self.session_send_prompt_with(run_id, text, &[])
    }

    /// 画像の添付つき（DEC-20261128-chat-image-input）：画像のパスを1枚ずつ貼り付け（CLIが `[Image #N]` に変える）、本文を貼り付けてEnter。
    pub fn session_send_prompt_with(
        &self,
        run_id: &str,
        text: &str,
        attachments: &[String],
    ) -> Result<Value> {
        self.suggestion_clear(run_id);
        let text = super::sessions::paste_safe_text(text);
        if text.is_empty() && attachments.is_empty() {
            return Err(AppError::validation(tr!(
                "送信する内容がありません",
                "Nothing to send"
            )));
        }
        if text.chars().count() > 100_000 {
            return Err(AppError::validation(tr!(
                "長すぎます（10万文字まで）",
                "Too long (up to 100,000 characters)"
            )));
        }
        if !attachments.is_empty() && crate::domain::slash_command::split_command(&text).is_some() {
            return Err(AppError::validation(tr!(
                "スラッシュコマンドと添付は一緒に送れません（添付の後ろではコマンドになりません）",
                "A slash command and attachments can't be sent together (it isn't a command after an attachment)"
            )));
        }
        if !self.supervisor.is_live(run_id) {
            return Err(AppError::conflict(tr!(
                "このセッションは稼働していません",
                "This session isn't running"
            )));
        }
        self.ensure_not_waiting_for_answer(run_id)?;
        // 1つでも使えない添付があれば、何も送らない
        let (images, files) = self.attachment_parts(run_id, attachments)?;
        for (path, size) in &images {
            self.send_text_to_run(run_id, path)?;
            // CLIが画像を読み込む間を待つ（小さな画像は0.15秒で取り込まれることを確認。大きいものは長めに）
            let mb = size / (1024 * 1024);
            std::thread::sleep(Duration::from_millis((300 + mb * 100).min(3000)));
        }
        // ファイル（DEC-20261205-chat-file-attachments）は本文の前に `@"<パス>"` で指名する（Claude Code が送信時に読む）
        let text_part = match (files.is_empty(), text.is_empty()) {
            (true, _) => text.clone(),
            (false, true) => files.join(" "),
            (false, false) => format!("{} {text}", files.join(" ")),
        };
        if !text_part.is_empty() {
            let body = if images.is_empty() {
                text_part
            } else {
                format!(" {text_part}")
            };
            self.send_text_to_run(run_id, &body)?;
        }
        std::thread::sleep(Duration::from_millis(40));
        // 貼り付けている間に承認の画面が開いたら、Enterを送らない
        self.ensure_not_waiting_for_answer(run_id)?;
        self.session_input(run_id, b"\r")?;
        self.execution_answered(run_id);
        // 端末の中に画面を開く組み込みのコマンド（/help・/model など）は、チャットからは見えないので切り替えてもらう（DEC-20261128-chat-slash-commands）
        let terminal_command = self.slash_needs_terminal(run_id, &text);
        Ok(json!({
            "sent": true,
            "images": images.len(),
            "files": files.len(),
            "openTerminal": terminal_command.is_some(),
            "command": terminal_command
        }))
    }
}

/// 分析で読む会話ログの上限（展開した後の大きさ。DEC-20261212-context-trend-analysis）
pub(crate) const ANALYSIS_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// 会話ログの全文（分析用。DEC-20261212-context-trend-analysis）
pub(crate) enum TranscriptText {
    Text(Format, String),
    /// 読めない・大きすぎる（理由）
    Unavailable(String),
    /// このCLIの会話ログには対応していない
    Unsupported,
}

impl Core {
    /// 会話ログの全文を読む（デモはデモの会話）。圧縮されたもの（.zst）は展開する。大きすぎるものは読まない
    pub(crate) fn transcript_text(&self, run_id: &str) -> Result<TranscriptText> {
        let (format, path, compressed, demo, reason) = {
            let mut all = self.conversations.lock();
            let Some(cache) = self.refresh_conversation(&mut all, run_id)? else {
                return Ok(TranscriptText::Unsupported);
            };
            (
                cache.conv.format,
                cache.path.clone(),
                cache.compressed,
                cache.located == Located::Demo,
                cache.reason.clone(),
            )
        };
        if demo {
            return Ok(TranscriptText::Text(
                format,
                demo_conversation(run_id, format).to_string(),
            ));
        }
        let Some(path) = path else {
            return Ok(TranscriptText::Unavailable(reason));
        };
        let too_big = || {
            TranscriptText::Unavailable(
                tr!(
                    "会話ログが大きすぎるため分析しません（64MB まで）",
                    "The conversation log is too large to analyze (64 MB max)"
                )
                .into(),
            )
        };
        let read = || -> std::io::Result<Option<Vec<u8>>> {
            let f = File::open(&path)?;
            let mut buf = vec![];
            if compressed {
                let dec =
                    ruzstd::decoding::StreamingDecoder::new(f).map_err(std::io::Error::other)?;
                dec.take(ANALYSIS_MAX_BYTES + 1).read_to_end(&mut buf)?;
            } else {
                f.take(ANALYSIS_MAX_BYTES + 1).read_to_end(&mut buf)?;
            }
            Ok((buf.len() as u64 <= ANALYSIS_MAX_BYTES).then_some(buf))
        };
        match read() {
            Ok(Some(buf)) => Ok(TranscriptText::Text(
                format,
                String::from_utf8_lossy(&buf).into_owned(),
            )),
            Ok(None) => Ok(too_big()),
            Err(e) => Ok(TranscriptText::Unavailable(e.to_string())),
        }
    }
}

pub(crate) fn feed_all(conv: &mut Conversation, bytes: &[u8]) {
    for line in bytes.split(|b| *b == b'\n') {
        conv.feed_line(&String::from_utf8_lossy(line));
    }
}

/// 追記分だけを読む。圧縮済み（.zst）は書き換わったときだけ全体を読み直す。
fn read_new(cache: &mut ConvCache, path: &Path) -> std::io::Result<()> {
    let meta = std::fs::metadata(path)?;
    let mtime = meta.modified().ok();
    if cache.compressed {
        if cache.mtime.is_some() && cache.mtime == mtime {
            return Ok(());
        }
        let mut decoder = ruzstd::decoding::StreamingDecoder::new(File::open(path)?)
            .map_err(std::io::Error::other)?;
        let mut buf = vec![];
        decoder.read_to_end(&mut buf)?;
        cache.conv = Conversation::new(cache.conv.format);
        feed_all(&mut cache.conv, &buf);
        cache.mtime = mtime;
        return Ok(());
    }
    read_appended(
        path,
        meta.len(),
        &mut cache.offset,
        &mut cache.pending,
        &mut cache.conv,
        &mut cache.head_skipped,
    )?;
    cache.mtime = mtime;
    Ok(())
}

/// 追記された行を読む（圧縮していない会話ログ。サブエージェントの会話ログにも使う）。
/// 切り詰められていたら最初から読み直す。大きなログの初回は末尾から読み、古い部分を省く。
pub(crate) fn read_appended(
    path: &Path,
    len: u64,
    offset: &mut u64,
    pending: &mut Vec<u8>,
    conv: &mut Conversation,
    head_skipped: &mut bool,
) -> std::io::Result<()> {
    if len < *offset {
        // 作り直された（切り詰められた）場合は最初から
        *offset = 0;
        pending.clear();
        *conv = conv.fresh();
    }
    if len == *offset {
        return Ok(());
    }
    let mut f = File::open(path)?;
    if *offset == 0 && len > MAX_READ {
        // 大きなログの初回は末尾から読む（最近の会話をすぐ出す）。途中の行は捨てる
        *offset = len - MAX_READ;
        *head_skipped = true;
        f.seek(SeekFrom::Start(*offset))?;
        let mut skip = vec![];
        BufReader::new((&mut f).take(1024 * 1024)).read_until(b'\n', &mut skip)?;
        *offset += skip.len() as u64;
    }
    f.seek(SeekFrom::Start(*offset))?;
    let mut buf = vec![];
    f.take(MAX_READ).read_to_end(&mut buf)?;
    *offset += buf.len() as u64;
    pending.extend_from_slice(&buf);
    // 最後の改行までを処理し、書きかけの行は次回へ残す
    if let Some(last_nl) = pending.iter().rposition(|b| *b == b'\n') {
        let complete: Vec<u8> = pending.drain(..=last_nl).collect();
        feed_all(conv, &complete);
    }
    Ok(())
}

fn started(run: &RunRef) -> Option<SystemTime> {
    chrono::DateTime::parse_from_rfc3339(&run.started_at)
        .ok()
        .map(SystemTime::from)
}

/// Claude Code：セッションIDが分かれば `projects/*/<id>.jsonl`、分からなければ作業フォルダのログのうち起動後に書かれた最新のもの（推定）。
fn locate_claude(run: &RunRef) -> Option<(PathBuf, Located)> {
    let root = claude::config_dir().join("projects");
    let dir = root.join(transcript::claude_project_dir_name(&run.cwd));
    if let Some(id) = run
        .native_session_id
        .as_deref()
        .filter(|s| !s.is_empty() && !s.contains('/'))
    {
        let name = format!("{id}.jsonl");
        let direct = dir.join(&name);
        if direct.is_file() {
            return Some((direct, Located::Exact));
        }
        for entry in std::fs::read_dir(&root).ok()?.flatten() {
            let p = entry.path().join(&name);
            if p.is_file() {
                return Some((p, Located::Exact));
            }
        }
    }
    let since = started(run)? - Duration::from_secs(5);
    newest_jsonl_since(&dir, since).map(|p| (p, Located::Estimated))
}

fn newest_jsonl_since(dir: &Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let m = e.metadata().ok()?.modified().ok()?;
            (p.extension().is_some_and(|x| x == "jsonl") && m >= since).then_some((m, p))
        })
        .max_by_key(|(m, _)| *m)
        .map(|(_, p)| p)
}

/// Codex：起動日（前後1日）の `sessions/YYYY/MM/DD/rollout-*.jsonl(.zst)` のうち、作業フォルダが同じで起動時刻に最も近いもの（推定）。
/// セッションIDが分かればファイル名で特定する。
fn locate_codex(run: &RunRef) -> Option<(PathBuf, Located)> {
    let root = codex::codex_home().join("sessions");
    let start = chrono::DateTime::parse_from_rfc3339(&run.started_at)
        .ok()?
        .with_timezone(&chrono::Local);
    let mut best: Option<(i64, PathBuf)> = None;
    for day in [-1i64, 0, 1] {
        let d = start + chrono::Duration::days(day);
        let dir = root
            .join(d.format("%Y").to_string())
            .join(d.format("%m").to_string())
            .join(d.format("%d").to_string());
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.starts_with("rollout-")
                || !(name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
            {
                continue;
            }
            if let Some(id) = run.native_session_id.as_deref().filter(|s| !s.is_empty())
                && name.contains(id)
            {
                return Some((p, Located::Exact));
            }
            let Some((cwd, ts)) = codex_meta(&p) else {
                continue;
            };
            if !same_dir(&cwd, &run.cwd) {
                continue;
            }
            let Ok(t) = chrono::DateTime::parse_from_rfc3339(&ts) else {
                continue;
            };
            let diff = (t.timestamp() - start.timestamp()).abs();
            // 起動の前後10分以内に始まったものだけを候補にする
            if diff <= 600 && best.as_ref().is_none_or(|(b, _)| diff < *b) {
                best = Some((diff, p));
            }
        }
    }
    best.map(|(_, p)| (p, Located::Estimated))
}

/// rollout の1行目（session_meta）から作業フォルダと開始時刻を読む
fn codex_meta(p: &Path) -> Option<(String, String)> {
    let file = File::open(p).ok()?;
    let mut first = String::new();
    if p.extension().is_some_and(|e| e == "zst") {
        let dec = ruzstd::decoding::StreamingDecoder::new(file).ok()?;
        BufReader::new(dec.take(256 * 1024))
            .read_line(&mut first)
            .ok()?;
    } else {
        BufReader::new(file.take(256 * 1024))
            .read_line(&mut first)
            .ok()?;
    }
    let v: Value = serde_json::from_str(&first).ok()?;
    let p = &v["payload"];
    let cwd = p.get("cwd").and_then(Value::as_str)?.to_string();
    let ts = p
        .get("timestamp")
        .or_else(|| v.get("timestamp"))
        .and_then(Value::as_str)?
        .to_string();
    Some((cwd, ts))
}

fn same_dir(a: &str, b: &str) -> bool {
    let canon = |s: &str| std::fs::canonicalize(s).unwrap_or_else(|_| PathBuf::from(s));
    a == b || canon(a) == canon(b)
}

/// デモ用の架空の会話（実際のログと同じ形式で書いたものをパーサーに通す）
fn demo_conversation(run_id: &str, format: Format) -> &'static str {
    let en = yoke_i18n::lang() == yoke_i18n::Lang::En;
    match (format, run_id, en) {
        (Format::Codex, _, false) => include_str!("demo_conversations/codex_search_api.jsonl"),
        (Format::Codex, _, true) => include_str!("demo_conversations/codex_search_api.en.jsonl"),
        (_, "run-demo-3", false) => include_str!("demo_conversations/claude_add_tests.jsonl"),
        (_, "run-demo-3", true) => include_str!("demo_conversations/claude_add_tests.en.jsonl"),
        (_, _, false) => include_str!("demo_conversations/claude_login_fix.jsonl"),
        (_, _, true) => include_str!("demo_conversations/claude_login_fix.en.jsonl"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_conversations_parse() {
        for (f, run) in [
            (Format::Claude, "run-example-1"),
            (Format::Claude, "run-demo-3"),
            (Format::Codex, "run-demo-2"),
        ] {
            let read = |l| {
                let mut c = Conversation::new(f);
                feed_all(
                    &mut c,
                    yoke_i18n::with_lang(l, || demo_conversation(run, f)).as_bytes(),
                );
                c
            };
            let c = read(yoke_i18n::Lang::Ja);
            assert!(c.items.len() >= 4, "{run}: {}", c.items.len());
            assert!(c.items.iter().any(|i| i.tool.is_some()));
            // 英語版は、同じ流れで文だけが違う
            let en = read(yoke_i18n::Lang::En);
            assert_eq!(c.items.len(), en.items.len(), "{run}");
        }
    }

    /// 実機の会話ログで読込時間と項目数を確かめる（手元でだけ実行：YOKE_SAMPLE_CLAUDE / YOKE_SAMPLE_CODEX にパス）
    #[test]
    #[ignore]
    fn real_logs_sample() {
        for (var, format) in [
            ("YOKE_SAMPLE_CLAUDE", Format::Claude),
            ("YOKE_SAMPLE_CODEX", Format::Codex),
        ] {
            let Ok(p) = std::env::var(var) else { continue };
            let path = PathBuf::from(&p);
            let mut cache = ConvCache {
                path: Some(path.clone()),
                compressed: p.ends_with(".zst"),
                located: Located::Exact,
                offset: 0,
                pending: vec![],
                mtime: None,
                conv: Conversation::new(format),
                last_locate: None,
                reason: String::new(),
                head_skipped: false,
                agents: Default::default(),
            };
            let t = Instant::now();
            read_new(&mut cache, &path).unwrap();
            let mut kinds = std::collections::BTreeMap::new();
            for i in &cache.conv.items {
                *kinds.entry(format!("{:?}", i.kind)).or_insert(0) += 1;
            }
            let undone = cache
                .conv
                .items
                .iter()
                .filter(|i| i.tool.as_ref().is_some_and(|t| !t.done))
                .count();
            eprintln!(
                "{var}: {} items in {:?} {:?} tools_without_result={undone}",
                cache.conv.items.len(),
                t.elapsed(),
                kinds
            );
        }
    }

    #[test]
    fn incremental_read_keeps_partial_lines() {
        let dir = std::env::temp_dir().join(format!("yoke-conv-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.jsonl");
        let line1 = r#"{"type":"user","uuid":"u1","message":{"content":"one"}}"#;
        let line2 = r#"{"type":"assistant","uuid":"a1","message":{"content":[{"type":"text","text":"two"}]}}"#;
        std::fs::write(&path, format!("{line1}\n{}", &line2[..20])).unwrap();
        let mut cache = ConvCache {
            path: Some(path.clone()),
            compressed: false,
            located: Located::Exact,
            offset: 0,
            pending: vec![],
            mtime: None,
            conv: Conversation::new(Format::Claude),
            last_locate: None,
            reason: String::new(),
            head_skipped: false,
            agents: Default::default(),
        };
        read_new(&mut cache, &path).unwrap();
        assert_eq!(cache.conv.items.len(), 1);
        // 書きかけの行は、残りが追記されてから読む
        std::fs::write(&path, format!("{line1}\n{line2}\n")).unwrap();
        read_new(&mut cache, &path).unwrap();
        assert_eq!(cache.conv.items.len(), 2);
        assert_eq!(cache.conv.items[1].text.as_deref(), Some("two"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
