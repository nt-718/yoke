-- yoke schema v7. アシスタント（docs/16-assistant-plan.md、DEC-20261128-assistant-and-proposals）。
-- projects.kind：assistant はアシスタントの run を置く内部プロジェクト（一覧・エクスプローラーには出さない）。
-- proposals：AI（yoke-cli）が作った変更案。反映・却下は画面で人が行う。

ALTER TABLE projects ADD COLUMN kind TEXT NOT NULL DEFAULT 'normal' CHECK (kind IN ('normal', 'assistant'));

CREATE TABLE proposals (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('work', 'launch')),
  status TEXT NOT NULL CHECK (status IN ('pending', 'applied', 'rejected', 'handed_off', 'failed', 'expired')),
  caller_kind TEXT NOT NULL CHECK (caller_kind IN ('human', 'run')),
  caller_run_id TEXT,
  title TEXT NOT NULL,
  payload_json TEXT NOT NULL CHECK (json_valid(payload_json)),
  preview_json TEXT NOT NULL CHECK (json_valid(preview_json)),
  result_json TEXT CHECK (result_json IS NULL OR json_valid(result_json)),
  message TEXT,
  revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
  created_at TEXT NOT NULL,
  decided_at TEXT
);
CREATE INDEX proposals_status ON proposals(status, created_at);
