-- yoke schema v15. タスクのお気に入り（DEC-20261205-favorite-tasks）。付けた日時。NULL はお気に入りでない。
-- 表示の好みなので、タスクの版（revision）は上げない。
ALTER TABLE tasks ADD COLUMN favorite_at TEXT;
