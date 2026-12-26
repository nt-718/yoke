-- yoke schema v3. プロジェクト＝名前＋リポジトリのリスト（DEC-20261126-project-repository-list）。
-- projects.canonical_path を「基準フォルダ（任意）」にし、一意制約を外す（同じフォルダを基準にした複数のプロジェクトを作れる）。
-- SQLiteは制約を外せないため表を作り直す（migration中は外部キーの検査を止め、最後に foreign_key_check で確認する）。

CREATE TABLE projects_v3 (
  id TEXT PRIMARY KEY,
  -- 基準フォルダ（任意）。CLAUDE.md・.claude/ の置き場、「そのまま起動」の作業フォルダ
  canonical_path TEXT,
  -- リポジトリが1つのプロジェクトのときだけ、そのリポジトリ（単一リポジトリの機能：worktree・差分）
  git_root TEXT,
  display_name TEXT NOT NULL,
  timezone TEXT NOT NULL DEFAULT 'Asia/Tokyo',
  tags_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(tags_json)),
  default_adapter TEXT CHECK(default_adapter IS NULL OR default_adapter IN ('claude_code','codex')),
  default_profile_id TEXT,
  revision INTEGER NOT NULL DEFAULT 1 CHECK(revision >= 1),
  unregistered_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  -- project_repos を設定済みか（v2以前のプロジェクトは起動時にフォルダから補う）
  repos_initialized INTEGER NOT NULL DEFAULT 0 CHECK(repos_initialized IN (0,1))
);
INSERT INTO projects_v3(id, canonical_path, git_root, display_name, timezone, tags_json, default_adapter, default_profile_id, revision, unregistered_at, created_at, updated_at)
  SELECT id, canonical_path, git_root, display_name, timezone, tags_json, default_adapter, default_profile_id, revision, unregistered_at, created_at, updated_at FROM projects;
DROP TABLE projects;
ALTER TABLE projects_v3 RENAME TO projects;
CREATE INDEX projects_path ON projects(canonical_path);

-- プロジェクトのリポジトリ。同じリポジトリを複数のプロジェクトに入れられる。1つのプロジェクトには同じ実体を1回だけ。
CREATE TABLE project_repos (
  project_id TEXT NOT NULL REFERENCES projects(id),
  -- 実体のパス（symlinkを解決したもの）。同じリポジトリの二重追加の判定に使う
  canonical_path TEXT NOT NULL,
  -- 選んだときのパス（symlinkのまま）。git操作と表示に使う
  path TEXT NOT NULL,
  -- プロジェクト内の名前（例: careercloud/careercloud-unittest）。rendererとの受け渡しに使う
  label TEXT NOT NULL,
  position INTEGER NOT NULL,
  added_at TEXT NOT NULL,
  PRIMARY KEY(project_id, canonical_path),
  UNIQUE(project_id, label)
);
CREATE INDEX project_repos_path ON project_repos(canonical_path);

-- 単一リポジトリのworktreeに本線のクローンを記録する（プロジェクトのリポジトリが増えてgit_rootが外れても辿れるように）
UPDATE worktrees SET clone_path = (SELECT p.git_root FROM projects p WHERE p.id = worktrees.project_id)
  WHERE clone_path IS NULL;
