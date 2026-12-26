# Lean による部分検証の導入計画

Lean導入の計画と、実装済みの活動状態・承認処理の検証をつなぐ資料です。モデルの証明、Rustとの比較、実際のGUIやCLIの確認を別の証拠として読みます。

## 先に押さえること

- FV-A01〜14はモデル上の性質として実装済みです。実行方法と境界は検証のREADMEを参照します。
- 本番Rustの関数と共通入力を比較し、手書きモデルと実装のずれを検出します。
- 任意入力でのRustとLeanの一致や、OS・GUI・通信の全経路まで証明したわけではありません。

## 証明と実装を証拠でつなぐ

![証明と実装を証拠でつなぐ](diagrams/lean-evidence.svg)

読み方：[検証のREADME](../verification/lean/README.md)で定理の前提と未対応の入力を確認します。比較ケースの件数を、全アプリの正しさの証明へ読み替えません。

作成・更新：2026-12-19。状態：**活動状態と承認処理の範囲（FV-A01〜14）を実装済み**。usage 以降は未着手。

最初に **run の活動状態の判定を Lean 4 でモデル化・証明し、Rust 実装との対応を差分テストで確認する**。この一巡を完了してから、usage 集計へ広げる。

本計画の成果は、選んだモデルの性質の証明と、実装との対応を確認する仕組み。Rust アプリ全体の正しさを保証するものとして扱わない。計画作成後、ユーザーの指示で初回範囲と承認処理の残りを実装した。実際の定理・比較件数・実行方法と対象の境界は [検証のREADME](../verification/lean/README.md)、判断は [DEC-20261219-lean-verification](adr/DEC-20261219-lean-verification.md)・[DEC-20261219-lean-approvals-and-hooks](adr/DEC-20261219-lean-approvals-and-hooks.md)。以下は導入の計画と拡張の条件。

## 1. 現状と目的

yoke は Tauri / Rust / React / TypeScript / SQLite のアプリで、純粋な判定を `yoke-core/src/domain/` に分けている（[アーキテクチャ](03-architecture.md)）。Lean を最初に適用する境界として、この層が適している。

既存の Rust unit / fixture 結合テスト、Vitest、型検査、文書検証、macOS での確認を継続し、その上に「任意の入力・状態について成り立つ性質」の検証を加える。目的は、テスト例の追加だけでは見落としやすい状態の組み合わせを扱うこと。

確認した実装と検証：

- [activity.rs](../crates/yoke-core/src/domain/activity.rs)：`RunActivity`、`Signal`、`reduce`、`effective_activity`、`is_waiting_for_answer`。プロセス・活動・注意事項を分ける純粋な処理。
- [types.rs](../crates/yoke-core/src/domain/types.rs)：プロセス・活動・注意事項の列挙型。
- [usage.rs](../crates/yoke-core/src/domain/usage.rs)：`decide` / `apply`、カテゴリ別トークンからの集計。
- [observe.rs](../crates/yoke-core/src/app/observe.rs)：受信・検証・重複排除・保存・状態反映。
- [CI](../.github/workflows/check.yml)：Ubuntu で文書・ツール、macOS で Rust / Web / ビルドを検証している。

計画作成時点の PATH では `lean` / `lake` / `elan` を確認できなかった。初回の実装検証は、公式配布の Lean 4.37.0 を一時環境に取得して行った。toolchain と manifest はリポジトリに固定した。

## 2. 候補と優先順位

| 優先度 | 対象 | 証明したい性質 | 判断 |
| --- | --- | --- | --- |
| P0 | run の活動状態・注意事項 | 終了したプロセスの表示、承認待ちの優先、古い hook、応答終了の意味 | 最初に着手。純粋関数で、既存の期待結果も明確 |
| P1 | usage の集計 | 累積値の差分、欠損値の保持、カテゴリの二重加算防止、重複受信の扱い | P0 完了後。`f64` と DB の境界を先に決める |
| P2 | CLI 制御の実行可否 | 明示確認が必要な操作・記憶した許可・回数上限の関係 | `app/control.rs` に副作用が混在。純粋な判定の切り出しから別途計画 |
| P2 | 自動化の実行可否 | 上限・実行間隔・対象 run の条件 | 日時と実行処理を分けた範囲で後から検討 |

UI・IME・PTY・OS のプロセス操作・CLI の実際の応答・SQLite のクラッシュ復旧・ファイルシステムの挙動は、既存の結合テストと実機確認で扱う。将来のプレイブックの「止まる段」は [別の計画](23-ai-dlc-adoption-plan.md) にあり、P0 の前提に含めない。

## 3. 検証方式の選択

