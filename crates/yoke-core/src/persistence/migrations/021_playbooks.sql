-- yoke schema v21. プレイブック（作業の進め方の型。DEC-20261216-playbooks）。
-- 段・終わりの条件・エージェント・頼むことのひな形を持つ。手順の本文はスキルに置き、ここには持たない。
CREATE TABLE playbooks (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  use_when TEXT NOT NULL DEFAULT '',
  request TEXT NOT NULL DEFAULT '',
  steps_json TEXT NOT NULL DEFAULT '[]',
  done_when TEXT NOT NULL DEFAULT '',
  profile_id TEXT,
  revision INTEGER NOT NULL CHECK(revision >= 1),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  archived_at TEXT
);
-- 開始時に写したプレイブック（id・名前・版・段・終わりの条件）。後でプレイブックを直しても変わらない。
ALTER TABLE tasks ADD COLUMN playbook_json TEXT;
