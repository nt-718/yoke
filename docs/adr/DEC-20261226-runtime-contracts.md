---
status: accepted
date: 2026-12-26
amends: [DEC-20261213-oss-release-docs]
---

# DEC-20261226-runtime-contracts：現行のDBと画面の呼び出しに合わせて検証と公開範囲を絞る

## Context and Problem Statement

初期設計の24テーブルへの検査は、現行の49テーブルの制約を保証できない。画面用のコマンドにも利用経路のなくなったものがある。

## Decision Outcome

- 初期SQLを廃止し、実装マイグレーション適用後の一時DBに同じイベントを入れる。索引専用のメモリ例も削除し、アプリやテストが読む例を残す。
- 画面からの参照がない project_reveal は Finder を開ける open_in_app に集約する。deployment_list は知識詳細、main_test_list は結合テスト、session_get・unit_get・skill_source_remove は制御ソケットでも利用するため、6件とも Tauri の入口だけを外す。
- worktree_plan・worktree_create は DEC-20261128-prune-weak-features の互換性方針を維持する。

### Confirmation

イベント10件のうち再送1件を除く9件を保存し、不正な状態、スコープ、外部キーと履歴削除後の再送を拒否する。生成するコマンド一覧と登録を照合する。

## More Information

### Unverified Points and Constraints

リポジトリ外からの独自の WebView 呼び出しは確認していない。
