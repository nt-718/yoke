//! CLI が起動時に自分で読み込む指示ファイルを探す（読むだけ。DEC-20261205-context-estimate-and-measure）。
//!
//! Claude Code 2.1.335 で確かめた読み込み方（偽 API と InstructionsLoaded フック、モデルは呼ばない）：
//! - 作業フォルダから上のすべてのフォルダの `CLAUDE.md`・`.claude/CLAUDE.md`・`CLAUDE.local.md`・
//!   `.claude/rules/**/*.md`（`paths:` のあるルールは条件つき）。ホームも上のフォルダなので、
//!   `--setting-sources project,local` でも `~/.claude/CLAUDE.md` と `~/.claude/rules` は読まれる。
//! - 個人（`CLAUDE_CONFIG_DIR` または `~/.claude`）の `CLAUDE.md`・`rules/` は `all` のときだけ。
//! - `@path` の取り込み（5段まで）。見つからない取り込みは黙って飛ばされる。
//! - auto memory の `MEMORY.md`（Git のリポジトリごと。worktree は本体と共有）。
//! - `AGENTS.md`・サブフォルダの `CLAUDE.md` は起動時には読まれない。
//! - `--setting-sources ""` では何も読まれない。

use crate::domain::context_estimate::{self as ce, ContextSource, Load};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

/// 1ファイルの上限（これより大きいものは読まずに「大きすぎる」とだけ出す）
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// rules・skills のフォルダを辿る上限
const MAX_WALK_FILES: usize = 300;
/// 取り込みの深さ（Claude Code と同じ）
const MAX_IMPORT_DEPTH: usize = 5;

pub struct ClaudeScan<'a> {
    pub cwd: &'a Path,
    pub home: Option<&'a Path>,
    /// `CLAUDE_CONFIG_DIR` か `~/.claude`
    pub config_dir: &'a Path,
    /// selected / project / all（DEC-20261128-agent-only-knowledge）
    pub cli_context: &'a str,
    /// 管理者の CLAUDE.md（macOS は /Library/Application Support/ClaudeCode/CLAUDE.md）
    pub managed: &'a Path,
}

/// 見つからない取り込み（診断用）
#[derive(Debug, Clone, PartialEq)]
pub struct MissingImport {
    pub from: PathBuf,
    pub target: String,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub sources: Vec<ContextSource>,
    pub missing_imports: Vec<MissingImport>,
    /// 読んだファイルの中身（診断で使う。起動時に入るものと条件つきのものだけ）
    pub texts: Vec<(PathBuf, String)>,
    pub notes: Vec<String>,
}

pub fn default_config_dir(home: Option<&Path>) -> Option<PathBuf> {
    match std::env::var_os("CLAUDE_CONFIG_DIR") {
        Some(d) if !d.is_empty() => Some(PathBuf::from(d)),
        _ => home.map(|h| h.join(".claude")),
    }
}

pub fn managed_claude_md() -> PathBuf {
    PathBuf::from("/Library/Application Support/ClaudeCode/CLAUDE.md")
}

fn read_text(p: &Path) -> Option<Result<String, u64>> {
    let meta = std::fs::metadata(p).ok()?;
    if !meta.is_file() {
        return None;
    }
    if meta.len() > MAX_FILE_BYTES {
        return Some(Err(meta.len()));
    }
    std::fs::read(p)
        .ok()
        .map(|b| Ok(String::from_utf8_lossy(&b).to_string()))
}

fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// 作業フォルダから上のフォルダ（作業フォルダが先頭。ルート `/` は含めない）
fn ancestors(cwd: &Path) -> Vec<PathBuf> {
    cwd.ancestors()
        .filter(|a| a.parent().is_some())
        .map(Path::to_path_buf)
        .collect()
}

/// `.md` を再帰で集める（symlink のフォルダは辿らない）
fn walk_md(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        if out.len() >= MAX_WALK_FILES {
            return;
        }
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            walk_md(&p, out);
        } else if p.extension().and_then(|x| x.to_str()) == Some("md") {
            out.push(p);
        }
    }
}

/// Git のリポジトリの一番上（`.git` のあるフォルダ）
pub fn git_root(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .find(|a| a.join(".git").exists())
        .map(Path::to_path_buf)
}

