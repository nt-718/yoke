-- yoke schema v1. database/001_reference.sql を出発点に、実装で必要な列・表を追加した。
-- 差分の理由は docs/adr/ の判断記録を参照。

CREATE TABLE projects (
  id TEXT PRIMARY KEY,
  canonical_path TEXT NOT NULL UNIQUE,
  git_root TEXT,
  display_name TEXT NOT NULL,
  timezone TEXT NOT NULL DEFAULT 'Asia/Tokyo',
  tags_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(tags_json)),
  default_adapter TEXT CHECK(default_adapter IS NULL OR default_adapter IN ('claude_code','codex')),
  default_profile_id TEXT,
  revision INTEGER NOT NULL DEFAULT 1 CHECK(revision >= 1),
  unregistered_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE tasks (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id),
  title TEXT NOT NULL,
  objective TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL CHECK(status IN ('open','ready','in_progress','resolved','pending','closed')),
  pending_reason TEXT,
  artifact_links_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(artifact_links_json)),
  revision INTEGER NOT NULL DEFAULT 1 CHECK(revision >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX tasks_project ON tasks(project_id, status);

CREATE TABLE accounts (
  id TEXT PRIMARY KEY,
  adapter TEXT NOT NULL CHECK(adapter IN ('claude_code','codex')),
  opaque_subject TEXT NOT NULL,
  display_name TEXT NOT NULL,
  auth_kind TEXT,
  plan_label TEXT,
  updated_at TEXT,
  UNIQUE(adapter, opaque_subject)
);

CREATE TABLE profiles (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  revision INTEGER NOT NULL CHECK(revision >= 1),
  config_json TEXT NOT NULL CHECK(json_valid(config_json)),
  archived_at TEXT,
  updated_at TEXT NOT NULL
);
CREATE TABLE profile_revisions (
  profile_id TEXT NOT NULL REFERENCES profiles(id),
  revision INTEGER NOT NULL,
  name TEXT NOT NULL,
  config_json TEXT NOT NULL CHECK(json_valid(config_json)),
  created_at TEXT NOT NULL,
  PRIMARY KEY(profile_id, revision)
);

CREATE TABLE registered_executables (
  id TEXT PRIMARY KEY,
  adapter TEXT NOT NULL CHECK(adapter IN ('claude_code','codex')),
  path TEXT NOT NULL,
  origin TEXT NOT NULL CHECK(origin IN ('detected','manual')),
  version TEXT,
  capabilities_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(capabilities_json)),
  known_flags_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(known_flags_json)),
  probe_error TEXT,
  selected INTEGER NOT NULL DEFAULT 0 CHECK(selected IN (0,1)),
  probed_at TEXT,
  UNIQUE(adapter, path)
);

CREATE TABLE sessions (
  id TEXT PRIMARY KEY,
  task_id TEXT NOT NULL REFERENCES tasks(id),
  adapter TEXT NOT NULL CHECK(adapter IN ('claude_code','codex')),
  account_id TEXT REFERENCES accounts(id),
  native_session_id TEXT,
  profile_snapshot_json TEXT NOT NULL CHECK(json_valid(profile_snapshot_json)),
  title TEXT,
  created_at TEXT NOT NULL,
  archived_at TEXT
);
CREATE INDEX sessions_task ON sessions(task_id);

CREATE TABLE worktrees (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id),
  canonical_path TEXT NOT NULL UNIQUE,
  branch TEXT NOT NULL,
  base_ref TEXT,
  base_commit TEXT,
  managed INTEGER NOT NULL CHECK(managed IN (0,1)),
  removed_at TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE runs (
  id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES sessions(id),
  worktree_id TEXT REFERENCES worktrees(id),
  launch_request_id TEXT UNIQUE,
  adapter TEXT NOT NULL CHECK(adapter IN ('claude_code','codex')),
  executable_path TEXT NOT NULL,
  argv_public_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(argv_public_json)),
  pid INTEGER,
  process_group_id INTEGER,
  process_identity_json TEXT CHECK(process_identity_json IS NULL OR json_valid(process_identity_json)),
  cwd TEXT NOT NULL,
  base_ref TEXT,
  base_commit TEXT,
  process_state TEXT NOT NULL CHECK(process_state IN ('starting','running','stopping','exited','failed','lost')),
  activity_state TEXT NOT NULL DEFAULT 'unknown' CHECK(activity_state IN ('unknown','working','awaiting_approval','awaiting_input','response_finished')),
  activity_reason TEXT,
  activity_source TEXT,
  activity_updated_at TEXT,
  activity_json TEXT CHECK(activity_json IS NULL OR json_valid(activity_json)),
  stop_requested INTEGER NOT NULL DEFAULT 0 CHECK(stop_requested IN (0,1)),
  started_at TEXT NOT NULL,
  ended_at TEXT,
  exit_code INTEGER,
  exit_signal TEXT,
  failure_message TEXT,
  model_label TEXT,
  capability_snapshot_json TEXT NOT NULL CHECK(json_valid(capability_snapshot_json)),
  integration_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(integration_json))
);
CREATE INDEX runs_session ON runs(session_id);
CREATE INDEX runs_state ON runs(process_state);

