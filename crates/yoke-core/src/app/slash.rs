//! チャットの入力欄のスラッシュコマンド候補（DEC-20261128-chat-slash-commands）。ファイルの読込（副作用）だけを行い、
//! 候補の作成・重複の除去・端末へ切り替えるかの判定は domain::slash_command に任せる。
//!
//! 読む場所（Claude Code）：セッションの作業フォルダの `.claude/commands`・`.claude/skills`、
//! `<CLAUDE_CONFIG_DIR>/commands`・`skills`（claude.ai同期の `skills/synced` を含む）、
//! `installed_plugins.json` に入っていて設定の `enabledPlugins` で有効なプラグインの `commands`・`skills`。
//! Codex 0.148.0 はカスタムのコマンドを持たない（スキルは `$` で呼ぶ）ので組み込みだけ。

use super::Core;
use crate::adapters::claude;
use crate::domain::slash_command::{self as sc, SlashCommand};
use crate::domain::types::Adapter;
use crate::error::Result;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use yoke_i18n::{tr, trf};

/// 1ファイルの上限（それより大きいものは候補にしない）
const FILE_MAX: u64 = 256 * 1024;
/// カスタムの候補の上限
const CUSTOM_MAX: usize = 400;
/// commands の下のフォルダの深さ
const DEPTH_MAX: usize = 3;

struct Collector {
    out: Vec<SlashCommand>,
}

impl Collector {
    fn full(&self) -> bool {
        self.out.len() >= CUSTOM_MAX
    }
}

