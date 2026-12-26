//! チャットのブックマーク（DEC-20261218-chat-bookmarks）。発言（ユーザーの発言・AIの返答）に印を付け、会話の中とタスクの画面から辿る。
//! 会話（yoke のセッション）と会話ログの項目 ID で持つので、再開した run でも同じ発言を指す。
//! 要約は付けた時点の発言の先頭を写す（会話ログが消えても一覧に出す）。会話ログ自体は書き換えない。

use super::{Core, query_json};
use crate::adapters::transcript::ItemKind;
use crate::error::{AppError, Result};
use crate::util::{new_id, now_str};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use yoke_i18n::tr;

/// 一覧に写す要約の長さ（文字）
pub const EXCERPT_MAX: usize = 120;

/// 発言の要約：空でない最初の行（Markdown の見出し・引用の記号は省く）を EXCERPT_MAX 文字まで
pub fn excerpt(text: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '>']).trim())
        .find(|l| !l.is_empty() && !l.starts_with("```"))
        .unwrap_or("");
    let mut out: String = line.chars().take(EXCERPT_MAX).collect();
    if line.chars().count() > EXCERPT_MAX {
        out.push('…');
    }
    out
}

const COLS: &str = "b.id, b.session_id, b.item_id, b.role, b.excerpt, b.item_ts, b.created_at,
    s.task_id, s.title AS session_title, t.title AS task_title, t.project_id,
    (SELECT r.id FROM runs r WHERE r.session_id=s.id ORDER BY r.started_at DESC LIMIT 1) AS run_id";

impl Core {
    fn session_of_run(&self, run_id: &str) -> Result<String> {
        self.db
            .with(|c| {
                Ok(
                    c.query_row("SELECT session_id FROM runs WHERE id=?1", [run_id], |r| {
                        r.get::<_, String>(0)
                    })
                    .optional()?,
                )
            })?
            .ok_or_else(|| {
                AppError::not_found(tr!("セッションが見つかりません", "Session not found"))
            })
    }

    /// 一覧。filter は runId（その会話）・sessionId・taskId のどれか。会話の中の順（発言の時刻）に並べる
    pub fn bookmark_list(&self, filter: &Value) -> Result<Vec<Value>> {
        let session = match filter.get("runId").and_then(Value::as_str) {
            Some(run) => Some(self.session_of_run(run)?),
            None => filter
                .get("sessionId")
                .and_then(Value::as_str)
                .map(str::to_string),
        };
        let task = filter.get("taskId").and_then(Value::as_str);
        if session.is_none() && task.is_none() {
            return Err(AppError::validation(tr!(
                "runId・sessionId・taskId のどれかを指定してください",
                "Specify runId, sessionId or taskId"
            )));
        }
        self.db.with(|c| {
            query_json(
                c,
                &format!(
                    "SELECT {COLS} FROM chat_bookmarks b JOIN sessions s ON s.id=b.session_id JOIN tasks t ON t.id=s.task_id
                     WHERE (?1 IS NULL OR b.session_id=?1) AND (?2 IS NULL OR s.task_id=?2)
                     ORDER BY s.created_at, COALESCE(b.item_ts, b.created_at), b.created_at"
                ),
                params![session, task],
            )
        })
    }

    /// 発言に印を付ける（同じ発言なら付いているものを返す）。発言は今の会話ログから読む
    pub fn bookmark_add(&self, run_id: &str, item_id: &str) -> Result<Value> {
        let session = self.session_of_run(run_id)?;
        let (role, text, ts) = {
            let mut all = self.conversations.lock();
            let cache = self
                .refresh_conversation(&mut all, run_id)?
                .ok_or_else(|| {
                    AppError::unsupported(tr!(
                        "会話ログが読めないため、ブックマークできません",
                        "Can't bookmark because the conversation log is unavailable"
                    ))
                })?;
            let it = cache
                .conv
                .items
                .iter()
                .find(|i| i.id == item_id)
                .ok_or_else(|| {
                    AppError::not_found(tr!(
                        "発言が見つかりません。チャットを読み直してください",
                        "Message not found. Reload the chat"
                    ))
                })?;
            let role = match it.kind {
                ItemKind::User => "user",
                ItemKind::Assistant => "assistant",
                _ => {
                    return Err(AppError::validation(tr!(
                        "ユーザーの発言か返答を選んでください",
                        "Choose a user message or an assistant reply"
                    )));
                }
            };
            (role, it.text.clone().unwrap_or_default(), it.ts.clone())
        };
        let id = new_id("bkm");
        self.db.with(|c| {
            c.execute(
                "INSERT INTO chat_bookmarks(id, session_id, item_id, role, excerpt, item_ts, created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(session_id, item_id) DO NOTHING",
                params![id, session, item_id, role, excerpt(&text), ts, now_str()],
            )?;
            Ok(())
        })?;
        self.emit("bookmark", Some(&session));
        let row = self.db.with(|c| {
            query_json(
                c,
                &format!("SELECT {COLS} FROM chat_bookmarks b JOIN sessions s ON s.id=b.session_id JOIN tasks t ON t.id=s.task_id WHERE b.session_id=?1 AND b.item_id=?2"),
                params![session, item_id],
            )
        })?;
        row.into_iter().next().ok_or_else(|| {
            AppError::not_found(tr!("ブックマークが見つかりません", "Bookmark not found"))
        })
    }

    /// 印を外す
    pub fn bookmark_remove(&self, id: &str) -> Result<Value> {
        let session: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "DELETE FROM chat_bookmarks WHERE id=?1 RETURNING session_id",
                [id],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        let Some(session) = session else {
            return Err(AppError::not_found(tr!(
                "ブックマークが見つかりません",
                "Bookmark not found"
            )));
        };
        self.emit("bookmark", Some(&session));
        Ok(json!({ "id": id, "sessionId": session }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpt_takes_the_first_meaningful_line() {
        assert_eq!(excerpt("\n## 設計の方針\n本文"), "設計の方針");
        assert_eq!(excerpt("```ts\ncode\n```\nあと"), "code");
        let long = "あ".repeat(EXCERPT_MAX + 5);
        assert_eq!(excerpt(&long).chars().count(), EXCERPT_MAX + 1);
        assert_eq!(excerpt(""), "");
    }
}
