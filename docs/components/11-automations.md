# 自動化（Automations） `auto`

自動化は、きっかけと動作を組み合わせる設定です。写真は作成前のフォームで、実行された結果や実CLIの成功を示すものではありません。

## 画面から読む

![自動化の参考画面：領域と操作を確認する](../screenshots/2026-12-20-automations.jpg)

1. スケジュールとイベントでは、対象・時刻・条件の読み方が異なります。
2. 動作の対象、起動設定、回数や同時実行の上限を確認します。
3. デモでは実行しません。通常利用でも終了やスリープをまたぐ条件を区別します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。きっかけ（スケジュール・イベント）と、やること（動作）の組です（DEC-20261127-automations）。判定と実行は Rust 側で行います。起動は手動と同じ通常の端末のセッションで、承認が要る操作は CLI で止まります。

| 項目 | 内容 |
| --- | --- |
| ルート | `{ screen: "automations" }` |
| コード | `src/features/automations/Automations.tsx` › `Automations`・`TaskSelect`・`AutomationEditor`・`PollStatus`・`FiringRows`・`Firings`・`RecentFirings`。文言と変換は `model.ts` |
| 入口 | サイドメニューの「自動化」・g a・タスク詳細の「自動化」（そのタスクを対象にした新しい自動化を開く） |
| データ | `automation_list`・`automation_get`・`automation_create`・`automation_update`・`automation_set_enabled`・`automation_run_now`・`automation_delete`・`automation_firings`・`task_list`・`project_list` |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | DEC-20261127-automations・DEC-20261208-scheduled-tasks-and-pr-checks |

## 領域の並び

```text
自動化
├ 見出し行 auto.head             … 作成
├ 左：一覧 auto.list
└ 右：編集 auto.edit（選んでいなければ 最近の実行 auto.recent）
  ├ 見出し（名前・有効）
  ├ 名前
  ├ きっかけ auto.trigger        … スケジュール（繰り返し・見に行くもの）／イベント（種類・条件）
  ├ 動作 auto.action             … 通知・送信・起動・タスクを作って起動
  ├ 上限 auto.limits
  ├ 保存・実行・削除
  └ 記録 auto.log
```

## 領域

### 見出し行と一覧（Head and list） `auto.head`・`auto.list`

| 項目 | 内容 |
| --- | --- |
| データ | `automation_list` |
| 状態 | 0件は「なし」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `auto.head.create` | 「作成」 | ボタン（主） | 押す → 新しい自動化の編集 | |
| `auto.list.item` | 自動化の行（名前・きっかけの要約・動作） | 行 | 押す → 右に編集 | 「無効」「確認エラー」。有効なら「次回 …」 |

### 編集の見出し（Editor head） `auto.edit.head`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `auto.edit.title` | 名前 | 表示 | ホバー → yoke の起動中だけ動く（ウィンドウを閉じても動く）こと | 保存済みのとき |
| `auto.edit.enabled` | 「有効」 | 切替 | 切り替える → すぐに有効・無効を保存 | 保存済みのとき |
| `auto.edit.poll` | 確認の状態 | 表示 | — | 見に行く自動化のとき。失敗なら「確認エラー」と時刻・理由 |
| `auto.edit.name` | 「名前」 | 入力欄 | 書く | |

### きっかけ（Trigger） `auto.trigger`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `auto.trigger.kind` | 「スケジュール」「イベント」 | 切替（ラジオ） | 選ぶ | |
| `auto.trigger.repeat` | 「繰り返し」（曜日・間隔・1回） | 選択 | 選ぶ | 見に行くときは間隔だけ |
| `auto.trigger.time` | 「時刻」・曜日 | 入力欄・切替 | 選ぶ | 曜日。何も選ばなければ「毎日」 |
| `auto.trigger.interval` | 「間隔（分）」 | 入力欄 | 書く（5〜10080分） | 間隔のとき |
| `auto.trigger.at` | 「日時」 | 入力欄 | 選ぶ | 1回のとき |
| `auto.trigger.watch` | 「見に行くもの」（なし・GitHub の自分へのレビュー依頼） | 選択 | 選ぶ | ホバー → 新しく見つかった PR ごとに1回動くこと（DEC-20261208-scheduled-tasks-and-pr-checks） |
| `auto.trigger.repos` | 「リポジトリ」（作成先のプロジェクトのリポジトリ・すべて） | 選択 | 選ぶ | 見に行くとき。gh を使うことの説明 |
| `auto.trigger.catch-up` | 「逃した予定を起動時に実行」 | 切替 | 入れる → スリープや終了で過ぎた予定を、起動時に1回だけ実行 | |
| `auto.trigger.event` | 「イベント」（応答終了・承認待ちが続いた・CLIが終了 など） | 選択 | 選ぶ | |
| `auto.trigger.waiting` | 承認待ちの分数 | 入力欄 | 書く（0〜1440分以上） | 承認待ちが続いたとき |
| `auto.trigger.ended` | 「終わり方」（どちらでも・正常終了・異常終了） | 選択 | 選ぶ | CLI の終了のとき |
| `auto.trigger.project` | 「プロジェクト」 | 選択 | 選ぶ（すべても） | イベントのとき |
| `auto.trigger.task` | 「タスク」 | 選択 | 選ぶ（すべても） | イベントのとき |

