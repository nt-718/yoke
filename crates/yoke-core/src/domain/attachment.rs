//! チャットの入力欄で添付する画像（DEC-20261128-chat-image-input）とファイル（DEC-20261205-chat-file-attachments）。純粋関数。
//!
//! - 画像はyokeが保存し、CLIへはファイルのパスを1枚ずつ貼り付ける（Claude Code 2.1.332・Codex 0.148.0 とも、
//!   貼り付けたパスが画像なら `[Image #N]` として取り込むことを確認。本文と同じ貼り付けに混ぜると取り込まない）。
//! - 種類はファイルの先頭のバイトで判定し、拡張子や画面から渡された名前・MIMEは信用しない。

use yoke_i18n::{tr, trf};

/// 1枚の上限（バイト）
pub const IMAGE_MAX_BYTES: usize = 20 * 1024 * 1024;
/// 1回の送信で添付できる枚数
pub const IMAGES_PER_MESSAGE: usize = 10;
/// 表示名の長さ
pub const NAME_MAX: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageType {
    pub mime: &'static str,
    pub ext: &'static str,
}

/// 先頭のバイトから画像の種類を判定する（PNG・JPEG・GIF・WebP）。SVGなど他は受け付けない。
pub fn sniff_image(b: &[u8]) -> Option<ImageType> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(ImageType {
            mime: "image/png",
            ext: "png",
        });
    }
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(ImageType {
            mime: "image/jpeg",
            ext: "jpg",
        });
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some(ImageType {
            mime: "image/gif",
            ext: "gif",
        });
    }
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        return Some(ImageType {
            mime: "image/webp",
            ext: "webp",
        });
    }
    None
}

/// 表示してよい画像のMIME（会話ログの画像の表示に使う）
pub fn displayable_mime(m: &str) -> bool {
    matches!(m, "image/png" | "image/jpeg" | "image/gif" | "image/webp")
}

/// 添付のID：`att_` ＋ 32桁の16進数（yokeが作る）。ファイル名にそのまま使うので形を厳密に確かめる。
pub fn valid_id(id: &str) -> bool {
    id.strip_prefix("att_")
        .is_some_and(|h| h.len() == 32 && h.bytes().all(|c| c.is_ascii_hexdigit()))
}

/// 画面から渡された元のファイル名を、表示用の1行にする（パスの区切りの前は捨てる）。
pub fn display_name(name: Option<&str>, fallback: &str) -> String {
    let base = name
        .map(|n| n.rsplit(['/', '\\']).next().unwrap_or(n))
        .unwrap_or("");
    let flat: String = base
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let t = flat.trim();
    if t.is_empty() {
        return fallback.to_string();
    }
    crate::util::truncate(t, NAME_MAX)
}

/// 端末へ貼り付けるパスの書き方。空白は `\ ` にする（両CLIで確認した、ターミナルへのドラッグと同じ書き方）。
/// それ以外の記号は、CLIがどう扱うか確かめていないので受け付けない（yokeが作る保存先にだけ使う）。
pub fn paste_path(path: &str) -> Result<String, String> {
    if !path.starts_with('/') {
        return Err(tr!(
            "画像の保存先が絶対パスではありません",
            "The image location is not an absolute path"
        )
        .into());
    }
    if let Some(c) = path
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | ' ')))
    {
        return Err(trf!(
            "画像の保存先のパスに、CLIへ渡せるか確かめていない文字（{c}）があります",
            "The image path contains a character not verified for passing to the CLI ({c})"
        ));
    }
    Ok(path.replace(' ', "\\ "))
}

/// `data:image/png;base64,xxxx` を（MIME, base64の本体）に分ける。表示できる画像のbase64だけを返す。
pub fn parse_data_url(s: &str) -> Option<(&str, &str)> {
    let rest = s.strip_prefix("data:")?;
    let (head, data) = rest.split_once(',')?;
    let mime = head.strip_suffix(";base64")?;
    displayable_mime(mime).then_some((mime, data))
}