-- 最新ゲージ（context率、CLI報告の推定費用snapshot等）。usageカウンタへ加算しない。
CREATE TABLE run_gauges (
  run_id TEXT NOT NULL REFERENCES runs(id),
  kind TEXT NOT NULL,
  value_json TEXT NOT NULL CHECK(json_valid(value_json)),
  source TEXT NOT NULL,
  observed_at TEXT NOT NULL,
  PRIMARY KEY(run_id, kind)
);

CREATE TABLE attention_requests (
  id TEXT PRIMARY KEY,
  run_id TEXT NOT NULL REFERENCES runs(id),
  native_request_id TEXT,
  kind TEXT NOT NULL CHECK(kind IN ('approval','input','error','review')),
  state TEXT NOT NULL CHECK(state IN ('open','resolved','dismissed','stale')),
  summary TEXT NOT NULL,
  turn_id TEXT,
  weak INTEGER NOT NULL DEFAULT 0 CHECK(weak IN (0,1)),
  created_at TEXT NOT NULL,
  resolved_at TEXT,
  dismissed_at TEXT,
  UNIQUE(run_id, native_request_id)
);
CREATE INDEX attention_open ON attention_requests(state, created_at);

CREATE TABLE observations (
  event_id TEXT PRIMARY KEY,
  source_key TEXT NOT NULL,
  dedup_key TEXT NOT NULL,
  schema_version INTEGER NOT NULL,
  event_type TEXT NOT NULL,
  scope_kind TEXT NOT NULL CHECK(scope_kind IN ('run','session','account','project','task','personal')),
  scope_id TEXT NOT NULL,
  project_id TEXT REFERENCES projects(id),
  task_id TEXT REFERENCES tasks(id),
  run_id TEXT REFERENCES runs(id),
  observed_at TEXT NOT NULL,
  received_at TEXT NOT NULL,
  quality TEXT NOT NULL CHECK(quality IN ('reported','derived','estimated','unknown')),
  normalized_json TEXT NOT NULL CHECK(json_valid(normalized_json)),
  UNIQUE(source_key, dedup_key),
  CHECK(scope_kind <> 'account' OR (project_id IS NULL AND task_id IS NULL AND run_id IS NULL)),
  CHECK(scope_kind <> 'run' OR (run_id IS NOT NULL AND scope_id = run_id))
);
CREATE INDEX observations_scope_time ON observations(scope_kind, scope_id, observed_at);
CREATE INDEX observations_received ON observations(received_at);

-- 未知のschemaVersion/検証失敗のイベント。既存データを書き換えず診断表示する。
CREATE TABLE quarantined_events (
  id TEXT PRIMARY KEY,
  reason TEXT NOT NULL,
  channel TEXT,
  run_id TEXT,
  raw_excerpt TEXT NOT NULL,
  received_at TEXT NOT NULL
);

-- 軽量receipt。raw観測の保持期間後も残し、再送を拒否する。
CREATE TABLE ingest_receipts (
  source_key TEXT NOT NULL,
  dedup_key TEXT NOT NULL,
  first_event_id TEXT NOT NULL,
  observed_at TEXT NOT NULL,
  received_at TEXT NOT NULL,
  PRIMARY KEY(source_key, dedup_key)
);
-- receipt整理後に古い観測を再取り込みしないためのsource別watermark。
CREATE TABLE replay_watermarks (
  source_key TEXT PRIMARY KEY,
  observed_before TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE usage_series (
  id TEXT PRIMARY KEY,
  scope_kind TEXT NOT NULL CHECK(scope_kind IN ('run','session','account')),
  scope_id TEXT NOT NULL,
  project_id TEXT,
  task_id TEXT,
  run_id TEXT,
  adapter TEXT NOT NULL,
  source_channel TEXT NOT NULL,
  metric TEXT NOT NULL,
  unit TEXT NOT NULL CHECK(unit IN ('tokens','USD')),
  model TEXT,
  source_key TEXT NOT NULL,
  epoch TEXT NOT NULL,
  dimensions_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(dimensions_json)),
  series_key TEXT NOT NULL UNIQUE,
  coverage TEXT NOT NULL CHECK(coverage IN ('complete_for_run','since_attach','native_period','unknown')),
  last_sequence INTEGER,
  last_observed_at TEXT,
  last_cumulative REAL CHECK(last_cumulative IS NULL OR last_cumulative >= 0),
  held_discontinuity REAL,
  discontinuity_count INTEGER NOT NULL DEFAULT 0,
  local_total REAL NOT NULL DEFAULT 0 CHECK(local_total >= 0)
);
CREATE INDEX usage_series_scope ON usage_series(scope_kind, scope_id);
CREATE INDEX usage_series_project ON usage_series(project_id);

