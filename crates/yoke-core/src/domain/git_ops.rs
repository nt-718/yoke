//! Git操作（DEC-20261127-git-in-app）の純粋な部分：差分のハンク分割とハンク単位のパッチ、ログ・stash・進行中の操作の読み取り。

use sha2::{Digest, Sha256};
use yoke_i18n::tr;

/// 1ファイルの差分を、ヘッダー（diff/index/---/+++ 等）とハンクに分けたもの。
#[derive(Debug, Clone, PartialEq)]
pub struct FileDiff {
    pub header: Vec<String>,
    pub hunks: Vec<Hunk>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hunk {
    /// `@@ -a,b +c,d @@ ...` の行
    pub head: String,
    /// 本文（' ' '+' '-' '\' で始まる行）
    pub lines: Vec<String>,
    /// 内容から作るID（操作のときに、表示した差分と同じかを確かめる）
    pub id: String,
    /// 新しい側の開始行（エディタで開く位置）
    pub new_start: u32,
}

pub fn hunk_id(head: &str, lines: &[String]) -> String {
    let mut h = Sha256::new();
    h.update(head.as_bytes());
    for l in lines {
        h.update(b"\n");
        h.update(l.as_bytes());
    }
    hex::encode(&h.finalize()[..8])
}

fn new_start(head: &str) -> u32 {
    head.split_whitespace()
        .find(|t| t.starts_with('+'))
        .and_then(|t| t[1..].split(',').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// `git diff` の出力（1ファイル分）を分ける。ハンクがなければ空。
pub fn parse_file_diff(text: &str) -> FileDiff {
    let mut header = vec![];
    let mut hunks: Vec<Hunk> = vec![];
    let mut cur: Option<(String, Vec<String>)> = None;
    for line in text.split('\n') {
        if line.starts_with("@@") {
            if let Some((h, ls)) = cur.take() {
                hunks.push(Hunk {
                    id: hunk_id(&h, &ls),
                    new_start: new_start(&h),
                    head: h,
                    lines: ls,
                });
            }
            cur = Some((line.to_string(), vec![]));
        } else if let Some((_, ls)) = cur.as_mut() {
            if line.starts_with([' ', '+', '-', '\\']) {
                ls.push(line.to_string());
            }
        } else if !line.is_empty() {
            header.push(line.to_string());
        }
    }
    if let Some((h, ls)) = cur {
        hunks.push(Hunk {
            id: hunk_id(&h, &ls),
            new_start: new_start(&h),
            head: h,
            lines: ls,
        });
    }
    FileDiff { header, hunks }
}

/// ハンク単位で適用できない差分（ファイルの追加・削除・名前の変更・バイナリ・モードの変更）なら理由。
pub fn hunk_unsupported(d: &FileDiff) -> Option<&'static str> {
    for h in &d.header {
        if h.starts_with("new file") || h.starts_with("deleted file") {
            return Some(tr!(
                "ファイルの追加・削除は、ファイル単位で操作してください",
                "Stage or discard added and deleted files as whole files"
            ));
        }
        if h.starts_with("rename ") || h.starts_with("copy ") || h.starts_with("similarity") {
            return Some(tr!(
                "名前の変更は、ファイル単位で操作してください",
                "Stage or discard renames as whole files"
            ));
        }
        if h.starts_with("Binary") || h.starts_with("GIT binary") {
            return Some(tr!(
                "バイナリファイルは、ファイル単位で操作してください",
                "Stage or discard binary files as whole files"
            ));
        }
        if h.starts_with("old mode") || h.starts_with("new mode") {
            return Some(tr!(
                "モードの変更を含むため、ファイル単位で操作してください",
                "Includes a mode change; stage or discard the whole file"
            ));
        }
    }
    None
}

/// 1つのハンクだけのパッチ（`git apply` に渡す）。
pub fn hunk_patch(d: &FileDiff, hunk: &Hunk) -> String {
    let mut out = String::new();
    for h in &d.header {
        out.push_str(h);
        out.push('\n');
    }
    out.push_str(&hunk.head);
    out.push('\n');
    for l in &hunk.lines {
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// コミット履歴の1件。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    pub short: String,
    pub author: String,
    pub date: String,
    pub refs: Vec<String>,
    pub subject: String,
    /// upstreamへまだpushしていない
    pub unpushed: bool,
}

/// `git log` の書式（区切りは \x1f、レコードは \x1e）
pub const LOG_FORMAT: &str = "--format=%H%x1f%h%x1f%an%x1f%aI%x1f%D%x1f%s%x1e";

pub fn parse_log(out: &str) -> Vec<Commit> {
    out.split('\x1e')
        .filter_map(|rec| {
            let rec = rec.trim_start_matches('\n');
            let f: Vec<&str> = rec.split('\x1f').collect();
            if f.len() < 6 || f[0].is_empty() {
                return None;
            }
            Some(Commit {
                hash: f[0].to_string(),
                short: f[1].to_string(),
                author: f[2].to_string(),
                date: f[3].to_string(),
                refs: f[4]
                    .split(", ")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
                subject: f[5].to_string(),
                unpushed: false,
            })
        })
        .collect()
}

/// `git stash list --format=%gd%x1f%s` の1件。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Stash {
    pub index: u32,
    pub message: String,
}

pub fn parse_stash_list(out: &str) -> Vec<Stash> {
    out.lines()
        .filter_map(|l| {
            let (r, m) = l.split_once('\x1f')?;
            let n = r.strip_prefix("stash@{")?.strip_suffix('}')?.parse().ok()?;
            Some(Stash {
                index: n,
                message: m.to_string(),
            })
        })
        .collect()
}

/// `git rev-list --left-right --count HEAD...@{u}` → (ahead, behind)
pub fn parse_ahead_behind(out: &str) -> Option<(u32, u32)> {
    let mut it = out.split_whitespace();
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

/// 進行中の操作（.git の中の目印から）。
pub fn in_progress(exists: impl Fn(&str) -> bool) -> Option<&'static str> {
    if exists("rebase-merge") || exists("rebase-apply") {
        Some("rebase")
    } else if exists("MERGE_HEAD") {
        Some("merge")
    } else if exists("CHERRY_PICK_HEAD") {
        Some("cherry-pick")
    } else if exists("REVERT_HEAD") {
        Some("revert")
    } else {
        None
    }
}

/// コミットメッセージ：前後の空白を落とし、空・長すぎ・NULを拒否する。
pub fn commit_message(msg: &str) -> Result<String, &'static str> {
    let m = msg.trim().replace("\r\n", "\n");
    if m.is_empty() {
        return Err(tr!(
            "コミットメッセージを入力してください",
            "Enter a commit message"
        ));
    }
    if m.len() > 64 * 1024 || m.contains('\0') {
        return Err(tr!(
            "コミットメッセージが長すぎるか、使えない文字を含んでいます",
            "The commit message is too long or has invalid characters"
        ));
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/src/a b.rs b/src/a b.rs\nindex 111..222 100644\n--- a/src/a b.rs\n+++ b/src/a b.rs\n@@ -1,3 +1,4 @@ fn main\n a\n+b\n c\n d\n@@ -10,2 +11,2 @@\n-x\n+y\n z\n\\ No newline at end of file\n";

    #[test]
    fn splits_hunks_and_builds_single_hunk_patch() {
        let d = parse_file_diff(DIFF);
        assert_eq!(d.header.len(), 4);
        assert_eq!(d.hunks.len(), 2);
        assert_eq!(d.hunks[0].new_start, 1);
        assert_eq!(d.hunks[1].new_start, 11);
        assert_eq!(
            d.hunks[1].lines.last().unwrap(),
            "\\ No newline at end of file"
        );
        assert_ne!(d.hunks[0].id, d.hunks[1].id);
        let p = hunk_patch(&d, &d.hunks[1]);
        assert!(p.starts_with("diff --git a/src/a b.rs b/src/a b.rs\nindex 111..222 100644\n--- a/src/a b.rs\n+++ b/src/a b.rs\n@@ -10,2 +11,2 @@\n-x\n+y\n"));
        assert!(!p.contains("+b\n"));
        // 同じ内容なら同じID（表示と操作の間に変わったかを確かめられる）
        assert_eq!(parse_file_diff(DIFF).hunks[0].id, d.hunks[0].id);
        let changed = DIFF.replace("+b", "+B");
        assert_ne!(parse_file_diff(&changed).hunks[0].id, d.hunks[0].id);
        assert_eq!(hunk_unsupported(&d), None);
        assert!(parse_file_diff("").hunks.is_empty());
    }

    #[test]
    fn whole_file_changes_are_not_split() {
        for h in [
            "new file mode 100644",
            "deleted file mode 100644",
            "rename from a",
            "similarity index 90%",
            "Binary files a and b differ",
            "old mode 100644",
        ] {
            let d = parse_file_diff(&format!("diff --git a/x b/x\n{h}\n@@ -1 +1 @@\n-a\n+b\n"));
            assert!(hunk_unsupported(&d).is_some(), "{h}");
        }
    }

    #[test]
    fn parses_log_stash_and_counts() {
        let out = "aaaa\x1faa\x1fYamada\x1f2026-11-27T10:00:00+09:00\x1fHEAD -> fix/x, origin/fix/x\x1ffix: 直す\x1e\nbbbb\x1fbb\x1fSato\x1f2026-11-26T10:00:00+09:00\x1f\x1finit\x1e\n";
        let c = parse_log(out);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].refs, vec!["HEAD -> fix/x", "origin/fix/x"]);
        assert_eq!(c[0].subject, "fix: 直す");
        assert!(c[1].refs.is_empty());
        let s =
            parse_stash_list("stash@{0}\x1fWIP on main: abc\nstash@{12}\x1fOn x: memo\nbroken\n");
        assert_eq!(
            s,
            vec![
                Stash {
                    index: 0,
                    message: "WIP on main: abc".into()
                },
                Stash {
                    index: 12,
                    message: "On x: memo".into()
                }
            ]
        );
        assert_eq!(parse_ahead_behind("3\t1\n"), Some((3, 1)));
        assert_eq!(parse_ahead_behind(""), None);
    }

    #[test]
    fn detects_operation_in_progress() {
        assert_eq!(in_progress(|p| p == "MERGE_HEAD"), Some("merge"));
        assert_eq!(
            in_progress(|p| p == "rebase-merge" || p == "MERGE_HEAD"),
            Some("rebase")
        );
        assert_eq!(in_progress(|_| false), None);
    }

    #[test]
    fn commit_message_is_trimmed_and_required() {
        assert_eq!(
            commit_message("  fix: a\r\n\r\nbody \n").unwrap(),
            "fix: a\n\nbody"
        );
        assert!(commit_message(" \n ").is_err());
        assert!(commit_message("a\0b").is_err());
    }
}
