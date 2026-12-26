---
status: accepted
date: 2026-11-25
---

# DEC-20261125-notifications：通知

## Context and Problem Statement

通知クリックの実機確認は未実施（下の未検証事項）

## Decision Outcome

採用：「macOS通知は `mac-notification-sys` でクリックを待ち、クリック時に該当runへ移動する」。

macOS通知は `mac-notification-sys` でクリックを待ち、クリック時に該当runへ移動。閉じる操作では何もしない。開発起動ではバンドルIDがないため別アプリ名義で表示される

### Consequences

- 悪い点：開発起動ではバンドルIDがないため、別アプリ名義で表示される。
