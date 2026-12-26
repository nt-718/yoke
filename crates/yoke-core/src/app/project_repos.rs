//! プロジェクトのリポジトリ（DEC-20261126-project-repository-list）。プロジェクト＝名前＋リポジトリのリスト＋基準フォルダ（任意）。
//!
//! - 同じリポジトリを複数のプロジェクトに入れられる。1つのプロジェクトには同じ実体（symlinkを解決したもの）を1回だけ。
//! - フォルダはネイティブのダイアログでRust側が受け取り（DEC-20261125-webview-boundary）、rendererには選択ID（pick）と、そのフォルダで
//!   見つかったリポジトリの名前だけを渡す。作成・追加はpickのIDと名前で指定する（任意のパスを受け取らない）。
//! - リポジトリが1つのときだけ `projects.git_root` をそのリポジトリにする（単一リポジトリの機能：worktree・差分）。
//! - リポジトリを外してもファイル・Gitには触れない。

use super::Core;
use super::units::{RepoInfo, discover_repos};
use crate::error::{AppError, Result};
use crate::util::{display_path, new_id, now_str};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

const PICK_TTL: Duration = Duration::from_secs(3600);
const MAX_PICKS: usize = 64;
const MAX_NAME: usize = 120;

/// ネイティブのダイアログで選んだフォルダと、そこで見つかったリポジトリ（rendererにはIDと名前だけを渡す）。
#[derive(Clone)]
pub(crate) struct PickedFolder {
    pub path: PathBuf,
    pub repos: Vec<RepoInfo>,
    pub at: Instant,
}

/// yoke-cli から追加するプロジェクト（保存前。DEC-20261129-assistant-add-project）。
pub(crate) struct ProjectAdd {
    pub folder: PathBuf,
    pub name: String,
    pub repos: Vec<RepoInfo>,
}

/// プロジェクトに入っているリポジトリ1件。
#[derive(Debug, Clone)]
pub struct ProjectRepo {
    pub label: String,
    pub path: PathBuf,
    pub canonical: PathBuf,
}

impl ProjectRepo {
    pub fn folder(&self) -> String {
        self.path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default()
    }
    pub fn info(&self) -> RepoInfo {
        RepoInfo {
            rel: self.label.clone(),
            folder: self.folder(),
            path: self.path.clone(),
        }
    }
}

fn validate_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > MAX_NAME {
        return Err(AppError::validation(tr!(
            "プロジェクト名は1〜120文字で入力してください",
            "The project name must be 1–120 characters"
        )));
    }
    Ok(n.to_string())
}

/// 表示の順序や見え方を変える文字（確認の画面で、見せた名前と実際が食い違わないように）
fn has_unsafe_chars(s: &str) -> bool {
    s.chars().any(|c| {
        c.is_control()
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
    })
}

/// プロジェクト名に見えない文字がないこと
pub(crate) fn check_visible_name(name: &str) -> Result<()> {
    if has_unsafe_chars(name) {
        return Err(AppError::validation(tr!(
            "プロジェクト名に制御文字などの見えない文字は使えません",
            "The project name can't contain control or other invisible characters"
        )));
    }
    Ok(())
}

/// パスで指定して追加できない理由（なければNone）。path・home・data は実体のパス（symlinkを解決したもの）。
/// 画面のフォルダ選択（人が選ぶ）にはこの制限をかけない。
fn folder_problem(path: &Path, home: Option<&Path>, data: &Path) -> Option<&'static str> {
    // APFSは既定で大文字小文字を区別しないので、小文字で比べる
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let (p, data) = (low(path), low(data));
    if has_unsafe_chars(&path.to_string_lossy()) {
        return Some(tr!(
            "フォルダ名に制御文字などの見えない文字が含まれています",
            "the folder name contains control or other invisible characters"
        ));
    }
    if p.starts_with(&data) || data.starts_with(&p) {
        return Some(tr!(
            "yokeのデータのフォルダ、またはそれを含むフォルダです",
            "it is yoke's data folder or contains it"
        ));
    }
    if let Some(home) = home.map(low) {
        if home.starts_with(&p) {
            return Some(tr!(
                "ホームフォルダか、それより上のフォルダです",
                "it is your home folder or above it"
            ));
        }
        if let Ok(rel) = p.strip_prefix(&home) {
            let hidden = rel
                .components()
                .any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().starts_with('.')));
            if hidden {
                return Some(tr!(
                    "隠しフォルダ（. で始まるフォルダ）の中です",
                    "it is inside a hidden folder (starting with .)"
                ));
            }
            if rel.starts_with("library") {
                return Some(tr!(
                    "ホームのライブラリフォルダの中です",
                    "it is inside your Library folder"
                ));
            }
        }
    }
    const SYSTEM: &[&str] = &[
        "/system",
        "/library",
        "/applications",
        "/usr",
        "/bin",
        "/sbin",
        "/etc",
        "/dev",
        "/private/etc",
        "/private/var/db",
        "/private/var/root",
    ];
    if p.components().count() <= 2 || SYSTEM.iter().any(|s| p.starts_with(s)) {
        return Some(tr!("システムのフォルダです", "it is a system folder"));
    }
    None
}

