-- yoke schema v12. 本線で試す（DEC-20261203-try-on-main-clone）。作業フォルダの状態を本線のクローンへ一時的に持ち込み、
-- 元のブランチへ戻すための記録。本線のクローン1つにつき1件。
CREATE TABLE main_tests (
  main_path TEXT PRIMARY KEY,
  source_path TEXT NOT NULL,
  source_target TEXT NOT NULL,
  source_repo TEXT,
  source_branch TEXT,
  return_branch TEXT,
  return_commit TEXT NOT NULL,
  snapshot_commit TEXT NOT NULL,
  started_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