CREATE TABLE usage_samples (
  id TEXT PRIMARY KEY,
  observation_id TEXT UNIQUE REFERENCES observations(event_id) ON DELETE SET NULL,
  series_id TEXT NOT NULL REFERENCES usage_series(id),
  mode TEXT NOT NULL CHECK(mode IN ('counter_delta','counter_cumulative','bucket_snapshot')),
  decision TEXT NOT NULL,
  reported_value REAL CHECK(reported_value IS NULL OR reported_value >= 0),
  applied_delta REAL CHECK(applied_delta IS NULL OR applied_delta >= 0),
  period_start TEXT,
  period_end TEXT,
  observed_at TEXT NOT NULL,
  CHECK(mode <> 'bucket_snapshot' OR (period_start IS NOT NULL AND period_end IS NOT NULL AND period_end > period_start))
);
CREATE INDEX usage_samples_series_time ON usage_samples(series_id, observed_at);

CREATE TABLE usage_buckets (
  series_id TEXT NOT NULL REFERENCES usage_series(id),
  period_start TEXT NOT NULL,
  period_end TEXT NOT NULL,
  value REAL NOT NULL CHECK(value >= 0),
  source_observed_at TEXT NOT NULL,
  PRIMARY KEY(series_id, period_start, period_end),
  CHECK(period_end > period_start)
);

-- 日別投影（設定タイムゾーンで計算）。rawを削除しても残る。
CREATE TABLE daily_rollups (
  series_id TEXT NOT NULL REFERENCES usage_series(id),
  timezone TEXT NOT NULL,
  day TEXT NOT NULL,
  value REAL NOT NULL CHECK(value >= 0),
  sample_count INTEGER NOT NULL DEFAULT 0,
  boundary_spans INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(series_id, timezone, day)
);
CREATE INDEX daily_rollups_day ON daily_rollups(timezone, day);

CREATE TABLE account_quotas (
  account_id TEXT NOT NULL REFERENCES accounts(id),
  window_id TEXT NOT NULL,
  used_percentage REAL CHECK(used_percentage IS NULL OR (used_percentage >= 0 AND used_percentage <= 100)),
  window_duration_mins INTEGER,
  resets_at TEXT,
  observed_at TEXT NOT NULL,
  source TEXT NOT NULL,
  PRIMARY KEY(account_id, window_id)
);
CREATE TABLE quota_snapshots (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id TEXT NOT NULL REFERENCES accounts(id),
  window_id TEXT NOT NULL,
  used_percentage REAL,
  resets_at TEXT,
  observed_at TEXT NOT NULL,
  source TEXT NOT NULL
);
CREATE TABLE quota_notifications (
  account_id TEXT NOT NULL,
  window_id TEXT NOT NULL,
  state_json TEXT NOT NULL CHECK(json_valid(state_json)),
  PRIMARY KEY(account_id, window_id)
);

CREATE TABLE knowledge_items (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('memory','rule','native_auto_memory')),
  title TEXT NOT NULL,
  scope_kind TEXT NOT NULL CHECK(scope_kind IN ('personal','project','task')),
  scope_id TEXT,
  source_kind TEXT NOT NULL CHECK(source_kind IN ('managed','native_reference')),
  source_path TEXT NOT NULL,
  source_reference TEXT,
  adapter_hint TEXT,
  read_only INTEGER NOT NULL DEFAULT 0 CHECK(read_only IN (0,1)),
  verification_status TEXT NOT NULL CHECK(verification_status IN ('draft','confirmed','needs_review')),
  tags_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(tags_json)),
  content_hash TEXT NOT NULL,
  file_mtime TEXT,
  external_change TEXT,
  revision INTEGER NOT NULL CHECK(revision >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  archived_at TEXT,
  CHECK((scope_kind = 'personal' AND scope_id IS NULL) OR (scope_kind <> 'personal' AND scope_id IS NOT NULL))
);
CREATE TABLE knowledge_revisions (
  item_id TEXT NOT NULL REFERENCES knowledge_items(id),
  revision INTEGER NOT NULL,
  title TEXT NOT NULL,
  body TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  note TEXT,
  created_at TEXT NOT NULL,
  PRIMARY KEY(item_id, revision)
);

