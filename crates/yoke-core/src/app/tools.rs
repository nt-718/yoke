//! ツール（AIが使うスクリプト・OpenAPI。DEC-20261202-tools-and-library）。元の場所のファイルを参照するだけで、写し・編集・実行はしない。
//! エージェントに持たせたものは、起動時の指示に名前・用途・呼び方・場所だけを入れる（中身は入れない）。

use super::{Core, query_json, query_one_json};
use crate::domain::tool::{self, ToolBrief, ToolKind};
use crate::error::{AppError, Result};
use crate::util::{display_path, new_id, now_str};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use yoke_i18n::{tr, trf};

const COLS: &str =
    "t.id, t.name, t.kind, t.purpose, t.usage, t.source_path, t.revision, t.created_at, t.updated_at, t.archived_at,
    (SELECT count(*) FROM profiles p, json_each(p.config_json,'$.toolIds') j WHERE p.archived_at IS NULL AND j.value=t.id) AS agent_count";
/// 「中身」に出す大きさの上限
const PREVIEW_MAX_BYTES: u64 = 512 * 1024;
/// 種類を判定するために読む大きさ（OpenAPI以外は先頭だけでよい）
const HEAD_BYTES: u64 = 4096;

fn not_found() -> AppError {
    AppError::not_found(tr!("ツールが見つかりません", "Tool not found"))
}

fn conflict() -> AppError {
    AppError::conflict(tr!(
        "他の操作でツールが更新されています。再読み込みしてください",
        "The tool was updated by another operation. Reload"
    ))
}

fn read_up_to(path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
    let mut out = vec![];
    std::fs::File::open(path)?.take(max).read_to_end(&mut out)?;
    Ok(out)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// 種類の判定。スクリプトは先頭だけ、OpenAPIでありうるものは上限まで読む。
fn kind_of(path: &Path) -> std::io::Result<ToolKind> {
    let meta = std::fs::metadata(path)?;
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let executable = false;
    let name = file_name(path);
    let max = if tool::may_be_openapi(&name) && meta.len() <= tool::OPENAPI_MAX_BYTES {
        tool::OPENAPI_MAX_BYTES
    } else {
        HEAD_BYTES
    };
    Ok(tool::detect_kind(
        &name,
        &read_up_to(path, max)?,
        executable,
    ))
}

/// 登録する場所を確かめる。最後がsymlinkならそのまま残す（Homebrewの更新などで、指す先だけが変わるため）。
fn checked_path(path: &Path, data_root: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err(AppError::validation(tr!(
            "ファイルは絶対パスで指定してください",
            "Specify the file as an absolute path"
        )));
    }
    let p = if path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    let real = std::fs::canonicalize(&p)
        .map_err(|_| AppError::validation(tr!("ファイルが見つかりません", "File not found")))?;
    if !real.is_file() {
        return Err(AppError::validation(tr!(
            "ファイルを選択してください",
            "Choose a file"
        )));
    }
    if p.to_str().is_none_or(|s| s.chars().any(char::is_control)) {
        return Err(AppError::validation(tr!(
            "このファイル名は登録できません（改行などが含まれています）",
            "This file name can't be registered (it contains line breaks or similar)"
        )));
    }
    let root = std::fs::canonicalize(data_root).unwrap_or_else(|_| data_root.to_path_buf());
    if real.starts_with(&root) {
        return Err(AppError::validation(tr!(
            "yokeのデータフォルダは登録できません",
            "yoke's data folder can't be registered"
        )));
    }
    Ok(p)
}

/// 登録の内容（保存する前。yoke-cli の確認の画面と同じ検証を通す）
pub(crate) struct ToolDraft {
    pub path: PathBuf,
    pub kind: ToolKind,
    pub name: String,
    pub purpose: String,
    pub usage: String,
}

