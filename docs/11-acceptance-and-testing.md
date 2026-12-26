# 受け入れ条件と検証

受け入れ条件は「何ができればよいか」、検証結果は「どの環境で何を確認したか」です。条件の表と、[検証結果](11-acceptance-results.md) を対にして読みます。

## 先に押さえること

- unitは純粋な判定、fixtureは再現可能な結合、実機はOSやCLIを含む操作を確認します。
- Leanの証明は限定したモデルの性質です。GUIや実CLIの結果の代わりにはしません。
- PASS・一部PASS・未確認を分け、再現条件と残る範囲を記録します。

## 対象に合う証拠を選ぶ

![対象に合う証拠を選ぶ](diagrams/verification-layers.svg)

記録例：ACのID、実施日、CLIとOSの版、操作、期待した結果、実際の結果、未確認の範囲を1組として残します。

各条件を PASS / FAIL / BLOCKED / NOT_TESTED で記録する。BLOCKEDに理由・必要環境を付け、PASSと数えない。デモ/fixtureでの成功と実CLIでの成功は別欄。

| ID | 条件 | 主な方法 |
| --- | --- | --- |
| AC-01 | クリーン環境で開発起動でき、日本語UIの全画面へ移動できる | macOS実機 |
| AC-02 | 実モードの空状態に架空のusage/セッションが出ない | UI |
| AC-03 | 同じ実フォルダをsymlink経由で二重登録しない（DEC-20261126-project-repository-list以降：1つのプロジェクトに同じ実体のリポジトリを二重に追加しない。複数のプロジェクトでの共有は可）。アーカイブ（以前の登録解除。DEC-20261213-archive-projects）で原本を消さない | filesystem |
| AC-04 | タスクのアーカイブを保存・復元でき、応答終了・プロセス終了では自動アーカイブしない | domain + UI |
| AC-05 | 空白/日本語/記号を含むパスでCLIを安全に起動できる | PTY実機 |
| AC-06 | 5つのPTYを切替しても出力先・入力先が混ざらない | PTY実機 |
| AC-07 | 日本語IME、絵文字、全角、Ctrl-C、矢印、貼付、リサイズが動く | macOS手動 |
| AC-08 | UTF-8/ANSIがread境界で分割されても文字化けやUI実行が起きない | adapter + UI |
| AC-09 | 未導入/未認証/異常終了に次の操作があり、unsupported表示が正しい | adapter + 手動 |
| AC-10 | 停止で対象runのみが停止し、関連する子プロセスを取り残さない | process integration |
| AC-11 | アプリ再起動で以前のrunを稼働中と誤表示せず、他PIDをkillしない | recovery |
| AC-12 | ウィンドウ閉じる/アプリ終了の違いと稼働runの扱いが明確 | macOS手動 |
| AC-13 | dirty/未追跡/稼働runのあるworktreeを自動force削除しない | Git integration |
| AC-14 | staged/unstaged/untracked/binary差分と比較基準が分かる | Git fixture |
| AC-15 | 既存hook/status line/OTel設定の破壊を防ぎ、差分が見える | adapter config |
| AC-16 | PermissionRequestは対応待ち、Stopは応答終了として扱う | hook fixture + 実機 |
| AC-17 | 無出力/idleだけで成功・完了・承認待ちを確定しない | state reducer |
| AC-18 | 通知をクリックすると正しいrunへ移動し、閉じただけで承認しない | UI + macOS |
| AC-19 | 同じイベント再送でusageが増えない | domain + DB |
| AC-20 | cumulative 1200→1500の合計が1500。順不同/epochで壊れない | fixture |
| AC-21 | input_totalにcache、output_totalにreasoningを二重追加しない | domain |
| AC-22 | account履歴とlocal usageを加算せず、アカウント枠をrun分足さない | domain + UI |
| AC-23 | 欠損と0、報告値と推定費用、contextとquotaを区別する | UI + contract |
| AC-24 | Asia/Tokyoの日境界と、別TZ/夏時間の期間が正しい | domain |
| AC-25 | 古いquotaをstale表示し、同じ閾値通知を繰り返さない | domain |
| AC-26 | Codex補助serverのaccount情報を別PTYスレッドへ誤帰属しない | adapter contract |
| AC-27 | メモリの種類、範囲、出典、状態、履歴が保存/検索できる | DB + UI |
| AC-28 | 外部編集後のhash不一致で保存を止め、原本を保つ | filesystem |
| AC-29 | managed block外の内容とユーザーの改行を維持できる | filesystem |
| AC-30 | prepared/deployed/read_confirmedを区別し、生成だけで読込済みにしない | domain + UI |
| AC-31 | 既存native参照の解除で元ファイルを消さない | filesystem |
| AC-32 | skillの構造チェックで補助スクリプトを実行しない | skill validator |
| AC-33 | unsupported metadata、同名衝突、読取専用sourceを表示する | adapter + UI |
| AC-34 | skill bundleの../やsymlinkで配置先の外へ書き出さない | filesystem |
| AC-35 | 配置コピーの外部変更を上書きせず、無効化で原本を消さない | skill deploy |
| AC-36 | profileの起動snapshotを保存し、編集で過去の版を書き換えない | DB + domain |
| AC-37 | 検出できないskill呼出や過去の版を実行済みとして補完しない | adapter + UI |
| AC-38 | 秘密値をDB本文/診断ログ/UIチャネルへ漏らさない | review + integration |
| AC-39 | 外部Webページから収集口/汎用IPCの不正操作ができない | security integration |
| AC-40 | 一貫したDB+管理本文backupを復元でき、外部原本を上書きしない | recovery integration |
| AC-41 | renderer切替でCLIを再起動せず、bounded queueで大量出力を処理 | stress |
| AC-42 | raw削除後も日別投影と再送防止を失わない | retention integration |
| AC-43 | CLI未対応で詳細観測をOFFにしてもPTY基本機能を使える | fallback |
| AC-44 | requirementsと実装statusに欠落がなく、macOS未検証を明記できる | release review |

