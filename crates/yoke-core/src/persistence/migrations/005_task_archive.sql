-- yoke schema v5. タスクのステータスをやめ「アーカイブ」だけにする（DEC-20261127-archive-instead-of-status）。
-- status 列は旧版との互換のため残すが使わない（CHECK制約を外すには表の作り直しが要るため）。新しいタスクは 'open' を入れる。
-- 「完了」だったタスクはアーカイブ済みにする。

ALTER TABLE tasks ADD COLUMN archived_at TEXT;
UPDATE tasks SET archived_at = updated_at WHERE status = 'closed';
CREATE INDEX tasks_active ON tasks(project_id, updated_at) WHERE archived_at IS NULL;

-- ステータスを使う自動化（ステータスが変わった・ステータスを変える）はなくなるため、アーカイブ（停止）する
UPDATE automations
   SET enabled = 0, next_fire_at = NULL, archived_at = COALESCE(archived_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
 WHERE json_extract(trigger_json, '$.event') = 'task_status_changed'
    OR json_extract(action_json, '$.kind') = 'set_task_status';