/// 画像のほかに添付できるファイル（DEC-20261205-chat-file-attachments。Claude Code のみ）。種類は拡張子と中身で確かめる
/// （テキストは UTF-8 として読めること、PDF は先頭が `%PDF-`）。
pub const FILE_EXTS: [&str; 10] = [
    "csv", "tsv", "txt", "md", "json", "yaml", "yml", "xml", "log", "pdf",
];

/// ファイルの種類（拡張子・MIME）。添付できなければ理由を返す。
pub fn sniff_file(name: &str, bytes: &[u8]) -> Result<(&'static str, &'static str), String> {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let Some(ext) = FILE_EXTS.iter().find(|e| **e == ext).copied() else {
        return Err(tr!(
            "添付できるのは画像と、CSV・TSV・テキスト・Markdown・JSON・YAML・XML・ログ・PDF です（Excel などは CSV に書き出してください）",
            "You can attach images and CSV, TSV, text, Markdown, JSON, YAML, XML, log or PDF files (export spreadsheets to CSV)"
        )
        .into());
    };
    if ext == "pdf" {
        return if bytes.starts_with(b"%PDF-") {
            Ok((ext, "application/pdf"))
        } else {
            Err(tr!("PDF として読めません", "This can't be read as a PDF").into())
        };
    }
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if std::str::from_utf8(body).is_err() {
        return Err(tr!(
            "UTF-8 のテキストとして読めません（文字コードを UTF-8 にして保存し直してください）",
            "This can't be read as UTF-8 text (save it as UTF-8 and try again)"
        )
        .into());
    }
    let mime = match ext {
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "md" => "text/markdown",
        "json" => "application/json",
        "yaml" | "yml" => "application/yaml",
        "xml" => "application/xml",
        _ => "text/plain",
    };
    Ok((ext, mime))
}

