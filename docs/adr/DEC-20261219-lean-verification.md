---
status: accepted
date: 2026-12-19
amended-by: [DEC-20261219-lean-approvals-and-hooks]
related: [DEC-20261125-activity-state-mapping, DEC-20261130-chat-approvals-questions, DEC-20261215-madr-records]
---

# DEC-20261219-lean-verification：活動状態・承認待ちの判定を Lean で部分検証する

## Context and Problem Statement

ユーザーの依頼：[部分検証の計画](../24-lean-verification-plan.md) に従い、まず実行状態・承認待ちの判定について、Lean での証明、Rust との比較、CI への組み込みまで実装する。

純粋な判定は `domain/activity.rs` に分離されている。プロセス終了と応答終了、承認待ちの優先、古い hook、別 ID の注意事項を閉じないことを、個々のテスト例に依存せずモデル上で確認したい。AC-11・16・17 の判定部分に対応する。

## Considered Options

- Lean の実行可能モデルで性質を証明し、本番 Rust と共通入力で比較する（採用）
- Rust を Aeneas 等で変換して証明する
- 判定本体を Lean に移して配布アプリから呼ぶ

## Decision Outcome

採用：Lean の実行可能モデルと、本番 Rust を直接呼ぶ比較用 runner。Lean は 4.37.0 に固定し、外部 Lean パッケージは使わない。配布アプリの実行時依存は増やさない。

FV-A01〜07 を [Properties.lean](../../verification/lean/Yoke/Activity/Properties.lean) に実装する。別 ID の注意事項については内容だけでなく順序・個数と Effects の対象も証明する。モデルと Rust の対応は、全フィールドの JSON 入出力を比較して確認する。この対応自体を任意の Rust 入力に対して証明したものとは扱わない。

対象はプロセス通知、PermissionClosed、UserPromptSubmit・Stop・idle_prompt。PermissionRequest の tool 対応付けや他の hook は未対応として明示し、列のその位置で止める。承認待ちを持つ初期状態から判定と解消を確認する。モデルの全状態・Effectsを保ち、理由文字列も比較する。

`check:lean` は全モジュールの import、警告をエラーにしたビルド、公理監査の毎回の実行、`leanchecker` による再検査を行う。公理は標準の3種類だけを許可し、所属モジュールの private / 補助宣言も推移的に調べる。`test:lean-gates` で未完・独自公理・native 評価の拒否を確かめる。

CI の Ubuntu job で証明・監査・拒否試験と `lake check`、既存 macOS job で Rust との比較を行う。Lean Action は v1.7.1 のコミットに固定。固定した Lean 4.37.0 の `lake check` は Linux namespaces を必要とするため、macOS のローカル再検査は `leanchecker` を使う。

### Consequences

- 良い点：既存の製品コードの動作を保ち、状態の組合せについて一般的な性質を証明できる。手で期待値を決めたケースと差分比較で実装とのずれを検出できる。
- 負担：モデル・JSON 変換・比較ケースの保守と、開発検証用の Lean の導入が必要になる。

### Confirmation

- macOS / arm64、Lean 4.37.0：FV-A01〜07 の証明、全ビルド、公理監査、`leanchecker Yoke` による再検査。
- 本番 Rust と Lean の比較：7,688ケース・11,371遷移。初期判定、一段の遷移、有限の短い列の全列挙、固定 seed、日英の理由、履歴上限、i64 の境界を含む。
- 手で期待値を定めた fixture 8件を両 runner で確認。未対応の報告を合計5ケースで確認。
- 未完の証明・独自公理・native 評価の証明が意図した理由で拒否されることを確認。
- 本番の `effective_activity` の非稼働時の戻り値を一時的に変えると比較が失敗し、反例を保存することを確認。原本を復元して再ビルドした。
- 全体：Web 507件・Rust・ツール・型・文言・文書・公開候補検査、Rust の fmt / clippy、Web の製品ビルド。Rust 結合はサンドボックス内でソケット作成を拒否されたため、fixture の前提の環境で制限外から再実行して通過した。

## More Information

実行方法・定理とコードの対応・比較の件数・境界は [検証のREADME](../../verification/lean/README.md)。

承認要求の生成・tool 対応付け・通知・ツール完了・turn の規則は、後続の [DEC-20261219-lean-approvals-and-hooks](DEC-20261219-lean-approvals-and-hooks.md) で FV-A08〜14 として拡張した。以下の制約は初回実装時点の記録。

### Unverified Points and Constraints

- GitHub 上での workflow 実行と Ubuntu の `lake check` は、このローカル実装作業では未確認。
- Rust とモデルの任意の入力についての一致の証明、全 hook、承認要求の生成から回答までの全経路、並行実行中の競合、UI / CLI / OS の操作は今回の形式証明の対象外。
- usage の検証、Aeneas による変換は未着手。
