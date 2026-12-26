-- yoke schema v13. プロジェクトの作業フォルダ（DEC-20261203-read-only-main-clone）。
-- 正本のクローン（project_repos）は参照だけにし、プロジェクトで作業する場所を作業フォルダ（workspace_units）にする。
-- home_unit_id は起動・「新しい作業」・外部アプリで開くときの既定の作業フォルダ。NULL なら正本のクローンを直接使う（以前の方式）。
ALTER TABLE projects ADD COLUMN home_unit_id TEXT REFERENCES workspace_units(id);

-- 付け替え：登録中の作業フォルダがちょうど1つのプロジェクトは、それを既定にする（2つ以上は画面で選ぶ）
UPDATE projects SET home_unit_id = (
  SELECT u.id FROM workspace_units u WHERE u.project_id = projects.id AND u.removed_at IS NULL
)
WHERE kind = 'normal' AND unregistered_at IS NULL AND (
  SELECT count(*) FROM workspace_units u WHERE u.project_id = projects.id AND u.removed_at IS NULL
) = 1;
