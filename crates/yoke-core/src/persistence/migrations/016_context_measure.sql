-- yoke schema v16. 文脈の実測と見積もり（DEC-20261205-context-estimate-and-measure）
-- 起動して最初に測れた量・最大の量（status line の current_usage。トークン）と圧縮の回数（SessionStart の compact）
ALTER TABLE runs ADD COLUMN ctx_first_tokens INTEGER CHECK(ctx_first_tokens IS NULL OR ctx_first_tokens >= 0);
ALTER TABLE runs ADD COLUMN ctx_peak_tokens INTEGER CHECK(ctx_peak_tokens IS NULL OR ctx_peak_tokens >= 0);
ALTER TABLE runs ADD COLUMN ctx_compactions INTEGER NOT NULL DEFAULT 0 CHECK(ctx_compactions >= 0);
-- 起動前の見積もり（数えられた分の合計と件数）。実測と並べるため
ALTER TABLE runs ADD COLUMN ctx_estimate_json TEXT CHECK(ctx_estimate_json IS NULL OR json_valid(ctx_estimate_json));
-- 実際に読み込まれた指示ファイル（InstructionsLoaded フック）
CREATE TABLE run_instruction_loads (
  run_id TEXT NOT NULL REFERENCES runs(id),
  path TEXT NOT NULL,
  memory_type TEXT,
  load_reason TEXT,
  chars INTEGER CHECK(chars IS NULL OR chars >= 0),
  observed_at TEXT NOT NULL,
  PRIMARY KEY(run_id, path)
);