### 動作（Action） `auto.action`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `auto.action.kind` | 「動作」（通知・送信・起動・タスクを作って起動） | 選択 | 選ぶ | きっかけによって選べるものが変わる |
| `auto.action.project` | 「プロジェクト」 | 選択 | 選ぶ | タスクを作って起動のとき |
| `auto.action.request` | 「頼むこと」 | 入力欄 | 書く | 作って起動：毎回新しいタスクを作り最初のメッセージとして送る（PR ごとなら URL・タイトルを足す）。起動：空ならタスクの内容。送信：応答の終わりが分かるセッション（`features.sendPrompt`。今は Claude Code）が応答を終えたときだけ送る（DEC-20261212-feature-based-ui） |
| `auto.action.launch` | 「起動の設定」 | 切替（開閉） | 開いてエージェント・モデル・権限モードを選ぶ。モデルは直接入力もできる | 起動するとき |
| `auto.action.task` | 「タスク」 | 選択 | 選ぶ | 起動・送信のとき。イベントなら「イベントのタスク」「イベントのセッション」も |
| `auto.action.if-running` | 「稼働中のとき」（何もしない・そのセッションへ送る・もう1つ起動） | 選択 | 選ぶ | 起動のとき |
| `auto.action.message` | 「本文」 | 入力欄 | 書く | 通知のとき。空ならきっかけの内容 |

### 上限・保存・実行（Limits and buttons） `auto.limits`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `auto.limits` | 「上限」：「1セッション」n回・「1時間」n回 | 切替（開閉）・入力欄 | 開いて書く | |
| `auto.save` | 「保存」／「作成」 | ボタン（主） | 押す → 保存（読んだときの版を条件にする） | 変更がないと押せない。押している間は「保存中…」 |
| `auto.run` | 「実行」／「今すぐ確認」 | ボタン | 押す → 今すぐ動かす。結果をトーストで出す | 保存していない変更があると押せない。見に行く自動化は「今すぐ確認」 |
| `auto.delete` | 「削除」 | ボタン（危険） | 押す → 確認のあと削除（実行の記録は残る） | 保存済みのとき |

### 記録・最近の実行（Log / Recent runs） `auto.log`・`auto.recent`

| 項目 | 内容 |
| --- | --- |
| データ | `automation_firings`（その自動化の50件・全体の30件） |
| 状態 | 0件は「なし」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `auto.log.row` | 実行の行（時刻・結果・理由） | 行 | — | 結果は「実行」「送信」「起動」「通知」「見送り」「未起動で見送り」「失敗」「実行中」など |
| `auto.log.open` | 「開く」 | ボタン | 押す → 起動したセッション | 起動したセッションがあるとき |
| `auto.recent` | 「最近の実行」 | 表示 | — | 何も選んでいないとき。自動化の名前つき |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 「送信」は Claude Code のセッションにだけ送る**（DEC-20261212-feature-based-ui で直した。CLI の名前ではなく能力 activityEvents で決め、説明も能力の言葉にした）。動作の「送信」の説明は「応答を終えた Claude Code のセッションにだけ送ります」。CLI の名前で動作を分けている（06-session.md 点検メモ 6 と同じ形）。
- [ ] **2. docs/02 に自動化の節がない**。画面の要件は DEC-20261127-automations・DEC-20261208-scheduled-tasks-and-pr-checks にだけある。
