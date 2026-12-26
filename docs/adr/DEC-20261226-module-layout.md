---
status: accepted
date: 2026-12-26
related: [DEC-20261226-runtime-contracts, DEC-20261226-ui-boundaries]
---

# DEC-20261226-module-layout：コマンドの登録と機能ごとの実装を分ける

## Context and Problem Statement

CLI、制御ソケット、Tauri の各入口に、引数や権限の定義と個々の機能の処理が集まっていた。IPC文書とCLIの翻訳検査は、実装がそれぞれ1ファイルにあることを前提にしていた。

## Decision Outcome

Coreではセッションの計画・起動・入出力・復旧などを分け、制御ソケットの登録・権限判定・承認・監査は control.rs に集約する。CLIは引数・実行・表示を分ける。Tauriは lib.rs に登録一覧を残し、commands/ に機能別の実装を置く。文書生成で登録と宣言のパスまで照合する。検査、文書生成、公開用のツールは用途別に配置し、npm コマンドを維持する。

### Confirmation

- 制御ソケットの登録表114件、Tauriの名前と引数230件が分割の前後で一致した。
- CLIのヘルプ、通常表示、JSON、エラーと終了コードを日英で比較した。
- 一時データのデモ環境でメインと別ウィンドウを開き、別ウィンドウを閉じてアプリを終了した。
- ツールの移動前後でNode 20件、Python 6件を実行した。Lean検証を含む npm run check が通った。

## More Information

### Unverified Points and Constraints

CLIの応答比較はローカルのテスト用ソケットを使った。実際の外部エージェントを起動する操作は含まない。
