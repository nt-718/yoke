---
status: accepted
date: 2026-11-25
---

# DEC-20261125-codex-account：Codexアカウント

## Context and Problem Statement

`codex app-server generate-json-schema` で0.148.0のschemaを確認。

## Decision Outcome

採用：「読み取り専用app-serverをワンショットで起動し、許可リストのメソッドだけ呼ぶ」。

読み取り専用app-serverをワンショットで起動し、`initialize`→`initialized`→`account/read`→`account/rateLimits/read`→`account/usage/read` のみ呼ぶ（許可リスト）。メールアドレスは保存せずhash（opaque subject）とマスク表示のみ。PTYとの紐付けは「未確認」と表示。自動更新は15分ごと

### Confirmation

**実機で取得**：5時間枠0%・7日枠27%
