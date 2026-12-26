-- yoke schema v25. 管理実行（依頼から完了までを Yoke が進める1件。DEC-20261226-task-orchestration）。
-- sessions は CLI との会話、runs はプロセスの1回の起動。task_executions はその上にある「1件の遂行」で、親の run が変わっても同じ。
-- 既存の表・行は変えない。管理実行にしたタスクだけに行ができる。
CREATE TABLE task_executions (
  id TEXT PRIMARY KEY,
  task_id TEXT NOT NULL REFERENCES tasks(id),
  state TEXT NOT NULL CHECK(state IN ('drafting','awaiting_input','ready','running','final_review','paused','completed','cancelled','failed')),
  -- 止める前の状態と理由コード（paused のときだけ）
  paused_from TEXT,
  stop_reason TEXT,
  -- 開始時に固定した依頼の原文・プレイブックの写し・外せない条件・ユーザーの選択
  request TEXT NOT NULL,
  playbook_json TEXT CHECK(playbook_json IS NULL OR json_valid(playbook_json)),
  base_json TEXT NOT NULL CHECK(json_valid(base_json)),
  policy_json TEXT NOT NULL CHECK(json_valid(policy_json)),
  parent_session_id TEXT REFERENCES sessions(id),
  parent_run_id TEXT REFERENCES runs(id),
  -- 親が読んでよい資料（ID・版・ハッシュ）
  parent_assets_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(parent_assets_json)),
  -- 確定している版（なければ NULL）
  spec_version INTEGER,
  plan_version INTEGER,
  -- 最終の承認：対象（全成果物の版のハッシュ）と判定
  final_digest TEXT,
  final_decision TEXT CHECK(final_decision IS NULL OR final_decision IN ('approve','reject')),
  report_json TEXT CHECK(report_json IS NULL OR json_valid(report_json)),
  revision INTEGER NOT NULL DEFAULT 1 CHECK(revision >= 1),
  last_seq INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  ended_at TEXT
);
-- 終わっていない管理実行は、1つのタスクに1件まで
CREATE UNIQUE INDEX task_executions_open ON task_executions(task_id) WHERE state NOT IN ('completed','cancelled','failed');
CREATE INDEX task_executions_task ON task_executions(task_id, created_at);
CREATE INDEX task_executions_parent ON task_executions(parent_run_id);

CREATE TABLE execution_specs (
  execution_id TEXT NOT NULL REFERENCES task_executions(id),
  version INTEGER NOT NULL CHECK(version >= 1),
  state TEXT NOT NULL CHECK(state IN ('proposed','confirmed','superseded','rejected')),
  body_json TEXT NOT NULL CHECK(json_valid(body_json)),
  created_at TEXT NOT NULL,
  PRIMARY KEY(execution_id, version)
);

-- 起動のプレビュー用の `plans`（期限付き）とは別のもの
CREATE TABLE execution_plans (
  execution_id TEXT NOT NULL,
  version INTEGER NOT NULL CHECK(version >= 1),
  spec_version INTEGER NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('proposed','confirmed','superseded','rejected')),
  body_json TEXT NOT NULL CHECK(json_valid(body_json)),
  reason TEXT NOT NULL DEFAULT '',
  decided_by TEXT CHECK(decided_by IS NULL OR decided_by IN ('yoke','human')),
  created_at TEXT NOT NULL,
  decided_at TEXT,
  PRIMARY KEY(execution_id, version),
  FOREIGN KEY(execution_id, spec_version) REFERENCES execution_specs(execution_id, version)
);

CREATE TABLE execution_steps (
  execution_id TEXT NOT NULL,
  plan_version INTEGER NOT NULL,
  step_id TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('pending','assigned','running','submitted','checking','awaiting_approval','rework','held','passed','skipped')),
  current_attempt_id TEXT,
  -- やり直しの上限（人が再開すると増える）
  allowance INTEGER NOT NULL CHECK(allowance >= 1),
  -- 差し戻し・保留・省略の理由
  reason_json TEXT CHECK(reason_json IS NULL OR json_valid(reason_json)),
  updated_at TEXT NOT NULL,
  PRIMARY KEY(execution_id, plan_version, step_id),
  FOREIGN KEY(execution_id, plan_version) REFERENCES execution_plans(execution_id, version),
  FOREIGN KEY(execution_id, current_attempt_id) REFERENCES step_attempts(execution_id, id)
);

CREATE TABLE step_attempts (
  id TEXT PRIMARY KEY,
  execution_id TEXT NOT NULL,
  plan_version INTEGER NOT NULL,
  step_id TEXT NOT NULL,
  number INTEGER NOT NULL CHECK(number >= 1),
  -- reserved（起動を予約）→ running（run と結び付いた）→ submitted（結果を受理）→ passed / returned。failed は提出の前に止まった
  state TEXT NOT NULL CHECK(state IN ('reserved','running','submitted','passed','returned','failed','cancelled')),
  run_id TEXT REFERENCES runs(id),
  -- 渡した入力（成果物の版・差し戻しの理由）と、読んでよい資料（ID・版・ハッシュ）
  input_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(input_json)),
  assets_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(assets_json)),
  stop_reason TEXT,
  created_at TEXT NOT NULL,
  started_at TEXT,
  ended_at TEXT,
  UNIQUE(execution_id, id),
  UNIQUE(execution_id, plan_version, step_id, number),
  FOREIGN KEY(execution_id, plan_version, step_id) REFERENCES execution_steps(execution_id, plan_version, step_id)
);
CREATE UNIQUE INDEX step_attempts_run ON step_attempts(run_id) WHERE run_id IS NOT NULL;
-- 初版は直列：作業中の担当は1件まで
CREATE UNIQUE INDEX step_attempts_active ON step_attempts(execution_id) WHERE state IN ('reserved','running');

