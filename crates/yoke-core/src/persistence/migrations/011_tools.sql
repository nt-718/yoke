-- yoke schema v11. ツール（AIが使うスクリプト・OpenAPI。DEC-20261202-tools-and-library）。
-- 原本は元の場所のファイル。ここには名前・用途・呼び方と、ファイルの場所だけを置く（中身は保存しない）。
CREATE TABLE tools (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('script','openapi','other')),
  purpose TEXT NOT NULL DEFAULT '',
  usage TEXT NOT NULL DEFAULT '',
  source_path TEXT NOT NULL,
  revision INTEGER NOT NULL CHECK(revision >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  archived_at TEXT
);
CREATE UNIQUE INDEX tools_live_path ON tools(source_path) WHERE archived_at IS NULL;
