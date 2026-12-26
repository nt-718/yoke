//! ファイル表示（DEC-20261129-file-viewers・DEC-20261129-safe-html-view・DEC-20261129-view-text-files）で扱う種類と、中身の確認（純粋）。
//! 画面へ渡すのは登録済みの作業フォルダの中の、この種類のファイルだけ（WebViewに汎用のファイル読取を公開しない）。

use super::attachment::sniff_image;
use yoke_i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Markdown,
    Csv,
    Pdf,
    Image,
    /// HTML。画面ではスクリプトを動かさない sandbox の iframe で描く（DEC-20261129-safe-html-view）
    Html,
    /// そのほかの文字のファイル（コード・設定など）。文字のまま表示する（DEC-20261129-view-text-files）
    Text,
}

const MIB: u64 = 1024 * 1024;

impl FileKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FileKind::Markdown => "markdown",
            FileKind::Csv => "csv",
            FileKind::Pdf => "pdf",
            FileKind::Image => "image",
            FileKind::Html => "html",
            FileKind::Text => "text",
        }
    }

    /// 表示する大きさの上限（超えるものは読まずに断る）
    pub fn max_bytes(self) -> u64 {
        match self {
            FileKind::Markdown => 2 * MIB,
            FileKind::Csv => 10 * MIB,
            FileKind::Pdf => 40 * MIB,
            FileKind::Image => 20 * MIB,
            FileKind::Html => 5 * MIB,
            FileKind::Text => 5 * MIB,
        }
    }
}

/// 表示する種類。整えて表示する種類（kind_of）でなければ、文字のファイルとして扱う。
pub fn view_kind(path: &str) -> FileKind {
    kind_of(path).unwrap_or(FileKind::Text)
}

/// 整えて表示する種類を拡張子から決める。対象外は None。
pub fn kind_of(path: &str) -> Option<FileKind> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    Some(match ext.to_ascii_lowercase().as_str() {
        "md" | "markdown" | "mdx" => FileKind::Markdown,
        "csv" | "tsv" => FileKind::Csv,
        "pdf" => FileKind::Pdf,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => FileKind::Image,
        "html" | "htm" => FileKind::Html,
        _ => return None,
    })
}

/// 拡張子から文字のファイルではないと分かるもの（一覧に出しても開けない）
const BINARY_EXT: &[&str] = &[
    "ico", "icns", "bmp", "tif", "tiff", "heic", "psd", "ai", "woff", "woff2", "ttf", "otf", "eot",
    "zip", "gz", "tgz", "bz2", "xz", "zst", "tar", "7z", "rar", "jar", "war", "class", "o", "a",
    "so", "dylib", "dll", "exe", "bin", "wasm", "pyc", "mp3", "mp4", "m4a", "mov", "wav", "avi",
    "webm", "ogg", "flac", "mkv", "sqlite", "sqlite3", "db", "xlsx", "xls", "docx", "doc", "pptx",
    "ppt", "key", "numbers", "pages", "dmg", "pkg", "iso",
];

/// 「ファイルを開く」の一覧（⌘P・ファイルの検索。DEC-20261221-quick-open-files）に出すか。整えて表示する種類と、
/// 拡張子から文字でないと分からないもの（コード・設定・拡張子なし）。最終的な判定は開くときの `check_content`。
pub fn listable(path: &str) -> bool {
    if kind_of(path).is_some() {
        return true;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => {
            !BINARY_EXT.contains(&ext.to_ascii_lowercase().as_str())
        }
        _ => !name.is_empty(),
    }
}

