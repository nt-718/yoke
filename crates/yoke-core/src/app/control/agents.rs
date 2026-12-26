use super::*;

pub(super) fn agent_list(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let archived = p.get("includeArchived").and_then(Value::as_bool);
    Ok(json!(c.profile_list_with(archived.unwrap_or(false))?))
}

pub(super) fn agent_get(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.profile_get(&c.resolve_agent(p)?)
}

pub(super) fn agent_usage(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.agent_usage(&c.resolve_agent(p)?)
}

pub(super) fn agent_export(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.agent_export(&c.resolve_agent(p)?)
}

pub(super) fn agent_import(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.agent_import(p)
}

pub(super) fn agent_archive(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    let id = c.resolve_agent(p)?;
    c.profile_archive(&id)?;
    Ok(json!({ "id": id, "archived": true }))
}

pub(super) fn agent_restore(c: &Core, _: &Caller, p: &Value) -> Result<Value> {
    c.profile_restore(&c.resolve_archived_agent(p)?)
}

impl Core {
    /// 名前かIDからエージェント（アーカイブしていないもの）を1つ決める。
    pub(crate) fn resolve_agent(&self, p: &Value) -> Result<String> {
        self.resolve_agent_in(p, false)
    }

    /// 名前かIDから、アーカイブしたエージェントを1つ決める。
    pub(crate) fn resolve_archived_agent(&self, p: &Value) -> Result<String> {
        self.resolve_agent_in(p, true)
    }