/// worktree なら本体のフォルダ。auto memory は本体と共有される
pub fn main_worktree_root(cwd: &Path) -> Option<PathBuf> {
    let root = git_root(cwd)?;
    let dotgit = root.join(".git");
    if dotgit.is_dir() {
        return Some(root);
    }
    let text = std::fs::read_to_string(&dotgit).ok()?;
    let gitdir = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let gitdir = if Path::new(gitdir).is_absolute() {
        PathBuf::from(gitdir)
    } else {
        root.join(gitdir)
    };
    // <本体>/.git/worktrees/<名前>
    let common = gitdir.parent()?.parent()?;
    if common.file_name().and_then(|n| n.to_str()) == Some(".git") {
        common.parent().map(Path::to_path_buf)
    } else {
        Some(root)
    }
}

fn label_of(p: &Path) -> String {
    crate::util::display_path(p)
}

struct Walker<'a> {
    scan: Scan,
    seen: BTreeSet<PathBuf>,
    home: Option<&'a Path>,
}

impl Walker<'_> {
    /// ファイル1つを足す。取り込みも辿る。すでに足したファイルは足さない
    fn add_file(
        &mut self,
        kind: &str,
        p: &Path,
        load: Load,
        scope: Option<&str>,
        note: Option<String>,
        depth: usize,
    ) {
        let c = canon(p);
        if self.seen.contains(&c) {
            return;
        }
        let Some(read) = read_text(&c) else { return };
        self.seen.insert(c.clone());
        let text = match read {
            Ok(t) => t,
            Err(size) => {
                let mut s = ContextSource::text(
                    kind,
                    label_of(p),
                    Some(c.to_string_lossy().to_string()),
                    "",
                    load,
                );
                s.chars = size;
                s.tokens = size / 3;
                s.note = Some(trf!(
                    "大きすぎるため中身は読んでいません（{size}バイト）",
                    "Too large to read ({size} bytes)"
                ));
                s.scope = scope.map(str::to_string);
                self.scan.sources.push(s);
                return;
            }
        };
        // paths のあるルールは条件つき
        let (load, note) = if kind == "rule" && load == Load::Start {
            match ce::rule_paths(&text) {
                Some(paths) => (
                    Load::Conditional,
                    Some(trf!(
                        "paths: {}（合うファイルを触ったときだけ）",
                        "paths: {} (only when matching files are touched)",
                        paths.join(", ")
                    )),
                ),
                None => (load, note),
            }
        } else {
            (load, note)
        };
        let mut s = ContextSource::text(
            kind,
            label_of(p),
            Some(c.to_string_lossy().to_string()),
            &text,
            load,
        );
        s.note = note;
        s.scope = scope.map(str::to_string);
        self.scan.sources.push(s);
        if load != Load::Skipped {
            self.scan.texts.push((c.clone(), text.clone()));
        }
        if depth >= MAX_IMPORT_DEPTH {
            return;
        }
        let base = c.parent().map(Path::to_path_buf).unwrap_or_default();
        for imp in ce::imports(&text) {
            let target = if let Some(rest) = imp.strip_prefix("~/") {
                match self.home {
                    Some(h) => h.join(rest),
                    None => continue,
                }
            } else if Path::new(&imp).is_absolute() {
                PathBuf::from(&imp)
            } else {
                base.join(&imp)
            };
            if target.is_file() {
                self.add_file(
                    "import",
                    &target,
                    load,
                    scope,
                    Some(trf!("{} から取り込み", "Imported from {}", label_of(&c))),
                    depth + 1,
                );
            } else if load != Load::Skipped {
                self.scan.missing_imports.push(MissingImport {
                    from: c.clone(),
                    target: imp,
                });
            }
        }
    }

    fn add_rules(&mut self, dir: &Path, load: Load, scope: Option<&str>) {
        let mut files = vec![];
        walk_md(dir, &mut files);
        for f in files {
            self.add_file("rule", &f, load, scope, None, 0);
        }
    }

    /// スキル・コマンド・サブエージェントの一覧（名前と説明だけが入る）を1行にまとめる
    fn add_listing(&mut self, base: &Path, label: String, load: Load, scope: Option<&str>) {
        let mut lines = vec![];
        // skills/<名前>/SKILL.md
        if let Ok(rd) = std::fs::read_dir(base.join("skills")) {
            let mut v: Vec<_> = rd.flatten().map(|e| e.path()).collect();
            v.sort();
            for d in v.into_iter().take(MAX_WALK_FILES) {
                let f = d.join("SKILL.md");
                if let Some(Ok(t)) = read_text(&f) {
                    let name = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    lines.push(ce::listing_text(name, &t));
                }
            }
        }
        for sub in ["commands", "agents"] {
            let mut files = vec![];
            walk_md(&base.join(sub), &mut files);
            for f in files {
                if let Some(Ok(t)) = read_text(&f) {
                    let name = f.file_stem().and_then(|n| n.to_str()).unwrap_or("");
                    lines.push(ce::listing_text(name, &t));
                }
            }
        }
        if lines.is_empty() {
            return;
        }
        let text = lines.join("\n");
        let mut s = ContextSource::text(
            "listing",
            label,
            Some(base.to_string_lossy().to_string()),
            &text,
            load,
        );
        s.note = Some(trf!(
            "{}件の名前と説明",
            "Names and descriptions of {} items",
            lines.len()
        ));
        s.scope = scope.map(str::to_string);
        self.scan.sources.push(s);
    }
}

