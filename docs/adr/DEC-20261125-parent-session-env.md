---
status: accepted
date: 2026-11-25
---

# DEC-20261125-parent-session-env：親セッションの環境変数

## Context and Problem Statement

開発中に親セッションの変数が漏れることを確認したため

## Decision Outcome

採用：「親セッション固有の変数を子CLIへ渡さない」。理由：開発中に親セッションの変数が漏れることを確認したため。

yoke自体がClaude Codeのセッション内（ターミナル等）から起動された場合に備え、`CLAUDECODE`・`CLAUDE_CODE_SESSION_ID`・`CLAUDE_CODE_MESSAGING_*` 等の親セッション固有の変数を子CLIへ渡さない（`PARENT_SESSION_ENV`）。`CLAUDE_CODE_USE_BEDROCK` 等のユーザー設定は渡す
