# 共有部品（Shared components） `ui`

共通部品は、入力・表示・確認の振る舞いをそろえるための土台です。写真では「新しい作業」を例に、ボタン・入力欄・折りたたみ・ダイアログの組み合わせを確認できます。

## 画面から読む

![共有部品の参考画面：領域と操作を確認する](../screenshots/2026-12-20-new-work.jpg)

1. 部品名から再利用元を探し、利用する画面の条件まで追います。
2. 入力できる・押せない・待っている状態を区別し、ラベルとキー操作をそろえます。
3. 確認ダイアログでは対象と結果が伝わるか確認します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。どの画面でも使う部品です。各ページのファイルの「部品」の欄は、ここの名前（`ui.Button` など）を指します。この部品は文言や判定を持たないので、表の形をほかのファイルと少し変え、「使い方」の欄で振る舞いを書きます。

| 項目 | 内容 |
| --- | --- |
| コード | `src/shared/ui/Button.tsx`・`src/shared/ui/Diff.tsx`・`src/shared/ui/Feedback.tsx`・`src/shared/ui/Fields.tsx`・`src/shared/ui/Icon.tsx`・`src/shared/ui/Markdown.tsx`・`src/shared/ui/MetricCard.tsx`・`src/shared/ui/Modal.tsx`・`src/shared/ui/Spinner.tsx`・`src/shared/ui/StackedBars.tsx`・`src/app/window/PageHead.tsx`（見出し）・`src/shared/notifications/store.ts`（トースト）・`src/shared/confirm.tsx`（確認ダイアログ）・`src/shared/PermissionNotes.tsx`（権限の注意） |
| 見た目 | 端末風の等幅の記号のアイコン（DEC-20261126-terminal-style-ui）。サイドメニューの画面のアイコンと、記号では形が伝わりにくいもの（道具のボタン DEC-20261212-merge-status-into-input、サイドメニューのサブエージェント・バックグラウンドの数 DEC-20261212-background-work-wording）は線画の SVG（DEC-20261127-side-menu-icons） |
| 関連 | DEC-20261126-terminal-style-ui・DEC-20261127-side-menu-icons・DEC-20261128-hide-window-buttons・DEC-20261128-link-only-existing-files・DEC-20261130-wording-and-visuals・DEC-20261130-confirm-destructive-actions・DEC-20261130-rounded-chat-input・DEC-20261202-frontmatter-table・DEC-20261202-live-activity-in-overview・DEC-20261204-markdown-comments・DEC-20261205-copy-chat-code・DEC-20261205-collapsible-replies |

## 部品の一覧

### 操作の部品（Controls）

| ID | 部品 | 使い方 | 状態・決まり | 主な使い所 |
| --- | --- | --- | --- | --- |
| `ui.Button` | ボタン（`variant`：primary・secondary・ghost・danger・amber、`size`：sm・md、`icon`、`busyLabel`） | 押す → `onClick`。非同期なら終わるまで待ち、二重に押せない | 待つ間は `busyLabel`（「…中」）。文言は短い動詞で「…」を付けない（docs/20 §3） | すべて |
| `ui.SendButton` | 入力欄の送信（丸に↑） | 押す → 送る | 待つ間は「送信中」（DEC-20261130-rounded-chat-input） | チャット・アシスタント |
| `ui.StopButton` | 入力欄の中断（枠だけの丸に■） | 押す → 中断を送る | 押している間は押せない（DEC-20261212-merge-status-into-input） | チャット（セッションのペイン）・スマホの会話 |
| `ui.ComposerAddButton` | 入力欄の左下の「＋」 | 押す → 添付を選ぶ | | チャット |
| `ui.CopyButton` | コードのコピー | 押す → クリップボードへ | 枠にホバー・フォーカスしたとき右上に出す。記号は CSS で描き、本文の文字に混ぜない（DEC-20261205-copy-chat-code）。`action` を付けると、チャットの発言の操作の列に並べる線画のボタンになる（DEC-20261223-message-action-bar） | チャットのツール・Markdown のコード |
| `ui.Toggle` | チェックと名前（`hint` があれば `Hint`） | 押す → 入れる・外す | `disabled` で押せない | 設定・ダイアログ |
| `ui.Tabs` | タブの並び | 押す・←→・Home・End → 移る | ページの中のタブは ⌥⌘[ ] でも移る（DEC-20261206-keyboard-only-operation） | プロジェクト・ライブラリ・設定など |
| `ui.Field` | 名前と入力欄の組（`hint`・`note`・`group`） | — | 説明は `hint`（ホバー）に書き、ボタンには書かない（DEC-20261130-wording-and-visuals） | 入力のある所すべて |

