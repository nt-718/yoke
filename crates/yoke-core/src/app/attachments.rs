//! チャットの入力欄の画像（DEC-20261128-chat-image-input）とファイル（DEC-20261205-chat-file-attachments）の添付。保存・削除・送信時のパス解決と、古い添付の片付け。
//!
//! 保存先は、画像は `<データ>/attachments/<runId>/<att_…>.<拡張子>`、ファイルは元の名前のまま
//! `<データ>/attachments/<runId>/<att_…>/<名前>`（フォルダは0700、ファイルは0600）。
//! 画面（WebView）からはパスを受け取らない：貼り付け・ドロップは画像の中身（base64）、
//! ファイル選択はTauri側のネイティブダイアログで選んだパスだけを受け付ける。送信時はIDから解決する。

use super::Core;
use crate::domain::attachment::{self as at, IMAGE_MAX_BYTES, IMAGES_PER_MESSAGE};
use crate::error::{AppError, Result};
use base64::Engine;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use yoke_i18n::{tr, trf};

/// 添付を残す日数（送信後もCLIが読み直すことがあるため、すぐには消さない）
const KEEP_DAYS: u64 = 7;
/// ファイル選択で返す縮小表示用のデータの上限
const PREVIEW_MAX_BYTES: usize = 4 * 1024 * 1024;
const EXTS: [&str; 4] = ["png", "jpg", "gif", "webp"];

fn safe_run_dir_name(run_id: &str) -> bool {
    !run_id.is_empty()
        && run_id.len() <= 80
        && run_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(unix)]
fn private(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}
#[cfg(not(unix))]
fn private(_: &Path, _: u32) {}

impl Core {
    fn attachments_root(&self) -> PathBuf {
        self.paths.root.join("attachments")
    }

    fn attachment_dir(&self, run_id: &str) -> Result<PathBuf> {
        self.run_ctx(run_id)?;
        if !safe_run_dir_name(run_id) {
            return Err(AppError::validation(tr!(
                "セッションのIDが不正です",
                "Invalid session ID"
            )));
        }
        Ok(self.attachments_root().join(run_id))
    }

    fn require_live(&self, run_id: &str) -> Result<()> {
        if !self.supervisor.is_live(run_id) {
            return Err(AppError::conflict(tr!(
                "このセッションは稼働していません",
                "This session isn't running"
            )));
        }
        Ok(())
    }

