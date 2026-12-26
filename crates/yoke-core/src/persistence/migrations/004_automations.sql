-- yoke schema v4. 自動化（DEC-20261127-automations）：トリガー（スケジュール・イベント）→アクション、と実行の記録。
-- トリガー・アクションの対象（プロジェクト・タスク）はJSONに持ち、保存時と実行時に存在を確かめる。

CREATE TABLE automations (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
  -- domain::automation::Trigger（{"kind":"schedule",...} / {"kind":"event",...}）
  trigger_json TEXT NOT NULL CHECK(json_valid(trigger_json)),
  -- domain::automation::Action
  action_json TEXT NOT NULL CHECK(json_valid(action_json)),
  -- domain::automation::Options（catchUp・maxPerRun・maxPerHour）
  options_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(options_json)),
  trigger_kind TEXT NOT NULL CHECK(trigger_kind IN ('schedule','event')),
  -- スケジュールの次の予定（UTC、RFC3339）。なければ予定なし（1回だけの予定の実行後・無効）
  next_fire_at TEXT,
  last_fired_at TEXT,
  revision INTEGER NOT NULL DEFAULT 1 CHECK(revision >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  archived_at TEXT
);
CREATE INDEX automations_due ON automations(enabled, trigger_kind, next_fire_at) WHERE archived_at IS NULL;

-- 実行の記録。dedup_key で同じきっかけ（同じ予定時刻・同じ応答終了・同じ承認待ち）の二重実行を防ぐ
CREATE TABLE automation_firings (
  id TEXT PRIMARY KEY,
  automation_id TEXT NOT NULL REFERENCES automations(id),
  dedup_key TEXT NOT NULL UNIQUE,
  fired_at TEXT NOT NULL,
  -- スケジュールの予定時刻
  scheduled_for TEXT,
  -- きっかけの説明（例: 「応答終了: ログイン不具合の修正」）
  detail TEXT NOT NULL,
  source_run_id TEXT,
  source_task_id TEXT,
  outcome TEXT NOT NULL CHECK(outcome IN ('running','done','skipped','failed','missed')),
  message TEXT,
  -- 起動・送信したrun
  run_id TEXT,
  finished_at TEXT
);
CREATE INDEX automation_firings_by_auto ON automation_firings(automation_id, fired_at);
CREATE INDEX automation_firings_by_run ON automation_firings(automation_id, source_run_id);
