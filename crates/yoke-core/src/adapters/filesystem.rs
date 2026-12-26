//! ファイル操作の副作用。hash条件付きの原子的保存（同一フォルダのtemp→fsync→rename）、
//! ルート外参照（symlink/..）の検査、スキルbundleの安全なコピー。

use crate::util::sha256_hex;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use yoke_i18n::trf;

#[derive(Debug, Clone)]
pub struct FileSnapshot {
    pub bytes: Vec<u8>,
    pub hash: String,
    pub mtime: Option<String>,
}

pub const MAX_TEXT_FILE: u64 = 4 * 1024 * 1024;

pub fn mtime_str(meta: &fs::Metadata) -> Option<String> {
    meta.modified()
        .ok()
        .map(|t| crate::util::ts(&chrono::DateTime::<chrono::Utc>::from(t)))
}

/// ファイルを読み、hashとmtimeを返す。存在しなければNone。
pub fn read_snapshot(path: &Path) -> io::Result<Option<FileSnapshot>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if meta.is_dir() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "directory"));
    }
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_TEXT_FILE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file too large"));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    File::open(path)?.read_to_end(&mut bytes)?;
    let hash = sha256_hex(&bytes);
    Ok(Some(FileSnapshot {
        bytes,
        hash,
        mtime: mtime_str(&meta),
    }))
}

pub fn current_hash(path: &Path) -> io::Result<Option<String>> {
    Ok(read_snapshot(path)?.map(|s| s.hash))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expected {
    /// ファイルが存在しないこと
    Absent,
    /// 現在のhashが一致すること
    Hash(String),
}

#[derive(Debug)]
pub enum WriteError {
    /// 期待した状態と異なる（外部編集等）。原本は変更していない。
    Conflict {
        current_hash: Option<String>,
    },
    Io(io::Error),
}

impl From<io::Error> for WriteError {
    fn from(e: io::Error) -> Self {
        WriteError::Io(e)
    }
}

fn check_expected(path: &Path, expected: &Expected) -> Result<(), WriteError> {
    let cur = current_hash(path)?;
    let ok = match (expected, &cur) {
        (Expected::Absent, None) => true,
        (Expected::Hash(h), Some(c)) => h == c,
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(WriteError::Conflict { current_hash: cur })
    }
}

/// hash条件付きの原子的保存。成功時は新しいhashを返す。
/// 失敗時（Conflict/Io）、原本は変更されていない（tempは削除する）。
pub fn atomic_write(path: &Path, bytes: &[u8], expected: &Expected) -> Result<String, WriteError> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent"))?;
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        // symlinkを置換すると参照関係が壊れるため、実体を書き換える
        let target = fs::canonicalize(path)?;
        return atomic_write(&target, bytes, expected);
    }
    check_expected(path, expected)?;
    let mode = fs::metadata(path).ok().map(|m| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            m.permissions().mode()
        }
        #[cfg(not(unix))]
        {
            let _ = m;
            0o644
        }
    });
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(
        ".{name}.yoke-tmp-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let result = (|| -> Result<String, WriteError> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        #[cfg(unix)]
        if let Some(mode) = mode {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&tmp, fs::Permissions::from_mode(mode & 0o7777))?;
        }
        drop(f);
        // rename直前に再確認（外部編集との競合窓を狭める）
        check_expected(path, expected)?;
        fs::rename(&tmp, path)?;
        if let Ok(d) = File::open(parent) {
            let _ = d.sync_all();
        }
        Ok(sha256_hex(bytes))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// アプリ専用ファイル（ユーザーのみ読書き）を書く。
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(bytes)?;
    f.sync_all()
}

/// 相対パスがルート内に収まるか（..や絶対パスを拒否）。
pub fn safe_relative(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(x) => out.push(x),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

pub fn is_within(root: &Path, candidate: &Path) -> bool {
    match (fs::canonicalize(root), fs::canonicalize(candidate)) {
        (Ok(r), Ok(c)) => c.starts_with(&r),
        _ => false,
    }
}

#[derive(Debug, Clone)]
pub struct BundleEntry {
    pub rel_path: String,
    pub size: u64,
    pub is_symlink: bool,
    pub escapes_root: bool,
    pub executable: bool,
    pub hash: Option<String>,
}

/// スキルbundleを走査する（symlinkは辿らない）。上限件数・サイズを超えたら打ち切る。
pub fn walk_bundle(root: &Path, max_files: usize) -> io::Result<Vec<BundleEntry>> {
    let canon_root = fs::canonicalize(root)?;
    let mut out = vec![];
    let mut stack = vec![PathBuf::new()];
    while let Some(rel_dir) = stack.pop() {
        let dir = root.join(&rel_dir);
        let mut entries: Vec<_> = fs::read_dir(&dir)?.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name();
            let name_s = name.to_string_lossy();
            if name_s == ".DS_Store" || name_s.starts_with(".yoke-") || name_s == ".git" {
                continue;
            }
            let rel = rel_dir.join(&name);
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            let meta = fs::symlink_metadata(e.path())?;
            if meta.file_type().is_symlink() {
                let escapes = match fs::canonicalize(e.path()) {
                    Ok(t) => !t.starts_with(&canon_root),
                    Err(_) => true,
                };
                out.push(BundleEntry {
                    rel_path: rel_s,
                    size: 0,
                    is_symlink: true,
                    escapes_root: escapes,
                    executable: false,
                    hash: None,
                });
            } else if meta.is_dir() {
                stack.push(rel);
            } else if meta.is_file() {
                #[cfg(unix)]
                let exec = {
                    use std::os::unix::fs::PermissionsExt;
                    meta.permissions().mode() & 0o111 != 0
                };
                #[cfg(not(unix))]
                let exec = false;
                let hash = if meta.len() <= MAX_TEXT_FILE {
                    let mut b = vec![];
                    File::open(e.path())?.read_to_end(&mut b)?;
                    Some(sha256_hex(&b))
                } else {
                    None
                };
                out.push(BundleEntry {
                    rel_path: rel_s,
                    size: meta.len(),
                    is_symlink: false,
                    escapes_root: false,
                    executable: exec,
                    hash,
                });
            }
            if out.len() >= max_files {
                return Ok(out);
            }
        }
    }
    out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(out)
}

