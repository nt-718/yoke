//! 同じデータフォルダを2つのyokeで開かないためのロック（DEC-20261129-single-instance-per-data）。
//! flock はプロセスが落ちても OS が外す。子プロセス（PTY）へは渡らない（O_CLOEXEC）。

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read, Seek, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::time::{Duration, Instant};

/// 終了処理中のyokeを待つ時間（`tauri dev` の再起動・入れ替えで前のプロセスが終わるまで）。
const WAIT: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_millis(100);

#[cfg(test)]
thread_local! {
    static TEST_WAIT: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

/// 断られることを確かめるテスト用：このスレッドの `f` の間だけ待ち時間を変える。
/// 並列に動くほかのテストは既定の時間を待つ（短くすると、fork 中の子プロセスが残す参照で不安定になる）。
#[cfg(test)]
pub(crate) fn with_wait<T>(wait: Duration, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<Duration>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_WAIT.set(self.0);
        }
    }
    let _restore = Restore(TEST_WAIT.replace(Some(wait)));
    f()
}

#[derive(Debug)]
pub enum InstanceError {
    /// 別のyokeが開いている。PIDは記録を読めたときだけ。
    InUse(Option<i32>),
    Io(std::io::Error),
}

#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
}

impl InstanceLock {
    pub fn acquire(root: &Path) -> Result<Self, InstanceError> {
        #[cfg(test)]
        let wait = TEST_WAIT.get().unwrap_or(WAIT);
        #[cfg(not(test))]
        let wait = WAIT;
        Self::acquire_within(root, wait)
    }

    fn acquire_within(root: &Path, wait: Duration) -> Result<Self, InstanceError> {
        let deadline = Instant::now() + wait;
        loop {
            match Self::try_acquire(root) {
                Err(InstanceError::InUse(_)) if Instant::now() < deadline => {
                    std::thread::sleep(RETRY);
                }
                r => return r,
            }
        }
    }

    fn try_acquire(root: &Path) -> Result<Self, InstanceError> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(root.join("instance.lock"))
            .map_err(InstanceError::Io)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                let mut s = String::new();
                let _ = Read::by_ref(&mut file).take(32).read_to_string(&mut s);
                return Err(InstanceError::InUse(s.trim().parse().ok()));
            }
            Err(TryLockError::Error(e)) => return Err(InstanceError::Io(e)),
        }
        // ロックを持たない以前の版のyokeは、制御ソケットの応答で見分ける
        if super::control::in_use(&root.join("control.sock")) {
            return Err(InstanceError::InUse(None));
        }
        // PIDは表示用。書けなくてもロックは有効
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        let _ = file
            .set_len(0)
            .and_then(|_| file.rewind())
            .and_then(|_| writeln!(file, "{}", std::process::id()));
        Ok(Self { _file: file })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn second_lock_is_refused_until_the_first_is_released() {
        let dir = tempfile::tempdir().unwrap();
        let first = InstanceLock::try_acquire(dir.path()).unwrap();
        let e = InstanceLock::try_acquire(dir.path()).unwrap_err();
        assert!(
            matches!(e, InstanceError::InUse(Some(p)) if p == std::process::id() as i32),
            "{e:?}"
        );
        // 待っている間に前のyokeが終われば開ける
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        let second = InstanceLock::acquire_within(dir.path(), Duration::from_secs(5)).unwrap();
        t.join().unwrap();
        drop(second);
        // 前回のファイルが残っているだけでは拒否しない
        assert!(dir.path().join("instance.lock").exists());
        InstanceLock::try_acquire(dir.path()).unwrap();
    }

    #[test]
    fn a_child_process_does_not_keep_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let lock = InstanceLock::try_acquire(dir.path()).unwrap();
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        drop(lock);
        let again = InstanceLock::try_acquire(dir.path());
        child.kill().unwrap();
        child.wait().unwrap();
        again.unwrap();
    }

    #[test]
    fn a_yoke_without_the_lock_is_found_by_its_socket() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("control.sock");
        let l = UnixListener::bind(&sock).unwrap();
        assert!(matches!(
            InstanceLock::try_acquire(dir.path()),
            Err(InstanceError::InUse(None))
        ));
        // 終了中に残る別の参照も再現する。並列テストの子プロセスへfork時に
        // 一時的に継承される場合もあるため、close直後の即時取得を要求しない。
        let inherited = l.try_clone().unwrap();
        drop(l);
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(inherited);
        });
        // 実際の起動と同じ待機経路を使う。最後の参照が閉じたあとの
        // ソケットファイルだけなら、使用中とみなさず取得できる。
        let lock = InstanceLock::acquire_within(dir.path(), Duration::from_secs(5));
        release.join().unwrap();
        assert!(sock.exists());
        lock.unwrap();
    }
}
