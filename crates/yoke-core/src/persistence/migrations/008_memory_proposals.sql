-- yoke schema v8. 変更案の種類に memory（覚えておくこと。DEC-20261129-memory-proposals）を足す。CHECK の変更のため表を作り直す。
CREATE TABLE proposals_v8 (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('work', 'launch', 'memory')),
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
INSERT INTO proposals_v8(id, kind, status, caller_kind, caller_run_id, title, payload_json, preview_json, result_json, message, revision, created_at, decided_at)
  SELECT id, kind, status, caller_kind, caller_run_id, title, payload_json, preview_json, result_json, message, revision, created_at, decided_at FROM proposals ORDER BY rowid;
DROP TABLE proposals;
ALTER TABLE proposals_v8 RENAME TO proposals;
CREATE INDEX proposals_status ON proposals(status, created_at);
