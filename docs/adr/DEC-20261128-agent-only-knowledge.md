---
status: accepted
date: 2026-11-28
amended-by: [DEC-20261205-context-estimate-and-measure, DEC-20261212-agentless-repo-settings, DEC-20261219-agents-behavior-knowledge-project]
---

# DEC-20261128-agent-only-knowledge：エージェントで起動したセッションは、既定で選んだ知識・スキルだけを読み込む（Claude Code）

## Context and Problem Statement

fixture の結合テスト（既定・project・all・エージェントなし・衝突・ファイルの書き出し）、実CLIの `/context`・デバッグログ・hooks の発火

## Considered Options

- エージェントの設定 `cliContext` で `--setting-sources` と `--strict-mcp-config` を使う（採用）
- `--bare` を使う
- `--safe-mode` を使う

## Decision Outcome

採用：「エージェントの設定 `cliContext`（既定 `selected`＝`--setting-sources ""` `--strict-mcp-config`）で、読み込む文脈を絞る」。理由：アシスタントが個人のスキル・claude.ai 同期のスキル・プラグイン・MCP を読み込んでいて、エージェントを設定したときは必要な知識だけを読み込んで欲しい、というユーザー指摘のため。

ユーザー指摘「Claude Code で勝手にコンテキストを読み込まれるのは微妙。エージェントを設定したときは必要な知識だけを読み込んで欲しい」。アシスタントが個人のスキル・claude.ai同期のスキル・プラグイン・MCP（claude.ai のコネクタ含む）を読み込んでいた。

**方式**：エージェントの設定 `cliContext`：`selected`（既定）＝`--setting-sources ""` `--strict-mcp-config`、環境変数 `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`／`project`＝`--setting-sources project,local` `--strict-mcp-config`、auto memory なし（リポジトリの CLAUDE.md・.claude の設定とスキルは読む）／`all`＝CLIのまま。エージェントなしの起動は `all`。既存のエージェント（項目なし）は `selected` になる。`--bare` は使わない（認証が ANTHROPIC_API_KEY だけになり、サブスクリプションのログインが使えないため）。`--safe-mode` は hooks も止めるため使わない。**確認（Claude Code 2.1.332・モデルは呼ばない `/context` とデバッグログ）**：`selected` で個人のスキル6件・claude.ai同期14件・プラグインのスキル16件・MCPのツール71件が消え、組み込みのスキル（loop・code-review 等）は残る。デバッグログで「project memory is off」（CLAUDE.md を読まない）。`--plugin-dir`（DEC-20261128-agent-skills-per-session）のスキルと `--settings` の hooks（yoke の連携）は効く。`project` ではリポジトリのスキルが残る。auto memory の環境変数は実行ファイルに名前があることだけ確認（効果は未確認）。

**失うもの**：個人の設定の許可（allow）・effort 等も読まないため、コマンドの許可はエージェントの追加の引数（`--allowedTools`）で渡す。**能力** `sessionIsolation`（ヘルプに `--setting-sources` と `--strict-mcp-config`）。Codex は絞る引数がないため未対応と表示。追加の引数の `--setting-sources`・`--strict-mcp-config`・`--bare` とは衝突として保存しない。エージェントのファイルに `context:`。起動計画の解決表に「読み込む文脈」、run の連携情報に `cliContext`

### Consequences

- 悪い点：個人の設定の許可（allow）・effort 等も読まないため、コマンドの許可はエージェントの追加の引数（`--allowedTools`）で渡す。
- 悪い点：Codex は絞る引数がないため未対応。

## Pros and Cons of the Options

### `--bare` を使う

- 悪い点：認証が ANTHROPIC_API_KEY だけになり、サブスクリプションのログインが使えない。

### `--safe-mode` を使う

- 悪い点：hooks も止める。

## More Information

- 変更：「エージェントなしの起動は `all`」は DEC-20261212-agentless-repo-settings で設定 `agentlessCliContext`（既定 `project`）に変更
