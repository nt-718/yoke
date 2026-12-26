-- yoke schema v14. タスクの起動の設定（DEC-20261205-task-agent-model-mode）。
-- 新しい作業で選んだエージェント・モデル・権限モードを JSON（{"profileId","model","permissionMode"}）で持つ。NULL・空の項目は既定。
ALTER TABLE tasks ADD COLUMN launch_json TEXT;
