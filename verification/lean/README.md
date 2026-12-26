# 活動状態・承認処理の Lean 検証

活動状態と承認処理のモデル上の性質を証明し、本番Rustの関数と共通入力で比較します。実際のCLIやOSの操作には別の検証が必要です。

## 証明・比較・実機の境界を読む

![証明・比較・実機の境界を読む](../../docs/diagrams/lean-evidence.svg)

- FV-A01〜14の前提と対象を、定理の表で確認します。
- 公理監査・カーネル再検査と、Rustとの比較は別々に実行します。
- 未知の入力や比較範囲を明示し、対象外を成功と数えません。

[導入計画](../../docs/24-lean-verification-plan.md) の初回範囲（FV-A01〜07）と、承認要求・通知・ツール完了・ターンの対応の拡張（FV-A08〜14）を実装した。Lean モデル上の性質を証明し、本番の Rust 関数と共通入力で比較する。判断は [DEC-20261219-lean-verification](../../docs/adr/DEC-20261219-lean-verification.md)・[DEC-20261219-lean-approvals-and-hooks](../../docs/adr/DEC-20261219-lean-approvals-and-hooks.md)。

## 実行する

リポジトリのルートから実行する。Node / Rust は既存の固定版、Lean は [lean-toolchain](lean-toolchain) の **4.37.0** を使う。Lean の配布に含まれる標準ライブラリだけを使用し、外部パッケージはない。[公式リリース](https://github.com/leanprover/lean4/releases/tag/v4.37.0)

Elan が導入されている環境では、次で固定版を準備できる。

```bash
elan toolchain install leanprover/lean4:v4.37.0
npm run check:lean
npm run test:lean-gates
npm run test:conformance
```

`check:lean` は import の網羅、全ビルド、毎回の公理監査、`leanchecker Yoke` によるカーネル再検査を行う。`test:lean-gates` は未完の証明・独自公理・native 評価に依存する証明が拒否されることを確認する。`test:conformance` は両 runner をビルドして比較する。すべて `npm run check` に含まれる。

Lean 単独のビルド・再検査は macOS / Linux で実行できる。Rust との比較は初回は macOS を検証環境とする。Lean 4.37.0 の `lake check` は Linux の `bubblewrap` と namespaces を必要とするため、Ubuntu の CI で追加実行する。固定版について macOS でこのコマンドが使えるとは扱わない。

## 証明すること

[Model.lean](Yoke/Activity/Model.lean) が実行可能モデル、[Properties.lean](Yoke/Activity/Properties.lean) と [ApprovalProperties.lean](Yoke/Activity/ApprovalProperties.lean) が証明。[AxiomAudit.lean](Yoke/AxiomAudit.lean) が全14項目の必須の定理名と許可公理を確認する。

| ID | 定理 | 主な前提・意味 |
| --- | --- | --- |
| FV-A01 | `inactive_unknown` | Running / Stopping 以外の実効表示は Unknown。Starting も含む |
| FV-A02 | `open_approval_priority` / `waiting_iff_open_request` | 稼働中の open 承認を表示で優先。回答待ちは open の承認・入力要求の存在と同値 |
| FV-A03 | `stale_hook_unchanged` | sequence が両方あり入力が小さい場合、全状態を保ち stale を返す |
| FV-A04 | `terminal_hook_preserves` / `terminal_hook_trace_preserves` | 終了状態で hook を1回、または任意長の対象 hook 列を受けても process・activity・注意事項・pending tools を保つ。sequence の更新は許す |
| FV-A05 | `stop_is_response_finished` | 受理された Stop は内部 activity を ResponseFinished にし、process を保つ |
| FV-A06 | `idle_preserves_working` / `idle_no_new_completion_or_approval` | 受理された idle は Working を保ち、完了・承認待ちを新たに作らず、注意事項を保つ |
| FV-A07 | `close_missing_noop` / `close_unrelated_preserved` / `close_unrelated_records_equal` / `close_effects_target_only` / `close_remaining_approval` | 対象が open でなければ全状態と Effects が不変。別 ID のレコードの内容・順序・個数を保ち、closed の通知対象も指定 ID に限る。稼働中の別の open 承認を表示で保つ |
| FV-A08 | `matching_tool_matches` / `latest_matching_tool` / `linked_permission_id` / `unmatched_permission_id` / `request_permission_marks_waiting` / `fresh_permission_opens` / `fresh_permission_waiting` | tool 名と inputDigest の両方が一致する最新の pending tool を選ぶ。一致がなければ現在の turn に基づく ID を使う。新規 ID で承認を生成し、稼働中なら実効表示・回答待ち判定にも反映する |
| FV-A09 | `pre_tool_preserves_approval` / `pre_tool_resolves_input` / `pre_tool_pending_bound` | ツール開始では承認を保ち、open の入力待ちを解消する。pending tools が32件以内の状態からは上限を保つ |
| FV-A10 | `finish_tool_preserves_strong_other` / `finish_tool_keeps_approval_priority` / `finish_tool_strong_other_records` | 別 ID の強い承認を保ち、実効表示でも優先する。対応しない強いレコードは順序・個数を含めて不変 |
| FV-A11 | `late_permission_prompt_noop` / `permission_seen_monotone` / `late_prompt_after_trace_noop` | 公式の PermissionRequest を受けた後、任意長の既知 hook 列を経ても permission_prompt で再オープンしない。既存の open 承認がある場合も補完を作らない |
| FV-A12 | `fresh_notification_opens_weak` / `input_prompt_keeps_approval_priority` | 公式要求が未観測・open 承認なし・新規 ID の通知は現在の turn に弱い承認を作る。入力要求の通知で既存の承認の優先表示を失わない |
| FV-A13 | `finish_tool_preserves_other_turn` / `finish_tool_resolves_matching_or_weak` / `stop_preserves_strong_other_turn` / `stop_resolves_weak_waiting` | ツール完了は一致 ID と同 turn の弱い承認を解消する。別 turn で一致しないレコードは保つ。Stop は別 turn の強い承認を保ち、弱い承認・入力待ちは turn にかかわらず解消する |
| FV-A14 | `session_end_waiting_stale` / `stop_failure_process_and_activity` / `stop_failure_preserves_other_turn` | SessionEnd は open の承認・入力待ちを stale にする。StopFailure は応答終了であり process を保つ。別 turn の open レコードを消さない |

`accepted_hook` が各規則を reducer の sequence / process ガードにつなぐ。新規生成の定理でいう「新規 ID」は、同じ request ID が既に open でないことを意味する。既存 ID の再送は原本を保持する別の分岐で、比較ケースにも含める。

これらの定理は任意のモデル状態について、各定理に明記した条件で成立する。`sorry`・`admit`・独自公理・`native_decide` への依存は認めない。モデルの所属モジュール内の private / 補助宣言も含め、推移的な依存公理を確認する。許可リストは `propext`・`Classical.choice`・`Quot.sound`。ビルドの警告はエラーにする。

## 対象の境界

| Rust | Lean / 比較用の表現 |
| --- | --- |
| `RunActivity` | `RunState`。全フィールドを保持。process / activity / reason / source / sequence / turn / permissionRequestSeen / pendingTools / attentions |
| `AttentionRec` / `PendingTool` | 内容・配列の順序を含めて全フィールドを保持 |
| `Effects` | permissionRequestId / activityChanged の状態と理由 / opened / closed / ignoredAsStale をすべて比較 |
| `ProcessState` 等の列挙型 | 対応する全コンストラクタ。JSON の名前は本番の serde と一致させる |
| `Option<i64>` | `Option Int`。runner の入出力境界では i64 範囲を検査。欠損は null |
| 言語 | ケースごとの ja / en。理由の比較で両言語を同じ値にまとめない |

対象のシグナルは ProcessRunning / ProcessExited / ProcessFailed / ProcessLost / PermissionClosed、および hook の SessionStart / UserPromptSubmit / PreToolUse / PermissionRequest / PostToolUse / PostToolUseFailure / PermissionDenied / Notification / Stop / StopFailure / SessionEnd。

Notification は permission_prompt / elicitation_dialog / elicitation_url_dialog / agent_needs_input / idle_prompt を扱う。同じ処理になる入力要求の3種は、モデルでは inputPrompt に対応させる。プロセス異常終了時の error 注意事項、64件を超えた履歴の扱い、32件の pending tools、weak / turn の解消規則もモデルに含める。

reason は `activity_changed` の有無に使われるため全体を保持する。source・summary も比較では省略しない。モデル上の等値性と Rust 上の等値性を照合し、表示文の差で Effects が変わるケースも確認する。

未知の hook 名・未知の Notification 種別は未対応の名前と位置を返し、その位置で列の実行を止める。既知 hook では承認待ちを含む初期状態に加え、要求の発生から完了までの列も比較する。

inputDigest は正規化済みの文字列として等値比較する。通知の ID は既存の UTF-8 / UInt64 の計算も実装して結果を比較するが、ID の一意性を仮定した証明にはしない。CLI payload の正規化、bridge の polling・回答配送・期限切れ・Mutex の並行実行は今回のモデルの外側で、既存の Rust 結合テストを継続する。

## Rust との比較

[Rust runner](../../crates/yoke-core/examples/activity_conformance.rs) は本番の `activity::reduce` / `effective_activity` / `is_waiting_for_answer` を直接呼ぶ。Lean runner は証明と同じ定義を [Codec.lean](Yoke/Activity/Codec.lean) 経由で呼ぶ。[比較スクリプト](../../tools/checks/test-conformance.mjs) は JSONL の同じ入力を渡し、初期表示と各段の全状態・表示判定・Effects を比較する。

入力は `id`、`lang`、`initial`、`signals`。hook の追加情報は `data` に toolUseId / toolName / inputDigest / summary / message / source / reason / notificationType を渡す。省略した文字列は空文字、Option は null とする。fixture ファイルだけは initial の省略値を既定の状態で補い、両 runner に渡す時点では全フィールドを揃える。[初回8ケース](../fixtures/activity/cases.json) と [承認処理16ケース](../fixtures/activity/approvals.json) の手で決めた期待値も両方に適用する。期待値を Rust の実行結果から生成しない。

比較件数：**23,488ケース・41,455遷移**、固定 seed `0x594f4b45`。内訳は以下のとおり。

- 初期判定 1,020件：言語2 × process6 × activity5 ×「注意事項なし、または kind4 × state4 の1件」。
- 一段の遷移 5,520件：言語2 × process6 × activity5 × 注意事項パターン4 × シグナル23。
- 短い列 750件：言語2 × process3 × 5種類のシグナルからなる長さ3の全列。
- reason と言語の組合せ100件、履歴上限20件、i64 境界10件、固定 seed の長さ12の列256件、明示的な未対応4件。
- 承認の一段の遷移9,216件、tool 対応付け288件、6種類のシグナルからなる長さ4の全列2,592件、pending tools 上限24件、通知の種別・UTF-8・再送1,920件、weak / turn の組合せ1,728件、承認を含む履歴上限16件。
- 上記の手で期待値を決めた24件。

同じ sequence、欠損、古い値、終了後の遅延、複数の承認、別 turn、weak、同じ ID の重複、close の再送、保存済みの理由と言語の違いを含む。未対応の報告は合計6ケース。Node の JSON 解析時も i64 の値を丸めずに比較する。

[承認のケース生成器](../../tools/lib/approval-cases.mjs) が比較対象の hook を列挙する。各必須 hook・通知種別が実際に適用された件数を `hookCoverage` に記録し、0件なら CI を失敗させる。古い sequence や終了後のために無視された段はこの件数に含めない。

不一致の場合はシグナルを除去して反例を縮小し、`target/verification/activity-counterexample.json` に保存する。初期状態は縮小せず、シグナルの除去についてこれ以上縮められない列にする。結果の件数・seed は `target/verification/activity-summary.json` に出す。

```bash
npm run test:conformance -- --fixtures-only
npm run test:conformance -- --case=target/verification/activity-counterexample.json
```

`--skip-build` は既に構築した runner で調査する場合にだけ使う。通常の検証と CI は必ずビルドする。

## CI と変更時の扱い

[Checks workflow](../../.github/workflows/check.yml) の `lean` job（Ubuntu）で証明・公理監査・不正な証明の拒否・`lake check` を実行する。既存の `macos` job で Rust / Lean の比較を実行する。Action と toolchain は固定し、実行時の配布アプリには Lean を組み込まない。

状態・列挙型・reducer を変更したら、このモデル、定理の意味、JSON 変換、fixture の期待値を同じ変更で見直す。モデルの定理はモデルについての一般的な証明であり、Rust との一致は実行したケースでの確認。入力生成器・JSON 変換・コンパイラにも通常の実装上の信頼を置く。

タスクのアーカイブ、PTY への送信経路、並行実行時の競合、DB の永続化、CLI / OS / UI の実際の操作は今回の形式証明の対象外。既存の結合テストと実機確認を継続する。