### 管理実行（DEC-20261226-task-orchestration）

| ID | 条件 | 主な方法 |
| --- | --- | --- |
| EX-01 | 作業フォルダなしで始められる。明確なら自動で着手し、不明なら質問のあと同じタスクで続く | 結合 + UI |
| EX-02 | 前の形のプレイブック・標準の6件・スキルなし・プレイブックなしを読み書きできる。後の編集は始めた写しに影響しない。再計画で必須の判定を統合・変更できず、判定に必要な任意工程を省けない | DB |
| EX-03 | 検査に通った後にレビューで落ちたら、再提出で前の版の合格・承認が無効になり、判定し直すまで完了できない。レビュー担当の提出ファイルが変わった場合も作り直す | domain + DB |
| EX-04 | AI の成功の申告・終了コード 0・Markdown の編集・アーカイブだけでは完了にならない | 結合 |
| EX-05 | 親・担当・別のタスク・古い run・トークンなしの CLI から、人の承認や権限外の提出をできない | 制御ソケット |
| EX-06 | 承認待ちのまま再起動しても残り、前の版への回答を断る。担当の停止は合格にならない。最終差し戻しは合格した工程と理由を指定し、再提出後に新しい版を承認する | recovery + UI |
| EX-07 | 起動の失敗・結果の重複・上限・同時更新でも、委任と完了は1回だけ | 結合 |
| EX-08 | 使っていないルール・メモリの本文が最初の指示に入らない。スキルの手順で指定した資料を読み、無関係な資料の取得履歴がない。読めなくても全文に切り替えない | fixture + 実CLI |
| EX-09 | 親に会話の全文が戻らず、成果物・参照先・未解決の点は残る | fixture + UI |
| EX-10 | 止まった理由、権限の確認との違い、過去の判定の根拠を日英で確かめられる。復元の後も照合できる | UI + backup |
| EX-11 | 全条件がそろって完了し、親が報告する。メモリは人が許した候補だけを保存する。アーカイブは独立 | 結合 |
| EX-12 | 人の返事を待つと、対応待ちの件数・ホーム・通知に出て、押すと決める画面が開く。自分で止めたものは数えない。担当やまとめ役が黙って止まっても分かる（DEC-20261226-hand-off） | 結合 + UI |
| EX-13 | 人が決める工程は、問いの形がそろわないと提出できない。画面だけで答えられ、選んだ答えと言葉が次の担当に届く（DEC-20261226-hand-off） | 結合 + UI |
| EX-14 | 対象外の工程と理由が初回の合意前に見える。確定後に範囲を削れない。任意の検証は現在の合格済みの前工程だけを再利用でき、ファイルの変更・古い版は拒否し、差し戻しで再判断する | domain + DB + UI |
| EX-15 | 同じ担当に最大3工程を任せても、確認と起動は1回、試行・提出・判定は工程ごと。独立レビューや承認をまたげない。負荷上昇・担当の申し出で次の工程から委任を決め直せる。再送で重複起動しない | domain + DB + 模擬CLI + UI |

