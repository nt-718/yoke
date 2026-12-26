---
status: accepted
date: 2026-12-05
related: [DEC-20261127-agent-role-instructions, DEC-20261128-agent-skills-per-session, DEC-20261128-agent-only-knowledge]
---

# DEC-20261205-layered-knowledge：知識を「常に渡す」層で重ね、「必要なときだけ」はスキルとして渡す（スキーマ v17）

## Context and Problem Statement

ユーザーのメモ（2026-12-05）：「yoke共通 → プロジェクト固有 → エージェント固有」を自動で重ねる層がない。ライブラリに登録しただけでは、どのセッションにも渡らない（エージェントで選ぶか、CLI が読む場所へ配置するしかない）。コンテキスト最適化の改善案 2a・2b。

もう一つの問題は、渡す知識がすべて全文で起動時の指示に入ること。大きなルールは毎回文脈を使う。Claude Code のスキルは名前と説明だけが文脈に入り、本文は使うときに読まれる。

## Considered Options

- 知識に「常に渡す」を足して層で重ね、「必要なときだけ」の知識はセッション専用のプラグインのスキルとして渡す（採用）
- CLI が読む場所（`~/.claude/CLAUDE.md` など）へ配置して共通の層にする
- 必要なときだけの知識を「名前と場所」だけ渡して AI に Read させる

## Decision Outcome

採用：「知識に「常に渡す」を足して層で重ね、「必要なときだけ」の知識はセッション専用のプラグインのスキルとして渡す」。理由：ライブラリに登録しただけではどのセッションにも渡らず、渡す知識がすべて全文で起動時の指示に入って大きなルールが毎回文脈を使うため。

**常に渡す（層）**：知識に「常に渡す」（`auto_apply`）を足す。範囲ごとに渡す先が決まる：個人＝yoke から起動するすべてのセッション（yoke共通）、プロジェクト＝そのプロジェクトのセッション、タスク＝そのタスクのセッション。起動時は 共通 → プロジェクト → タスク → エージェントで選んだ知識 の順に重ね、同じ知識は先の層に 1 回だけ（`domain::knowledge_layers::combine`）。アーカイブしたものは渡さない。

**エージェントなしの起動にも効かせる（仮定）**：2026-12-05 の質問（「yoke共通」をエージェントなしの起動にも効かせるか）に回答がなかったため、効かせることにした。項目ごとに自分で「常に渡す」をオンにしたものだけが対象で、起動確認の「知識」に層ごとに出るため。CLI が自分で読む文脈（DEC-20261128-agent-only-knowledge）は変えない。

**渡し方**：「全文」（今まで通り起動時の指示へ）と「必要なときだけ」（`delivery = on_demand`）。必要なときだけの知識は、Claude Code で `--plugin-dir` に対応していれば、セッション専用のプラグイン（DEC-20261128-agent-skills-per-session）に `SKILL.md` だけのスキルとして入れる。名前は題名が英数字ならそれから、なければ `knowledge-<ID の末尾>`。説明は「使う場面」（`use_when`、200 文字まで）、なければ題名から。Codex と対応していない版では全文で渡し、起動確認に理由を出す。

**画面**：ライブラリの編集に「常に渡す」（範囲ごとの説明つき）・「渡し方」・「使う場面」。一覧に「常に」「必要なとき」。起動確認の「知識」は層ごと（「共通: A ／ プロジェクト: B（必要なとき）」）、「文脈」の見積もり（DEC-20261205-context-estimate-and-measure）では全文の知識と「知識の目次」を分ける。起動の解決表の「知識」は層の知識があれば「渡す」。

**記録**：起動時の snapshot に `knowledgeLayers`（id・層・渡し方）。

**スキーマ v17**（`017_knowledge_layers.sql`）：`knowledge_items.auto_apply`・`delivery`・`use_when`。`knowledge_save` は `autoApply`・`delivery`・`useWhen`（更新でキーがなければ今の値のまま）。

### Confirmation

- Rust：`domain::knowledge_layers`（層の順・重複・スキル名・SKILL.md の説明の引用と frontmatter の解釈・使う場面の長さ）。
- 結合テスト `knowledge_layers_and_on_demand_delivery`：保存と更新（キーがなければ残す・渡し方の検査）、エージェントなしの起動に共通とプロジェクトの層、別タスク・常に渡さない・アーカイブしたものは渡さない、全文はシステムの指示へ・必要なときだけはスキルへ（fixture の `PLUGIN_SKILLS`）、SKILL.md の説明と本文、snapshot、エージェントの知識は後ろで重複しない、Codex は全文に落として理由を出す。
- vitest `knowledgeSummary.test.ts`、型検査・check:i18n。
- GUI：ライブラリの一覧に「常に」「必要なとき」、編集に「常に渡す」「渡し方」「使う場面」。起動すると fixture に、全文の知識（共通の約束）だけがシステムの指示に入り、必要なときだけの知識 2 件とエージェントのスキルが `PLUGIN_SKILLS` に入った。

## Pros and Cons of the Options

### CLI が読む場所（`~/.claude/CLAUDE.md` など）へ配置して共通の層にする

- 悪い点：yoke の外で起動した CLI にも入り、元のファイルを書き換える（配置は既存の機能として残す）。

### 必要なときだけの知識を「名前と場所」だけ渡して AI に Read させる

- 悪い点：作業フォルダの外のファイルの読み取りに毎回確認が出る（DEC-20261202-tools-and-library で確認済み）。

## More Information

- 関連：DEC-20261127-agent-role-instructions（起動時に知識を渡す）、DEC-20261128-agent-skills-per-session（セッション専用のスキル）、DEC-20261128-agent-only-knowledge（読み込む文脈）

### Unverified Points and Constraints

- 実際のモデルが、説明を見て必要なときに知識のスキルを読むこと。
- 範囲「タスク」はライブラリの画面からは選べない（変更案などで作られた項目だけ）。
- yoke-cli で知識を編集する口はまだない（DEC-20261128-cli-skill-management の残り）。
