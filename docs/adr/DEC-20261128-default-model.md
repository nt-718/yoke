---
status: accepted
date: 2026-11-28
amended-by: [DEC-20261205-task-agent-model-mode]
---

# DEC-20261128-default-model：モデルの既定を設定で決める（Claude Code の初期値は sonnet）

## Context and Problem Statement

確認：結合テスト（初期値 sonnet・起動時の指定・"" でCLIの既定・エージェントが先・CLIからの取得/変更/検証）

## Decision Outcome

採用：「設定に CLI ごとのモデルの既定（`defaultModelClaude` 初期値 `sonnet`・`defaultModelCodex`）を置く」。理由：ユーザー指示「設定でデフォルトのモデルを設定できるように。sonnet でいい」のため。

ユーザー指示「設定でデフォルトのモデルを設定できるように。sonnet でいい」。

**設定**：`defaultModelClaude`（初期値 `sonnet`）・`defaultModelCodex`（初期値 空＝CLIの既定）。検証はアシスタントのモデルと同じ（`valid_model`）。既存のデータには起動時の初期値の書き込み（INSERT OR IGNORE）で入る。

**優先順**：起動時の指定（アシスタントのモデル選択など。"" はCLIの既定）＞エージェントのモデル＞設定の既定＞CLIの既定。会話の再開（起動時のsnapshot）は元のモデルのままで、設定の既定を後から当てない。起動計画に `model`・`modelSource`（request/agent/default/snapshot/cli）。

**画面**：設定に「モデルの既定」カード（Claude Code は別名の候補つき）、エージェントのモデル欄の説明「空欄なら設定の既定（sonnet）」、アシスタントのモデル選択の説明。

**yoke-cli**：`settings default-model [--cli …] [<モデル>]`（取得は read、変更は write）。「課題から作業を始める（AI）」のモデル（`aiDraftModel`）は別の設定のまま

## More Information

- ステータスの補足：採用（タスクのモデルを [DEC-20261205-task-agent-model-mode](DEC-20261205-task-agent-model-mode.md) で優先順に追加）
