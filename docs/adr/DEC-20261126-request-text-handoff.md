---
status: accepted
date: 2026-11-26
amended-by: [DEC-20261126-request-as-first-message]
---

# DEC-20261126-request-text-handoff：依頼文の受け渡し

## Context and Problem Statement

UX調査：目的がCLIへ自動送信されず入力し直す負担があった。自動送信しない方針は維持し、明示的な操作で渡す。fixture CLIの結合テストで端末への到達と終了後の拒否を確認

## Considered Options

- 依頼文を明示的な操作（「端末へ入力」）で稼働中のCLIへ貼り付ける（採用）
- 起動直後に自動送信する

## Decision Outcome

採用：「タスクの目的を「依頼文」として、明示的な操作（「端末へ入力」）で稼働中のCLIへ貼り付ける」。理由：目的がCLIへ自動送信されず入力し直す負担があったが、自動送信しない方針は維持するため。

タスクの目的を「依頼文」として、ペイン上部（コンパクト表示では「⋯」メニュー）の「端末へ入力」で稼働中のCLIへ貼り付ける。新しいコマンド `session_paste_objective(runId)` はrendererから本文を受け取らずDBのタスクから読み、制御文字（改行・タブ以外）を除いてbracketed pasteで送る。Enterは送らない。「コピー」も用意する。起動直後の自動送信はしない（CLIの起動画面・信頼確認と競合するため。起動時の引数で渡す方式はDEC-20261126-request-as-first-messageで追加）

## Pros and Cons of the Options

### 起動直後に自動送信する

- 悪い点：CLIの起動画面・信頼確認と競合する。

## More Information

- ステータスの補足：採用（一部を [DEC-20261126-request-as-first-message](DEC-20261126-request-as-first-message.md) で変更）
