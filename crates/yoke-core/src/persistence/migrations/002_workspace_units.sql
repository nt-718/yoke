-- yoke schema v2. テーマ（複数リポジトリの作業単位）。DEC-20261126-themes。
-- <テーマの作成先>/<slug>/ に、各リポジトリのgit worktreeと config/（TASK.md・theme.json・ルール）をまとめる。
-- 構成は ai-secretary の `secretary theme` と同じ（theme.jsonの互換を保つ）。

CREATE TABLE workspace_units (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id),
  slug TEXT NOT NULL,
  canonical_path TEXT NOT NULL,
  -- created: yokeが作成 / imported: 既存のテーマフォルダ（secretary等で作成）を読み込んだ
  origin TEXT NOT NULL CHECK(origin IN ('created','imported')),
  archived_path TEXT,
  removed_at TEXT,
  created_at TEXT NOT NULL
);
CREATE UNIQUE INDEX workspace_units_live_path ON workspace_units(canonical_path) WHERE removed_at IS NULL;
CREATE INDEX workspace_units_project ON workspace_units(project_id);

-- テーマに属するworktree。clone_pathは本線のクローン（NULLならプロジェクトのgit_root）。
ALTER TABLE worktrees ADD COLUMN unit_id TEXT REFERENCES workspace_units(id);
ALTER TABLE worktrees ADD COLUMN clone_path TEXT;
-- テーマ内のフォルダ名（リポジトリ名）
ALTER TABLE worktrees ADD COLUMN folder TEXT;
-- existing（手元のブランチ）/ remote（originから取得）/ new（新規作成）/ detached（コミットを読むだけ）
ALTER TABLE worktrees ADD COLUMN checkout_mode TEXT CHECK(checkout_mode IS NULL OR checkout_mode IN ('existing','remote','new','detached'));
CREATE INDEX worktrees_unit ON worktrees(unit_id);

ALTER TABLE runs ADD COLUMN unit_id TEXT REFERENCES workspace_units(id);
