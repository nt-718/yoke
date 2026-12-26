//! 外部アプリ（エディタ・ターミナル・Finder）でフォルダ/ファイルを開く。
//! 許可リストにあるアプリだけを、解決したアプリ本体の絶対パスと対象の絶対パスを引数配列にして
//! `/usr/bin/open` で起動する。シェル文字列は組み立てない。
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use yoke_i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKind {
    Editor,
    Terminal,
    Finder,
    /// macOSでその種類のファイルに関連付けられたアプリ（`open <file>`）。
    /// 任意のファイルを実行させないよう、HTMLファイルにだけ使う（呼び出し側で確かめる。DEC-20261129-safe-html-view）
    Default,
}

impl AppKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AppKind::Editor => "editor",
            AppKind::Terminal => "terminal",
            AppKind::Finder => "finder",
            AppKind::Default => "default",
        }
    }
}

#[derive(Debug)]
pub struct KnownApp {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: AppKind,
    /// 検索フォルダからの相対パス（最初に見つかったものを使う）
    pub bundles: &'static [&'static str],
}

impl KnownApp {
    pub fn label(&self) -> &'static str {
        match self.id {
            "terminal" => tr!("ターミナル", "Terminal"),
            "default" => tr!("既定のアプリ", "Default app"),
            _ => self.label,
        }
    }
}

pub const KNOWN_APPS: &[KnownApp] = &[
    KnownApp {
        id: "cursor",
        label: "Cursor",
        kind: AppKind::Editor,
        bundles: &["Cursor.app"],
    },
    KnownApp {
        id: "vscode",
        label: "VS Code",
        kind: AppKind::Editor,
        bundles: &["Visual Studio Code.app"],
    },
    KnownApp {
        id: "windsurf",
        label: "Windsurf",
        kind: AppKind::Editor,
        bundles: &["Windsurf.app"],
    },
    KnownApp {
        id: "zed",
        label: "Zed",
        kind: AppKind::Editor,
        bundles: &["Zed.app"],
    },
    KnownApp {
        id: "sublime",
        label: "Sublime Text",
        kind: AppKind::Editor,
        bundles: &["Sublime Text.app"],
    },
    KnownApp {
        id: "terminal",
        label: "Terminal",
        kind: AppKind::Terminal,
        bundles: &["Utilities/Terminal.app", "Terminal.app"],
    },
    KnownApp {
        id: "iterm",
        label: "iTerm",
        kind: AppKind::Terminal,
        bundles: &["iTerm.app"],
    },
    KnownApp {
        id: "ghostty",
        label: "Ghostty",
        kind: AppKind::Terminal,
        bundles: &["Ghostty.app"],
    },
    KnownApp {
        id: "warp",
        label: "Warp",
        kind: AppKind::Terminal,
        bundles: &["Warp.app"],
    },
    KnownApp {
        id: "finder",
        label: "Finder",
        kind: AppKind::Finder,
        bundles: &[],
    },
    KnownApp {
        id: "default",
        label: "Default app",
        kind: AppKind::Default,
        bundles: &[],
    },
];

pub const OPEN: &str = "/usr/bin/open";

pub fn find(id: &str) -> Option<&'static KnownApp> {
    KNOWN_APPS.iter().find(|a| a.id == id)
}

/// アプリを探すフォルダ。ユーザーの ~/Applications も含める。
pub fn search_dirs(home: Option<&Path>) -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from("/Applications")];
    if let Some(h) = home {
        v.push(h.join("Applications"));
    }
    v.push(PathBuf::from("/System/Applications"));
    v
}

/// アプリ本体（.app）の絶対パス。Finder・既定のアプリは常に使えるのでNone（パス不要）を返す。
pub fn resolve(app: &KnownApp, dirs: &[PathBuf]) -> Option<PathBuf> {
    for d in dirs {
        for b in app.bundles {
            let p = d.join(b);
            if p.join("Contents").is_dir() {
                return Some(p);
            }
        }
    }
    None
}