    pub(super) fn resolve_agent_in(&self, p: &Value, archived: bool) -> Result<String> {
        let what = if archived {
            tr!("アーカイブしたエージェント", "Archived agent")
        } else {
            tr!("エージェント", "Agent")
        };
        let key = opt_str(p, "id")
            .or_else(|| opt_str(p, "name"))
            .ok_or_else(|| {
                AppError::validation(tr!(
                    "エージェントの名前かIDを指定してください",
                    "Specify the agent's name or ID"
                ))
            })?;
        let ids: Vec<String> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id FROM profiles WHERE (archived_at IS NOT NULL)=?2 AND (id=?1 OR name=?1) ORDER BY id=?1 DESC",
            )?;
            let v = st
                .query_map(params![key, archived], |r| r.get(0))?
                .collect::<std::result::Result<Vec<String>, _>>()?;
            Ok(v)
        })?;
        match ids.as_slice() {
            [] => Err(AppError::not_found(trf!(
                "{what}「{key}」が見つかりません",
                "{what} “{key}” was not found"
            ))),
            [one] => Ok(one.clone()),
            [first, ..] if first == key => Ok(first.clone()),
            _ => Err(AppError::conflict(trf!(
                "「{key}」という名前の{what}が複数あります。IDで指定してください",
                "{what} “{key}” matches more than one. Specify it by ID"
            ))),
        }
    }

    /// タイトル・名前かIDを、知識・スキルのIDへ。見つからない・同名が複数ならVALIDATION。
    pub(super) fn resolve_refs(
        &self,
        table: &str,
        label_col: &str,
        what: &str,
        refs: &[String],
    ) -> Result<Vec<String>> {
        // IDはアーカイブ済みでも解決する（紐づけは残す。DEC-20261208-archive-skills・DEC-20261210-keep-links-on-agent-import）。名前・タイトルは有効なものだけ。
        let sql = format!(
            "SELECT id FROM {table} WHERE id=?1 OR ({label_col}=?1 AND archived_at IS NULL) ORDER BY id=?1 DESC"
        );
        let mut out = vec![];
        for r in refs {
            let ids: Vec<String> = self.db.with(|c| {
                let mut st = c.prepare(&sql)?;
                let v = st
                    .query_map([r], |x| x.get(0))?
                    .collect::<std::result::Result<Vec<String>, _>>()?;
                Ok(v)
            })?;
            match ids.as_slice() {
                [] => {
                    return Err(AppError::validation(trf!(
                        "{what}「{r}」が見つかりません",
                        "{what} “{r}” was not found"
                    )));
                }
                [one] => out.push(one.clone()),
                [first, ..] if first == r => out.push(first.clone()),
                _ => {
                    return Err(AppError::validation(trf!(
                        "{what}「{r}」が複数あります。IDで指定してください",
                        "{what} “{r}” matches more than one. Specify it by ID"
                    )));
                }
            }
        }
        Ok(out)
    }

    /// IDを書き出し用の参照へ（有効で同名がなければタイトル・名前、ほかはID）。
    /// アーカイブ済みは名前では取り込めない（同名の別の項目へ付け替わる）ので、常にIDで書く（DEC-20261210-keep-links-on-agent-import）。
    pub(super) fn ref_labels(
        &self,
        table: &str,
        label_col: &str,
        ids: &[String],
    ) -> Result<Vec<String>> {
        let one = format!("SELECT {label_col} FROM {table} WHERE id=?1 AND archived_at IS NULL");
        let count =
            format!("SELECT count(*) FROM {table} WHERE archived_at IS NULL AND {label_col}=?1");
        ids.iter()
            .map(|id| {
                self.db.with(|c| {
                    let label: Option<String> = c.query_row(&one, [id], |r| r.get(0)).ok();
                    Ok(match label {
                        Some(l) if c.query_row(&count, [&l], |r| r.get::<_, i64>(0))? == 1 => l,
                        _ => id.clone(),
                    })
                })
            })
            .collect()
    }

    pub(super) fn agent_export(&self, id: &str) -> Result<Value> {
        let (_, name, cfg) = self.load_profile(id)?;
        let f = self.agent_file_of(&name, &cfg)?;
        Ok(
            json!({ "id": id, "name": name, "fileName": agent_file::file_name(&name), "content": agent_file::render(&f) }),
        )
    }

    pub(super) fn agent_file_of(&self, name: &str, cfg: &ProfileConfig) -> Result<AgentFile> {
        Ok(AgentFile {
            name: name.to_string(),
            icon: cfg.icon.clone(),
            summary: cfg.summary.clone(),
            adapter: Some(cfg.adapter),
            model: Some(cfg.model.clone().unwrap_or_default()),
            knowledge: Some(self.ref_labels("knowledge_items", "title", &cfg.knowledge_ids)?),
            skills: Some(self.ref_labels("skills", "name", &cfg.skill_ids)?),
            tools: Some(self.ref_labels("tools", "name", &cfg.tool_ids)?),
            args: Some(cfg.extra_argv.clone()),
            context: Some(cfg.cli_context.clone()),
            autocompact: cfg.autocompact_tokens,
            instructions: cfg.instructions.clone().unwrap_or_default(),
            ..Default::default()
        })
    }

    /// 新しく作るエージェントの土台（DEC-20261219-agents-behavior-knowledge-project）。ファイルに context がなければリポジトリの設定まで読み込む
    pub(super) fn new_agent_config(&self, adapter: Adapter) -> ProfileConfig {
        ProfileConfig {
            cli_context: crate::domain::profile::NEW_AGENT_CLI_CONTEXT.into(),
            ..self.default_profile_config(adapter)
        }
    }

    /// ファイルの内容をエージェントの設定へ。書かれていない項目は base の値を残す。
    pub(super) fn agent_config_from_file(
        &self,
        f: &AgentFile,
        mut cfg: ProfileConfig,
    ) -> Result<ProfileConfig> {
        let non_empty = |s: &String| Some(s.clone()).filter(|s| !s.is_empty());
        if let Some(a) = f.adapter {
            cfg.adapter = a;
        }
        if let Some(m) = &f.model {
            cfg.model = non_empty(m);
        }
        if let Some(i) = &f.icon {
            cfg.icon = non_empty(i);
        }
        if let Some(s) = &f.summary {
            cfg.summary = non_empty(s);
        }
        if let Some(k) = &f.knowledge {
            cfg.knowledge_ids =
                self.resolve_refs("knowledge_items", "title", tr!("知識", "Knowledge"), k)?;
        }
        if let Some(s) = &f.skills {
            cfg.skill_ids = self.resolve_refs("skills", "name", tr!("スキル", "Skill"), s)?;
        }
        if let Some(t) = &f.tools {
            cfg.tool_ids = self.resolve_refs("tools", "name", tr!("ツール", "Tool"), t)?;
        }
        if let Some(a) = &f.args {
            cfg.extra_argv = a.clone();
        }
        if let Some(c) = &f.context {
            cfg.cli_context = c.clone();
        }
        if let Some(n) = f.autocompact {
            cfg.autocompact_tokens = Some(n);
        }
        cfg.instructions = non_empty(&f.instructions);
        Ok(cfg)
    }

    /// 同じ名前のエージェントがあれば更新して版を1つ増やす。new=true なら同名があればCONFLICT。
    /// 検証は画面からの保存（profile_save）と同じ。
    pub(super) fn agent_import(&self, p: &Value) -> Result<Value> {
        let a = self.agent_import_prepare(p)?;
        let saved = self.profile_save(
            a.existing.as_ref().map(|e| e.0.as_str()),
            &a.file.name,
            &a.cfg,
            a.existing.as_ref().map(|e| e.1),
        )?;
        let warnings: Vec<Value> = saved["check"]["issues"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|i| i["severity"] == "warning")
            .map(|i| i["message"].clone())
            .collect();
        Ok(json!({
            "id": saved["id"], "name": saved["name"], "revision": saved["revision"],
            "created": a.existing.is_none(), "ignored": a.file.ignored, "notes": a.file.notes, "warnings": warnings,
        }))
    }

    /// 取り込む内容を読み、保存する設定を決める（保存しない）。確認の画面の差分も同じものから作る。
    pub(super) fn agent_import_prepare(&self, p: &Value) -> Result<AgentImport> {
        let content = p.get("content").and_then(Value::as_str).ok_or_else(|| {
            AppError::validation(tr!(
                "content（ファイルの内容）を指定してください",
                "Specify content (the file contents)"
            ))
        })?;
        let new = p.get("new").and_then(Value::as_bool).unwrap_or(false);
        let f = agent_file::parse(content).map_err(AppError::validation)?;
        let same: Vec<String> = self.db.with(|c| {
            let mut st =
                c.prepare("SELECT id FROM profiles WHERE archived_at IS NULL AND name=?1")?;
            let v = st
                .query_map([&f.name], |r| r.get(0))?
                .collect::<std::result::Result<Vec<String>, _>>()?;
            Ok(v)
        })?;
        if same.len() > 1 {
            return Err(AppError::conflict(trf!(
                "「{}」という名前のエージェントが複数あります。画面で名前を変えてから取り込んでください",
                "More than one agent is named “{}”. Rename one on screen before importing",
                f.name
            )));
        }
        if new && !same.is_empty() {
            return Err(AppError::conflict(trf!(
                "「{}」という名前のエージェントが既にあります（--new を外すと更新します）",
                "An agent named “{}” already exists (drop --new to update it)",
                f.name
            )));
        }
        let existing = match same.into_iter().next() {
            Some(id) => {
                let (rev, _, cfg) = self.load_profile(&id)?;
                Some((id, rev, cfg))
            }
            None => None,
        };
        let base = match &existing {
            Some((_, _, cfg)) => cfg.clone(),
            None => self.new_agent_config(f.adapter.unwrap_or(Adapter::ClaudeCode)),
        };
        let cfg = self.agent_config_from_file(&f, base)?;
        Ok(AgentImport {
            file: f,
            existing,
            cfg,
        })
    }

    // ---- AI向けの同梱物 ----

    /// 「yoke 操作」エージェントのひな形（保存しない。画面の新規作成の初期値にする）。
    pub fn profile_template(&self) -> Result<Value> {
        let f = agent_file::parse(operator_asset()).map_err(AppError::internal)?;
        let base = self.new_agent_config(f.adapter.unwrap_or(Adapter::ClaudeCode));
        let cfg = self.agent_config_from_file(&f, base)?;
        Ok(json!({ "name": f.name, "config": cfg }))
    }

    /// yoke-cli の使い方のスキルをスキルの一覧へ追加する（既にあればそれを返す）。配置はスキル画面で行う。
    pub fn skill_install_bundled(&self) -> Result<Value> {
        const NAME: &str = "yoke-cli";
        let existing: Option<String> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT id FROM skills WHERE name=?1 AND source_kind='managed' AND archived_at IS NULL",
                [NAME],
                |r| r.get(0),
            )
            .ok())
        })?;
        if let Some(id) = existing {
            return Ok(json!({ "id": id, "created": false }));
        }
        let parsed = parse_skill_md(skill_asset());
        let description = parsed
            .frontmatter
            .as_ref()
            .and_then(|f| f.get("description"))
            .and_then(|d| d.as_str())
            .unwrap_or(tr!(
                "yoke を yoke-cli コマンドで操作する",
                "Operate yoke with the yoke-cli command"
            ))
            .to_string();
        let s = self.skill_create(NAME, &description, parsed.body.trim())?;
        Ok(json!({ "id": s["id"], "created": true }))
    }
}