/// bundle全体のhash（相対パス＋内容hashから）。
pub fn bundle_hash(entries: &[BundleEntry]) -> String {
    let mut s = String::new();
    for e in entries {
        s.push_str(&e.rel_path);
        s.push('\0');
        s.push_str(
            e.hash
                .as_deref()
                .unwrap_or(if e.is_symlink { "symlink" } else { "large" }),
        );
        s.push('\n');
    }
    sha256_hex(s.as_bytes())
}

/// bundleを新しいフォルダへコピーする。symlinkと..を含むエントリは拒否する。
/// dstは存在してはならない。tempへコピーしてからrenameする。
pub fn copy_bundle(src_root: &Path, dst: &Path, entries: &[BundleEntry]) -> io::Result<()> {
    if dst.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination exists",
        ));
    }
    let parent = dst
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent"))?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".yoke-tmp-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&tmp)?;
    let res = (|| -> io::Result<()> {
        for e in entries {
            if e.is_symlink {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    trf!(
                        "symlinkは配置しません: {}",
                        "Symlinks aren't deployed: {}",
                        e.rel_path
                    ),
                ));
            }
            let rel = safe_relative(&e.rel_path)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path escapes root"))?;
            let from = src_root.join(&rel);
            if !is_within(src_root, &from) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "source escapes root",
                ));
            }
            let to = tmp.join(&rel);
            if let Some(p) = to.parent() {
                fs::create_dir_all(p)?;
            }
            fs::copy(&from, &to)?;
        }
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, dst)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_respects_expected_hash() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.md");
        let h1 = atomic_write(&p, b"one", &Expected::Absent).unwrap();
        assert!(matches!(
            atomic_write(&p, b"x", &Expected::Absent),
            Err(WriteError::Conflict { .. })
        ));
        // 外部編集
        fs::write(&p, b"external").unwrap();
        match atomic_write(&p, b"two", &Expected::Hash(h1)) {
            Err(WriteError::Conflict { current_hash }) => {
                assert_eq!(current_hash, Some(sha256_hex(b"external")))
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            fs::read(&p).unwrap(),
            b"external",
            "original must be preserved"
        );
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("yoke-tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn preserves_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.sh");
        fs::write(&p, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o750)).unwrap();
        atomic_write(
            &p,
            b"#!/bin/sh\necho\n",
            &Expected::Hash(sha256_hex(b"#!/bin/sh\n")),
        )
        .unwrap();
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o750
        );
    }

    #[cfg(unix)]
    #[test]
    fn bundle_walk_flags_escaping_symlinks_and_copy_refuses_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skill");
        fs::create_dir_all(root.join("scripts")).unwrap();
        fs::write(root.join("SKILL.md"), "---\nname: s\n---\n").unwrap();
        fs::write(root.join("scripts/run.sh"), "echo").unwrap();
        std::os::unix::fs::symlink("/etc/hosts", root.join("evil")).unwrap();
        let entries = walk_bundle(&root, 1000).unwrap();
        let evil = entries.iter().find(|e| e.rel_path == "evil").unwrap();
        assert!(evil.is_symlink && evil.escapes_root);
        assert!(copy_bundle(&root, &dir.path().join("out"), &entries).is_err());
        assert!(!dir.path().join("out").exists());
        let safe: Vec<_> = entries.into_iter().filter(|e| !e.is_symlink).collect();
        copy_bundle(&root, &dir.path().join("out"), &safe).unwrap();
        assert!(dir.path().join("out/scripts/run.sh").exists());
        assert!(safe_relative("../x").is_none());
        assert!(safe_relative("/etc").is_none());
        assert_eq!(safe_relative("a/./b").unwrap(), PathBuf::from("a/b"));
    }
}