/// 拡張子と中身が合うかを確かめ、MIMEを返す。合わなければ利用者向けの理由。
pub fn check_content(path: &str, kind: FileKind, bytes: &[u8]) -> Result<&'static str, String> {
    match kind {
        FileKind::Markdown => Ok("text/markdown"),
        FileKind::Csv => Ok("text/csv"),
        FileKind::Html => Ok("text/html"),
        FileKind::Text => {
            let utf16 = bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]);
            // gitと同じく、先頭にNULがあれば文字のファイルではないとみなす
            if !utf16 && bytes[..bytes.len().min(8000)].contains(&0) {
                return Err(tr!(
                    "文字のファイルではないため、yokeの中では表示できません",
                    "Can't be shown in yoke because it isn't a text file"
                )
                .into());
            }
            Ok("text/plain")
        }
        FileKind::Pdf => {
            // ヘッダーの前に余分なバイトがあるPDFもある（先頭1024バイトまで）
            let head = &bytes[..bytes.len().min(1024)];
            if head.windows(5).any(|w| w == b"%PDF-") {
                Ok("application/pdf")
            } else {
                Err(tr!(
                    "PDFとして読めません（中身がPDFではありません）",
                    "Can't be read as a PDF (the contents aren't PDF)"
                )
                .into())
            }
        }
        FileKind::Image => {
            if path.to_ascii_lowercase().ends_with(".svg") {
                // <img> で表示するのでスクリプトは動かない。文字のSVGであることだけ確かめる
                let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
                return if head.contains("<svg") {
                    Ok("image/svg+xml")
                } else {
                    Err(tr!("SVGとして読めません", "Can't be read as an SVG").into())
                };
            }
            sniff_image(bytes).map(|t| t.mime).ok_or_else(|| {
                tr!(
                    "画像として読めません（PNG・JPEG・GIF・WebP・SVGに対応）",
                    "Can't be read as an image (PNG, JPEG, GIF, WebP, and SVG are supported)"
                )
                .into()
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_is_decided_by_extension() {
        assert_eq!(kind_of("docs/設計 書.MD"), Some(FileKind::Markdown));
        assert_eq!(kind_of("a.tsv"), Some(FileKind::Csv));
        assert_eq!(kind_of("a/b.PDF"), Some(FileKind::Pdf));
        assert_eq!(kind_of("x.jpeg"), Some(FileKind::Image));
        assert_eq!(kind_of("out/report.HTML"), Some(FileKind::Html));
        assert_eq!(kind_of("index.htm"), Some(FileKind::Html));
        for p in [
            "a.rs",
            ".md",
            "md",
            "a.md/secret",
            "id_rsa",
            ".env",
            ".html",
            "a.xhtml",
            "a.",
        ] {
            assert_eq!(kind_of(p), None, "{p}");
            assert_eq!(view_kind(p), FileKind::Text, "{p}");
        }
    }

    #[test]
    fn listable_keeps_text_and_drops_known_binaries() {
        for p in [
            "a.rs",
            "src/App.tsx",
            "Makefile",
            ".gitignore",
            "Cargo.lock",
            "a.md",
            "x.PNG",
        ] {
            assert!(listable(p), "{p}");
        }
        for p in [
            "font.woff2",
            "a/b.ZIP",
            "app.icns",
            "data.sqlite",
            "dir/",
            "",
        ] {
            assert!(!listable(p), "{p}");
        }
    }

    #[test]
    fn text_is_refused_when_binary() {
        let ok = |b: &[u8]| check_content("a.rs", FileKind::Text, b);
        assert_eq!(ok(b"fn main() {}\n"), Ok("text/plain"));
        assert_eq!(ok(b""), Ok("text/plain"));
        assert_eq!(ok(&[0x93, 0xfa, 0x96, 0x7b]), Ok("text/plain")); // Shift_JIS
        assert_eq!(ok(&[0xff, 0xfe, b'a', 0]), Ok("text/plain")); // UTF-16
        assert!(ok(b"\xcf\xfa\xed\xfe\0\0").is_err());
    }

    #[test]
    fn content_must_match_kind() {
        assert_eq!(
            check_content("a.pdf", FileKind::Pdf, b"\n\n%PDF-1.7\n"),
            Ok("application/pdf")
        );
        assert!(check_content("a.pdf", FileKind::Pdf, b"<html>").is_err());
        assert!(check_content("a.pdf", FileKind::Pdf, b"").is_err());
        assert_eq!(
            check_content("a.png", FileKind::Image, b"\x89PNG\r\n\x1a\n0000"),
            Ok("image/png")
        );
        assert!(check_content("a.png", FileKind::Image, b"-----BEGIN KEY").is_err());
        assert_eq!(
            check_content("a.svg", FileKind::Image, b"<?xml version=\"1.0\"?><svg/>"),
            Ok("image/svg+xml")
        );
        assert!(check_content("a.svg", FileKind::Image, b"<html>").is_err());
    }
}
