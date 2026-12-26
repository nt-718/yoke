//! エディタペイン（DEC-20261127-editor-pane）：ユーザーの nvim / vim を、ユーザーの設定のまま開くための解決。
//!
//! - 実行ファイルは設定（`paneEditor`：nvim／vim／絶対パス）と、ログインシェルの環境のPATHから決める。
//! - 環境はログインシェル（対話）に固定のスクリプト（`env -0` を出すだけ）を実行させて読む。
//!   ユーザー入力をシェルに渡さない。値はメモリだけに置き、DB・ログへ書かない。
//! - 起動は実行ファイル＋引数配列。ファイルは `--` の後ろに置く。

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

pub const DEFAULT_EDITOR: &str = "nvim";
/// 名前で指定できるエディタ（PATHから探す）
pub const NAMED_EDITORS: &[&str] = &["nvim", "vim"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    /// `--listen` のソケットで、開いているエディタへファイルを送れる
    Nvim,
    /// ファイルごとに開く（未保存の状態は分からない）
    Vim,
}

impl Flavor {
    pub fn of(program: &Path) -> Flavor {
        match program.file_name().and_then(|n| n.to_str()) {
            Some(n) if n == "nvim" || n.starts_with("nvim-") => Flavor::Nvim,
            _ => Flavor::Vim,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Flavor::Nvim => "nvim",
            Flavor::Vim => "vim",
        }
    }
}

/// 設定値の検証。nvim・vim・実在する実行可能ファイルの絶対パス（空は既定）。
pub fn validate_setting(s: &str) -> Result<(), String> {
    let s = s.trim();
    if s.is_empty() || NAMED_EDITORS.contains(&s) {
        return Ok(());
    }
    let p = Path::new(s);
    if !p.is_absolute() || s.split('/').any(|c| c == "..") {
        return Err(tr!(
            "エディタは nvim・vim か、実行ファイルの絶対パスで指定してください",
            "Set the editor to nvim, vim, or an absolute path to an executable"
        )
        .into());
    }
    if !is_executable(p) {
        return Err(trf!(
            "実行できるファイルではありません: {s}",
            "Not an executable file: {s}"
        ));
    }
    Ok(())
}

pub fn is_executable(p: &Path) -> bool {
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// PATH（`:` 区切り）から実行ファイルを探す。相対のフォルダは使わない。
pub fn find_in_path(name: &str, path: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return None;
    }
    path.split(':')
        .filter(|d| d.starts_with('/'))
        .map(|d| Path::new(d).join(name))
        .find(|p| is_executable(p))
}

/// 起動の引数。nvimはソケットで待ち受ける。行は `+N`、ファイルは `--` の後ろ。
/// ファイルの指定がないときは作業フォルダ（cwd）の `.` を開く（何も渡さないと空のバッファになり、
/// フォルダを開いたことが分からない。`.` ならnetrwや利用者のファイラー設定で一覧が出る）。
pub fn launch_args(
    flavor: Flavor,
    socket: Option<&Path>,
    file: Option<&Path>,
    line: Option<u32>,
) -> Vec<String> {
    let mut a = vec![];
    if let (Flavor::Nvim, Some(s)) = (flavor, socket) {
        a.push("--listen".to_string());
        a.push(s.to_string_lossy().to_string());
    }
    match file {
        Some(f) => {
            if let Some(n) = line.filter(|n| *n > 0) {
                a.push(format!("+{n}"));
            }
            a.push("--".to_string());
            a.push(f.to_string_lossy().to_string());
        }
        None => {
            a.push("--".to_string());
            a.push(".".to_string());
        }
    }
    a
}

/// 端末・シェルの状態に関わる変数（エディタへは引き継がない。PTY側で設定する）
const SKIP_ENV: &[&str] = &[
    "PWD",
    "OLDPWD",
    "SHLVL",
    "_",
    "TERM",
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "TERM_SESSION_ID",
    "COLORTERM",
    "COLUMNS",
    "LINES",
    "TMUX",
    "TMUX_PANE",
    "STY",
    "WINDOWID",
    "ITERM_SESSION_ID",
    "NVIM",
    "NVIM_LISTEN_ADDRESS",
    "VIMRUNTIME",
    "MYVIMRC",
];

/// エディタへ引き継ぐ変数だけにする。不正な名前・端末の状態・yoke/親セッションの変数は落とす。
pub fn filter_env(
    vars: impl IntoIterator<Item = (String, String)>,
    drop: &[&str],
) -> Vec<(String, String)> {
    vars.into_iter()
        .filter(|(k, _)| {
            let valid = !k.is_empty()
                && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !k.starts_with(|c: char| c.is_ascii_digit());
            valid
                && !SKIP_ENV.contains(&k.as_str())
                && !k.starts_with("YOKE_")
                && !drop.contains(&k.as_str())
        })
        .collect()
}

/// `env -0` の出力（印の後ろ）を変数の組にする（`filter_env` を通す）。PATHがなければ使わない。
pub fn parse_env0(out: &[u8], marker: &str, drop: &[&str]) -> Option<Vec<(String, String)>> {
    let text = String::from_utf8_lossy(out);
    let (_, tail) = text.rsplit_once(marker)?;
    let pairs = tail.split('\0').filter_map(|item| {
        let (k, v) = item.split_once('=')?;
        Some((k.trim_start_matches('\n').to_string(), v.to_string()))
    });
    let v = filter_env(pairs, drop);
    v.iter().any(|(k, _)| k == "PATH").then_some(v)
}