CREATE TABLE execution_artifacts (
  execution_id TEXT NOT NULL,
  -- 作った工程の ID
  artifact_id TEXT NOT NULL,
  version INTEGER NOT NULL CHECK(version >= 1),
  attempt_id TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('text','file','review')),
  content TEXT,
  -- file：作業場所と、その中の相対パス。内容は写さず、読み直すたびにハッシュで確かめる
  root TEXT,
  path TEXT,
  hash TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  summary TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  PRIMARY KEY(execution_id, artifact_id, version),
  FOREIGN KEY(execution_id, attempt_id) REFERENCES step_attempts(execution_id, id),
  CHECK((kind='file') = (path IS NOT NULL AND root IS NOT NULL)),
  CHECK((kind='file') = (content IS NULL))
);

CREATE TABLE gate_evidence (
  id TEXT PRIMARY KEY,
  execution_id TEXT NOT NULL,
  plan_version INTEGER NOT NULL,
  step_id TEXT NOT NULL,
  gate_id TEXT NOT NULL,
  attempt_id TEXT NOT NULL,
  artifact_id TEXT NOT NULL,
  artifact_version INTEGER NOT NULL,
  artifact_hash TEXT NOT NULL,
  source TEXT NOT NULL CHECK(source IN ('checker','reviewer','human')),
  run_id TEXT REFERENCES runs(id),
  check_json TEXT CHECK(check_json IS NULL OR json_valid(check_json)),
  check_rev INTEGER NOT NULL,
  verdict TEXT NOT NULL CHECK(verdict IN ('pass','fail','unavailable')),
  reason TEXT NOT NULL DEFAULT '',
  detail_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(detail_json)),
  created_at TEXT NOT NULL,
  UNIQUE(execution_id, id),
  FOREIGN KEY(execution_id, plan_version, step_id) REFERENCES execution_steps(execution_id, plan_version, step_id),
  FOREIGN KEY(execution_id, attempt_id) REFERENCES step_attempts(execution_id, id),
  FOREIGN KEY(execution_id, artifact_id, artifact_version) REFERENCES execution_artifacts(execution_id, artifact_id, version)
);
CREATE INDEX gate_evidence_step ON gate_evidence(execution_id, plan_version, step_id);

-- 判定したときの結果（どの証拠で、通した・止めたか）
CREATE TABLE gate_decisions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  execution_id TEXT NOT NULL,
  plan_version INTEGER NOT NULL,
  step_id TEXT NOT NULL,
  gate_id TEXT NOT NULL,
  evidence_id TEXT,
  phase TEXT NOT NULL CHECK(phase IN ('step','final')),
  outcome TEXT NOT NULL CHECK(outcome IN ('passed','failed','unavailable','missing')),
  reason TEXT NOT NULL,
  at TEXT NOT NULL,
  FOREIGN KEY(execution_id, plan_version, step_id) REFERENCES execution_steps(execution_id, plan_version, step_id),
  FOREIGN KEY(execution_id, evidence_id) REFERENCES gate_evidence(execution_id, id)
);
CREATE INDEX gate_decisions_step ON gate_decisions(execution_id, plan_version, step_id);

-- 履歴。本文・秘密は入れない（ID・版・理由コードだけ）
CREATE TABLE execution_events (
  execution_id TEXT NOT NULL REFERENCES task_executions(id),
  seq INTEGER NOT NULL CHECK(seq >= 1),
  at TEXT NOT NULL,
  actor TEXT NOT NULL CHECK(actor IN ('yoke','human','orchestrator','worker')),
  run_id TEXT,
  kind TEXT NOT NULL,
  step_id TEXT,
  attempt_id TEXT,
  from_state TEXT,
  to_state TEXT,
  reason TEXT,
  detail_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(detail_json)),
  -- 要求の重複の検出：同じ ID・同じ内容なら result を返し、内容が違えば競合
  request_id TEXT,
  request_hash TEXT,
  result_json TEXT CHECK(result_json IS NULL OR json_valid(result_json)),
  PRIMARY KEY(execution_id, seq)
);
CREATE UNIQUE INDEX execution_events_request ON execution_events(execution_id, request_id) WHERE request_id IS NOT NULL;

-- control_audit：管理実行の読み取りで断ったもの（別の実行を読もうとしたなど）も残す（level に read を足すために作り直す）
CREATE TABLE control_audit_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  at TEXT NOT NULL,
  caller_kind TEXT NOT NULL CHECK (caller_kind IN ('human', 'run', 'device')),
  caller_run_id TEXT,
  caller_device_id TEXT,
  method TEXT NOT NULL,
  level TEXT NOT NULL CHECK (level IN ('read', 'write', 'act')),
  target TEXT,
  outcome TEXT NOT NULL CHECK (outcome IN ('ok', 'error', 'denied')),
  message TEXT
);
INSERT INTO control_audit_new(id, at, caller_kind, caller_run_id, caller_device_id, method, level, target, outcome, message)
  SELECT id, at, caller_kind, caller_run_id, caller_device_id, method, level, target, outcome, message FROM control_audit;
DROP TABLE control_audit;
ALTER TABLE control_audit_new RENAME TO control_audit;
CREATE INDEX control_audit_at ON control_audit(at);
