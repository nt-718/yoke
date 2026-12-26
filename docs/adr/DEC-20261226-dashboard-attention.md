---
status: accepted
date: 2026-12-26
related: [DEC-20261212-dashboard-waiting-consistency]
---

# DEC-20261226-dashboard-attention：対応待ちの表示を承認・入力の2種類に揃える

## Context and Problem Statement

ダッシュボードの取得処理は開いている承認・入力だけを返すが、画面にエラーとレビュー向けの文言・色・ボタンの分岐が残っていた。

## Decision Outcome

対応待ちの型を承認と入力に限定し、どちらもアンバーのバッジと「開いて答える」を表示する。共通のスタイルをダッシュボードに移す。セッションの対応一覧とレビュー待ちのタスク表示は従来どおりにする。

### Confirmation

結合テストで承認、入力、エラー、レビュー、消した承認を用意し、ダッシュボードの件数と一覧が一致すること、エラーとレビューはセッションの対応一覧に残ることを確認する。

## More Information

### Unverified Points and Constraints

新しい種類の要求をダッシュボードに加えるときは、取得条件・表示の型・文言を一緒に見直す。
