-- yoke schema v22. チャットのブックマーク（DEC-20261218-chat-bookmarks）。
-- 発言（ユーザーの発言・AIの返答）に付ける印。会話（yoke のセッション）と会話ログの項目 ID で持つので、
-- 再開（同じセッションの別の run）でも同じ発言を指す。要約は付けた時点の発言の先頭（会話ログが消えても一覧に出す）。
CREATE TABLE chat_bookmarks (
  id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  item_id TEXT NOT NULL,
  role TEXT NOT NULL CHECK(role IN ('user','assistant')),
  excerpt TEXT NOT NULL DEFAULT '',
  item_ts TEXT,
  created_at TEXT NOT NULL,
  UNIQUE(session_id, item_id)
);
CREATE INDEX idx_chat_bookmarks_session ON chat_bookmarks(session_id);