fn read_small(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > FILE_MAX {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

/// `commands/` 以下の `*.md`。名前はファイル名（拡張子なし）。下のフォルダは出どころの表示にだけ使う
/// （Claude Codeはフォルダを名前に含めない）。
fn scan_commands(
    c: &mut Collector,
    dir: &Path,
    sub: &str,
    depth: usize,
    prefix: Option<&str>,
    source: &str,
    label: &str,
) {
    for p in sorted_entries(dir) {
        if c.full() {
            return;
        }
        let Some(file_name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if file_name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if depth < DEPTH_MAX {
                let next = if sub.is_empty() {
                    file_name.to_string()
                } else {
                    format!("{sub}/{file_name}")
                };
                scan_commands(c, &p, &next, depth + 1, prefix, source, label);
            }
            continue;
        }
        let Some(stem) = file_name.strip_suffix(".md") else {
            continue;
        };
        let Some(text) = read_small(&p) else { continue };
        let label = if sub.is_empty() {
            label.to_string()
        } else {
            trf!("{label}（{sub}）", "{label} ({sub})")
        };
        let name = match prefix {
            Some(p) => format!("{p}:{stem}"),
            None => stem.to_string(),
        };
        if let Some(cmd) = sc::command_from_md(&name, &text, source, &label) {
            c.out.push(cmd);
        }
    }
}

/// `skills/<name>/SKILL.md`。
fn scan_skills(c: &mut Collector, dir: &Path, prefix: Option<&str>, source: &str, label: &str) {
    for p in sorted_entries(dir) {
        if c.full() {
            return;
        }
        let Some(dir_name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if dir_name.starts_with('.') || !p.is_dir() {
            continue;
        }
        let Some(text) = read_small(&p.join("SKILL.md")) else {
            continue;
        };
        if let Some(cmd) = sc::skill_command(dir_name, &text, prefix, source, label) {
            c.out.push(cmd);
        }
    }
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&read_small(path)?).ok()
}

/// 設定の `enabledPlugins`（ユーザー→プロジェクト→ローカルの順に上書き）。
fn enabled_plugins(config: &Path, cwd: &Path) -> BTreeMap<String, bool> {
    let mut m = BTreeMap::new();
    for p in [
        config.join("settings.json"),
        cwd.join(".claude/settings.json"),
        cwd.join(".claude/settings.local.json"),
    ] {
        if let Some(Value::Object(o)) = read_json(&p).and_then(|v| v.get("enabledPlugins").cloned())
        {
            for (k, v) in o {
                if let Some(b) = v.as_bool() {
                    m.insert(k, b);
                }
            }
        }
    }
    m
}

/// installed_plugins.json の項目のうち、このセッションで使われるもの（ユーザー単位、または作業フォルダかその上のプロジェクト単位）。
fn plugin_installs(config: &Path, cwd: &Path) -> Vec<(String, PathBuf)> {
    let Some(v) = read_json(&config.join("plugins/installed_plugins.json")) else {
        return vec![];
    };
    let enabled = enabled_plugins(config, cwd);
    let mut out = vec![];
    let Some(plugins) = v.get("plugins").and_then(Value::as_object) else {
        return out;
    };
    for (key, entries) in plugins {
        if enabled.get(key) != Some(&true) {
            continue;
        }
        let Some(arr) = entries.as_array() else {
            continue;
        };
        let entry = arr
            .iter()
            .find(|e| match e.get("scope").and_then(Value::as_str) {
                Some("user") | None => true,
                Some(_) => e
                    .get("projectPath")
                    .and_then(Value::as_str)
                    .is_some_and(|pp| cwd.starts_with(pp)),
            });
        if let Some(path) = entry
            .and_then(|e| e.get("installPath"))
            .and_then(Value::as_str)
        {
            out.push((key.clone(), PathBuf::from(path)));
        }
    }
    out
}

fn plugin_name(key: &str, install: &Path) -> String {
    read_json(&install.join(".claude-plugin/plugin.json"))
        .and_then(|v| v.get("name").and_then(Value::as_str).map(str::to_string))
        .filter(|n| sc::valid_name(n))
        .unwrap_or_else(|| key.split('@').next().unwrap_or(key).to_string())
}

/// Claude Code のカスタムの候補（優先順：プロジェクト→ユーザー→プラグイン）。
pub(crate) fn claude_custom(config: &Path, cwd: &Path) -> Vec<SlashCommand> {
    let mut c = Collector { out: vec![] };
    // スキルとコマンドが同じ名前ならスキルが優先される（Claude Codeの文書）
    scan_skills(
        &mut c,
        &cwd.join(".claude/skills"),
        None,
        "project",
        tr!("プロジェクトのスキル", "Project skill"),
    );
    scan_commands(
        &mut c,
        &cwd.join(".claude/commands"),
        "",
        0,
        None,
        "project",
        tr!("プロジェクトのコマンド", "Project command"),
    );
    scan_skills(
        &mut c,
        &config.join("skills"),
        None,
        "user",
        tr!("個人のスキル", "Personal skill"),
    );
    // claude.aiから同期したスキルは skills/synced/<バケット>/<スキル>/SKILL.md
    for bucket in sorted_entries(&config.join("skills/synced")) {
        if bucket.is_dir() {
            scan_skills(
                &mut c,
                &bucket,
                None,
                "user",
                tr!("claude.ai同期のスキル", "Skill synced from claude.ai"),
            );
        }
    }
    scan_commands(
        &mut c,
        &config.join("commands"),
        "",
        0,
        None,
        "user",
        tr!("個人のコマンド", "Personal command"),
    );
    for (key, install) in plugin_installs(config, cwd) {
        let name = plugin_name(&key, &install);
        let label = trf!("プラグイン {name}", "Plugin {name}");
        scan_skills(
            &mut c,
            &install.join("skills"),
            Some(&name),
            "plugin",
            &label,
        );
        scan_commands(
            &mut c,
            &install.join("commands"),
            "",
            0,
            Some(&name),
            "plugin",
            &label,
        );
    }
    c.out
}

/// `agents/` 以下の `*.md`（下のフォルダも読む）。名前は定義の `name`。プラグインは名前空間（プラグイン名と
/// 下のフォルダ）を前に付ける（`my-plugin:review:security`。Claude Code の文書）。
fn scan_agents(
    out: &mut Vec<sc::Subagent>,
    dir: &Path,
    sub: &str,
    depth: usize,
    plugin: Option<&str>,
    source: &str,
    label: &str,
) {
    for p in sorted_entries(dir) {
        if out.len() >= CUSTOM_MAX {
            return;
        }
        let Some(file_name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if file_name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if depth < DEPTH_MAX {
                let next = if sub.is_empty() {
                    file_name.to_string()
                } else {
                    format!("{sub}:{file_name}")
                };
                scan_agents(out, &p, &next, depth + 1, plugin, source, label);
            }
            continue;
        }
        if !file_name.ends_with(".md") {
            continue;
        }
        let Some(text) = read_small(&p) else { continue };
        let prefix = match (plugin, sub.is_empty()) {
            (Some(pl), true) => Some(pl.to_string()),
            (Some(pl), false) => Some(format!("{pl}:{sub}")),
            (None, _) => None,
        };
        if let Some(a) = sc::subagent_from_md(&text, prefix.as_deref(), source, label) {
            out.push(a);
        }
    }
}

/// プロジェクトの `.claude/agents` を探すフォルダ：作業フォルダから、Git リポジトリのルートまで上へ（近いものが先）。
/// リポジトリの外（テーマのルートなど）なら作業フォルダだけ。
fn project_agent_dirs(cwd: &Path) -> Vec<PathBuf> {
    let mut chain = vec![];
    for d in cwd.ancestors() {
        chain.push(d.to_path_buf());
        if d.join(".git").exists() {
            return chain;
        }
    }
    vec![cwd.to_path_buf()]
}

/// Claude Code のサブエージェントの候補（優先順：プロジェクト→ユーザー→プラグイン→組み込み）。
pub(crate) fn claude_subagents(config: &Path, cwd: &Path) -> Vec<sc::Subagent> {
    let mut out = vec![];
    for d in project_agent_dirs(cwd) {
        scan_agents(
            &mut out,
            &d.join(".claude/agents"),
            "",
            0,
            None,
            "project",
            tr!("プロジェクト", "Project"),
        );
    }
    scan_agents(
        &mut out,
        &config.join("agents"),
        "",
        0,
        None,
        "user",
        tr!("個人", "Personal"),
    );
    for (key, install) in plugin_installs(config, cwd) {
        let name = plugin_name(&key, &install);
        let label = trf!("プラグイン {name}", "Plugin {name}");
        scan_agents(
            &mut out,
            &install.join("agents"),
            "",
            0,
            Some(&name),
            "plugin",
            &label,
        );
    }
    out.extend(sc::builtin_subagents());
    sc::dedupe_subagents(out)
}

impl Core {
    /// 入力欄の `@` の候補（DEC-20261205-mention-subagents）：Claude Code のサブエージェントの名前・説明・出どころだけ（本文は返さない）。
    /// Codex は対象外（空の一覧）。
    pub fn session_subagents(&self, run_id: &str) -> Result<Value> {
        let ctx = self.run_ctx(run_id)?;
        if ctx.adapter != Adapter::ClaudeCode {
            return Ok(json!({ "adapter": ctx.adapter.as_str(), "agents": [], "notes": [] }));
        }
        let cwd: String = self.db.with(|c| {
            Ok(c.query_row("SELECT cwd FROM runs WHERE id=?1", [run_id], |r| r.get(0))?)
        })?;
        let agents = claude_subagents(&claude::config_dir(), Path::new(&cwd));
        let mut notes: Vec<String> = vec![];
        let verified = sc::SUBAGENT_VERIFIED_VERSION;
        let cli_version = self
            .selected_executable(ctx.adapter)
            .ok()
            .and_then(|(_, _, v, _, _)| v)
            .and_then(|v| sc::version_number(&v));
        if cli_version.as_deref().is_some_and(|v| v != verified) {
            notes.push(trf!(
                "組み込みのサブエージェントは Claude Code {verified} で確認した一覧です（使用中は {}）",
                "Built-in subagents were verified with Claude Code {verified} (in use: {})",
                cli_version.as_deref().unwrap_or("")
            ));
        }
        Ok(json!({ "adapter": ctx.adapter.as_str(), "agents": agents, "notes": notes }))
    }

    /// 入力欄の / の候補（組み込み＋カスタム）。本文は返さず、名前・説明・引数の書式・出どころだけ。
    pub fn session_slash_commands(&self, run_id: &str) -> Result<Value> {
        let ctx = self.run_ctx(run_id)?;
        let cwd: String = self.db.with(|c| {
            Ok(c.query_row("SELECT cwd FROM runs WHERE id=?1", [run_id], |r| r.get(0))?)
        })?;
        let cwd = PathBuf::from(cwd);
        let mut notes: Vec<String> = vec![];
        let mut list = sc::builtins(ctx.adapter);
        match ctx.adapter {
            Adapter::ClaudeCode => {
                let config = claude::config_dir();
                list.extend(claude_custom(&config, &cwd));
                if config.join("plugins/synced").is_dir() {
                    notes.push(
                        tr!("claude.aiから同期したプラグインのコマンドは一覧に出ません（入力すれば送れます）", "Commands of plugins synced from claude.ai aren't listed (you can still type them)").into(),
                    );
                }
            }
            Adapter::Codex => {
                notes.push(
                    tr!(
                        "Codexのスキルは $ で呼び出します（一覧には出しません）",
                        "Codex skills are called with $ (not listed)"
                    )
                    .into(),
                );
            }
        }
        let list = sc::dedupe(list);
        let verified = sc::verified_version(ctx.adapter);
        let cli_version = self
            .selected_executable(ctx.adapter)
            .ok()
            .and_then(|(_, _, v, _, _)| v)
            .and_then(|v| sc::version_number(&v));
        let matches = cli_version.as_deref().map(|v| v == verified);
        if matches == Some(false) {
            notes.push(trf!(
                "組み込みのコマンドは {} {verified} で確認した一覧です（使用中は {}）。一覧にないものも入力すれば送れます", "Built-in commands were verified with {} {verified} (in use: {}). You can type ones not listed",
                ctx.adapter.label(),
                cli_version.as_deref().unwrap_or("")
            ));
        }
        Ok(json!({
            "adapter": ctx.adapter.as_str(),
            "commands": list,
            "verifiedVersion": verified,
            "cliVersion": cli_version,
            "versionMatches": matches,
            "notes": notes,
        }))
    }

    /// 送信する入力が、端末に画面を開く組み込みのコマンドか（送信後に端末表示へ切り替える）。
    pub(crate) fn slash_needs_terminal(&self, run_id: &str, text: &str) -> Option<String> {
        let ctx = self.run_ctx(run_id).ok()?;
        let list = sc::builtins(ctx.adapter);
        sc::needs_terminal(&list, text).map(|c| c.name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn collects_subagents_by_priority_and_walks_up_to_the_repo_root() {
        let cfg = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".git")).unwrap();
        let cwd = repo.path().join("pkg/app");
        let md = |n: &str, d: &str| format!("---\nname: {n}\ndescription: {d}\n---\nbody\n");
        write(&cwd.join(".claude/agents/near.md"), &md("reviewer", "near"));
        write(
            &repo.path().join(".claude/agents/far.md"),
            &md("reviewer", "far"),
        );
        write(
            &repo.path().join(".claude/agents/sub/deep.md"),
            &md("deep", "in a subfolder"),
        );
        write(&cfg.path().join("agents/mine.md"), &md("mine", "personal"));
        write(
            &cfg.path().join("agents/explore.md"),
            &md("Explore", "my own explore"),
        );
        write(
            &cfg.path().join("agents/broken.md"),
            "---\nname: broken\n---\n",
        );
        // 有効なプラグインのサブエージェントは名前空間付き（下のフォルダも名前に入る）
        let plug = tempfile::tempdir().unwrap();
        write(
            &plug.path().join(".claude-plugin/plugin.json"),
            r#"{"name":"eng"}"#,
        );
        write(
            &plug.path().join("agents/review/security.md"),
            &md("security", "plugin agent"),
        );
        let installed = json!({"version": 2, "plugins": {"eng@mk": [{"scope": "user", "installPath": plug.path()}]}});
        write(
            &cfg.path().join("plugins/installed_plugins.json"),
            &installed.to_string(),
        );
        write(
            &cfg.path().join("settings.json"),
            r#"{"enabledPlugins":{"eng@mk":true}}"#,
        );
        let v = claude_subagents(cfg.path(), &cwd);
        assert_eq!(
            v.iter()
                .find(|a| a.source == "plugin")
                .map(|a| a.name.as_str()),
            Some("eng:review:security")
        );
        let by = |n: &str| v.iter().find(|a| a.name == n).unwrap();
        assert_eq!(by("reviewer").description, "near", "近いフォルダが優先");
        assert_eq!(by("deep").source, "project");
        assert_eq!(by("mine").source, "user");
        assert_eq!(
            by("Explore").description,
            "my own explore",
            "同じ名前なら組み込みより個人の定義"
        );
        assert_eq!(by("Plan").source, "builtin");
        assert!(v.iter().all(|a| a.name != "broken"));
        // リポジトリの外なら作業フォルダだけ
        let loose = tempfile::tempdir().unwrap();
        write(&loose.path().join(".claude/agents/x.md"), &md("x", "d"));
        assert!(
            claude_subagents(cfg.path(), loose.path())
                .iter()
                .any(|a| a.name == "x")
        );
    }

    #[test]
    fn collects_project_user_and_enabled_plugins() {
        let cfg = tempfile::tempdir().unwrap();
        let proj = tempfile::tempdir().unwrap();
        let plug = tempfile::tempdir().unwrap();
        let off = tempfile::tempdir().unwrap();
        let cfg = cfg.path();
        let cwd = proj.path();
        write(
            &cwd.join(".claude/commands/fix.md"),
            "---\ndescription: 直す\nargument-hint: <n>\n---\n",
        );
        write(&cwd.join(".claude/commands/front/comp.md"), "部品を作る");
        write(&cwd.join(".claude/commands/notes.txt"), "対象外");
        write(
            &cwd.join(".claude/skills/deploy/SKILL.md"),
            "---\nname: deploy\ndescription: 配布\n---\n",
        );
        write(
            &cwd.join(".claude/skills/hidden/SKILL.md"),
            "---\nname: hidden\nuser-invocable: false\n---\n",
        );
        write(
            &cfg.join("commands/mine.md"),
            "---\ndescription: 個人\n---\n",
        );
        write(
            &cfg.join("skills/synced/b1/synced-one/SKILL.md"),
            "---\nname: synced-one\ndescription: 同期\n---\n",
        );
        write(
            &cfg.join("skills/fix/SKILL.md"),
            "---\nname: fix\ndescription: 個人のfix\n---\n",
        );
        write(
            &cfg.join("commands/big.md"),
            &"x".repeat(FILE_MAX as usize + 1),
        );
        // プラグイン：有効なものだけ
        write(
            &plug.path().join(".claude-plugin/plugin.json"),
            r#"{"name":"eng"}"#,
        );
        write(
            &plug.path().join("skills/review/SKILL.md"),
            "---\nname: review\ndescription: 見る\n---\n",
        );
        write(&plug.path().join("commands/ship.md"), "出荷する");
        write(&off.path().join("commands/nope.md"), "無効");
        let installed = json!({"version": 2, "plugins": {
            "eng@mk": [{"scope": "user", "installPath": plug.path()}],
            "off@mk": [{"scope": "user", "installPath": off.path()}],
            "other@mk": [{"scope": "project", "projectPath": "/elsewhere", "installPath": off.path()}]
        }});
        write(
            &cfg.join("plugins/installed_plugins.json"),
            &installed.to_string(),
        );
        write(
            &cfg.join("settings.json"),
            r#"{"enabledPlugins":{"eng@mk":true,"off@mk":true,"other@mk":true}}"#,
        );
        write(
            &cwd.join(".claude/settings.local.json"),
            r#"{"enabledPlugins":{"off@mk":false}}"#,
        );

        let list = sc::dedupe(claude_custom(cfg, cwd));
        let names: Vec<&str> = list.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"fix"));
        assert!(names.contains(&"comp"));
        assert!(names.contains(&"deploy"));
        assert!(names.contains(&"mine"));
        assert!(names.contains(&"synced-one"));
        assert!(names.contains(&"eng:review"));
        assert!(names.contains(&"eng:ship"));
        assert!(!names.contains(&"hidden"));
        assert!(!names.contains(&"big"));
        assert!(!names.contains(&"nope"));
        assert!(!names.iter().any(|n| n.contains("notes")));
        // プロジェクトのコマンドが個人のスキルより先
        let fix = list.iter().find(|c| c.name == "fix").unwrap();
        assert_eq!(fix.source, "project");
        assert_eq!(fix.argument_hint.as_deref(), Some("<n>"));
        let comp = list.iter().find(|c| c.name == "comp").unwrap();
        assert_eq!(comp.source_label, "プロジェクトのコマンド（front）");
        assert_eq!(comp.description, "部品を作る");
    }
}