pub fn available(app: &KnownApp, dirs: &[PathBuf]) -> bool {
    matches!(app.kind, AppKind::Finder | AppKind::Default) || resolve(app, dirs).is_some()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenCommand {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

/// 起動コマンドを組み立てる（副作用なし）。
/// - エディタ：フォルダ/ファイルをそのまま渡す
/// - ターミナル：ファイルが指定されたら親フォルダで開く
/// - Finder：フォルダは開き、ファイルはFinder上で選択表示する
pub fn build(
    app: &KnownApp,
    app_path: Option<&Path>,
    target: &Path,
    target_is_dir: bool,
) -> Option<OpenCommand> {
    let program = PathBuf::from(OPEN);
    let args: Vec<OsString> = match app.kind {
        AppKind::Finder => {
            if target_is_dir {
                vec![target.into()]
            } else {
                vec!["-R".into(), target.into()]
            }
        }
        AppKind::Terminal => {
            let dir = if target_is_dir {
                target.to_path_buf()
            } else {
                target.parent()?.to_path_buf()
            };
            vec!["-a".into(), app_path?.into(), dir.into()]
        }
        AppKind::Editor => vec!["-a".into(), app_path?.into(), target.into()],
        AppKind::Default if !target_is_dir => vec![target.into()],
        AppKind::Default => return None,
    };
    Some(OpenCommand { program, args })
}

/// 起動する。`open` は短時間で戻るので終了まで待ち、失敗理由（stderr）を返す。
pub fn launch(cmd: &OpenCommand) -> io::Result<()> {
    let out = Command::new(&cmd.program)
        .args(&cmd.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(&out.stderr);
        Err(io::Error::other(
            msg.lines()
                .next()
                .unwrap_or(tr!("open が失敗しました", "open failed"))
                .to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_only_real_bundles_and_finder_is_always_available() {
        let tmp = tempfile::tempdir().unwrap();
        let apps = tmp.path().join("Applications");
        std::fs::create_dir_all(apps.join("Cursor.app/Contents")).unwrap();
        // Contentsのない名前だけのフォルダはアプリとみなさない
        std::fs::create_dir_all(apps.join("Zed.app")).unwrap();
        let dirs = vec![apps.clone()];
        assert_eq!(
            resolve(find("cursor").unwrap(), &dirs),
            Some(apps.join("Cursor.app"))
        );
        assert_eq!(resolve(find("zed").unwrap(), &dirs), None);
        assert!(!available(find("vscode").unwrap(), &dirs));
        assert!(available(find("finder").unwrap(), &dirs));
        assert!(find("bash").is_none());
    }

    #[test]
    fn builds_argv_without_shell() {
        let app = Path::new("/Applications/Cursor.app");
        let dir = Path::new("/Users/me/my repo; rm -rf ~");
        let c = build(find("cursor").unwrap(), Some(app), dir, true).unwrap();
        assert_eq!(c.program, PathBuf::from("/usr/bin/open"));
        assert_eq!(
            c.args,
            vec![
                OsString::from("-a"),
                OsString::from("/Applications/Cursor.app"),
                OsString::from("/Users/me/my repo; rm -rf ~"),
            ]
        );
        // ターミナルはファイルの親フォルダで開く
        let f = Path::new("/w/src/main.rs");
        let t = build(
            find("warp").unwrap(),
            Some(Path::new("/Applications/Warp.app")),
            f,
            false,
        )
        .unwrap();
        assert_eq!(t.args[2], OsString::from("/w/src"));
        // Finderはファイルを選択表示
        let fi = build(find("finder").unwrap(), None, f, false).unwrap();
        assert_eq!(fi.args, vec![OsString::from("-R"), OsString::from(f)]);
        // 既定のアプリはファイルだけ（フォルダは組み立てない）
        let h = Path::new("/w/out/report.html");
        let d = build(find("default").unwrap(), None, h, false).unwrap();
        assert_eq!(d.args, vec![OsString::from(h)]);
        assert!(build(find("default").unwrap(), None, Path::new("/w"), true).is_none());
        assert!(available(find("default").unwrap(), &[]));
        // アプリのパスが解決できないエディタは組み立てない
        assert!(build(find("vscode").unwrap(), None, f, false).is_none());
    }
}