CREATE TABLE skill_sources (
  id TEXT PRIMARY KEY,
  adapter TEXT CHECK(adapter IS NULL OR adapter IN ('claude_code','codex')),
  label TEXT NOT NULL,
  canonical_directory TEXT NOT NULL UNIQUE,
  source_kind TEXT NOT NULL CHECK(source_kind IN ('managed','native_reference','vendor')),
  read_only INTEGER NOT NULL CHECK(read_only IN (0,1)),
  created_at TEXT NOT NULL
);

CREATE TABLE skills (
  id TEXT PRIMARY KEY,
  source_id TEXT REFERENCES skill_sources(id),
  name TEXT NOT NULL,
  description TEXT NOT NULL,
  source_kind TEXT NOT NULL CHECK(source_kind IN ('managed','native_reference','vendor')),
  canonical_directory TEXT NOT NULL UNIQUE,
  revision INTEGER NOT NULL CHECK(revision >= 1),
  content_hash TEXT NOT NULL,
  compatibility_json TEXT NOT NULL CHECK(json_valid(compatibility_json)),
  check_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(check_json)),
  tags_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(tags_json)),
  read_only INTEGER NOT NULL CHECK(read_only IN (0,1)),
  external_change TEXT,
  archived_at TEXT,
  updated_at TEXT NOT NULL
);
CREATE TABLE skill_revisions (
  skill_id TEXT NOT NULL REFERENCES skills(id),
  revision INTEGER NOT NULL,
  bundle_root TEXT NOT NULL,
  manifest_json TEXT NOT NULL CHECK(json_valid(manifest_json)),
  note TEXT,
  created_at TEXT NOT NULL,
  PRIMARY KEY(skill_id, revision)
);

CREATE TABLE deployments (
  id TEXT PRIMARY KEY,
  artifact_kind TEXT NOT NULL CHECK(artifact_kind IN ('knowledge','skill')),
  artifact_id TEXT NOT NULL,
  artifact_revision INTEGER NOT NULL,
  adapter TEXT NOT NULL CHECK(adapter IN ('claude_code','codex')),
  method TEXT NOT NULL,
  target_path TEXT,
  target_scope_json TEXT NOT NULL CHECK(json_valid(target_scope_json)),
  state TEXT NOT NULL CHECK(state IN ('draft','prepared','deployed','read_confirmed','outdated','conflict','unsupported')),
  expected_hash TEXT,
  result_hash TEXT,
  manifest_json TEXT CHECK(manifest_json IS NULL OR json_valid(manifest_json)),
  evidence_json TEXT CHECK(evidence_json IS NULL OR json_valid(evidence_json)),
  run_id TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX deployments_artifact ON deployments(artifact_kind, artifact_id);

-- 計画（plan→apply）。期限・hash付き。applyで対象が変わっていればCONFLICT。
CREATE TABLE plans (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  plan_json TEXT NOT NULL CHECK(json_valid(plan_json)),
  plan_hash TEXT NOT NULL,
  expires_at TEXT NOT NULL,
  consumed_at TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE skill_invocations (
  id TEXT PRIMARY KEY,
  run_id TEXT NOT NULL REFERENCES runs(id),
  skill_id TEXT REFERENCES skills(id),
  skill_name TEXT,
  skill_revision INTEGER,
  native_call_id TEXT,
  source TEXT NOT NULL,
  observed_at TEXT NOT NULL,
  UNIQUE(run_id, native_call_id)
);

CREATE TABLE operation_requests (
  request_id TEXT PRIMARY KEY,
  operation TEXT NOT NULL,
  request_hash TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('pending','completed','failed')),
  result_json TEXT CHECK(result_json IS NULL OR json_valid(result_json)),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE projection_checkpoints (
  projection_id TEXT PRIMARY KEY,
  checkpoint_json TEXT NOT NULL CHECK(json_valid(checkpoint_json)),
  updated_at TEXT NOT NULL
);

CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value_json TEXT NOT NULL CHECK(json_valid(value_json))
);

CREATE TABLE price_entries (
  id TEXT PRIMARY KEY,
  table_version TEXT NOT NULL,
  entry_json TEXT NOT NULL CHECK(json_valid(entry_json)),
  updated_at TEXT NOT NULL
);

-- 管理本文の書込journal。DB投影と本文更新をクラッシュ後に整合させる。
CREATE TABLE write_journal (
  id TEXT PRIMARY KEY,
  target_path TEXT NOT NULL,
  expected_hash TEXT,
  new_hash TEXT NOT NULL,
  entity_kind TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('pending','committed','rolled_back')),
  created_at TEXT NOT NULL
);