pub fn scan_claude(s: &ClaudeScan) -> Scan {
    let all = s.cli_context == crate::domain::profile::CLI_CONTEXT_ALL;
    let project = all || s.cli_context == crate::domain::profile::CLI_CONTEXT_PROJECT;
    let mut w = Walker {
        scan: Scan::default(),
        seen: BTreeSet::new(),
        home: s.home,
    };
    if s.managed.is_file() {
        w.add_file(
            "managed",
            s.managed,
            Load::Start,
            Some("everywhere"),
            Some(tr!("管理者の設定", "Set by an administrator").into()),
            0,
        );
    }
    let cfg = canon(s.config_dir);
    let repo = git_root(s.cwd).map(|r| canon(&r));
    // 作業フォルダから上（ホームの .claude も上のフォルダとして読まれる）
    let ploads = if project { Load::Start } else { Load::Skipped };
    for dir in ancestors(s.cwd) {
        let d = canon(&dir);
        let scope = if d == cfg.parent().map(Path::to_path_buf).unwrap_or_default()
            && cfg.ends_with(".claude")
        {
            "everywhere"
        } else if repo.as_ref().is_some_and(|r| d.starts_with(r)) {
            "repo"
        } else {
            "parent"
        };
        w.add_file(
            "project",
            &dir.join("CLAUDE.md"),
            ploads,
            Some(scope),
            None,
            0,
        );
        w.add_file(
            "project",
            &dir.join(".claude").join("CLAUDE.md"),
            ploads,
            Some(scope),
            None,
            0,
        );
        w.add_file(
            "local",
            &dir.join("CLAUDE.local.md"),
            ploads,
            Some(scope),
            None,
            0,
        );
        w.add_rules(&dir.join(".claude").join("rules"), ploads, Some(scope));
    }
    // 個人の設定（all のときだけ。上のフォルダとして読んだものは足さない）
    let uload = if all { Load::Start } else { Load::Skipped };
    w.add_file(
        "user",
        &s.config_dir.join("CLAUDE.md"),
        uload,
        Some("everywhere"),
        None,
        0,
    );
    w.add_rules(&s.config_dir.join("rules"), uload, Some("everywhere"));
    // auto memory（yoke は絞るときに CLAUDE_CODE_DISABLE_AUTO_MEMORY=1 を渡す）
    let mem_root = main_worktree_root(s.cwd).unwrap_or_else(|| s.cwd.to_path_buf());
    let mem = s
        .config_dir
        .join("projects")
        .join(ce::project_slug(&mem_root.to_string_lossy()))
        .join("memory")
        .join("MEMORY.md");
    if let Some(Ok(t)) = read_text(&mem) {
        let head = ce::auto_memory_head(&t);
        let mut src = ContextSource::text(
            "autoMemory",
            label_of(&mem),
            Some(mem.to_string_lossy().to_string()),
            &head,
            uload,
        );
        src.note = Some(trf!("先頭の{}行", "First {} lines", ce::AUTO_MEMORY_LINES));
        src.scope = Some("repo".into());
        w.scan.sources.push(src);
        if all {
            w.scan.texts.push((mem.clone(), head));
        }
    }
    // スキル・コマンド・サブエージェントの一覧
    w.add_listing(
        s.config_dir,
        tr!(
            "個人のスキル・コマンド・エージェント",
            "Personal skills, commands, and agents"
        )
        .into(),
        uload,
        Some("everywhere"),
    );
    if let Some(r) = &repo {
        w.add_listing(
            &r.join(".claude"),
            tr!(
                "リポジトリのスキル・コマンド・エージェント",
                "Repository skills, commands, and agents"
            )
            .into(),
            ploads,
            Some("repo"),
        );
    }
    w.scan.notes.push(
        tr!(
            "CLI 本体の指示・ツールの定義、プラグインと MCP のツール、サブフォルダの CLAUDE.md は数えていません",
            "Not counted: the CLI's own instructions and tool definitions, plugin and MCP tools, and CLAUDE.md files in subfolders"
        )
        .into(),
    );
    w.scan
}

