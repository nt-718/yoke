-- yoke schema v23. スマホの画面（DEC-20261224-phone-remote）。
-- remote_devices：人が Mac の画面で登録した端末。鍵はハッシュだけを持つ（元の値は端末のブラウザにしかない）。
-- 解除しても行は残し、操作の記録に端末の名前を出せるようにする。
-- control_audit：端末からの操作も同じ表に残す（caller_kind に device を足すために作り直す）。
CREATE TABLE remote_devices (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  token_hash TEXT NOT NULL UNIQUE,
  created_at TEXT NOT NULL,
  last_used_at TEXT,
  revoked_at TEXT
);

CREATE TABLE control_audit_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  at TEXT NOT NULL,
  caller_kind TEXT NOT NULL CHECK (caller_kind IN ('human', 'run', 'device')),
  caller_run_id TEXT,
  caller_device_id TEXT,
  method TEXT NOT NULL,
  level TEXT NOT NULL CHECK (level IN ('write', 'act')),
  target TEXT,
  outcome TEXT NOT NULL CHECK (outcome IN ('ok', 'error', 'denied')),
  message TEXT
);
INSERT INTO control_audit_new(id, at, caller_kind, caller_run_id, method, level, target, outcome, message)
  SELECT id, at, caller_kind, caller_run_id, method, level, target, outcome, message FROM control_audit;
DROP TABLE control_audit;
ALTER TABLE control_audit_new RENAME TO control_audit;
CREATE INDEX control_audit_at ON control_audit(at);