/// リポジトリを追加する。同じ実体は追加しない（skipped）。名前がぶつかったら「名前 (2)」のように付け直す。
fn insert_repos(
    c: &Connection,
    project_id: &str,
    repos: &[RepoInfo],
    now: &str,
) -> Result<(Vec<String>, Vec<String>)> {
    let mut added = vec![];
    let mut skipped = vec![];
    let mut pos: i64 = c.query_row(
        "SELECT COALESCE(max(position), -1) + 1 FROM project_repos WHERE project_id=?1",
        [project_id],
        |r| r.get(0),
    )?;
    for r in repos {
        let canonical = std::fs::canonicalize(&r.path).map_err(|_| {
            AppError::not_found(trf!(
                "リポジトリ {} が見つかりません",
                "Repository {} was not found",
                display_path(&r.path)
            ))
        })?;
        let canon_s = canonical.to_string_lossy().to_string();
        let dup: Option<String> = c
            .query_row(
                "SELECT label FROM project_repos WHERE project_id=?1 AND canonical_path=?2",
                params![project_id, canon_s],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(l) = dup {
            skipped.push(l);
            continue;
        }
        let mut label = r.rel.clone();
        let mut n = 2;
        while c
            .query_row(
                "SELECT 1 FROM project_repos WHERE project_id=?1 AND label=?2",
                params![project_id, label],
                |_| Ok(()),
            )
            .optional()?
            .is_some()
        {
            label = format!("{} ({n})", r.rel);
            n += 1;
        }
        c.execute(
            "INSERT INTO project_repos(project_id, canonical_path, path, label, position, added_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![project_id, canon_s, r.path.to_string_lossy(), label, pos, now],
        )?;
        pos += 1;
        added.push(label);
    }
    Ok((added, skipped))
}

/// リポジトリが1つならそのリポジトリを git_root にし、それ以外は外す。
/// 外す前に、単一リポジトリのworktreeへ本線のクローンを記録する（worktreeの削除・差分で辿れるように）。
fn sync_git_root(c: &Connection, project_id: &str) -> Result<()> {
    let rows: Vec<String> = {
        let mut st = c.prepare("SELECT canonical_path FROM project_repos WHERE project_id=?1")?;
        st.query_map([project_id], |r| r.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?
    };
    let new = if rows.len() == 1 {
        Some(rows[0].clone())
    } else {
        None
    };
    let old: Option<String> = c.query_row(
        "SELECT git_root FROM projects WHERE id=?1",
        [project_id],
        |r| r.get(0),
    )?;
    if old != new {
        if let Some(o) = &old {
            c.execute(
                "UPDATE worktrees SET clone_path=?2 WHERE project_id=?1 AND clone_path IS NULL",
                params![project_id, o],
            )?;
        }
        c.execute(
            "UPDATE projects SET git_root=?2 WHERE id=?1",
            params![project_id, new],
        )?;
    }
    Ok(())
}

/// プロジェクトを1件入れる（トランザクションの中で。作業フォルダと同時に作るときにも使う）。
pub(crate) fn insert_project_tx(
    tx: &Connection,
    name: &str,
    repos: &[RepoInfo],
    base: Option<&Path>,
    now: &str,
) -> Result<String> {
    let name = validate_name(name)?;
    check_visible_name(&name)?;
    let id = new_id("prj");
    tx.execute(
        "INSERT INTO projects(id, canonical_path, display_name, repos_initialized, created_at, updated_at) VALUES(?1,?2,?3,1,?4,?4)",
        params![id, base.map(|b| b.to_string_lossy().to_string()), name, now],
    )?;
    insert_repos(tx, &id, repos, now)?;
    sync_git_root(tx, &id)?;
    Ok(id)
}

impl Core {
    fn folder_candidates(&self, selected: &Path) -> Result<PickedFolder> {
        let canonical = std::fs::canonicalize(selected).map_err(|_| {
            AppError::validation(tr!("フォルダが見つかりません", "Folder not found"))
        })?;
        if !canonical.is_dir() {
            return Err(AppError::validation(tr!(
                "フォルダを選択してください",
                "Choose a folder"
            )));
        }
        // フォルダがリポジトリ（の中）ならそのリポジトリ、そうでなければ直下と1つ下のリポジトリ
        let repos = match self.git.as_ref().and_then(|g| g.toplevel(&canonical)) {
            Some(top) => {
                let top = std::fs::canonicalize(&top).unwrap_or(top);
                let folder = top
                    .file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_else(|| display_path(&top));
                vec![RepoInfo {
                    rel: folder.clone(),
                    folder,
                    path: top,
                }]
            }
            None => discover_repos(&canonical),
        };
        Ok(PickedFolder {
            path: canonical,
            repos,
            at: Instant::now(),
        })
    }

    /// ネイティブのフォルダ選択の結果を受け取り、候補のリポジトリを返す（ファイルは変更しない）。
    pub fn folder_pick(&self, selected: &Path) -> Result<Value> {
        let picked = self.folder_candidates(selected)?;
        let id = new_id("pick");
        {
            let mut picks = self.picks.lock();
            picks.retain(|_, p| p.at.elapsed() < PICK_TTL);
            if picks.len() >= MAX_PICKS {
                let oldest = picks
                    .iter()
                    .min_by_key(|(_, p)| p.at)
                    .map(|(k, _)| k.clone());
                if let Some(k) = oldest {
                    picks.remove(&k);
                }
            }
            picks.insert(id.clone(), picked.clone());
        }
        let mut v = self.picked_json(&picked)?;
        v["pickId"] = json!(id);
        Ok(v)
    }

    fn picked_json(&self, picked: &PickedFolder) -> Result<Value> {
        let g = self.git.as_ref();
        let is_repo = g.and_then(|g| g.toplevel(&picked.path)).is_some();
        Ok(json!({
            "displayPath": display_path(&picked.path),
            "name": picked.path.file_name().map(|f| f.to_string_lossy().to_string()),
            "isRepo": is_repo,
            "repos": picked.repos.iter().map(|r| json!({
                "repo": r.rel, "folder": r.folder, "displayPath": display_path(&r.path),
                "branch": g.and_then(|g| g.branch(&r.path)),
            })).collect::<Vec<_>>(),
            "sameBase": self.projects_with_base(&picked.path)?,
        }))
    }

    /// 同じ基準フォルダのプロジェクト（アーカイブしたものを除く）。
    fn projects_with_base(&self, path: &Path) -> Result<Vec<Value>> {
        let path_s = path.to_string_lossy().to_string();
        self.db.with(|c| {
            super::query_json(
                c,
                "SELECT id, display_name FROM projects WHERE canonical_path=?1 AND unregistered_at IS NULL ORDER BY created_at",
                [&path_s],
            )
        })
    }

    /// パスで指定したフォルダの候補（yoke-cli。DEC-20261129-assistant-add-project）。フォルダも、中で見つかったリポジトリも、追加できる場所だけ。
    fn folder_candidates_at(&self, path: &str) -> Result<PickedFolder> {
        let p = Path::new(path);
        if !p.is_absolute() {
            return Err(AppError::validation(tr!(
                "フォルダは絶対パスで指定してください",
                "Specify the folder as an absolute path"
            )));
        }
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let home = std::env::var_os("HOME").map(|h| canon(Path::new(&h)));
        let data = canon(&self.paths.root);
        let check = |path: &Path| match folder_problem(path, home.as_deref(), &data) {
            Some(why) => Err(AppError::validation(trf!(
                "{} は yoke-cli から追加できません：{why}。必要ならyokeの画面でフォルダを選んで追加してください",
                "{} can't be added from yoke-cli: {why}. If needed, choose the folder on the yoke screen",
                display_path(path)
            ))),
            None => Ok(()),
        };
        let real = std::fs::canonicalize(p).map_err(|_| {
            AppError::not_found(tr!("フォルダが見つかりません", "Folder not found"))
        })?;
        // 中を読む前に確かめる
        check(&real)?;
        let picked = self.folder_candidates(&real)?;
        for r in &picked.repos {
            check(&canon(&r.path))?;
        }
        Ok(picked)
    }

    /// フォルダの確認（登録しない。ファイルは変更しない）。
    pub(crate) fn project_inspect(&self, path: &str) -> Result<Value> {
        let picked = self.folder_candidates_at(path)?;
        let mut v = self.picked_json(&picked)?;
        v["path"] = json!(picked.path.to_string_lossy());
        Ok(v)
    }

    /// パスで指定したフォルダを追加する準備。repos が空なら見つかったリポジトリをすべて入れる（作成ダイアログの初期値と同じ）。
    pub(crate) fn project_add_prepare(
        &self,
        path: &str,
        name: Option<&str>,
        repos: &[String],
    ) -> Result<ProjectAdd> {
        let picked = self.folder_candidates_at(path)?;
        if let Some(p) = self.projects_with_base(&picked.path)?.first() {
            return Err(AppError::conflict(trf!(
                "このフォルダは登録済みです: 「{}」（{}）",
                "This folder is already registered: “{}” ({})",
                p["displayName"].as_str().unwrap_or(""),
                p["id"].as_str().unwrap_or("")
            )));
        }
        let folder_name = picked
            .path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        let name = validate_name(name.unwrap_or(&folder_name))?;
        check_visible_name(&name)?;
        let repos = if repos.is_empty() {
            picked.repos.clone()
        } else {
            self.picked_repos(&picked, repos)?
        };
        Ok(ProjectAdd {
            folder: picked.path,
            name,
            repos,
        })
    }

    /// フォルダを基準フォルダにしてプロジェクトを追加する（yoke-cli。runからは画面の確認の後）。ファイルは変更しない。
    pub(crate) fn project_add(
        &self,
        path: &str,
        name: Option<&str>,
        repos: &[String],
    ) -> Result<Value> {
        let a = self.project_add_prepare(path, name, repos)?;
        self.insert_project(&a.name, &a.repos, Some(&a.folder))
    }

    fn pick(&self, id: &str) -> Result<PickedFolder> {
        self.picks
            .lock()
            .get(id)
            .filter(|p| p.at.elapsed() < PICK_TTL)
            .cloned()
            .ok_or_else(|| AppError::not_found(tr!("フォルダの選択が見つかりません（有効期限切れ）。もう一度フォルダを選んでください", "The folder selection was not found (expired). Choose the folder again")))
    }

    /// pickの中から名前で選んだリポジトリ（pickで見つかったもの以外は受け付けない）。
    fn picked_repos(&self, pick: &PickedFolder, labels: &[String]) -> Result<Vec<RepoInfo>> {
        labels
            .iter()
            .map(|l| {
                pick.repos
                    .iter()
                    .find(|r| &r.rel == l)
                    .cloned()
                    .ok_or_else(|| {
                        AppError::not_found(trf!(
                            "リポジトリ「{l}」は選んだフォルダにありません",
                            "Repository “{l}” is not in the chosen folder"
                        ))
                    })
            })
            .collect()
    }

    pub(crate) fn project_repo_rows(&self, project_id: &str) -> Result<Vec<ProjectRepo>> {
        self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT label, path, canonical_path FROM project_repos WHERE project_id=?1 ORDER BY position, label",
            )?;
            let v = st
                .query_map([project_id], |r| {
                    Ok(ProjectRepo {
                        label: r.get(0)?,
                        path: PathBuf::from(r.get::<_, String>(1)?),
                        canonical: PathBuf::from(r.get::<_, String>(2)?),
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })
    }

    fn project_paths(&self, id: &str) -> Result<(Option<String>, Option<String>)> {
        self.db.with(|c| {
            c.query_row(
                "SELECT canonical_path, git_root FROM projects WHERE id=?1 AND unregistered_at IS NULL",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| AppError::not_found(tr!("プロジェクトが見つかりません", "Project not found")))
        })
    }

    /// プロジェクトのフォルダ：基準フォルダ、無ければ単一リポジトリ。知識・スキルのプロジェクト単位の配置、Finder等で使う。
    pub fn project_folder(&self, id: &str) -> Result<PathBuf> {
        let (base, git_root) = self.project_paths(id)?;
        base.or(git_root).map(PathBuf::from).ok_or_else(|| {
            AppError::validation(
                tr!("このプロジェクトには基準フォルダがありません。プロジェクト設定で基準フォルダを設定してください", "This project has no base folder. Set one in the project's settings"),
            )
        })
    }

    /// 「そのまま起動」の作業フォルダ：単一リポジトリのプロジェクトはそのリポジトリ（基準フォルダがリポジトリの中なら基準フォルダ）、
    /// 複数リポジトリのプロジェクトは基準フォルダ。
    pub(crate) fn project_launch_dir(&self, id: &str) -> Result<PathBuf> {
        let (base, git_root) = self.project_paths(id)?;
        match (base.map(PathBuf::from), git_root.map(PathBuf::from)) {
            (Some(b), Some(g)) if b.starts_with(&g) => Ok(b),
            (_, Some(g)) => Ok(g),
            (Some(b), None) => Ok(b),
            (None, None) => Err(AppError::validation(tr!(
                "基準フォルダがないため、そのまま起動できません。作業フォルダかリポジトリを選んでください",
                "Can't start as is because there's no base folder. Choose a working folder or repository"
            ))),
        }
    }

    /// 作成するプロジェクトの名前・リポジトリ・基準フォルダを、画面の選択（pick）から解決する。
    /// picks: [{pickId, repos: [名前]}]、base_pick: 基準フォルダにする選択（無ければ基準フォルダなし）。
    pub(crate) fn project_spec(
        &self,
        name: &str,
        picks: &Value,
        base_pick: Option<&str>,
    ) -> Result<(String, Vec<RepoInfo>, Option<PathBuf>)> {
        let name = validate_name(name)?;
        check_visible_name(&name)?;
        let mut repos: Vec<RepoInfo> = vec![];
        for p in picks.as_array().cloned().unwrap_or_default() {
            let pick = self.pick(p["pickId"].as_str().unwrap_or(""))?;
            let labels: Vec<String> = p["repos"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            repos.extend(self.picked_repos(&pick, &labels)?);
        }
        let base = match base_pick {
            Some(id) => Some(self.pick(id)?.path),
            None => None,
        };
        Ok((name, repos, base))
    }

    /// プロジェクトを作る（作業フォルダは作らない）。picks・base_pick は project_spec と同じ。
    pub fn project_create(
        &self,
        name: &str,
        picks: &Value,
        base_pick: Option<&str>,
    ) -> Result<Value> {
        let (name, repos, base) = self.project_spec(name, picks, base_pick)?;
        if repos.is_empty() && base.is_none() {
            return Err(AppError::validation(tr!(
                "リポジトリか基準フォルダを1つ以上選んでください",
                "Choose at least one repository or a base folder"
            )));
        }
        self.insert_project(&name, &repos, base.as_deref())
    }

    /// パスで指定したフォルダから、まだ入っていないリポジトリを選ぶ（DEC-20261129-assistant-open-and-read）。labels が空なら見つかったものすべて。
    pub(crate) fn project_add_repos_prepare(
        &self,
        id: &str,
        path: &str,
        labels: &[String],
    ) -> Result<Vec<RepoInfo>> {
        self.project_paths(id)?;
        let project = self.project_get(id)?;
        if project["kind"] != "normal" {
            return Err(AppError::validation(tr!(
                "このプロジェクトは変更できません",
                "This project can't be changed"
            )));
        }
        let picked = self.folder_candidates_at(path)?;
        let repos = if labels.is_empty() {
            picked.repos.clone()
        } else {
            self.picked_repos(&picked, labels)?
        };
        if repos.is_empty() {
            return Err(AppError::validation(tr!(
                "このフォルダにGitのリポジトリがありません",
                "There's no Git repository in this folder"
            )));
        }
        let have: HashSet<PathBuf> = self
            .project_repo_rows(id)?
            .into_iter()
            .map(|r| r.canonical)
            .collect();
        let new: Vec<RepoInfo> = repos
            .into_iter()
            .filter(|r| std::fs::canonicalize(&r.path).is_ok_and(|c| !have.contains(&c)))
            .collect();
        if new.is_empty() {
            return Err(AppError::conflict(tr!(
                "このリポジトリはもうプロジェクトに入っています",
                "This repository is already in the project"
            )));
        }
        Ok(new)
    }

    pub(crate) fn project_add_repos_at(
        &self,
        id: &str,
        path: &str,
        labels: &[String],
    ) -> Result<Value> {
        let repos = self.project_add_repos_prepare(id, path, labels)?;
        self.change_repos(id, |tx, now| {
            let (added, skipped) = insert_repos(tx, id, &repos, now)?;
            Ok(json!({ "added": added, "skipped": skipped }))
        })
    }

    fn insert_project(&self, name: &str, repos: &[RepoInfo], base: Option<&Path>) -> Result<Value> {
        let now = now_str();
        let id = self
            .db
            .tx(|tx| insert_project_tx(tx, name, repos, base, &now))?;
        self.emit("projects", Some(&id));
        self.project_get(&id)
    }

    /// 本線のクローンの置き場（設定 `sourceRoots`、DEC-20261203-read-only-main-clone）。~/ は展開する。
    pub(crate) fn source_roots(&self) -> Vec<PathBuf> {
        let home = crate::adapters::probe::home();
        self.setting("sourceRoots")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_str().map(str::trim).map(str::to_string))
            .filter(|s| !s.is_empty())
            .map(|s| match s.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None => PathBuf::from(s),
            })
            .collect()
    }

    /// 本線の置き場ごとのリポジトリ（プロジェクトの作成で選ぶ）。置き場はフォルダ選択（pick）として返すので、
    /// 作成は画面のフォルダ選択と同じく pickId とリポジトリの名前で指定する。読めない置き場は理由だけ返す。
    pub fn project_sources(&self) -> Result<Value> {
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let home = std::env::var_os("HOME").map(|h| canon(Path::new(&h)));
        let data = canon(&self.paths.root);
        let mut out = vec![];
        for root in self.source_roots() {
            let shown = display_path(&root);
            let Ok(real) = std::fs::canonicalize(&root) else {
                out.push(json!({ "root": shown, "problem": tr!("フォルダが見つかりません", "Folder not found") }));
                continue;
            };
            if let Some(why) = folder_problem(&real, home.as_deref(), &data) {
                out.push(json!({ "root": shown, "problem": why }));
                continue;
            }
            let picked = match self.folder_candidates(&real) {
                Ok(p) => p,
                Err(e) => {
                    out.push(json!({ "root": shown, "problem": e.to_string() }));
                    continue;
                }
            };
            let id = new_id("pick");
            {
                let mut picks = self.picks.lock();
                picks.retain(|_, p| p.at.elapsed() < PICK_TTL);
                picks.insert(id.clone(), picked.clone());
            }
            let mut v = self.picked_json(&picked)?;
            v["pickId"] = json!(id);
            v["root"] = json!(shown);
            // 置き場がリポジトリ置き場（Gitではない）なら、CLAUDE.md・.claude/ の置き場（基準フォルダ）の候補
            v["baseCandidate"] = json!(!v["isRepo"].as_bool().unwrap_or(false));
            v["hasClaude"] = json!(
                picked.path.join("CLAUDE.md").is_file() || picked.path.join(".claude").is_dir()
            );
            out.push(v);
        }
        Ok(json!({ "roots": out }))
    }

    /// プロジェクトの既定の作業フォルダ（片付けていないもの。DEC-20261203-read-only-main-clone）。
    pub(crate) fn project_home_unit(&self, project_id: &str) -> Option<String> {
        self.db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT u.id FROM projects p JOIN workspace_units u ON u.id=p.home_unit_id
                     WHERE p.id=?1 AND u.removed_at IS NULL AND u.project_id=p.id",
                    [project_id],
                    |r| r.get::<_, String>(0),
                )
                .optional()?)
            })
            .ok()
            .flatten()
    }

    /// 既定の作業フォルダを決める（unit_id が None なら外す）。このプロジェクトの片付けていない作業フォルダに限る。
    pub fn project_set_home(&self, id: &str, unit_id: Option<&str>) -> Result<Value> {
        self.project_paths(id)?;
        if let Some(u) = unit_id {
            let ok: bool = self.db.with(|c| {
                Ok(c.query_row(
                    "SELECT count(*) FROM workspace_units WHERE id=?1 AND project_id=?2 AND removed_at IS NULL",
                    params![u, id],
                    |r| r.get::<_, i64>(0),
                )? > 0)
            })?;
            if !ok {
                return Err(AppError::not_found(tr!(
                    "このプロジェクトの作業フォルダではありません",
                    "Not a working folder of this project"
                )));
            }
        }
        let now = now_str();
        self.db.with(|c| {
            c.execute(
                "UPDATE projects SET home_unit_id=?2, updated_at=?3, revision=revision+1 WHERE id=?1",
                params![id, unit_id, now],
            )?;
            Ok(())
        })?;
        self.emit("projects", Some(id));
        self.emit("units", None);
        self.project_get(id)
    }

    /// フォルダを選んで、そのままプロジェクトにする（フォルダのリポジトリをすべて含め、フォルダを基準フォルダにする）。
    /// 同じフォルダを基準にしたプロジェクトがあればそれを返す（アーカイブ済みなら戻す）。AC-03。
    pub fn project_register(&self, selected: &Path) -> Result<Value> {
        let picked = self.folder_candidates(selected)?;
        let canon_s = picked.path.to_string_lossy().to_string();
        let name = picked
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| canon_s.clone());
        let now = now_str();
        let (id, existed) = self.db.tx(|tx| {
            let existing: Option<(String, Option<String>)> = tx
                .query_row(
                    "SELECT id, unregistered_at FROM projects WHERE canonical_path=?1 ORDER BY unregistered_at IS NOT NULL, created_at LIMIT 1",
                    [&canon_s],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            match existing {
                Some((id, Some(_))) => {
                    tx.execute("UPDATE projects SET unregistered_at=NULL, updated_at=?2, revision=revision+1 WHERE id=?1", params![id, now])?;
                    Ok((id, false))
                }
                Some((id, None)) => Ok((id, true)),
                None => {
                    let id = new_id("prj");
                    tx.execute(
                        "INSERT INTO projects(id, canonical_path, display_name, repos_initialized, created_at, updated_at) VALUES(?1,?2,?3,1,?4,?4)",
                        params![id, canon_s, name, now],
                    )?;
                    insert_repos(tx, &id, &picked.repos, &now)?;
                    sync_git_root(tx, &id)?;
                    Ok((id, false))
                }
            }
        })?;
        self.emit("projects", Some(&id));
        let mut p = self.project_get(&id)?;
        p["alreadyRegistered"] = json!(existed);
        Ok(p)
    }

    fn change_repos(
        &self,
        id: &str,
        f: impl FnOnce(&Connection, &str) -> Result<Value>,
    ) -> Result<Value> {
        self.project_paths(id)?;
        let now = now_str();
        let out = self.db.tx(|tx| {
            let out = f(tx, &now)?;
            sync_git_root(tx, id)?;
            tx.execute(
                "UPDATE projects SET revision=revision+1, updated_at=?2, repos_initialized=1 WHERE id=?1",
                params![id, now],
            )?;
            Ok(out)
        })?;
        self.emit("projects", Some(id));
        let mut p = self.project_get(id)?;
        p["changed"] = out;
        Ok(p)
    }

    /// 選んだフォルダのリポジトリを追加する（既に入っているものは追加しない）。
    pub fn project_add_repos(&self, id: &str, pick_id: &str, labels: &[String]) -> Result<Value> {
        let pick = self.pick(pick_id)?;
        let repos = self.picked_repos(&pick, labels)?;
        if repos.is_empty() {
            return Err(AppError::validation(tr!(
                "追加するリポジトリを選んでください",
                "Choose repositories to add"
            )));
        }
        self.change_repos(id, |tx, now| {
            let (added, skipped) = insert_repos(tx, id, &repos, now)?;
            Ok(json!({ "added": added, "skipped": skipped }))
        })
    }

    /// 基準フォルダにあって、まだ入っていないリポジトリを追加する（基準フォルダで見つかったものに限る）。
    pub fn project_add_detected(&self, id: &str, labels: &[String]) -> Result<Value> {
        let base = self.project_paths(id)?.0.ok_or_else(|| {
            AppError::validation(tr!("基準フォルダがありません", "There's no base folder"))
        })?;
        let found = discover_repos(Path::new(&base));
        let repos: Vec<RepoInfo> = labels
            .iter()
            .map(|l| {
                found.iter().find(|r| &r.rel == l).cloned().ok_or_else(|| {
                    AppError::not_found(trf!(
                        "リポジトリ「{l}」は基準フォルダにありません",
                        "Repository “{l}” is not in the base folder"
                    ))
                })
            })
            .collect::<Result<_>>()?;
        self.change_repos(id, |tx, now| {
            let (added, skipped) = insert_repos(tx, id, &repos, now)?;
            Ok(json!({ "added": added, "skipped": skipped }))
        })
    }

    /// プロジェクトからリポジトリを外す。ファイル・Git・作成済みのテーマには触れない。
    pub fn project_remove_repo(&self, id: &str, label: &str) -> Result<Value> {
        let (base, _) = self.project_paths(id)?;
        let rows = self.project_repo_rows(id)?;
        if !rows.iter().any(|r| r.label == label) {
            return Err(AppError::not_found(trf!(
                "リポジトリ「{label}」はこのプロジェクトにありません",
                "Repository “{label}” is not in this project"
            )));
        }
        if rows.len() == 1 && base.is_none() {
            return Err(AppError::validation(tr!(
                "基準フォルダがないため、最後のリポジトリは外せません",
                "The last repository can't be removed because there's no base folder"
            )));
        }
        self.change_repos(id, |tx, _| {
            tx.execute(
                "DELETE FROM project_repos WHERE project_id=?1 AND label=?2",
                params![id, label],
            )?;
            Ok(json!({ "removed": label, "filesTouched": false }))
        })
    }

    /// 基準フォルダを変える（pickId）か外す（None）。
    pub fn project_set_base(&self, id: &str, pick_id: Option<&str>) -> Result<Value> {
        let base = match pick_id {
            Some(p) => Some(self.pick(p)?.path.to_string_lossy().to_string()),
            None => None,
        };
        if base.is_none() && self.project_repo_rows(id)?.is_empty() {
            return Err(AppError::validation(tr!(
                "リポジトリがないため、基準フォルダは外せません",
                "The base folder can't be removed because there are no repositories"
            )));
        }
        self.change_repos(id, |tx, _| {
            tx.execute(
                "UPDATE projects SET canonical_path=?2 WHERE id=?1",
                params![id, base],
            )?;
            Ok(json!({ "base": base }))
        })
    }

    /// v2以前のプロジェクトのリポジトリを、登録フォルダから補う（1回だけ。フォルダが見つからなければ次回に回す）。
    /// 単一リポジトリのプロジェクトはそのリポジトリ、リポジトリ置き場は配下のリポジトリすべて。
    pub(crate) fn backfill_project_repos(&self) -> Result<()> {
        let rows: Vec<(String, Option<String>, Option<String>)> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id, canonical_path, git_root FROM projects WHERE repos_initialized=0",
            )?;
            let v = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        let mut changed = false;
        for (id, base, git_root) in rows {
            let repos = match (&git_root, &base) {
                (Some(g), _) if Path::new(g).is_dir() => {
                    let p = PathBuf::from(g);
                    let folder = p
                        .file_name()
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or_else(|| g.clone());
                    vec![RepoInfo {
                        rel: folder.clone(),
                        folder,
                        path: p,
                    }]
                }
                (None, Some(b)) if Path::new(b).is_dir() => discover_repos(Path::new(b)),
                _ => continue,
            };
            let now = now_str();
            self.db.tx(|tx| {
                insert_repos(tx, &id, &repos, &now)?;
                sync_git_root(tx, &id)?;
                tx.execute("UPDATE projects SET repos_initialized=1 WHERE id=?1", [&id])?;
                Ok(())
            })?;
            changed = true;
        }
        if changed {
            self.emit("projects", None);
        }
        Ok(())
    }

    /// 基準フォルダにあって、どのプロジェクトにも入っていないリポジトリ（新しくcloneしたもの等）。
    /// 勝手には追加せず知らせるだけ。同じフォルダを分けた別のプロジェクトのリポジトリは出さない。
    pub(crate) fn unadded_repos(&self, base: Option<&str>) -> Vec<Value> {
        let Some(b) = base.map(Path::new).filter(|b| b.is_dir()) else {
            return vec![];
        };
        if self.git.as_ref().and_then(|g| g.toplevel(b)).is_some() {
            return vec![];
        }
        let known: HashSet<PathBuf> = self
            .db
            .with(|c| {
                let mut st = c.prepare(
                    "SELECT r.canonical_path FROM project_repos r JOIN projects p ON p.id=r.project_id WHERE p.unregistered_at IS NULL",
                )?;
                let v = st
                    .query_map([], |r| r.get::<_, String>(0))?
                    .map(|x| x.map(PathBuf::from))
                    .collect::<std::result::Result<HashSet<_>, _>>()?;
                Ok(v)
            })
            .unwrap_or_default();
        discover_repos(b)
            .into_iter()
            .filter(|r| {
                std::fs::canonicalize(&r.path)
                    .map(|c| !known.contains(&c))
                    .unwrap_or(false)
            })
            .map(|r| json!({ "repo": r.rel, "folder": r.folder }))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_problem_refuses_home_hidden_system_and_data_folders() {
        let home = Path::new("/Users/me");
        let data = Path::new("/Users/me/Library/Application Support/app.yoke.desktop/real");
        let ng = |p: &str| folder_problem(Path::new(p), Some(home), data).is_some();
        for p in [
            "/",
            "/Users",
            "/Users/me",
            "/users/ME",
            "/Users/me/.ssh",
            "/Users/me/dev/.git",
            "/Users/me/Library",
            "/Users/me/library/Mail",
            "/System/Library",
            "/private/etc/ssh",
            "/Volumes",
            "/Users/me/dev/a\u{202E}b",
            "/Users/me/dev/a\nb",
        ] {
            assert!(ng(p), "{p}");
        }
        for p in [
            "/Users/me/dev/app",
            "/Users/me/dev",
            "/Users/me2/app",
            "/Volumes/Disk/app",
            "/Users/me/dev/library",
            "/Users/me/開発/アプリ",
        ] {
            assert!(!ng(p), "{p}");
        }
        assert!(
            folder_problem(Path::new("/data/x"), None, Path::new("/data/x/real")).is_some(),
            "データのフォルダを含む"
        );
        assert!(
            folder_problem(Path::new("/data/x/real/a"), None, Path::new("/data/x/real")).is_some()
        );
    }
}