### 表示の部品（Display）

| ID | 部品 | 使い方 | 状態・決まり | 主な使い所 |
| --- | --- | --- | --- | --- |
| `ui.Icon` | 等幅の記号のアイコン（`name`） | — | 名前から記号を引く（DEC-20261126-terminal-style-ui）。`fork` は会話の分岐と分岐元を示す（DEC-20261212-branch-from-message）。チャットの発言の操作は線画の `copy-line`・`fork-line`・`check-line`・`bookmark`（DEC-20261223-message-action-bar） | すべて |
| `ui.NavIcon` | サイドメニューの画面のアイコン（線画の SVG） | — | `filledSide` で開閉の状態を示す | サイドメニュー・タブ列 |
| `ui.Pill` | バッジ（`tone`：muted・amber・red・teal・info など） | ホバー → `title` | 色だけで意味を伝えず、文字を入れる | すべて |
| `ui.StatusDot` | 状態の点（`tone`・`live`） | — | `live` で脈打つ（いまの動き。DEC-20261202-live-activity-in-overview）。読み上げはしない（隣に文字を置く） | セッションの一覧・タブ・状態行 |
| `ui.Branch` | ブランチ名（git:(branch) の形） | — | | 見出し・一覧 |
| `ui.Spinner` | 点字の回転 | — | 動きを減らす設定では止める | 読み込み中 |
| `ui.Hint` | 補足のある言葉（点線の下線） | ホバー → 補足 | | カードの見出し・欄の名前 |
| `ui.KV` | 名前と値の表 | — | | 詳細・計画の確認 |
| `ui.MetricCard` | 数のカード（値・単位・品質・取得元・範囲・計測・状態） | `onClick` があれば押す・Enter・Space → 移る（右に「›」） | 値が null は「未取得」。partial・stale は「部分計測」「古い値」。ホバー → 取得元・範囲・計測・品質・注記 | ダッシュボード |
| `ui.StackedBars` | 積み上げ棒（端末のブロック文字と同じ見た目） | ホバー → その日の値 | 計測のない日は区別して描く | 使用量 |

### 枠の部品（Containers）

| ID | 部品 | 使い方 | 状態・決まり | 主な使い所 |
| --- | --- | --- | --- | --- |
| `ui.PageHead` | ページの見出し行（ボタン・絞り込み） | — | ペインの中ではペインの見出しの行に入る（`PageHeadSlot`。DEC-20261204-single-header-row）。タイトルバーを隠しているときは空いた所でウィンドウを動かせる（DEC-20261128-hide-window-buttons） | 各ページ |
| `ui.Card` | カード（`title`・`actions`） | — | | 各ページ |
| `ui.Modal` | ダイアログ（`title`・`footer`・`wide`） | Esc（IME の変換中は除く）・外側を押す・× → 閉じる | | すべてのダイアログ |
| `ui.Empty` | 空のときの表示（`title`・`action`） | `action` があれば次の操作のボタン | 空の状態には次の操作を置く（docs/02「空・失敗状態」） | 一覧 |
| `ui.ErrorBox` | 失敗の枠（`error`・`onRetry`） | 「再試行」→ 読み直す | エラーの種類ごとに説明（競合・未対応・認証が必要・見つからない・入力の誤り・プロセスの失敗・ファイル操作の失敗・内部エラー）と詳細 ID | 読み込みのある所 |
| `ui.Loading` | 読み込み中（`label`） | — | 4秒を過ぎたら「（時間がかかっています）」を足す。スケルトンを無限に出さない | 読み込みのある所 |

### 文書の部品（Documents）

本文・差分は信頼しない表示データとして扱い、HTML として実行しません。