pub const ENV_MARKER: &str = "__YOKE_ENV__";

/// ログインシェルに渡す固定のスクリプト（rcが何か出力しても、印の後ろだけを読む）。
pub fn env_script() -> String {
    format!("printf '\\n{ENV_MARKER}'; /usr/bin/env -0")
}

/// ソケットを置くフォルダ（自分だけが読めるもの）。Unixソケットのパス長の上限（104バイト）に収まる場所を選ぶ。
pub fn socket_dir() -> std::io::Result<PathBuf> {
    let uid = unsafe { libc::getuid() };
    let tmp = std::env::temp_dir();
    let base = if tmp.to_string_lossy().len() <= 60 {
        tmp
    } else {
        PathBuf::from("/tmp")
    };
    let dir = base.join(format!("yoke-{uid}"));
    match std::fs::symlink_metadata(&dir) {
        Ok(m) => {
            use std::os::unix::fs::MetadataExt;
            if !m.is_dir() || m.uid() != uid {
                return Err(std::io::Error::other(tr!(
                    "エディタのソケット用フォルダを使えません（別の所有者かリンクです）",
                    "Can't use the editor socket folder (it has another owner or is a link)"
                )));
            }
            if m.permissions().mode() & 0o077 != 0 {
                std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
            }
        }
        Err(_) => {
            std::fs::create_dir_all(&dir)?;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_accepts_named_or_absolute_executable() {
        assert!(validate_setting("").is_ok());
        assert!(validate_setting("nvim").is_ok());
        assert!(validate_setting("vim").is_ok());
        assert!(validate_setting("/bin/sh").is_ok());
        for bad in [
            "emacs",
            "nvim -u NONE",
            "bin/sh",
            "/bin/../bin/sh",
            "/no/such/editor",
            "/etc/hosts",
        ] {
            assert!(validate_setting(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn finds_executable_only_in_absolute_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("nvim");
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(bin.join("vim"), "not executable").unwrap();
        let path = format!("relative:{}:/nonexistent", bin.display());
        assert_eq!(find_in_path("nvim", &path), Some(exe));
        assert_eq!(find_in_path("vim", &path), None);
        assert_eq!(find_in_path("../bin/nvim", &path), None);
    }

    #[test]
    fn args_put_file_after_double_dash() {
        let s = Path::new("/tmp/yoke-501/nv.sock");
        assert_eq!(
            launch_args(
                Flavor::Nvim,
                Some(s),
                Some(Path::new("/w/-rf x.rs")),
                Some(12)
            ),
            vec![
                "--listen",
                "/tmp/yoke-501/nv.sock",
                "+12",
                "--",
                "/w/-rf x.rs"
            ]
        );
        assert_eq!(
            launch_args(Flavor::Nvim, Some(s), None, Some(3)),
            vec!["--listen", "/tmp/yoke-501/nv.sock", "--", "."]
        );
        assert_eq!(
            launch_args(Flavor::Vim, Some(s), Some(Path::new("/w/a")), Some(0)),
            vec!["--", "/w/a"]
        );
        assert_eq!(launch_args(Flavor::Vim, None, None, None), vec!["--", "."]);
        assert_eq!(
            Flavor::of(Path::new("/opt/homebrew/bin/nvim")),
            Flavor::Nvim
        );
        assert_eq!(Flavor::of(Path::new("/usr/bin/vim")), Flavor::Vim);
    }

    #[test]
    fn parses_env_after_marker_and_drops_terminal_state() {
        let mut out = b"Welcome!\n\x1b[1mprompt noise\n".to_vec();
        out.extend_from_slice(format!("\n{ENV_MARKER}").as_bytes());
        for kv in [
            "PATH=/opt/homebrew/bin:/usr/bin",
            "LANG=ja_JP.UTF-8",
            "TERM=dumb",
            "SHLVL=2",
            "YOKE_DATA_DIR=/x",
            "CLAUDECODE=1",
            "MULTI=a\nb",
            "1BAD=x",
            "A-B=x",
            "GOPATH=/Users/u/go",
        ] {
            out.extend_from_slice(kv.as_bytes());
            out.push(0);
        }
        let v = parse_env0(&out, ENV_MARKER, &["CLAUDECODE"]).unwrap();
        let keys: Vec<&str> = v.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, vec!["PATH", "LANG", "MULTI", "GOPATH"]);
        assert_eq!(v[2].1, "a\nb");
        // 印がない・PATHがない出力は使わない
        assert!(parse_env0(b"PATH=/usr/bin\0", ENV_MARKER, &[]).is_none());
        assert!(parse_env0(format!("{ENV_MARKER}LANG=C\0").as_bytes(), ENV_MARKER, &[]).is_none());
    }

    #[test]
    fn socket_dir_is_private_and_short() {
        let d = socket_dir().unwrap();
        let m = std::fs::metadata(&d).unwrap();
        assert_eq!(m.permissions().mode() & 0o777, 0o700);
        assert!(d.join("nv-0123456789ab.sock").to_string_lossy().len() < 104);
    }
}
