---
status: accepted
date: 2026-12-19
amends: [DEC-20261219-lean-verification]
related: [DEC-20261125-activity-state-mapping, DEC-20261130-chat-approvals-questions]
---

# DEC-20261219-lean-approvals-and-hooks：Lean の検証を承認要求・通知・ツール完了の対応へ広げる

## Context and Problem Statement

ユーザーの依頼：初回の活動状態・承認待ちの検証に続けて、承認処理の残りを Lean の証明・Rust との比較・CI への組み込みまで進める。

DEC-20261219-lean-verification の初回範囲は、承認待ちを持つ初期状態の判定と PermissionClosed が中心だった。今回は正規化された hook からの承認要求の生成、pending tool の対応付け、強い承認と通知由来の弱い承認の違い、turn・再送・遅延を対象にする。

## Decision Outcome

採用：既存の実行可能モデルを拡張し、[ApprovalProperties.lean](../../verification/lean/Yoke/Activity/ApprovalProperties.lean) に FV-A08〜14 を加える。既存の FV-A01〜07 も拡張された Hook 型について再検査する。Lean の版・依存・本番 Rust 関数を直接呼ぶ方針は DEC-20261219-lean-verification を継続する。

追加した主な性質：

- tool 名と inputDigest の両方が一致する最新の pending tool を使う。一致しなければ現在の turn に基づく ID を使う。新規 ID の承認が回答待ちの判定・表示につながる。
- PreToolUse では強い承認を保ち、入力待ちを解消する。32件以内の pending tools からは上限を維持する。
- ツール完了・失敗・拒否では一致する ID と同 turn の弱い承認を解消し、対応しない強いレコードの内容・順序・個数を保つ。
- 公式 PermissionRequest を受けた印は既知 hook で失わず、任意長の hook 列の後でも遅れた permission_prompt で再オープンしない。
- 公式要求を観測していない場合の通知由来の弱い承認、入力通知と既存の承認の表示優先、turn ごとの解消の例外を扱う。Stop は弱い承認・入力待ちを turn にかかわらず解消する現行規則を保つ。
- SessionEnd は承認・入力待ちを stale にし、StopFailure は process を終わらせず応答終了を示す。別 turn の open レコードを保つ。

モデルは SessionStart / UserPromptSubmit / PreToolUse / PermissionRequest / PostToolUse / PostToolUseFailure / PermissionDenied / Notification（既知5種）/ Stop / StopFailure / SessionEnd を扱う。未知の hook・通知種別は明示的な未対応で止める。通知 ID の UTF-8 / UInt64 計算も実装して比較するが、ID の一意性や inputDigest の生成の正しさを前提にした証明にはしない。

Rust runner の hook に `data` を加え、旧形式のケースも継続する。追加情報の省略値は Rust / Lean で一致させる。ケース生成器で要求の発生から完了までの列、対応付け、weak / turn、通知の UTF-8、pending tools / 注意事項の上限を検証する。各必須 hook・通知種別の適用件数を報告し、0件なら比較を失敗させる。

CI は既存の Ubuntu の証明・監査・再検査と macOS の Rust / Lean 比較に、この拡張を必須として含める。未完・独自公理・native 評価の拒否試験は、監査ファイルと同じ import を使い、拡張の定理も読み込む。

### Consequences

- 良い点：初期状態に承認待ちを置くだけの検証から、要求の発生・対応付け・完了・遅延通知を含む検証へつながる。
- 負担：正規化後の入力、モデル、runner、ケース生成器、必須の定理一覧を同じ変更で保守する必要がある。

### Confirmation

- Lean 4.37.0 / macOS arm64：全14項目、標準公理だけに依存すること、カーネルによる再検査。
- 本番 Rust と Lean：23,488ケース・41,455遷移で一致。手で期待値を決めた24ケース、既存のケース、承認処理の追加の有限列挙を含む。未対応6ケース。
- 必須 hook・通知種別のすべてで、古い sequence や終了状態として無視されるだけでなく、処理が適用されたことを確認。
- 未完の証明・独自公理・native 評価が意図した理由で拒否されることを確認。
- Rust の活動状態コードの一時コピーで最新の pending tool を選ぶ処理を変え、最初の `tool:old` と Lean の `tool:new` の不一致を検出。本番のソースは変更していない。
- `npm run check`・`npm run lint:rust`・`npm run build:web` が通過。全体の検査は、Rust の結合テストが使うソケット・プロセス情報を利用できる環境で実行した。

## More Information

命題と前提・実行方法・比較の件数は [検証のREADME](../../verification/lean/README.md)。

### Unverified Points and Constraints

- GitHub 上での workflow と Ubuntu の `lake check` は、このローカル実装作業では未実行。
- 新規要求を生成する性質は、同じ ID が既に open でないことを前提にする。既存 ID の再送を含む実装との一致は比較ケースでも確認する。
- Rust とモデルの任意の入力についての一致の証明、CLI payload の正規化、bridge の polling・回答配送・期限切れ・Mutex の並行実行、UI / CLI / OS の操作は今回の形式証明の外側。結合テストは継続する。
- usage の検証、Rust→Lean の変換は未着手。