    /// 添付できる拡張子（ファイルの選択ダイアログの絞り込み）。ファイルを添付できる CLI（今は Claude Code）は画像とファイル、
    /// ほかは画像だけ（DEC-20261205-chat-file-attachments）。CLI の名前ではなく run の機能で決める（DEC-20261212-feature-based-ui）
    pub fn attachable_exts(&self, run_id: &str) -> Result<Vec<&'static str>> {
        let mut v = vec!["png", "jpg", "jpeg", "gif", "webp"];
        if self.run_features_of(run_id)?.file_attachments {
            v.extend(at::FILE_EXTS);
        }
        Ok(v)
    }

    /// 貼り付け・ドロップしたもの（中身のbase64）を保存する。画像でなければファイルとして（Claude Code のみ。DEC-20261205-chat-file-attachments）
    pub fn session_attach_data(
        &self,
        run_id: &str,
        data_base64: &str,
        name: Option<&str>,
    ) -> Result<Value> {
        self.require_live(run_id)?;
        if data_base64.len() > IMAGE_MAX_BYTES / 3 * 4 + 16 {
            return Err(too_large());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data_base64.trim())
            .map_err(|_| {
                AppError::validation(tr!(
                    "ファイルのデータを読めませんでした",
                    "Couldn't read the file data"
                ))
            })?;
        self.save_any(run_id, &bytes, name, false)
    }

    /// ファイル選択ダイアログ（Tauri側のネイティブダイアログ）で選んだものを保存する（画像・ファイル）。
    pub fn session_attach_path(&self, run_id: &str, path: &Path) -> Result<Value> {
        self.require_live(run_id)?;
        let meta = std::fs::metadata(path).map_err(|_| {
            AppError::not_found(tr!("ファイルを読めませんでした", "Couldn't read the file"))
        })?;
        if !meta.is_file() {
            return Err(AppError::validation(tr!(
                "ファイルではありません",
                "Not a file"
            )));
        }
        if meta.len() as usize > IMAGE_MAX_BYTES {
            return Err(too_large());
        }
        let bytes = std::fs::read(path)?;
        let name = path.file_name().map(|n| n.to_string_lossy().to_string());
        self.save_any(run_id, &bytes, name.as_deref(), true)
    }

    fn save_any(
        &self,
        run_id: &str,
        bytes: &[u8],
        name: Option<&str>,
        with_preview: bool,
    ) -> Result<Value> {
        if at::sniff_image(bytes).is_some() {
            return self.save_attachment(run_id, bytes, name, with_preview);
        }
        if !self.run_features_of(run_id)?.file_attachments {
            return Err(AppError::validation(tr!(
                "このセッションに添付できるのは画像（PNG・JPEG・GIF・WebP）だけです",
                "Only images (PNG, JPEG, GIF, WebP) can be attached to this session"
            )));
        }
        let (ext, mime) =
            at::sniff_file(name.unwrap_or(""), bytes).map_err(AppError::validation)?;
        self.save_file(run_id, bytes, name, ext, mime)
    }

    /// ファイル（DEC-20261205-chat-file-attachments）を元の名前で `<runId>/<att_…>/` に置く。送るときは `@"<パス>"` で指名する。
    fn save_file(
        &self,
        run_id: &str,
        bytes: &[u8],
        name: Option<&str>,
        ext: &str,
        mime: &str,
    ) -> Result<Value> {
        if bytes.len() > IMAGE_MAX_BYTES {
            return Err(too_large());
        }
        let dir = self.attachment_dir(run_id)?;
        std::fs::create_dir_all(&dir)?;
        private(&self.attachments_root(), 0o700);
        private(&dir, 0o700);
        let id = format!("att_{}", uuid::Uuid::new_v4().simple());
        let own = dir.join(&id);
        let path = own.join(at::file_name_for_cli(name, ext));
        // 送るときに使えないパスなら、添付の時点で知らせる
        at::mention(&path.to_string_lossy()).map_err(AppError::validation)?;
        std::fs::create_dir_all(&own)?;
        private(&own, 0o700);
        let tmp = own.join(format!(".{id}.tmp"));
        std::fs::write(&tmp, bytes)?;
        private(&tmp, 0o600);
        std::fs::rename(&tmp, &path)?;
        Ok(json!({
            "id": id,
            "name": at::display_name(name, &format!("file.{ext}")),
            "mediaType": mime,
            "bytes": bytes.len(),
            "kind": "file",
        }))
    }

    /// 貼り付け・ドロップした画像（中身のbase64）を保存する。
    pub fn session_attach_image(
        &self,
        run_id: &str,
        data_base64: &str,
        name: Option<&str>,
    ) -> Result<Value> {
        self.require_live(run_id)?;
        if data_base64.len() > IMAGE_MAX_BYTES / 3 * 4 + 16 {
            return Err(too_large());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data_base64.trim())
            .map_err(|_| {
                AppError::validation(tr!(
                    "画像のデータを読めませんでした",
                    "Couldn't read the image data"
                ))
            })?;
        self.save_attachment(run_id, &bytes, name, false)
    }

    fn save_attachment(
        &self,
        run_id: &str,
        bytes: &[u8],
        name: Option<&str>,
        with_preview: bool,
    ) -> Result<Value> {
        if bytes.len() > IMAGE_MAX_BYTES {
            return Err(too_large());
        }
        let ty = at::sniff_image(bytes).ok_or_else(|| {
            AppError::validation(tr!(
                "PNG・JPEG・GIF・WebP の画像だけ添付できます",
                "Only PNG, JPEG, GIF, and WebP images can be attached"
            ))
        })?;
        let dir = self.attachment_dir(run_id)?;
        std::fs::create_dir_all(&dir)?;
        private(&self.attachments_root(), 0o700);
        private(&dir, 0o700);
        let id = format!("att_{}", uuid::Uuid::new_v4().simple());
        let path = dir.join(format!("{id}.{}", ty.ext));
        // 送るときに使えないパスなら、添付の時点で知らせる
        at::paste_path(&path.to_string_lossy()).map_err(AppError::validation)?;
        let tmp = dir.join(format!(".{id}.tmp"));
        std::fs::write(&tmp, bytes)?;
        private(&tmp, 0o600);
        std::fs::rename(&tmp, &path)?;
        let mut out = json!({
            "id": id,
            "name": at::display_name(name, &trf!("画像.{}", "image.{}", ty.ext)),
            "mediaType": ty.mime,
            "bytes": bytes.len(),
            "kind": "image",
        });
        if with_preview && bytes.len() <= PREVIEW_MAX_BYTES {
            out["preview"] = json!(format!(
                "data:{};base64,{}",
                ty.mime,
                base64::engine::general_purpose::STANDARD.encode(bytes)
            ));
        }
        Ok(out)
    }

    fn attachment_path(&self, run_id: &str, id: &str) -> Result<PathBuf> {
        if !at::valid_id(id) {
            return Err(AppError::validation(tr!(
                "添付のIDが不正です",
                "Invalid attachment ID"
            )));
        }
        let dir = self.attachment_dir(run_id)?;
        EXTS.iter()
            .map(|e| dir.join(format!("{id}.{e}")))
            .find(|p| p.is_file())
            // ファイル（DEC-20261205-chat-file-attachments）は `<att_…>/<名前>` の1つだけ
            .or_else(|| {
                sorted_files(&dir.join(id)).into_iter().find(|p| {
                    !p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                })
            })
            .ok_or_else(|| {
                AppError::not_found(tr!(
                    "添付したファイルが見つかりません。添付し直してください",
                    "The attached file was not found. Attach it again"
                ))
            })
    }

    /// 送る前に外した添付を消す。
    pub fn session_attachment_remove(&self, run_id: &str, id: &str) -> Result<()> {
        let p = self.attachment_path(run_id, id)?;
        match p.parent() {
            Some(own) if own.file_name().is_some_and(|n| n == id) => std::fs::remove_dir_all(own)?,
            _ => std::fs::remove_file(p)?,
        }
        Ok(())
    }

    /// 送信時：添付のIDを、画像は端末へ貼り付けるパス（空白はエスケープ済み）とサイズに、ファイルは
    /// 本文の前に付ける指名（`@"<パス>"`。DEC-20261205-chat-file-attachments）に変える。1つでも使えなければ何も送らない。
    pub(crate) fn attachment_parts(
        &self,
        run_id: &str,
        ids: &[String],
    ) -> Result<(Vec<(String, u64)>, Vec<String>)> {
        if ids.len() > IMAGES_PER_MESSAGE {
            return Err(AppError::validation(trf!(
                "添付は1回に{IMAGES_PER_MESSAGE}個までです",
                "Up to {IMAGES_PER_MESSAGE} attachments per message"
            )));
        }
        let mut images = vec![];
        let mut files = vec![];
        for id in ids {
            let p = self.attachment_path(run_id, id)?;
            let is_file = p
                .parent()
                .and_then(|d| d.file_name())
                .is_some_and(|n| n == id.as_str());
            if is_file {
                files.push(at::mention(&p.to_string_lossy()).map_err(AppError::validation)?);
            } else {
                let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                images.push((
                    at::paste_path(&p.to_string_lossy()).map_err(AppError::validation)?,
                    size,
                ));
            }
        }
        Ok((images, files))
    }

    /// 古い添付を片付ける（稼働中のセッションのものは残す）。消したフォルダ数を返す。
    pub(crate) fn prune_attachments(&self) -> usize {
        let Ok(rd) = std::fs::read_dir(self.attachments_root()) else {
            return 0;
        };
        let cut = SystemTime::now() - Duration::from_secs(KEEP_DAYS * 24 * 3600);
        let mut n = 0;
        for e in rd.flatten() {
            let p = e.path();
            let Some(run_id) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !p.is_dir() || self.supervisor.is_live(run_id) {
                continue;
            }
            let newest = std::fs::read_dir(&p)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|f| f.metadata().ok()?.modified().ok())
                .max();
            if newest.is_none_or(|t| t < cut) && std::fs::remove_dir_all(&p).is_ok() {
                n += 1;
            }
        }
        n
    }
}

fn too_large() -> AppError {
    AppError::validation(trf!(
        "大きすぎます（{}MBまで）",
        "Too large (up to {} MB)",
        IMAGE_MAX_BYTES / 1024 / 1024
    ))
}

fn sorted_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    v.sort();
    v
}
