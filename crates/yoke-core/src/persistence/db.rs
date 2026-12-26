//! SQLite接続。単一writer（Mutex）、WAL、foreign_keys、busy timeout、
//! migration前のonline backup、FTS5の利用可否確認。

use crate::error::{AppError, Result};
use parking_lot::Mutex;
use rusqlite::{Connection, OpenFlags, Transaction};
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("migrations/001_init.sql")),
    (2, include_str!("migrations/002_workspace_units.sql")),
    (3, include_str!("migrations/003_project_repos.sql")),
    (4, include_str!("migrations/004_automations.sql")),
    (5, include_str!("migrations/005_task_archive.sql")),
    (6, include_str!("migrations/006_control.sql")),
    (7, include_str!("migrations/007_assistant.sql")),
    (8, include_str!("migrations/008_memory_proposals.sql")),
    (9, include_str!("migrations/009_review_comments.sql")),
    (10, include_str!("migrations/010_drop_review_comments.sql")),
    (11, include_str!("migrations/011_tools.sql")),
    (12, include_str!("migrations/012_main_tests.sql")),
    (13, include_str!("migrations/013_project_home_unit.sql")),
    (14, include_str!("migrations/014_task_launch.sql")),
    (15, include_str!("migrations/015_task_favorite.sql")),
    (16, include_str!("migrations/016_context_measure.sql")),
    (17, include_str!("migrations/017_knowledge_layers.sql")),
    (18, include_str!("migrations/018_skill_user_archive.sql")),
    (19, include_str!("migrations/019_automation_watch.sql")),
    (20, include_str!("migrations/020_session_forks.sql")),
    (21, include_str!("migrations/021_playbooks.sql")),
    (22, include_str!("migrations/022_chat_bookmarks.sql")),
    (23, include_str!("migrations/023_remote_devices.sql")),
    (24, include_str!("migrations/024_remote_push.sql")),
    (25, include_str!("migrations/025_task_executions.sql")),
    (26, include_str!("migrations/026_execution_asks.sql")),
    (27, include_str!("migrations/027_worker_steps.sql")),
];

pub struct Db {
    conn: Mutex<Connection>,
    path: PathBuf,
    pub fts5: bool,
}

impl Db {
    /// DBを開き、必要ならmigrationを適用する。既存DBのmigration前に `backups_dir` へ整合backupを取る。
    pub fn open(path: &Path, backups_dir: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let existed = path.exists();
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let db = Db {
            conn: Mutex::new(conn),
            path: path.to_path_buf(),
            fts5: false,
        };
        db.migrate(existed, backups_dir)?;
        let fts5 = db.setup_fts()?;
        Ok(Db { fts5, ..db })
    }