/// Codex の AGENTS.md（全体の1つ＋リポジトリの一番上から作業フォルダまで。合計 32KiB で切られる）
pub fn scan_codex(cwd: &Path, codex_home: Option<&Path>) -> Scan {
    let mut scan = Scan::default();
    let pick = |dir: &Path| -> Option<PathBuf> {
        ["AGENTS.override.md", "AGENTS.md"]
            .iter()
            .map(|n| dir.join(n))
            .find(|p| p.is_file())
    };
    let mut used: u64 = 0;
    let mut push = |scan: &mut Scan, kind: &str, p: PathBuf, scope: &str, limit: bool| {
        let Some(Ok(t)) = read_text(&p) else { return };
        let bytes = t.len() as u64;
        let mut s = ContextSource::text(
            kind,
            label_of(&p),
            Some(p.to_string_lossy().to_string()),
            &t,
            Load::Start,
        );
        s.scope = Some(scope.into());
        if limit {
            if used >= ce::CODEX_DOC_MAX_BYTES {
                s.load = Load::Skipped;
                s.note = Some(trf!(
                    "合計 {} バイトの上限を超えるため読み込まれません",
                    "Not loaded: over the {}-byte total limit",
                    ce::CODEX_DOC_MAX_BYTES
                ));
            } else if used + bytes > ce::CODEX_DOC_MAX_BYTES {
                let keep = ce::CODEX_DOC_MAX_BYTES - used;
                s.note = Some(trf!(
                    "上限のため先頭の {keep} バイトだけ",
                    "Only the first {keep} bytes, due to the limit"
                ));
                s.tokens = s.tokens * keep / bytes.max(1);
            }
            used += bytes;
        }
        if s.load != Load::Skipped {
            scan.texts.push((p.clone(), t));
        }
        scan.sources.push(s);
    };
    if let Some(h) = codex_home
        && let Some(p) = pick(h)
    {
        push(&mut scan, "user", p, "everywhere", false);
    }
    let root = git_root(cwd).unwrap_or_else(|| cwd.to_path_buf());
    let mut dirs: Vec<PathBuf> = cwd
        .ancestors()
        .take_while(|a| a.starts_with(&root))
        .map(Path::to_path_buf)
        .collect();
    dirs.reverse();
    for d in dirs {
        if let Some(p) = pick(&d) {
            push(&mut scan, "codexDoc", p, "repo", true);
        }
    }
    scan.notes.push(
        tr!(
            "CLI 本体の指示・ツールの定義は数えていません",
            "Not counted: the CLI's own instructions and tool definitions"
        )
        .into(),
    );
    scan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    fn tree() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let repo = home.join("dev").join("repo");
        write(&home.join("dev").join("CLAUDE.md"), "parent");
        write(&repo.join(".git").join("HEAD"), "ref: x");
        write(&repo.join("CLAUDE.md"), "root\n@docs/a.md\n@missing.md\n");
        write(&repo.join("docs").join("a.md"), "imported");
        write(&repo.join("CLAUDE.local.md"), "local");
        write(&repo.join("AGENTS.md"), "agents");
        write(&repo.join(".claude").join("rules").join("x.md"), "always");
        write(
            &repo.join(".claude").join("rules").join("y.md"),
            "---\npaths:\n  - src/**\n---\nscoped",
        );
        write(
            &repo
                .join(".claude")
                .join("skills")
                .join("s")
                .join("SKILL.md"),
            "---\nname: s\ndescription: d\n---\n",
        );
        write(&home.join(".claude").join("CLAUDE.md"), "user");
        write(
            &home.join(".claude").join("rules").join("u.md"),
            "user rule",
        );
        (t, home, repo)
    }

    fn loaded(scan: &Scan) -> Vec<(String, Load)> {
        scan.sources
            .iter()
            .map(|s| {
                (
                    std::path::Path::new(s.path.as_deref().unwrap_or(""))
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .to_string(),
                    s.load,
                )
            })
            .collect()
    }

    #[test]
    fn project_context_reads_ancestors_including_home_claude() {
        let (_t, home, repo) = tree();
        let cfg = home.join(".claude");
        let managed = home.join("none");
        let scan = scan_claude(&ClaudeScan {
            cwd: &repo,
            home: Some(&home),
            config_dir: &cfg,
            cli_context: "project",
            managed: &managed,
        });
        let l = loaded(&scan);
        let get = |n: &str| l.iter().find(|(f, _)| f == n).map(|(_, x)| *x);
        assert_eq!(get("a.md"), Some(Load::Start));
        assert_eq!(get("x.md"), Some(Load::Start));
        assert_eq!(get("y.md"), Some(Load::Conditional));
        assert_eq!(get("CLAUDE.local.md"), Some(Load::Start));
        assert_eq!(get("AGENTS.md"), None);
        // ホームの .claude は上のフォルダとして読まれる（project でも）
        assert_eq!(get("u.md"), Some(Load::Start));
        let user_md = scan
            .sources
            .iter()
            .find(|s| {
                s.label.ends_with(".claude/CLAUDE.md")
                    || s.path
                        .as_deref()
                        .is_some_and(|p| p.ends_with("home/.claude/CLAUDE.md"))
            })
            .unwrap();
        assert_eq!(user_md.load, Load::Start);
        assert_eq!(user_md.scope.as_deref(), Some("everywhere"));
        assert_eq!(scan.missing_imports.len(), 1);
        assert_eq!(scan.missing_imports[0].target, "missing.md");
        // 親フォルダの CLAUDE.md も読まれる
        assert!(
            scan.sources
                .iter()
                .any(|s| s.scope.as_deref() == Some("parent") && s.load == Load::Start)
        );
        assert!(
            scan.sources
                .iter()
                .any(|s| s.kind == "listing" && s.load == Load::Start)
        );
    }

    #[test]
    fn selected_context_reads_nothing_and_all_reads_user_settings() {
        let (_t, home, repo) = tree();
        let cfg = home.join("cfg-elsewhere");
        write(&cfg.join("CLAUDE.md"), "user elsewhere");
        let managed = home.join("none");
        let scan = scan_claude(&ClaudeScan {
            cwd: &repo,
            home: Some(&home),
            config_dir: &cfg,
            cli_context: "selected",
            managed: &managed,
        });
        assert!(scan.sources.iter().all(|s| s.load == Load::Skipped));
        assert_eq!(ce::totals(&scan.sources).0, 0);
        let scan = scan_claude(&ClaudeScan {
            cwd: &repo,
            home: Some(&home),
            config_dir: &cfg,
            cli_context: "project",
            managed: &managed,
        });
        let u = scan.sources.iter().find(|s| s.kind == "user").unwrap();
        assert_eq!(u.load, Load::Skipped);
        let scan = scan_claude(&ClaudeScan {
            cwd: &repo,
            home: Some(&home),
            config_dir: &cfg,
            cli_context: "all",
            managed: &managed,
        });
        let u = scan.sources.iter().find(|s| s.kind == "user").unwrap();
        assert_eq!(u.load, Load::Start);
    }

    #[test]
    fn auto_memory_uses_main_worktree() {
        let (_t, home, repo) = tree();
        let wt = home.join("dev").join("wt");
        write(
            &wt.join(".git"),
            &format!("gitdir: {}/.git/worktrees/wt\n", repo.display()),
        );
        std::fs::create_dir_all(repo.join(".git").join("worktrees").join("wt")).unwrap();
        assert_eq!(
            main_worktree_root(&wt).map(|p| canon(&p)),
            Some(canon(&repo))
        );
        let cfg = home.join(".claude");
        let slug = ce::project_slug(&repo.to_string_lossy());
        write(
            &cfg.join("projects")
                .join(&slug)
                .join("memory")
                .join("MEMORY.md"),
            "mem",
        );
        let managed = home.join("none");
        let scan = scan_claude(&ClaudeScan {
            cwd: &wt,
            home: Some(&home),
            config_dir: &cfg,
            cli_context: "all",
            managed: &managed,
        });
        assert!(
            scan.sources
                .iter()
                .any(|s| s.kind == "autoMemory" && s.load == Load::Start)
        );
    }

    #[test]
    fn codex_reads_agents_from_root_to_cwd_with_limit() {
        let (_t, home, repo) = tree();
        write(
            &repo.join("sub").join("AGENTS.override.md"),
            &"x".repeat(40_000),
        );
        write(&repo.join("sub").join("AGENTS.md"), "ignored");
        let scan = scan_codex(&repo.join("sub"), Some(&home.join(".codex")));
        let names: Vec<_> = scan.sources.iter().map(|s| s.label.clone()).collect();
        assert_eq!(names.len(), 2);
        assert!(names[0].ends_with("repo/AGENTS.md"));
        assert!(names[1].ends_with("sub/AGENTS.override.md"));
        assert!(scan.sources[1].note.is_some());
    }
}
