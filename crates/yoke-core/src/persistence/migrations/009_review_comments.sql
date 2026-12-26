-- yoke schema v9. レビューの指摘（DEC-20261130-review-findings）。
-- root はリポジトリの場所（worktreeごとに別）、path はそこからの相対パス、line は登録したときの変更後の行、
-- anchor はその行の文字（行がずれたときに探すため）。status は人が決める（エージェントは変えない）。
CREATE TABLE review_comments (
  id TEXT PRIMARY KEY,
  root TEXT NOT NULL,
  path TEXT NOT NULL,
  line INTEGER CHECK (line IS NULL OR line >= 1),
  end_line INTEGER CHECK (end_line IS NULL OR end_line >= line),
  anchor TEXT,
  level TEXT NOT NULL CHECK (level IN ('must', 'should', 'ask', 'nits', 'good')),
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'done', 'wontfix')),
  author TEXT,
  run_id TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  decided_at TEXT,
  UNIQUE (root, path, title)
);