## 必須の実データ確認

Claude Codeで短い依頼を実行し、起動→処理→応答終了を確認。承認を要する通常の操作が発生したときに対応待ちを確認。usage/context/quotaは提供された項目だけを比較し、native表示と測定範囲を照合する。

CodexではPTY操作とアカウント読取を別々に確認する。アカウント読取不可でも原因を表示。session usageがないことを不具合隠しで0表示しない。

実API利用に伴う料金や契約はユーザーの環境に依存。意図しない大量課題や長時間の自動評価を実行しない。

## 初めて使う人のチェックリスト（使いやすさ）

画面・操作を変えるたびに、変えた体験について確かめる（[docs/18](18-usability-plan.md) §4-5、[用語集](20-glossary.md)）。検証用のビルド（別の identifier・一時の HOME・fixture の CLI）で、初めて開いた人のつもりで操作する。前後で操作数が増えたら、理由を DEC に書く。

| # | 確かめること | 目安 |
| --- | --- | --- |
| UX-1 | 何もない状態から、最初の依頼を出せる（J1） | フォルダを選ぶ → 頼むことを書く → 開始の3操作。専門用語を見ない |
| UX-2 | どの画面からでも、すぐ新しい作業を頼める（J2） | 1つのキーで開き、必須は「頼むこと」だけ |
| UX-3 | 承認待ちに気付いて応えられる（J3） | 通知かバッジから1操作でその場面へ。チャットから承認・返答できる |
| UX-4 | 結果を確かめて終えられる（J4） | 差分 → コミット（または PR）→ アーカイブが1つの画面で済む |
| UX-5 | 全部のエージェントの様子が一目で分かる（J5） | 1画面で状態が分かる。エージェントの画面が狭くなりすぎない（右パネルとアシスタントを両方開いても600px以上。DEC-20261206-narrow-window-panels） |
| UX-6 | 設定を探さずに見つけられる（J6） | 「一般」によく変えるもの。検索で見つかる（DEC-20261206-settings-search） |
| UX-7 | 再起動しても続きから始められる（J7） | 画面・タブ・ペイン・選択が戻る。書きかけはダイアログを閉じても戻り、未保存なら終了前に確認が出る（DEC-20261128-stress-free-usability・DEC-20261206-keep-dialog-drafts） |
| UX-8 | 入力が消えない | 変換中の Esc でダイアログが閉じない。Esc・外側のクリックで閉じても書きかけが戻る |
| UX-9 | 言葉が用語集に合っている | 主な経路に [用語集](20-glossary.md) §2 の言葉（worktree・run・hooks など）が出ない |
| UX-10 | 待つ操作は待っていることが分かる | ボタンが「…中」になり、数秒以上かかるものは理由を出す。押したらすぐ反応する |
| UX-11 | 注意書きを繰り返さない | 同じ但し書きが1画面に2回以上出ない。説明は短く、詳しくはホバー |

## 試験データ

活動状態・承認待ちの純粋な判定には、[Leanによる部分検証](../verification/lean/README.md) を加える（DEC-20261219-lean-verification・DEC-20261219-ci-cache-and-faster-tests）。FV-A01〜14 はモデル上で証明し、本番Rustとの対応は共通入力の差分テストで確認する。AC-11 の表示判定、AC-16・17 の対象分岐、承認要求の対応付け・close・遅延通知・weak / turn が範囲。プロセスの復旧・タスクのアーカイブ・送信経路・通知の操作は結合テストや実機確認を継続し、Leanの証明でその確認までPASSにしない。

[events.jsonl](../examples/events.jsonl) に再送、順不同、新epoch、account snapshotを含む。パッケージ検証器はその不変条件を確認する。実装のunit/integrationテストでは、外部CLI payloadをそのまま扱うバージョン別fixtureも別途追加する。

## 完了時の報告

動作環境、CLIの版、PASS/FAIL/BLOCKED/NOT_TESTED、実データ/fixtureの別、起動方法、残課題を簡潔に残す。R0の画面やモック通信だけを完成アプリと説明しない。