| 案 | 得られるもの | 負担・制約 | 今回の位置付け |
| --- | --- | --- | --- |
| A：Lean の実行可能モデル＋定理＋Rust との共通ケース比較 | モデルについて一般的な性質を証明でき、現行実装との差を継続検出できる | モデルと Rust の一致には別の検証が必要 | 採用案 |
| B：Rust の小さな関数を Aeneas 等で Lean に変換して証明 | 手で写す部分を減らし、実装に近い検証へ進められる | Rust の対応範囲、依存、変換器と toolchain の固定が必要 | P0 後の強化候補 |
| C：判定本体を Lean に移しアプリから呼ぶ | 証明した定義を実行する構成にできる | FFI・配布・ビルド・実行時の保守が増える | 初回は採用しない |

A を選ぶ理由は、既存の構成を保ちながら、意味のある証明と実装への接続を小さく試せるため。代わりに、モデルの二重管理と対応確認の保守が増える。Lean は開発時の検証に使い、配布アプリの実行時依存には加えない。

Aeneas は Rust の一部を Lean 等へ関数的に変換するツールで、対応範囲に制約がある。yoke への適用可否は未検証。採用を検討するときは、純粋な小関数で変換を試し、生成物・外部関数のモデル・変換器に置く信頼を確認する。[公式 README](https://github.com/AeneasVerif/aeneas)

## 4. 最初に証明する性質

以下は証明する命題の案。着手時に、前提条件を含めて仕様と Rust の双方を照合し、定理名と対象関数を固定する。

| ID | 性質・前提 | 対応する処理・条件 |
| --- | --- | --- |
| FV-A01 | `process` が `Running` / `Stopping` のいずれでもなければ、実効活動状態は `Unknown` | `effective_activity`。`Starting` も含む。AC-11 の表示判定の一部 |
| FV-A02 | `Running` / `Stopping` で open の承認があれば、実効活動状態は `AwaitingApproval`。回答待ち判定は open の承認または入力要求の存在と同値 | `effective_activity` / `is_waiting_for_answer`。AC-16 の判定の一部 |
| FV-A03 | 保存済み・入力の sequence が両方あり、入力が厳密に小さい hook では、状態を保ち `ignored_as_stale` を返す | `reduce` の古い hook の分岐。sequence が同じ場合・欠ける場合はこの定理の対象外 |
| FV-A04 | `Exited` / `Failed` / `Lost` の状態に hook が来ても、process・activity・注意事項・pending tools は変化しない | `reduce` の終了後のガード。`last_hook_seq` は更新され得る |
| FV-A05 | 受理された `Stop` は process を保ち、内部の activity を `ResponseFinished` にする | `apply_hook`。AC-16。別の open 承認が残る場合の実効表示は FV-A02 に従う |
| FV-A06 | 受理された `idle_prompt` 通知は `Working` を保ち、完了や承認待ちを新たに作らない | `apply_hook`。AC-17。`Unknown` から `AwaitingInput` への変化は許す |
| FV-A07 | `PermissionClosed(id)` は別 ID の注意事項を閉じない。対象が open でなければ状態・Effects を変えない。`Running` / `Stopping` で別の open 承認が残れば、実効表示は承認待ちを保つ | `reduce` / `close_where`。承認の取り違えと二重 close の扱い |

初回の遷移モデルは、これらに必要なプロセス通知、`PermissionClosed`、hook の `UserPromptSubmit` / `Stop` / `idle_prompt` とその補助処理に限定した。その後、承認処理を FV-A08〜14 として拡張し、`PermissionRequest` の tool 対応付け、通知由来の弱い承認、ツール完了・拒否、SessionStart / StopFailure / SessionEnd も実装した。未対応は未知の hook・通知種別として明示し、無視した成功にはしない。

FV-A01・02 は任意のモデル状態について、FV-A03〜07 は対象シグナルと必要な前提の下で証明する。終了状態から hook だけを受ける列など、閉じた範囲では一段の性質を帰納法で任意長の列へ拡張する。全シグナルの任意の列について終了状態が永久に不変、という命題にはしない。

対応する既存テストは `activity.rs` 内の `stale_hook_does_not_roll_back`、`process_exit_overrides_activity_and_marks_attention_stale`、`idle_notification_does_not_mark_completion_or_override_working`、`permission_closed_resolves_only_that_request` など。これらの例を比較ケースの出発点にし、証明は例の値に依存しない形にする。

AC-04 の「応答終了・プロセス終了でタスクを自動アーカイブしない」は、task を持たない activity モデルだけでは証明できない。[結合テスト](../crates/yoke-core/src/app/e2e_tests.rs) と app 層の対応確認を継続する。同様に、FV-A02 は回答待ちの判定を扱い、実際の送信経路がその判定を通ることや並行実行中の競合まで保証しない。

## 5. Rust 実装との対応を保つ方法

### 抽象化の契約

Rust の状態から Lean の状態へ写す変換 `α` を定義し、対応表に各フィールドの扱いを書く。

- process・activity・sequence・turn / request ID・注意事項の kind / state / weak・必要な pending tools を保持する。ID は等値比較の意味を保つ。
- sequence を Lean の `Int` で扱う場合は、Rust の `i64` からの埋め込みと有効範囲を明記する。`None` は独立した値として扱う。
- reason は `set_activity` で `Effects.activity_changed` の有無を決める等値比較に使うため、その比較を保つデータとして残す。日英の文を無条件に同じタグへまとめない。source・summary 等を除外するときは、対象の判定に使われていないことを確認する。
- Effects も抽象化し、状態変更の有無、opened / closed の対象と状態、stale 判定を比較する。表示文を除外した箇所を列挙する。
- Vec の順序、対象 ID の照合、履歴を捨てる条件など、選んだ分岐に影響する規則はモデルにも含める。

求める対応は「対象範囲で Rust を一段実行して抽象化した結果と、抽象化した入力を Lean で一段実行した結果が一致すること」。**初回はこの対応自体の一般的な証明までは行わず、コードの対応表と差分テストで確認する**。

### 比較の流れ

1. 架空の初期状態とシグナル列を共通の JSON 形式にする。既存 fixture から対象範囲の例を移し、手で期待結果を確認した代表ケースを用意する。
2. Rust 側は本番の `activity::reduce` 等を呼ぶテスト用 runner、Lean 側は証明対象と同じ定義を呼ぶ runner を用意する。
3. 同じ入力に対し、各段階の状態と Effects の抽象化結果を比較する。実装のコピーを Rust の runner に作らない。
4. 有限の列挙型の組合せは全列挙する。注意事項の数・ID・シグナル列の長さを制限した列挙と、固定 seed の生成ケースも加える。範囲・件数・seed を記録する。
5. 不一致を起こす最小の列を保存し、仕様・Rust・Lean のどこを直すか決める。Rust の出力だけから生成した期待値で一致を正当化しない。

境界ケースには、`Starting` と `Stopping`、sequence の同値・欠損・前後、終了後の遅延、複数の open 承認、同じ close の再送、別 turn の承認、活動状態が同じで reason だけが異なる場合を含める。reason の比較は日英それぞれと、保存済みの理由と現在の言語が異なる場合も確認する。未対応シグナルの件数も報告し、モデル化した範囲を確認できるようにする。

定理はモデル上の対象入力全体に対する主張、差分テストは実行したケースに対する一致の確認として記録する。Rust→Lean の変換や refinement の証明による強化は、案 B の段階で判断する。

## 6. 配置と CI の案

初回の実装は以下の構成にした。JSON の変換は追加した `Yoke/Activity/Codec.lean` に置く。

```text
verification/lean/
  lean-toolchain                 Lean の版を固定
  lakefile.toml                  証明ライブラリと比較用 runner の設定
  lake-manifest.json             依存の解決結果
  Yoke.lean                      対象の証明モジュールをすべて import
  Yoke/Activity/Model.lean        状態・抽象化の契約・対象遷移
  Yoke/Activity/Properties.lean   FV-A01〜07
  Yoke/Activity/ApprovalProperties.lean  FV-A08〜14
  Yoke/AxiomAudit.lean            定理一覧と依存公理の監査
  Main.lean                      JSON 入出力の比較用 runner
  README.md                      前提・対応表・実行方法・対象外
verification/fixtures/activity/  共通ケース・回帰用の最小例
```

Rust の比較用 runner は `yoke-core` のテスト用ターゲットとして追加する。`.lake/` 等の生成物を Git の対象から外す。証明は当初 Lean 同梱のライブラリを中心にし、mathlib が必要になった時点で理由と保守負担を判断する。

Lean は着手時に選んだ安定版の正確なバージョンを固定し、依存も manifest で固定する。[Lake の公式資料](https://lean-lang.org/doc/reference/latest/Build-Tools-and-Distribution/Lake/) に沿って、次の検証を用意する。

- **Lean 単独の job（Ubuntu）**：全対象モジュールの `lake build`、警告のエラー扱い、全対象定理の依存公理の監査。Linux の `lake check` による再検査も組み込む。固定版 4.37.0 の macOS では `leanchecker` を使う。ビルドの既定ターゲットが全証明を含むことを確認する。
- **対応確認の job（初回は既存 macOS job に追加）**：Rust と Lean の runner を構築し、共通ケース・列挙・生成ケースを比較する。既存の Rust / Web 検査も継続する。必要なら後で Linux 対応を評価する。
- **一括実行**：`npm run check:lean` と `npm run test:conformance`（名称案）を追加し、実行方法を CONTRIBUTING に書く。CI では両方を必須にする。

`lake build` の成功だけを完了条件にしない。`sorry` / `admit` と独自の公理を認めず、全対象定理の依存を `#print axioms` 等で確認する。許可する公理は Lean 標準の `propext`・`Classical.choice`・`Quot.sound` の範囲とする。初回の証明は `native_decide` に依存させない。監査は文字列検索だけに頼らず、推移的な依存も対象にする。[証明の検証に関する公式資料](https://lean-lang.org/doc/reference/latest/ValidatingProofs/)

導入時には、未完の証明・余分な公理・対象モジュールの import 漏れ、および意図的に変えた Rust の状態判定を、それぞれ検証が検出することも確認する。定理の前提を強めて空虚に真にしたり、比較時のフィールドを減らして失敗を消したりせず、仕様との差をレビューする。

## 7. 実施順序と完了条件

| 段階 | 作業と成果物 | 完了条件 | 工数の目安 |
| --- | --- | --- | --- |
| 0：契約 | FV-A01〜07 の命題・前提・抽象化対応表・対象シグナルを確定 | 人が仕様と Rust を照合し、代表例と対象外を説明できる | 0.5〜1日 |
| 1：最小の一巡 | Lean プロジェクト、FV-A01・02 の証明、両 runner、少数の共通ケース | 一つのコマンドで証明と実装比較ができる。ここで保守負担を評価 | 1〜2日 |
| 2：遷移 | 対象分岐のモデル、FV-A03〜07、境界・生成ケース | 対象の全性質に未完の証明がなく、状態と Effects の比較が通る | 2〜4日 |
| 3：継続運用 | 公理監査・CI・失敗検出の確認・文書・実施結果 | 新規 checkout で再現でき、意図的な誤りを検出できる | 1日程度 |
| 4：拡張判断 | P0 の工数・CI 時間・不一致・保守例を評価 | usage / Aeneas / 活動状態の対象拡張の次の範囲を決める | 0.5日 |

P0 は合計 **5〜9人日程度**を仮置きする。Lean の学習時間を含めた確約ではなく、段階1の結果で見直す。証明が難航した場合は対象を小さく保ち、未完了の FV を明記して見積もりを更新する。

実装時には [ADR の書式](adr/TEMPLATE.md) で、判断を記録する。[受け入れ条件](11-acceptance-and-testing.md)、[要件と検証の対応](15-requirements-traceability.md)、ADR に、証明済みのモデル・対応確認済みのケース・結合/実機での確認を分けて追記する。

## 8. P1：usage に広げるときの条件

P0 の仕組みを使い、次の順で検討する。P0 と同時に着手しない。

1. `derive_totals` の既知/欠損と報告値優先の規則から始める。入力全体があれば cache を足し直さず、reasoning を output に足し直さず、内訳不足を 0 にしない（AC-21・23）。
2. `decide` / `apply` の cumulative を扱う。完全計測の 1200→1500 は 1500、接続後計測の初回は基準値、古い値は不変、同じ epoch の減少は保留する（AC-20）。
3. 系列・epoch・scope と重複排除を含む取り込みモデルへ広げる（AC-19・22）。`CounterDelta` は重複排除後に加算する前提であり、`decide` 単体の冪等性は主張しない。DB の receipt と投影のトランザクションは結合テストでも確認する。

現実装の値は `f64`。Lean の `Nat` や数学的な実数での加減算を証明しても、そのまま浮動小数点演算の証明にはならない。最初は欠損・分岐・加算するカテゴリの選択を対象とし、数値については有限・非負・表現可能範囲・中間演算の丸めを別途定める。整数へ変更する場合は仕様変更として判断する。価格・費用・任意の小数の厳密性は、その意味を決めてから扱う。

## 9. 着手時のチェックリスト

- [x] 対象の命題・前提・Rust との対応表を固定する。
- [x] Lean の版・依存・全証明を含むビルド対象を固定する。
- [x] FV-A01・02 と共通ケース比較を通す。
- [x] FV-A03〜07、境界・生成ケース、未対応入力の報告を追加する。
- [x] 承認処理を FV-A08〜14 に広げ、要求の生成から完了までの列・弱い承認・遅延通知を証明・比較する。
- [x] 公理監査・意図的な誤りの検出をローカルで確認し、CI の設定を追加する。
- [x] 証明と実装比較の範囲を文書に残す。
- [ ] GitHub 上の workflow の実行結果を確認する。
- [ ] 次の検証対象を判断する（usage / Aeneas は未着手）。

## 10. 今回の計画作成で確認した範囲

計画作成では現行の設計資料・対象コード・既存テスト・CI と、Lean / Lake / Aeneas の公式資料を確認した。その後の初回実装で、対象定理のコンパイルと監査・カーネル再検査、Rust との比較、意図的な誤りの検出をローカルで確認した。Rust→Lean の変換、GitHub 上の CI の実行結果・所要時間は未検証。