/// 保存するファイル名：元の名前（AI が名前から中身を推し量れるように）から、パスの区切り・引用符・
/// バックスラッシュ・制御文字を除く。拡張子は確かめた種類に合わせる。
pub fn file_name_for_cli(name: Option<&str>, ext: &str) -> String {
    let base = display_name(name, "file");
    let clean: String = base
        .chars()
        .map(|c| {
            if matches!(c, '"' | '\\' | '/' | ':' | '`' | '$') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = match clean.rsplit_once('.') {
        Some((s, e)) if e.eq_ignore_ascii_case(ext) => s.to_string(),
        _ => clean.clone(),
    };
    let stem = stem.trim().trim_start_matches(['.', '-']).to_string();
    let stem = if stem.is_empty() {
        "file".to_string()
    } else {
        stem
    };
    format!("{stem}.{ext}")
}

/// 送るときの指名：`@"<絶対パス>"`。Claude Code が送信時に自分で読む（作業フォルダの外でも確認なし）。
/// 引用符・バックスラッシュ・改行などを含むパスは、CLI がどう読むか確かめていないので受け付けない。
pub fn mention(path: &str) -> Result<String, String> {
    if !path.starts_with('/') {
        return Err(tr!(
            "添付の保存先が絶対パスではありません",
            "The attachment location is not an absolute path"
        )
        .into());
    }
    if let Some(c) = path
        .chars()
        .find(|c| matches!(c, '"' | '\\') || c.is_control())
    {
        return Err(trf!(
            "添付の保存先のパスに、CLIへ渡せるか確かめていない文字（{c:?}）があります",
            "The attachment path contains a character not verified for passing to the CLI ({c:?})"
        ));
    }
    Ok(format!("@\"{path}\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_checked_by_extension_and_content() {
        assert_eq!(
            sniff_file("売上.CSV", b"a,b\n1,2\n"),
            Ok(("csv", "text/csv"))
        );
        assert_eq!(
            sniff_file("x.json", "\u{feff}{}".as_bytes()).map(|t| t.0),
            Ok("json")
        );
        assert_eq!(
            sniff_file("doc.pdf", b"%PDF-1.7\n...").map(|t| t.1),
            Ok("application/pdf")
        );
        assert!(sniff_file("doc.pdf", b"not a pdf").is_err());
        assert!(
            sniff_file("sjis.csv", &[0x82, 0xa0, 0x82]).is_err(),
            "UTF-8 でない"
        );
        assert!(sniff_file("book.xlsx", b"PK..").is_err());
        assert!(sniff_file("noext", b"x").is_err());
    }

    #[test]
    fn file_names_keep_the_original_but_drop_risky_characters() {
        assert_eq!(
            file_name_for_cli(Some("/Users/x/売上 2026.csv"), "csv"),
            "売上 2026.csv"
        );
        assert_eq!(file_name_for_cli(Some("a\"b`c$.CSV"), "csv"), "a_b_c_.csv");
        assert_eq!(file_name_for_cli(Some("notes"), "md"), "notes.md");
        assert_eq!(file_name_for_cli(Some(".hidden.txt"), "txt"), "hidden.txt");
        assert_eq!(file_name_for_cli(None, "pdf"), "file.pdf");
    }

    #[test]
    fn mentions_quote_the_path() {
        assert_eq!(mention("/a b/c.csv").unwrap(), "@\"/a b/c.csv\"");
        assert!(mention("rel/c.csv").is_err());
        assert!(mention("/a\"b.csv").is_err());
        assert!(mention("/a\nb.csv").is_err());
    }

    #[test]
    fn sniffs_only_raster_images() {
        assert_eq!(sniff_image(b"\x89PNG\r\n\x1a\n....").unwrap().ext, "png");
        assert_eq!(
            sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0]).unwrap().mime,
            "image/jpeg"
        );
        assert_eq!(sniff_image(b"GIF89a..").unwrap().ext, "gif");
        assert_eq!(sniff_image(b"RIFF\0\0\0\0WEBPVP8 ").unwrap().ext, "webp");
        assert!(sniff_image(b"<svg xmlns=").is_none());
        assert!(sniff_image(b"%PDF-1.7").is_none());
        assert!(sniff_image(b"").is_none());
        assert!(sniff_image(b"RIFF\0\0\0\0WAVE").is_none());
    }

    #[test]
    fn ids_and_names() {
        assert!(valid_id(&format!("att_{}", "a1".repeat(16))));
        assert!(!valid_id("att_../../etc"));
        assert!(!valid_id(&format!("att_{}", "g".repeat(32))));
        assert!(!valid_id("run_0123"));
        assert_eq!(
            display_name(Some("/Users/x/スクリーンショット 1.png"), "画像"),
            "スクリーンショット 1.png"
        );
        assert_eq!(display_name(Some("a\nb.png"), "画像"), "a b.png");
        assert_eq!(display_name(Some("  "), "画像"), "画像");
        assert_eq!(display_name(None, "画像"), "画像");
    }

    #[test]
    fn paste_paths_escape_spaces_and_reject_unknown_symbols() {
        assert_eq!(
            paste_path("/Users/a/Library/Application Support/x/att_1.png").unwrap(),
            "/Users/a/Library/Application\\ Support/x/att_1.png"
        );
        assert!(paste_path("relative/a.png").is_err());
        assert!(paste_path("/tmp/a'b.png").is_err());
        assert!(paste_path("/tmp/$(id).png").is_err());
        assert!(paste_path("/tmp/画像.png").is_err());
    }

    #[test]
    fn data_urls() {
        assert_eq!(
            parse_data_url("data:image/png;base64,AAAA"),
            Some(("image/png", "AAAA"))
        );
        assert_eq!(parse_data_url("data:image/svg+xml;base64,AAAA"), None);
        assert_eq!(parse_data_url("data:image/png,raw"), None);
        assert_eq!(parse_data_url("https://example.com/a.png"), None);
    }
}
