//! 作業フォルダの外のファイルを開いてよいか（DEC-20261203-open-outside-files）。
//! チャットに出た絶対パス（`~/Desktop/a.md`・`/private/tmp/…/b.md` など）を、ファイル表示・エディタ・外部エディタで開くための判定。
//! 画面（WebView）から渡るパスは信頼しないので、開けるのはホームフォルダと一時フォルダの、秘密が置かれにくい場所に限る。
//! パスは symlink を解決した実体を受け取る（純粋関数。ファイルには触れない）。

use std::path::{Component, Path, PathBuf};
use yoke_i18n::tr;

/// ホームの隠しフォルダのうち、開いてよいもの（AIが計画・メモを書く場所）。中の隠しファイルは開かない
const HOME_HIDDEN_OK: &[&str] = &[".claude", ".codex"];

/// 秘密の鍵・認証情報に使われる名前（小文字で比べる）
const SECRET_EXT: &[&str] = &[
    "pem",
    "key",
    "p12",
    "pfx",
    "keychain",
    "keychain-db",
    "kdbx",
    "gpg",
    "asc",
];
const SECRET_PREFIX: &[&str] = &[
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "credentials",
    "secrets.",
];

/// 開けない理由（開いてよければ None）。real・home・data・temps は実体のパス。
/// temps は一時フォルダ（`/private/tmp`・`$TMPDIR` の実体）。
pub fn problem(
    real: &Path,
    home: Option<&Path>,
    data: &Path,
    temps: &[PathBuf],
) -> Option<&'static str> {
    // APFSは既定で大文字小文字を区別しないので、小文字で比べる
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let p = low(real);
    if !p.is_absolute() {
        return Some(tr!("絶対パスではありません", "it isn't an absolute path"));
    }
    if p.starts_with(low(data)) {
        return Some(tr!(
            "yokeのデータのフォルダの中です",
            "it is inside yoke's data folder"
        ));
    }
    let under_home = home
        .map(low)
        .and_then(|h| p.strip_prefix(&h).ok().map(Path::to_path_buf));
    let under_temp = temps
        .iter()
        .find_map(|t| p.strip_prefix(low(t)).ok().map(Path::to_path_buf));
    let (rel, in_home) = match (under_home, under_temp) {
        (Some(r), _) => (r, true),
        (None, Some(r)) => (r, false),
        (None, None) => {
            return Some(tr!(
                "ホームフォルダと一時フォルダの外です",
                "it is outside your home folder and the temporary folders"
            ));
        }
    };
    let names: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    if names.is_empty() {
        return Some(tr!("ファイルではありません", "it isn't a file"));
    }
    if in_home && names[0] == "library" {
        return Some(tr!(
            "ホームのライブラリフォルダの中です",
            "it is inside your Library folder"
        ));
    }
    for (i, n) in names.iter().enumerate() {
        let allowed = in_home && i == 0 && names.len() > 1 && HOME_HIDDEN_OK.contains(&n.as_str());
        if n.starts_with('.') && !allowed {
            return Some(tr!(
                "隠しフォルダ・隠しファイル（. で始まるもの）です",
                "it is a hidden folder or file (starting with .)"
            ));
        }
    }
    let file = names.last().map(String::as_str).unwrap_or("");
    let ext = file.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if SECRET_EXT.contains(&ext) || SECRET_PREFIX.iter().any(|s| file.starts_with(s)) {
        return Some(tr!(
            "鍵・認証情報に使われる名前のファイルです",
            "its name is one used for keys or credentials"
        ));
    }
    None
}

/// 参照が作業フォルダの外を指す形か（絶対パスか `~/`）
pub fn is_absolute_ref(reference: &str) -> bool {
    reference.starts_with('/') || reference.starts_with("~/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(p: &str) -> bool {
        let home = Path::new("/Users/me");
        let data = Path::new("/Users/me/Library/Application Support/app.yoke.desktop/real");
        let temps = vec![
            PathBuf::from("/private/tmp"),
            PathBuf::from("/private/var/folders/ab/xyz/T"),
        ];
        problem(Path::new(p), Some(home), data, &temps).is_none()
    }

    #[test]
    fn opens_documents_in_home_and_temp() {
        assert!(ok("/Users/me/Desktop/AI-201_review_round3.md"));
        assert!(ok("/Users/me/dev/other-repo/src/a.ts"));
        assert!(ok("/Users/me/.claude/plans/plan.md"));
        assert!(ok("/Users/me/.codex/notes.md"));
        assert!(ok("/private/tmp/claude-501/scratch/out.csv"));
        assert!(ok("/private/var/folders/ab/xyz/T/report.html"));
        // 大文字小文字の違いは同じ場所として扱う
        assert!(ok("/USERS/me/Desktop/a.md"));
    }

    #[test]
    fn refuses_secrets_system_and_data() {
        for p in [
            "/Users/me/.ssh/config",
            "/Users/me/.aws/credentials",
            "/Users/me/.config/gh/hosts.yml",
            "/Users/me/.claude/.credentials.json",
            "/Users/me/.claude",
            "/Users/me/dev/app/.env",
            "/Users/me/dev/app/.git/config",
            "/Users/me/Library/Keychains/login.keychain-db",
            "/Users/me/Library/Application Support/app.yoke.desktop/real/yoke.sqlite",
            "/Users/me/dev/certs/server.pem",
            "/Users/me/dev/keys/id_ed25519",
            "/Users/me/Downloads/credentials.json",
            "/etc/hosts",
            "/private/etc/passwd",
            "/Users/other/Desktop/a.md",
            "/Users/me",
            "relative/a.md",
        ] {
            assert!(!ok(p), "{p} は開けないはず");
        }
    }

    #[test]
    fn absolute_ref_shapes() {
        assert!(is_absolute_ref("/Users/me/a.md"));
        assert!(is_absolute_ref("~/Desktop/a.md"));
        assert!(!is_absolute_ref("src/a.ts"));
        assert!(!is_absolute_ref("~a.md"));
    }
}
