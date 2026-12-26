---
status: accepted
date: 2026-11-25
---

# DEC-20261125-skill-disable：スキルの無効化

## Context and Problem Statement

公式文書の仕組みに合わせる。原本は削除しない

## Decision Outcome

採用：「各CLIの公式の仕組みでスキルを無効化し、原本は削除しない」。理由：公式文書の仕組みに合わせるため。

Codexは `~/.codex/config.toml` の `[[skills.config]] path=… enabled=false`（toml_editでコメント保持）。Claudeは `skillOverrides`（JSONを整形し直すため差分を必ず提示）。yokeが配置したコピーは削除せずアプリ管理領域へ移動

### Consequences

- 悪い点：Claudeの `skillOverrides` はJSONを整形し直すため、差分を必ず提示する。