| ID | 部品 | 使い方 | 状態・決まり | 主な使い所 |
| --- | --- | --- | --- | --- |
| `ui.Markdown` | Markdown（GFM：表・取り消し線・タスクリスト・URL の自動リンク） | ファイルの参照を押す → 開く（`codeLink`）。見出しのリンク → 移る（`onAnchor`）。▾／▸ → 節をたたむ（`foldHeadings`。DEC-20261205-collapsible-replies） | HTML は描かない。見つからない参照はリンクにしない（DEC-20261128-link-only-existing-files）。ブロックに原文の行を付けてコメントに使う（`sourceLines`。DEC-20261204-markdown-comments） | チャット・計画・ファイル・ライブラリ |
| `ui.MarkdownFile` | ファイル全体の Markdown | — | 先頭の frontmatter を表にする（DEC-20261202-frontmatter-table・DEC-20261202-skill-preview）。読めない書き方は原文のまま | ファイル表示・スキル |
| `ui.UnifiedDiff` | unified diff（`hunkTools` でハンクごとの操作、`lineNumbers` で行に番号の属性。DEC-20261223-diff-line-comments） | ハンクの操作 → 呼ぶ側が決める | 途中まで・バイナリ・大きすぎるはその旨 | 変更レビュー |
| `ui.LineDiffView` | 行の差分（ドメインで計算したもの） | — | | 知識の競合・反映 |

### 確認ダイアログ（Confirm） `ui.confirm`

取り消せない操作の前に、どこからでも `askConfirm` で尋ねます。元に戻せる操作（タスクのアーカイブ・再配置できるスキルなど）には使いません。確認に慣れて読まずに押すのを避けるためです（DEC-20261130-confirm-destructive-actions）。

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ui.confirm` | 確認（題・文・ボタンの名前・危険かどうか） | ダイアログ | 実行のボタン → 進む。「キャンセル」→ やめる | `confirm.tsx` › `ConfirmHost`（App に1つ） |
| `ui.confirm.discard` | 「未保存の編集を破棄しますか？」 | ダイアログ | 同上 | `askDiscard` |
| `ui.confirm.terminate` | 「残ったプロセスを終了しますか？」 | ダイアログ | 同上 | `askTerminate` |
| `ui.confirm.stop` | 「セッションを停止しますか？」 | ダイアログ | 「停止」→ 止める | `askStop`。応答を終えていて会話を再開できる（`features.resume`。DEC-20261212-feature-based-ui）なら尋ねない（`stopNeedsConfirm`） |

### 失敗の知らせ方（Failure toast） `ui.notify`

利用者が押した操作の IPC が失敗したら、捨てずにエラーのトーストで知らせます（DEC-20261212-toast-failed-actions）。書き方は `notify.ts` の2つにそろえ、`.catch(() => {})`・catch なし・`e.message` は使いません。押していない裏の処理（外観の反映・下書きの数の通知など）は、知らせずに捨ててよい。

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ui.notify.toast-error` | 失敗のトースト | 関数 | `toastError(e)` → `errorMessage(e)` の文でエラーのトーストを出す。`.catch(toastError)`・`catch (e) { toastError(e); }` で使う | `notify.ts` › `toastError` |
| `ui.notify.on-fail` | 失敗したら知らせて続ける | 関数 | `notifyOnFail(call(...))` → 失敗はトーストに出し、例外を投げずに undefined を返す。押したときの処理にそのまま渡す | `notify.ts` › `notifyOnFail` |
| `ui.notify.message` | 失敗の文 | 関数 | `errorMessage(e)` → message がない・空でも「不明なエラーが起きました」にし、空や「undefined」にしない | `ipc.ts` › `errorMessage` |

### 権限の注意（Permission notes） `ui.permission-notes`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ui.permission-notes` | 権限に関わる追加の引数の注意 | 表示 | — | 確認・起動・エージェントの画面で同じ見た目にする（DEC-20261129-confirm-agent-rule-changes）。使う所は開始ダイアログ・エージェント・アシスタント・操作の許可 |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 共有の判定にも CLI の名前が入っている**（DEC-20261212-feature-based-ui で直した。`features.resume` で決める）。`stopNeedsConfirm` は `adapter === "claude_code"` で再開できるかを決める（06-session.md 点検メモ 6 と同じ形）。
- [x] **2. 失敗のトーストの出し方を1つにまとめる部品がない**（DEC-20261212-toast-failed-actions で直した。`notify.ts` の `toastError`・`notifyOnFail` にそろえた。`ui.notify`）。各画面が `toast("error", errorMessage(e))` を書くので、書き忘れ（`.catch(() => {})`・catch なし・`e.message`）がいくつかある（06・07・03・04・08・09 の点検メモ）。