    /// テスト用のインメモリDB。
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Db {
            conn: Mutex::new(conn),
            path: PathBuf::from(":memory:"),
            fts5: false,
        };
        db.migrate(false, Path::new("/nonexistent"))?;
        let fts5 = db.setup_fts()?;
        Ok(Db { fts5, ..db })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .lock()
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    fn migrate(&self, existed: bool, backups_dir: &Path) -> Result<()> {
        let current: i64 = self
            .conn
            .lock()
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        let target = MIGRATIONS.last().map(|m| m.0).unwrap_or(0);
        if current > target {
            return Err(AppError::internal(trf!(
                "データベースのスキーマ(v{current})がこのアプリ(v{target})より新しいため開けません",
                "Can't open: the database schema (v{current}) is newer than this app (v{target})"
            )));
        }
        if current == target {
            return Ok(());
        }
        if existed && current > 0 {
            std::fs::create_dir_all(backups_dir)?;
            let dest = backups_dir.join(format!(
                "pre-migration-v{current}-{}.sqlite",
                chrono::Utc::now().format("%Y%m%dT%H%M%SZ")
            ));
            self.backup_to(&dest)?;
        }
        let mut conn = self.conn.lock();
        // 表の作り直し（制約の変更）に備え、migration中は外部キーの検査を止め、各migrationの最後に
        // foreign_key_check で整合を確かめてから確定する（SQLiteの推奨手順。PRAGMAはトランザクション外で切り替える）
        let fk_on: bool = conn.pragma_query_value(None, "foreign_keys", |r| r.get(0))?;
        conn.pragma_update(None, "foreign_keys", "OFF")?;
        let result = (|| -> Result<()> {
            for (version, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > current) {
                let tx = conn.transaction()?;
                tx.execute_batch(sql)?;
                let broken: i64 =
                    tx.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                        r.get(0)
                    })?;
                if broken > 0 {
                    return Err(AppError::internal(trf!(
                        "migration v{version} の後に外部キーの不整合が{broken}件あります（適用しませんでした）",
                        "Foreign key problems after migration v{version}: {broken} (not applied)"
                    )));
                }
                tx.pragma_update(None, "user_version", version)?;
                tx.commit()?;
            }
            Ok(())
        })();
        if fk_on {
            conn.pragma_update(None, "foreign_keys", "ON")?;
        }
        result
    }

    fn setup_fts(&self) -> Result<bool> {
        let conn = self.conn.lock();
        let has: bool = conn
            .query_row("SELECT sqlite_compileoption_used('ENABLE_FTS5')", [], |r| {
                r.get::<_, i64>(0)
            })
            .map(|v| v == 1)
            .unwrap_or(false);
        if has {
            conn.execute_batch(
                "CREATE VIRTUAL TABLE IF NOT EXISTS knowledge_fts USING fts5(item_id UNINDEXED, title, body, tags, tokenize='trigram');",
            )?;
        }
        Ok(has)
    }

    pub fn with<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let conn = self.conn.lock();
        f(&conn)
    }

    /// 1つのトランザクションで確定する（イベント保存・系列更新・投影更新など）。
    pub fn tx<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// SQLite online backup APIで整合したコピーを作る（WAL稼働中のファイルコピーとは異なる）。
    pub fn backup_to(&self, dest: &Path) -> Result<()> {
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p)?;
        }
        let conn = self.conn.lock();
        let mut dst = Connection::open(dest)?;
        {
            let backup = rusqlite::backup::Backup::new(&conn, &mut dst)?;
            backup.run_to_completion(256, std::time::Duration::from_millis(5), None)?;
        }
        dst.pragma_update(None, "journal_mode", "DELETE")?;
        drop(dst);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    /// backupファイルの内容で現在のDBを置き換える（online backup APIを逆向きに使う）。
    pub fn restore_from(&self, src: &Path) -> Result<()> {
        let src_conn = Connection::open_with_flags(src, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let v: i64 = src_conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let target = MIGRATIONS.last().map(|m| m.0).unwrap_or(0);
        if v > target {
            return Err(AppError::validation(tr!(
                "backupのスキーマがこのアプリより新しいため復元できません",
                "Can't restore: the backup's schema is newer than this app"
            )));
        }
        let mut conn = self.conn.lock();
        {
            let backup = rusqlite::backup::Backup::new(&src_conn, &mut conn)?;
            backup.run_to_completion(256, std::time::Duration::from_millis(5), None)?;
        }
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        drop(conn);
        if v < target {
            self.migrate(
                true,
                &self.path.parent().unwrap_or(Path::new(".")).join("backups"),
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_and_has_expected_tables() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), 27);
        let n: i64 = db
            .with(|c| Ok(c.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'knowledge_fts%'", [], |r| r.get(0))?))
            .unwrap();
        assert!(n >= 30, "tables: {n}");
        assert!(db.fts5, "bundled SQLite should have FTS5");
    }

    /// v10（DEC-20261130-remove-plugins-and-findings）：v9 で起動したデータも開け、使わない表だけがなくなる
    #[test]
    fn v9_review_comments_are_dropped_and_other_rows_stay() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v9.sqlite");
        let backups = dir.path().join("backups");
        {
            let c = Connection::open(&path).unwrap();
            for (v, sql) in MIGRATIONS.iter().filter(|(v, _)| *v <= 9) {
                c.execute_batch(sql).unwrap();
                c.pragma_update(None, "user_version", v).unwrap();
            }
            c.execute_batch("INSERT INTO review_comments(id, root, path, level, title, created_at, updated_at) VALUES('r','/x','a','must','t','t','t');
                INSERT INTO proposals(id, kind, status, caller_kind, title, payload_json, preview_json, created_at) VALUES('p1','memory','pending','human','x','{}','{}','t');").unwrap();
        }
        let db = Db::open(&path, &backups).unwrap();
        assert_eq!(db.schema_version().unwrap(), 27);
        db.with(|c| {
            let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0));
            assert_eq!(
                n("SELECT count(*) FROM sqlite_master WHERE name='review_comments'")?,
                0
            );
            assert_eq!(n("SELECT count(*) FROM proposals")?, 1);
            Ok(())
        })
        .unwrap();
        // 更新前の内容はバックアップに残る
        let b = std::fs::read_dir(&backups)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let old = Connection::open(b).unwrap();
        let n: i64 = old
            .query_row("SELECT count(*) FROM review_comments", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    /// v13（DEC-20261203-read-only-main-clone）：作業フォルダがちょうど1つのプロジェクトだけ、それを既定の作業フォルダにする
    #[test]
    fn v12_projects_with_one_working_folder_get_it_as_home() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v12.sqlite");
        {
            let c = Connection::open(&path).unwrap();
            for (v, sql) in MIGRATIONS.iter().filter(|(v, _)| *v <= 12) {
                c.execute_batch(sql).unwrap();
                c.pragma_update(None, "user_version", v).unwrap();
            }
            c.execute_batch(
                "INSERT INTO projects(id, display_name, created_at, updated_at) VALUES('one','1','t','t'),('two','2','t','t'),('none','0','t','t'),('gone','x','t','t');
                 INSERT INTO workspace_units(id, project_id, slug, canonical_path, origin, created_at) VALUES
                   ('u1','one','a','/w/a','created','t'),
                   ('u2','two','b','/w/b','created','t'),('u3','two','c','/w/c','created','t'),
                   ('u4','gone','d','/w/d','created','t');
                 UPDATE workspace_units SET removed_at='t' WHERE id='u4';",
            )
            .unwrap();
        }
        let db = Db::open(&path, &dir.path().join("backups")).unwrap();
        db.with(|c| {
            let home = |id: &str| {
                c.query_row("SELECT home_unit_id FROM projects WHERE id=?1", [id], |r| {
                    r.get::<_, Option<String>>(0)
                })
            };
            assert_eq!(home("one")?.as_deref(), Some("u1"));
            assert_eq!(home("two")?, None, "2つ以上は画面で選ぶ");
            assert_eq!(home("none")?, None);
            assert_eq!(home("gone")?, None, "片付けたものは使わない");
            Ok(())
        })
        .unwrap();
    }

    /// v8（DEC-20261129-memory-proposals）：変更案の表を作り直しても、行と内容が残り、memory を入れられる
    #[test]
    fn v7_proposals_survive_the_rebuild() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v7.sqlite");
        {
            let c = Connection::open(&path).unwrap();
            for (v, sql) in MIGRATIONS.iter().filter(|(v, _)| *v <= 7) {
                c.execute_batch(sql).unwrap();
                c.pragma_update(None, "user_version", v).unwrap();
            }
            c.execute_batch("INSERT INTO proposals(id, kind, status, caller_kind, title, payload_json, preview_json, result_json, revision, created_at) VALUES('p1','work','applied','human','題','{}','{\"a\":1}','{\"taskId\":\"t\"}',3,'t');").unwrap();
        }
        let db = Db::open(&path, &dir.path().join("backups")).unwrap();
        assert_eq!(db.schema_version().unwrap(), 27);
        db.with(|c| {
            let row: (String, String, String, i64) = c.query_row(
                "SELECT kind, preview_json, result_json, revision FROM proposals WHERE id='p1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
            assert_eq!(
                row,
                ("work".into(), "{\"a\":1}".into(), "{\"taskId\":\"t\"}".into(), 3)
            );
            let ins = |kind: &str| c.execute("INSERT INTO proposals(id, kind, status, caller_kind, title, payload_json, preview_json, created_at) VALUES(?1,?1,'pending','human','x','{}','{}','t')", [kind]);
            assert!(ins("memory").is_ok());
            assert!(ins("other").is_err());
            Ok(())
        })
        .unwrap();
    }

    /// v23（DEC-20261224-phone-remote）：操作の記録を作り直しても行が残り、端末からの操作を入れられる
    #[test]
    fn v22_control_audit_survives_and_accepts_devices() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v22.sqlite");
        {
            let c = Connection::open(&path).unwrap();
            for (v, sql) in MIGRATIONS.iter().filter(|(v, _)| *v <= 22) {
                c.execute_batch(sql).unwrap();
                c.pragma_update(None, "user_version", v).unwrap();
            }
            c.execute_batch("INSERT INTO control_audit(at, caller_kind, method, level, target, outcome) VALUES('t','human','session_send','act','runId=r','ok');").unwrap();
        }
        let db = Db::open(&path, &dir.path().join("backups")).unwrap();
        db.with(|c| {
            let row: (i64, String, String) =
                c.query_row("SELECT id, method, target FROM control_audit", [], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?;
            assert_eq!(row, (1, "session_send".into(), "runId=r".into()));
            let ins = |kind: &str| c.execute("INSERT INTO control_audit(at, caller_kind, method, level, outcome) VALUES('t',?1,'m','act','ok')", [kind]);
            assert!(ins("device").is_ok());
            assert!(ins("other").is_err());
            Ok(())
        })
        .unwrap();
    }

    /// v25（DEC-20261226-task-orchestration）：v24 のタスク・写し・アーカイブは変わらず、別の実行の証拠・成果物を混ぜられない
    #[test]
    fn v24_tasks_stay_and_execution_rows_are_isolated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v24.sqlite");
        let pb = r#"{"id":"pb","name":"n","revision":1,"steps":[{"text":"a","doneWhen":""}],"doneWhen":""}"#;
        {
            let c = Connection::open(&path).unwrap();
            for (v, sql) in MIGRATIONS.iter().filter(|(v, _)| *v <= 24) {
                c.execute_batch(sql).unwrap();
                c.pragma_update(None, "user_version", v).unwrap();
            }
            c.execute_batch("INSERT INTO projects(id, display_name, created_at, updated_at) VALUES('p','p','t','t');").unwrap();
            c.execute("INSERT INTO tasks(id, project_id, title, status, created_at, updated_at, archived_at, playbook_json) VALUES('t1','p','x','open','t','t','ar',?1)", [pb]).unwrap();
            c.execute_batch("INSERT INTO control_audit(at, caller_kind, caller_device_id, method, level, target, outcome) VALUES('t','device','d1','session_send','act','runId=r','ok');").unwrap();
        }
        let backups = dir.path().join("backups");
        let db = Db::open(&path, &backups).unwrap();
        assert_eq!(db.schema_version().unwrap(), 27);
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);
        db.with(|c| {
            let row: (String, String, i64) = c.query_row("SELECT playbook_json, archived_at, revision FROM tasks", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            assert_eq!(row, (pb.to_string(), "ar".into(), 1));
            // 監査は残したまま、断った読み取りも残せるようにする
            let audit: (i64, String, String) = c.query_row("SELECT id, caller_device_id, target FROM control_audit", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            assert_eq!(audit, (1, "d1".into(), "runId=r".into()));
            c.execute("INSERT INTO control_audit(at, caller_kind, method, level, outcome) VALUES('t','run','execution_get','read','denied')", [])?;
            assert_eq!(c.query_row("SELECT count(*) FROM task_executions", [], |r| r.get::<_, i64>(0))?, 0);
            let exec = |id: &str, state: &str| c.execute("INSERT INTO task_executions(id, task_id, state, request, base_json, policy_json, created_at, updated_at) VALUES(?1,'t1',?2,'r','{}','{}','t','t')", [id, state]);
            exec("e1", "completed")?;
            exec("e2", "drafting")?;
            assert!(exec("e3", "running").is_err(), "終わっていないものは1件まで");
            for e in ["e1", "e2"] {
                c.execute("INSERT INTO execution_specs(execution_id, version, state, body_json, created_at) VALUES(?1,1,'confirmed','{}','t')", [e])?;
                c.execute("INSERT INTO execution_plans(execution_id, version, spec_version, state, body_json, created_at) VALUES(?1,1,1,'confirmed','{}','t')", [e])?;
                c.execute("INSERT INTO execution_steps(execution_id, plan_version, step_id, state, allowance, updated_at) VALUES(?1,1,'S1','running',5,'t')", [e])?;
                c.execute("INSERT INTO step_attempts(id, execution_id, plan_version, step_id, number, state, created_at) VALUES('a-'||?1,?1,1,'S1',1,'running','t')", [e])?;
            }
            let artifact = |e: &str, a: &str, v: i64| c.execute("INSERT INTO execution_artifacts(execution_id, artifact_id, version, attempt_id, kind, content, hash, bytes, created_at) VALUES(?1,'S1',?3,?2,'text','x','h',1,'t')", rusqlite::params![e, a, v]);
            artifact("e1", "a-e1", 1)?;
            assert!(artifact("e2", "a-e1", 1).is_err(), "別の実行の試行の成果物");
            let evidence = |e: &str, a: &str| c.execute("INSERT INTO gate_evidence(id, execution_id, plan_version, step_id, gate_id, attempt_id, artifact_id, artifact_version, artifact_hash, source, check_rev, verdict, created_at) VALUES('v-'||?1,?1,1,'S1','g',?2,'S1',1,'h','checker',1,'pass','t')", [e, a]);
            evidence("e1", "a-e1")?;
            assert!(evidence("e2", "a-e2").is_err(), "別の実行の成果物の証拠");
            assert!(evidence("e2", "a-e1").is_err());
            assert!(c.execute("UPDATE execution_steps SET current_attempt_id='a-e1' WHERE execution_id='e2'", []).is_err());
            assert!(c.execute("INSERT INTO step_attempts(id, execution_id, plan_version, step_id, number, state, created_at) VALUES('b','e1',1,'S1',2,'reserved','t')", []).is_err(), "作業中は1件まで");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn v1_database_migrates_to_latest_with_backup_and_keeps_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.sqlite");
        {
            let c = Connection::open(&path).unwrap();
            c.pragma_update(None, "foreign_keys", "ON").unwrap();
            c.execute_batch(MIGRATIONS[0].1).unwrap();
            c.pragma_update(None, "user_version", 1).unwrap();
            c.execute_batch(
                "INSERT INTO projects(id, canonical_path, git_root, display_name, tags_json, created_at, updated_at) VALUES('p','/x','/x','x','[\"a\"]','t','t');
                 INSERT INTO tasks(id, project_id, title, status, created_at, updated_at) VALUES('t1','p','task','open','t','t');
                 INSERT INTO worktrees(id, project_id, canonical_path, branch, managed, created_at) VALUES('w1','p','/wt/1','feat',1,'t');",
            )
            .unwrap();
        }
        let backups = dir.path().join("backups");
        let db = Db::open(&path, &backups).unwrap();
        assert_eq!(db.schema_version().unwrap(), 27);
        assert!(
            std::fs::read_dir(&backups).unwrap().any(|e| e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("pre-migration-v1-")),
            "migration前にbackupを取る"
        );
        db.with(|c| {
            c.execute("INSERT INTO workspace_units(id, project_id, slug, canonical_path, origin, created_at) VALUES('u','p','s','/w/s','created','t')", [])?;
            // 片付けたテーマと同じパスで作り直せる（生きている行だけ一意）
            c.execute("UPDATE workspace_units SET removed_at='t' WHERE id='u'", [])?;
            c.execute("INSERT INTO workspace_units(id, project_id, slug, canonical_path, origin, created_at) VALUES('u2','p','s','/w/s','created','t')", [])?;
            assert!(c.execute("INSERT INTO workspace_units(id, project_id, slug, canonical_path, origin, created_at) VALUES('u3','p','s','/w/s','created','t')", []).is_err());
            let n: i64 = c.query_row("SELECT count(*) FROM projects", [], |r| r.get(0))?;
            assert_eq!(n, 1);
            // v3：表を作り直しても行・タスクの参照・タグは残り、外部キーの検査は有効に戻る
            let (tags, init): (String, i64) = c.query_row("SELECT tags_json, repos_initialized FROM projects WHERE id='p'", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            assert_eq!((tags.as_str(), init), ("[\"a\"]", 0));
            let fk: i64 = c.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
            assert_eq!(fk, 1);
            assert!(c.execute("INSERT INTO tasks(id, project_id, title, status, created_at, updated_at) VALUES('t2','nope','x','open','t','t')", []).is_err());
            // 同じ基準フォルダの別プロジェクト・基準フォルダなしのプロジェクトを作れる
            c.execute("INSERT INTO projects(id, canonical_path, display_name, created_at, updated_at) VALUES('p2','/x','y','t','t')", [])?;
            c.execute("INSERT INTO projects(id, canonical_path, display_name, created_at, updated_at) VALUES('p3',NULL,'z','t','t')", [])?;
            // 単一リポジトリのworktreeに本線のクローンを補う
            let clone: String = c.query_row("SELECT clone_path FROM worktrees WHERE id='w1'", [], |r| r.get(0))?;
            assert_eq!(clone, "/x");
            // 同じリポジトリは複数のプロジェクトに入れられるが、1つのプロジェクトには1回だけ
            c.execute("INSERT INTO project_repos(project_id, canonical_path, path, label, position, added_at) VALUES('p','/r','/r','r',0,'t')", [])?;
            c.execute("INSERT INTO project_repos(project_id, canonical_path, path, label, position, added_at) VALUES('p2','/r','/r','r',0,'t')", [])?;
            assert!(c.execute("INSERT INTO project_repos(project_id, canonical_path, path, label, position, added_at) VALUES('p','/r','/link','r2',1,'t')", []).is_err());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn account_scope_check_and_backup_restore() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("a.sqlite"), &dir.path().join("b")).unwrap();
        let err = db.with(|c| {
            Ok(c.execute(
                "INSERT INTO observations(event_id,source_key,dedup_key,schema_version,event_type,scope_kind,scope_id,project_id,observed_at,received_at,quality,normalized_json)
                 VALUES('e','s','d',1,'quota.observed','account','acc','p','t','t','reported','{}')",
                [],
            )?)
        });
        assert!(err.is_err(), "account scope with project must be rejected");
        db.with(|c| Ok(c.execute("INSERT INTO settings(key,value_json) VALUES('k','1')", [])?))
            .unwrap();
        let bk = dir.path().join("bk.sqlite");
        db.backup_to(&bk).unwrap();
        db.with(|c| Ok(c.execute("UPDATE settings SET value_json='2'", [])?))
            .unwrap();
        db.restore_from(&bk).unwrap();
        let v: String = db
            .with(|c| {
                Ok(
                    c.query_row("SELECT value_json FROM settings WHERE key='k'", [], |r| {
                        r.get(0)
                    })?,
                )
            })
            .unwrap();
        assert_eq!(v, "1");
    }
}