/// yoke-cli からの変更（保存する前）
pub(crate) struct ToolUpdate {
    pub revision: i64,
    pub before: String,
    pub after: String,
    pub path: Option<PathBuf>,
    pub name: String,
    pub purpose: String,
    pub usage: String,
}

impl Core {
    /// 一覧・詳細に添える、ファイルの今の状態
    fn tool_decorate(&self, t: &mut Value, endpoints: bool) {
        let path = PathBuf::from(t["sourcePath"].as_str().unwrap_or(""));
        t["sourceDisplay"] = json!(display_path(&path));
        let exists = path.is_file();
        t["fileExists"] = json!(exists);
        t["api"] = Value::Null;
        t["apiError"] = Value::Null;
        if exists && t["kind"] == ToolKind::Openapi.as_str() {
            match read_openapi(&path) {
                Ok(mut a) => {
                    if !endpoints {
                        a.endpoints.clear();
                    }
                    t["api"] = json!(a);
                }
                Err(e) => t["apiError"] = json!(e),
            }
        }
    }

    pub fn tool_list(&self, filter: &Value) -> Result<Vec<Value>> {
        let kind = filter.get("kind").and_then(Value::as_str);
        let archived = filter
            .get("includeArchived")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let q = filter
            .get("q")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|q| {
                format!(
                    "%{}%",
                    q.replace('\\', "\\\\")
                        .replace('%', "\\%")
                        .replace('_', "\\_")
                )
            });
        let mut rows = self.db.with(|c| {
            query_json(
                c,
                &format!(
                    "SELECT {COLS} FROM tools t
                     WHERE (?1 IS NULL OR t.kind=?1) AND (?2 OR t.archived_at IS NULL)
                       AND (?3 IS NULL OR t.name LIKE ?3 ESCAPE '\\' OR t.purpose LIKE ?3 ESCAPE '\\' OR t.source_path LIKE ?3 ESCAPE '\\')
                     ORDER BY t.archived_at IS NOT NULL, t.name COLLATE NOCASE LIMIT 1000"
                ),
                params![kind, archived, q],
            )
        })?;
        for t in rows.iter_mut() {
            self.tool_decorate(t, false);
        }
        Ok(rows)
    }

    fn tool_row(&self, id: &str) -> Result<Value> {
        self.db
            .with(|c| {
                query_one_json(
                    c,
                    &format!("SELECT {COLS} FROM tools t WHERE t.id=?1"),
                    [id],
                )
            })?
            .ok_or_else(not_found)
    }

    pub fn tool_get(&self, id: &str) -> Result<Value> {
        let mut t = self.tool_row(id)?;
        self.tool_decorate(&mut t, true);
        t["agents"] = json!(self.db.with(|c| query_json(
            c,
            "SELECT p.id, p.name FROM profiles p, json_each(p.config_json,'$.toolIds') j
              WHERE p.archived_at IS NULL AND j.value=?1 ORDER BY p.name COLLATE NOCASE",
            [id],
        ))?);
        Ok(t)
    }

    /// 中身（表示用）。登録したファイルだけ。保存・ログには残さない。
    pub fn tool_read(&self, id: &str) -> Result<Value> {
        let t = self.tool_row(id)?;
        let path = PathBuf::from(t["sourcePath"].as_str().unwrap_or(""));
        let meta = std::fs::metadata(&path)
            .ok()
            .filter(|m| m.is_file())
            .ok_or_else(|| {
                AppError::not_found(tr!("ファイルが見つかりません", "File not found"))
            })?;
        let bytes = read_up_to(&path, PREVIEW_MAX_BYTES)
            .map_err(|e| AppError::io(trf!("読めません: {e}", "Can't read: {e}")))?;
        let binary = bytes.contains(&0);
        Ok(json!({
            "size": meta.len(), "binary": binary,
            "truncated": meta.len() > PREVIEW_MAX_BYTES,
            "text": if binary { Value::Null } else { json!(String::from_utf8_lossy(&bytes)) },
        }))
    }

    pub(crate) fn tool_prepare(
        &self,
        path: &Path,
        name: Option<&str>,
        purpose: &str,
        usage: &str,
    ) -> Result<ToolDraft> {
        let path = checked_path(path, &self.paths.root)?;
        let kind =
            kind_of(&path).map_err(|e| AppError::io(trf!("読めません: {e}", "Can't read: {e}")))?;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().chars().take(tool::NAME_MAX).collect())
            .unwrap_or_else(String::new);
        let name = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(&stem);
        let (name, purpose, usage) =
            tool::validate(name, purpose, usage).map_err(AppError::validation)?;
        Ok(ToolDraft {
            path,
            kind,
            name,
            purpose,
            usage,
        })
    }

    fn tool_at(&self, path: &Path) -> Result<Option<String>> {
        let ps = path.to_string_lossy().to_string();
        self.db.with(|c| {
            Ok(c.query_row(
                "SELECT id FROM tools WHERE source_path=?1 AND archived_at IS NULL",
                [&ps],
                |r| r.get(0),
            )
            .optional()?)
        })
    }

    /// 登録（同じファイルが登録済みならそれを返す。内容は変えない）。
    pub fn tool_register(
        &self,
        path: &Path,
        name: Option<&str>,
        purpose: &str,
        usage: &str,
    ) -> Result<Value> {
        let d = self.tool_prepare(path, name, purpose, usage)?;
        if let Some(id) = self.tool_at(&d.path)? {
            let mut t = self.tool_get(&id)?;
            t["created"] = json!(false);
            return Ok(t);
        }
        let id = new_id("tool");
        let now = now_str();
        self.db.with(|c| {
            Ok(c.execute(
                "INSERT INTO tools(id, name, kind, purpose, usage, source_path, revision, created_at, updated_at) VALUES(?1,?2,?3,?4,?5,?6,1,?7,?7)",
                params![id, d.name, d.kind.as_str(), d.purpose, d.usage, d.path.to_string_lossy(), now],
            )?)
        })?;
        self.emit("tools", Some(&id));
        let mut t = self.tool_get(&id)?;
        t["created"] = json!(true);
        Ok(t)
    }

    /// 名前・用途・呼び方・場所の変更。指定のない項目は変えない。
    pub fn tool_save(&self, id: &str, patch: &Value, expected_revision: i64) -> Result<Value> {
        let cur = self.tool_row(id)?;
        if cur["revision"].as_i64() != Some(expected_revision) {
            return Err(conflict());
        }
        let field = |k: &str| {
            patch
                .get(k)
                .and_then(Value::as_str)
                .or(cur[k].as_str())
                .unwrap_or("")
                .to_string()
        };
        let (name, purpose, usage) =
            tool::validate(&field("name"), &field("purpose"), &field("usage"))
                .map_err(AppError::validation)?;
        self.tool_write(id, expected_revision, (&name, &purpose, &usage), None)
    }

    /// 原本の場所を変える（移動した・別の版にした）。
    pub fn tool_relink(&self, id: &str, path: &Path, expected_revision: i64) -> Result<Value> {
        let cur = self.tool_row(id)?;
        let s = |k: &str| cur[k].as_str().unwrap_or("").to_string();
        let d = self.tool_prepare(path, Some(&s("name")), &s("purpose"), &s("usage"))?;
        self.tool_write(
            id,
            expected_revision,
            (&d.name, &d.purpose, &d.usage),
            Some((&d.path, d.kind)),
        )
    }

    /// yoke-cli からの変更（場所と文を1回で変える）。
    pub(crate) fn tool_update(&self, id: &str, p: &Value) -> Result<Value> {
        let a = self.tool_update_prepare(id, p)?;
        let file = match &a.path {
            Some(path) => Some((
                path.as_path(),
                kind_of(path)
                    .map_err(|e| AppError::io(trf!("読めません: {e}", "Can't read: {e}")))?,
            )),
            None => None,
        };
        self.tool_write(id, a.revision, (&a.name, &a.purpose, &a.usage), file)
    }

    /// yoke-cli からの変更の内容（保存しない）。確認の画面の差分も同じものから作る。
    pub(crate) fn tool_update_prepare(&self, id: &str, p: &Value) -> Result<ToolUpdate> {
        let cur = self.tool_row(id)?;
        let text = |v: &dyn Fn(&str) -> String| {
            trf!(
                "名前：{}\n用途：{}\n呼び方：{}\nファイル：{}\n",
                "Name: {}\nPurpose: {}\nUsage: {}\nFile: {}\n",
                v("name"),
                v("purpose"),
                v("usage"),
                v("sourcePath")
            )
        };
        let s = |k: &str| cur[k].as_str().unwrap_or("").to_string();
        let path = match p.get("path").and_then(Value::as_str) {
            Some(x) => Some(checked_path(Path::new(x), &self.paths.root)?),
            None => None,
        };
        let pick = |k: &str| p.get(k).and_then(Value::as_str).map(str::to_string);
        let (name, purpose, usage) = tool::validate(
            &pick("name").unwrap_or_else(|| s("name")),
            &pick("purpose").unwrap_or_else(|| s("purpose")),
            &pick("usage").unwrap_or_else(|| s("usage")),
        )
        .map_err(AppError::validation)?;
        let after = text(&|k: &str| match k {
            "name" => name.clone(),
            "purpose" => purpose.clone(),
            "usage" => usage.clone(),
            _ => path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| s(k)),
        });
        Ok(ToolUpdate {
            revision: cur["revision"].as_i64().unwrap_or(0),
            before: text(&s),
            after,
            path,
            name,
            purpose,
            usage,
        })
    }

    fn tool_write(
        &self,
        id: &str,
        expected_revision: i64,
        (name, purpose, usage): (&str, &str, &str),
        file: Option<(&Path, ToolKind)>,
    ) -> Result<Value> {
        if let Some((path, _)) = file
            && self.tool_at(path)?.is_some_and(|x| x != id)
        {
            return Err(AppError::validation(tr!(
                "このファイルは別のツールとして登録されています",
                "This file is registered as another tool"
            )));
        }
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE tools SET name=?3, purpose=?4, usage=?5, source_path=COALESCE(?6,source_path), kind=COALESCE(?7,kind), revision=revision+1, updated_at=?8 WHERE id=?1 AND revision=?2",
                params![id, expected_revision, name, purpose, usage, file.map(|f| f.0.to_string_lossy().to_string()), file.map(|f| f.1.as_str()), now_str()],
            )?)
        })?;
        if n == 0 {
            return Err(conflict());
        }
        self.emit("tools", Some(id));
        self.tool_get(id)
    }

    /// 一覧から外す・戻す（ファイルは変えない）。
    pub fn tool_archive(&self, id: &str, expected_revision: i64, archived: bool) -> Result<Value> {
        let cur = self.tool_row(id)?;
        let path = PathBuf::from(cur["sourcePath"].as_str().unwrap_or(""));
        if !archived && self.tool_at(&path)?.is_some_and(|x| x != id) {
            return Err(AppError::conflict(tr!(
                "同じファイルのツールが登録されています",
                "A tool for the same file is registered"
            )));
        }
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE tools SET archived_at=?3, revision=revision+1, updated_at=?4 WHERE id=?1 AND revision=?2",
                params![id, expected_revision, archived.then(now_str), now_str()],
            )?)
        })?;
        if n == 0 {
            return Err(conflict());
        }
        self.emit("tools", Some(id));
        Ok(json!({ "id": id, "archived": archived, "fileDeleted": false }))
    }

    /// IDか名前 → ID。archived：アーカイブしたものから探す
    pub(crate) fn resolve_tool(&self, key: &str, archived: bool) -> Result<String> {
        let key = key.trim();
        let ids: Vec<String> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id FROM tools WHERE (archived_at IS NOT NULL)=?2 AND (id=?1 OR name=?1) ORDER BY id=?1 DESC",
            )?;
            let v = st
                .query_map(params![key, archived], |r| r.get(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        match ids.as_slice() {
            [] => Err(AppError::not_found(trf!(
                "ツールが見つかりません: {key}",
                "Tool not found: {key}"
            ))),
            [one] => Ok(one.clone()),
            [first, ..] if first == key => Ok(first.clone()),
            many => Err(AppError::validation(trf!(
                "同じ名前のツールが{}件あります。IDで指定してください: {}",
                "{} tools have the same name. Specify one by ID: {}",
                many.len(),
                many.join(" / ")
            ))),
        }
    }

    /// 起動時に渡すツール。アーカイブしたもの・ファイルがないものは渡さず、理由を返す。
    pub(crate) fn tools_for_launch(&self, ids: &[String]) -> Result<(Vec<Value>, Vec<String>)> {
        let mut out = vec![];
        let mut notes = vec![];
        for id in ids {
            let t = match self.tool_row(id) {
                Ok(t) if t["archivedAt"].is_null() => t,
                Ok(t) => {
                    notes.push(trf!(
                        "ツール「{}」はアーカイブされているため渡しません",
                        "Tool “{}” is archived, so it isn't passed",
                        t["name"].as_str().unwrap_or("")
                    ));
                    continue;
                }
                Err(_) => {
                    notes.push(trf!(
                        "ツール {id} が見つかりません",
                        "Tool {id} was not found"
                    ));
                    continue;
                }
            };
            let path = t["sourcePath"].as_str().unwrap_or("");
            if !Path::new(path).is_file() {
                notes.push(trf!(
                    "ツール「{}」のファイルがないため渡しません（{}）",
                    "Tool “{}” isn't passed because its file is missing ({})",
                    t["name"].as_str().unwrap_or(""),
                    display_path(Path::new(path))
                ));
                continue;
            }
            out.push(json!({ "id": id, "name": t["name"], "revision": t["revision"] }));
        }
        Ok((out, notes))
    }

    /// 計画に入れたツールの、起動時に渡す文。計画後に変わっていれば CONFLICT。
    pub(crate) fn tools_text_for(&self, planned: &[Value]) -> Result<(String, Vec<(String, i64)>)> {
        let mut briefs = vec![];
        let mut revs = vec![];
        for p in planned {
            let id = p["id"].as_str().unwrap_or("");
            let t = self.tool_row(id)?;
            if t["revision"] != p["revision"] {
                return Err(AppError::conflict(tr!(
                    "計画後に選択したツールが更新されました。もう一度プレビューしてください",
                    "The selected tools were updated after planning. Preview again"
                )));
            }
            let s = |k: &str| t[k].as_str().unwrap_or("").to_string();
            briefs.push(ToolBrief {
                name: s("name"),
                kind: ToolKind::parse(&s("kind")).unwrap_or(ToolKind::Other),
                purpose: s("purpose"),
                usage: s("usage"),
                path: s("sourcePath"),
            });
            revs.push((id.to_string(), t["revision"].as_i64().unwrap_or(1)));
        }
        Ok((tool::tools_text(&briefs), revs))
    }
}

fn read_openapi(path: &Path) -> std::result::Result<tool::ApiSummary, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > tool::OPENAPI_MAX_BYTES {
        return Err(tr!(
            "大きすぎるため読みません（5MBまで）",
            "Too large to read (up to 5 MB)"
        )
        .into());
    }
    let bytes = read_up_to(path, tool::OPENAPI_MAX_BYTES).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes)
        .map_err(|_| tr!("UTF-8のテキストではありません", "Not UTF-8 text").to_string())?;
    tool::parse_openapi(&text)
}
