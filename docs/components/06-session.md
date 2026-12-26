# セッションペイン（Session pane） `pane`

セッションペインは、会話・CLIへの入力・観測された状態をつなぐ場所です。返答の本文と、承認待ちやcontextなどの構造化された表示を分けて読んでください。

## 画面から読む

![セッションペインの参考画面：領域と操作を確認する](../screenshots/2026-12-20-workspace.jpg)

1. チャットと端末は同じrunへの異なる表示です。切り替えだけでは起動し直しません。
2. 発言の分岐やCLIの引き継ぎは、元の会話・作業ファイルの扱いまで確認します。
3. 活動状態・承認の根拠と、右パネルの変更の対象が一致しているか確認します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。ペインの枠・分割・閉じる操作は [05-workspace.md](05-workspace.md) に、⌘F の検索・コメント・変更レビューのペインは [07-viewers.md](07-viewers.md) に書きます。

| 項目 | 内容 |
| --- | --- |
| ルート | `{ screen: "session", id: runId }`（ワークスペースのペインに入る）。ペインの中身は `{ kind: "run" }` |
| コード | `src/features/sessions/RunPane.tsx` › `RunPane`（ペイン）・`RunSide`（右パネル）・`InfoPanel`（詳細）。従っているものは `RunGuidance.tsx`。チャットは `ChatView.tsx`、承認は `ApprovalCard.tsx`、Git は `GitBar.tsx`、変更は `ChangesPanel.tsx` |
| 入口 | ホーム・作業一覧・タスク詳細・コマンドパレットからセッションを開く。新しい作業・開始ダイアログで起動する |
| データ | `session_list` の行（`run`）・`attention`（対応待ち）・`conversation_read`（2秒ごと、終了後は5秒ごと）・`approval_pending`（0.7秒ごと、待ちがある間だけ）・`settings_get`・`useNow`（いまの動き） |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S03。DEC-20261126-chat-view・DEC-20261127-less-screen-duplication・DEC-20261128-chat-slash-commands・DEC-20261128-chat-image-input・DEC-20261130-chat-approvals-questions・DEC-20261202-switch-model-and-mode・DEC-20261202-consistent-workspace-background・DEC-20261202-live-activity-in-overview・DEC-20261202-plan-approval-in-chat・DEC-20261204-markdown-comments・DEC-20261205-mention-subagents・DEC-20261205-right-panel-and-changes-pane・DEC-20261205-continue-in-new-session・DEC-20261206-activity-history-in-menu・DEC-20261210-show-subagents-and-background・DEC-20261210-context-size-breakdown・DEC-20261212-shell-beside-chat・DEC-20261212-model-picker-when-switchable・DEC-20261212-show-effective-instructions・DEC-20261212-same-context-value・DEC-20261226-work-sheet |

## 領域の並び

```text
セッションペイン
├ 見出し pane.head               … プロジェクトの色・★・セッション名・作業フォルダ・ブランチ・シェル・⋯・最大化・閉じる
│ ├ シェルの開き方 pane.head.shell-menu
│ ├ ⋯メニュー pane.menu
│ └ 従っているもの pane.guide     … 計画（今・残り）か今やること・知識・スキル・指示ファイルの件数
├ 本線で試している帯 pane.main-test … 本線で試しているとき（DEC-20261212-shell-beside-chat）
├ 承認待ちの帯 pane.wait-strip    … 端末表示のときだけ
├ エラーの帯 pane.error
├ 本体（どちらか）
│ ├ チャット pane.chat
│ │ ├ 会話 pane.chat.log         … 依頼・返答・思考・ツール・サブエージェント・スキル・コマンド
│ │ ├ いま動いているもの pane.chat.tray
│ │ ├ 決めていただくことの帯 pane.ask-bar … 任せた作業のまとめ役の会話だけ
│ │ ├ 承認カード pane.approval
│ │ └ 入力欄 pane.composer        … 稼働中は下の行に表示の切替・状態・経過・中断もまとめる（DEC-20261212-merge-status-into-input）
│ │   └ コンテキストの内訳 pane.ctx-pop
│ └ 端末 pane.term
├ 終了の帯 pane.ended             … プロセスが終わったとき
├ 任せた作業 pane.work            … 見出しより下に重ねる。決めていただくこと・進み具合・担当の会話（DEC-20261226-work-sheet）
└ 状態行 pane.status              … 端末表示・終わったセッション・会話ログがまだないとき（DEC-20261212-merge-status-into-input）

ペインから開くもの：強制終了の確認 pane.force・活動履歴 pane.activity・詳細 pane.details・コンテキストの分析 pane.ctx-analysis・新しいセッションで続ける pane.continue・開始ダイアログ（14-dialogs.md）

右パネル（ワークスペースの右端。フォーカス中のセッションに追従）
├ 対象 pane.side.target
├ 「変更｜ファイル」の切り替え（ファイルのツリーは 05-workspace.md の ws.side.files。DEC-20261221-workspace-files-tab）
├ タスクのアーカイブ pane.side.archive
├ 変更の一覧 pane.side.changes
└ Git の操作 pane.side.git
```

ペインの幅が 640px 以下のときは `compact` になり、状態行の CLI・経過を隠し、ctx をトークンだけにします（DEC-20261202-consistent-workspace-background）。

## 領域

### 見出し（Pane header） `pane.head`

どのセッションかを示す行です。ボタンはシェル・「⋯」・最大化・閉じるだけを並べます（DEC-20261127-less-screen-duplication・DEC-20261205-remove-cursor-button・DEC-20261212-shell-beside-chat）。

| 項目 | 内容 |
| --- | --- |
| コード | `RunPane.tsx` › `RunPane` の `.pane-head`。シェルは `mainTest.tsx` › `TerminalButton`（目印：`.term-button`）、右端は `workspace/PaneTools.tsx` › `PaneTools` |
| 部品 | `ui.Branch`・`tasks/FavoriteToggle` |
| データ | `run.sessionTitle`・`taskTitle`・`unitSlug`・`branch`・`branchRecorded`・`taskFavoriteAt` |
| 出る条件 | いつも |
| 状態 | ホバーで、セッション名（タスク名）・エージェント・プロジェクト/ブランチ・CLI・モデル・作業フォルダのパスを出す |
| 関連 | DEC-20261127-less-screen-duplication・DEC-20261202-consistent-workspace-background・DEC-20261205-remove-cursor-button・DEC-20261205-show-branch-and-folder・DEC-20261205-favorite-tasks・DEC-20261212-shell-beside-chat |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.head.color` | プロジェクトの色 | 表示 | — | |
| `pane.head.fav` | ★ | ボタン | 押す → お気に入りから外す | お気に入りのタスクのとき |
| `pane.head.title` | セッション名 | リンク | 押す → タスク詳細 | 名前がなければタスク名 |
| `pane.head.unit` | 作業フォルダの名前 | 表示 | ホバー → 「作業フォルダ: …」 | 作業フォルダがあるとき |
| `pane.head.branch` | ブランチ | 表示 | ホバー → 作成時から変わっていれば、作成時のブランチも | ブランチが分かるとき |
| `pane.head.shell` | シェル（`$`） | ボタン | 押す・⌥⌘T → 作業フォルダのシェルを右に開く。このタブに同じフォルダで動いているシェルがあれば、そこへ移る（`shell_find`） | |
| `pane.head.shell-menu` | 「シェルの開き方」▾ | メニュー | 押す → 本線の状態を読み直して開く。「作業フォルダのシェル」・「新しいシェル」（いつも新しく開く）。作業フォルダ（worktree）なら、持ち込んでいなければ「本線で試して開く」（確認 → 持ち込む → 本線のクローンでシェルを右に開く）、持ち込み中なら「本線のシェル」・「最新を持ち込んで開く」。複数リポジトリならリポジトリごと | 本線の項目は Git のリポジトリで本線が見つかるとき |
| `pane.head.more` | 「⋯」（ペインの操作） | ボタン | 押す → ⋯メニュー（`pane.menu`） | |
| `pane.head.zoom` | 最大化・元に戻す | ボタン | 押す・⇧⌘↩ → ペインを最大化／戻す | 複数のペインがあるか、最大化しているとき |
| `pane.head.close` | ペインを閉じる | ボタン | 押す・⌘W → ペインを閉じる。セッションは止めない | |

### 従っているもの（Guidance） `pane.guide`

見出しの2行目です。このセッションの AI が何に従っているかを示します（DEC-20261212-show-effective-instructions）。作業フォルダで起動したときは、タスクの計画（`config/plans/<タスクID>.md`。DEC-20261212-live-work-plan）の「今」と残りの件数を出します。計画と TASK.md は yoke の外でも書き換わるので、10秒ごとにも読み直します。

| 項目 | 内容 |
| --- | --- |
| コード | `RunGuidance.tsx` › `RunGuidance`・`GuidanceList`。文言は `guidance.ts` › `planLine`・`focusText`・`countsLabel` |
| 部品 | `ui.Modal`（wide）・`ui.KV`・`ui.Pill` |
| データ | `run_guidance`（10秒ごとと、entity `runs`・`knowledge`・`profiles` の通知で再取得） |
| 出る条件 | `run_guidance` が返ったとき（失敗したら出さない） |
| 状態 | 取れないもの（Codex のスキル・指示ファイル）は「—」で、0件と分ける |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.guide.plan` | 「今 …・残り n」 | ボタン | 押す → `pane.guide-list`。ホバー → 全文と計画のファイルのパス | 作業フォルダで起動したとき（DEC-20261212-live-work-plan）。Now が空で残りがあれば「次 …」、全部空なら「計画 まだ」、残りも空で済みがあれば「計画 すべて済み」、ファイルがなければ「計画 ファイルなし」 |
| `pane.guide.focus` | 「今やること」 | 表示 | ホバー → TASK.md のパスと全文 | 計画がないとき（作業フォルダの TASK.md を読む経路は残す）。空なら「未設定」、ファイルがなければ「TASK.md がありません」 |
| `pane.guide.managed` | 「まとめ役」／「工程n 担当の名前」＋状態 | ボタン | 押す → このペインに `pane.work` を重ねる。もう一度押す → 閉じる | 任せた作業のまとめ役か担当の会話のとき。同じ会話で続けるときは最新の工程を表示。会話一覧では担当した工程の範囲を表示（`features/executions/ExecutionPanel.tsx` › `ExecutionLink`、`execution_for_run`。DEC-20261226-task-orchestration・DEC-20261226-hand-off） |
| `pane.guide.open` | 「知識 n・スキル n・指示 n」 | ボタン | 押す → `pane.guide-list` | いつも。取れないものは「—」 |

### 従っているものの一覧（Guidance list） `pane.guide-list`

| 項目 | 内容 |
| --- | --- |
| コード | `RunGuidance.tsx` › `GuidanceList` |
| 部品 | `ui.Modal`（wide）・`ui.KV`・`ui.Pill` |
| データ | `run_guidance` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.guide-list.plan` | 「計画」（今・残り（n）・済み（n）とファイルのパス） | 表示 | — | 作業フォルダで起動したとき（DEC-20261212-live-work-plan）。中身は `task.plan` と同じ（`PlanList`） |
| `pane.guide-list.focus` | 「今やること」・「エージェント」 | 表示 | — | 「今やること」は計画がないときだけ。作業フォルダでなければ「作業フォルダで起動していません」。エージェントなしは「なし」 |
| `pane.guide-list.knowledge` | 「起動時に渡した知識」 | 表示 | — | 名前・層（共通・プロジェクト・タスク・エージェント）・渡し方（「いつも」「必要なとき」）。消えた項目は「（消えた項目）」 |
| `pane.guide-list.skills` | 「読み込んだスキル」 | 表示 | — | Claude Code のとき。ほかの CLI は「この CLI は知らせません」 |
| `pane.guide-list.instructions` | 「読まれた指示ファイル」 | 表示 | — | Claude Code のとき（hook で知らされたもの）。まだなければ「まだ知らされていません」 |

### ⋯メニュー（Pane menu） `pane.menu`

セッションの操作をまとめたメニューです。下半分（シェル以降）はどのペインでも共通で、[05-workspace.md](05-workspace.md) の `ws.pane-tools` に書きます。↑↓ で移り、Esc で閉じます。

| 項目 | 内容 |
| --- | --- |
| コード | `RunPane.tsx` › `menuExtra`、メニューは `PaneTools.tsx` › `PaneMenu`（目印：`.pane-menu`）。コピーは `workspace/copyItems.ts` |
| 部品 | `PaneMenu` |
| データ | `run`・`taskObjective` |
| 状態 | 項目の並びは、セッションの操作 → シェル・エディタ・ファイル・外部アプリ → コピー → 分割。右クリックでもコピーと「Finderで表示」を出す |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.menu.rename` | 「名前」 | メニュー項目 | 押す → セッションの名前のダイアログ（14-dialogs.md） | 右に今の名前 |
| `pane.menu.memory` | 「メモリに残す」 | メニュー項目 | 押す → アシスタントの入力欄に依頼を入れる（送信は人） | |
| `pane.menu.task` | 「タスク」 | メニュー項目 | 押す → タスク詳細 | |
| `pane.menu.task-split` | 「タスクを右に分割」 | メニュー項目 | 押す → タスク詳細を右のペインに開く | |
| `pane.menu.continue` | 「新しいセッションで続ける」 | メニュー項目 | 押す → `pane.continue` | |
| `pane.menu.switch-cli` | 「Codexで続ける」／「Claude Codeで続ける」 | メニュー項目 | 押す → 別のCLIを選んだ `pane.continue` | 元が Claude Code なら Codex、それ以外は Claude Code（DEC-20261212-handoff-between-clis） |
| `pane.menu.activity` | 「活動履歴」 | メニュー項目 | 押す → `pane.activity` | DEC-20261206-activity-history-in-menu |
| `pane.menu.details` | 「詳細」 | メニュー項目 | 押す → `pane.details` | DEC-20261205-right-panel-and-changes-pane |
| `pane.menu.paste` | 「頼むことを端末へ入力」 | メニュー項目 | 押す → 頼むことを端末に入れる（Enter は送らない） | 稼働中で、頼むことがあるとき |
| `pane.menu.copy-request` | 「頼むことをコピー」 | メニュー項目 | 押す → クリップボードへ | 頼むことがあるとき |
| `pane.menu.stop` | 「停止」 | メニュー項目（危険） | 押す → 確認のあと `session_stop`（graceful：中断→猶予→終了） | 稼働中のとき |
| `pane.menu.copy-path` | 「パスをコピー」 | メニュー項目 | 押す → 作業フォルダのパス | DEC-20261201-copy-path-branch-session |
| `pane.menu.copy-branch` | 「ブランチ名をコピー」 | メニュー項目 | 押す → ブランチ名 | ブランチが分かるとき |
| `pane.menu.copy-session` | 「セッションIDをコピー」 | メニュー項目 | 押す → CLI のセッション ID | 取れているとき |

### 承認待ちの帯（Approval strip） `pane.wait-strip`

端末表示のときに、承認・入力を待っていることを見出しの下に出します。チャット表示では承認カード（`pane.approval`）が代わりに出ます。

| 項目 | 内容 |
| --- | --- |
| コード | `RunPane.tsx` › `RunPane` の `.approval-compact` |
| データ | `attention` のうち `approval`・`input` |
| 出る条件 | 端末表示で、承認・入力の待ちがあるとき（1件ごとに1本） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.wait-strip.text` | 「承認待ち」「入力待ち」＋要約 | 表示 | ホバー → 全文・相対時刻・「通知由来（推定）」 | |
| `pane.wait-strip.term` | `>_` | ボタン | 押す → 端末にフォーカス | ホバー → 「端末で答える」（DEC-20261212-merge-status-into-input） |
| `pane.wait-strip.dismiss` | 消す（×） | ボタン | 押す → `attention_dismiss`。承認はされない。失敗はトースト（DEC-20261212-toast-failed-actions） | |

### エラーの帯（Error notice） `pane.error`

| 項目 | 内容 |
| --- | --- |
| コード | `RunPane.tsx` › `RunPane` の `.pane-notice` |
| データ | `attention` のうち `error`・`run_terminate_leftovers` |
| 出る条件 | エラーの対応待ちがあるとき（1件ごとに1本） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.error.text` | エラーの要約 | 表示 | ホバー → 全文 | |
| `pane.error.terminate` | 「残りを終了」 | ボタン（危険） | 押す → 確認のあと `run_terminate_leftovers`。終了を送った件数をトーストで出す | CLI の終了後に子プロセスが残ったとき（`process:leftover`・`process:orphan`） |
| `pane.error.dismiss` | 消す（×） | ボタン | 押す → `attention_dismiss`。失敗はトースト（DEC-20261212-toast-failed-actions） | |

### チャット（Chat） `pane.chat`

CLI の会話ログを、チャットの形で出します。CLI は裏の端末で動き続け、送った文は端末へ貼り付けて Enter を送ります（DEC-20261126-chat-view）。本文は信頼しない表示データとして扱います。Markdown は HTML として解釈せず、リンクは http(s) だけを外部のブラウザで開きます。

| 項目 | 内容 |
| --- | --- |
| コード | `ChatView.tsx` › `ChatView`（目印：`.chat`・`.chat-log`）。`ChatItem.tsx`・`ToolGroup.tsx`・`ToolCard.tsx`・`MessageImages.tsx`・`BookmarkMenu.tsx` |
| 部品 | `ui.Markdown`・`ui.CopyButton`・`ui.Spinner`・`ui.Modal`・`find/ChatFind`・`comments/*`・`AgentCard.tsx` |
| データ | `conversation_read`（`knownRev` で差分だけ）・`conversation_image`・`conversation_agents`・`bookmark_list`・`bookmark_add`・`bookmark_remove`（`bookmarks.ts`） |
| 出る条件 | 表示の切替が「チャット」のとき（Claude Code の既定） |
| 状態 | 最初の読み込みは「読み込み中」。失敗は赤い文。会話ログがまだないとき（最初の入力の前・フォルダの信頼の確認中など）は理由の文と端末を出す。0件は「会話なし」。古い部分を省いたら「-- 省略 --」。場所を推定した会話ログなら「推定した会話ログ」。最下部にいるときだけ自動でスクロールする |
| 関連 | DEC-20261126-chat-view・DEC-20261128-chat-image-input・DEC-20261201-chat-terminal-search・DEC-20261204-markdown-comments・DEC-20261205-collapsible-replies・DEC-20261210-show-subagents-and-background・DEC-20261210-context-size-breakdown・DEC-20261215-copy-reply・DEC-20261215-group-tool-calls・DEC-20261218-tool-card-headings・DEC-20261218-chat-bookmarks・DEC-20261223-collapse-long-requests・DEC-20261223-message-action-bar |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.chat.user` | 依頼（❯） | 表示 | — | 添付したファイルは名前の札で、画像は縮小で出す。長い依頼（折り返しを含めておよそ12行を超えるもの。圧縮のあとの引き継ぎ文・貼り付けた長文など）は、先頭の5行ほどだけ出して閉じておく（DEC-20261223-collapse-long-requests） |
| `pane.chat.user.fold` | 「▸ 全文を開く（n文字）」「▾ たたむ」 | 切替（開閉） | 押す → 依頼の全文を出す／先頭だけに戻す | 長い依頼だけ。既定は閉じる。開いている間は、見えている範囲の下端に留まる。⌘F・ブックマークで移ると開く（DEC-20261223-collapse-long-requests） |
| `pane.chat.user.grow` | 増えた量（+n） | バッジ | ホバー → 次の依頼までに増えたコンテキストの量 | 量で色が変わる（DEC-20261210-context-size-breakdown） |
| `pane.chat.user.image` | 添付した画像 | ボタン | 押す → 拡大のダイアログ | 表示できない画像は「画像」の札 |
| `pane.chat.user.copy` | 「依頼をコピー」 | ボタン | 押す → 依頼の全文（たたんだ続き・添付したファイルのパスも）をクリップボードへ。1.5秒「✓」 | `pane.chat.actions` の中。画像だけの依頼には出さない（DEC-20261223-message-action-bar） |
| `pane.chat.reply` | 返答 | 表示 | 見出しの ▾/▸ → その節をたたむ。ファイルの参照を押す → 開く（⌥はエディタ、⌘は新しいタブでファイル表示）。文字を選ぶ → コメント | コメントは稼働中だけ付けられる（DEC-20261204-markdown-comments）。⌘クリックは表示中のファイルも別のタブに開く（DEC-20261212-cmd-click-new-tab） |
| `pane.chat.actions` | 発言の操作（コピー・ここから分岐・ブックマーク） | 表示 | — | ユーザーの発言・返答の右上に、横並びの1つの枠で浮かせる。ホバー・キーでのフォーカスで出す（タッチでは常時）。発言と発言のすき間に置き、本文の幅を取らない（DEC-20261223-message-action-bar） |
| `pane.chat.reply.copy` | 「返答をコピー」 | ボタン | 押す → 返答の原文（Markdown）をクリップボードへ。1.5秒「✓」 | `pane.chat.actions` の中。アシスタント専用画面・サブエージェントの会話でも出す（DEC-20261215-copy-reply） |
| `pane.chat.bookmark` | 「ブックマーク」「ブックマークを外す」（栞のアイコン） | 切替 | 押す → その発言に印を付ける／外す。付いた発言は左端に線（返答は文字に触れないよう余白の側） | `pane.chat.actions` の中（右端）。印が付いていれば、栞だけを常に出す。会話ログが読めるときだけ（DEC-20261218-chat-bookmarks・DEC-20261223-message-action-bar） |
| `pane.chat.bookmarks` | この会話のブックマーク（右上の栞と件数） | メニュー | 押す → 印を付けた発言の一覧（自分・AI・抜粋・時刻）。項目を押す → その発言へ移る（トレイ・検索と同じ移り方）。読み込んだ範囲の外なら「この発言は、読み込んだ範囲（直近の会話）の外にあります」 | 印が1件以上あるとき。Esc・外を押す → 閉じる（DEC-20261218-chat-bookmarks） |
| `pane.chat.fork` | 「ここから分岐」 | ボタン | 押す → 選んだ発言までを引き継ぐ分岐画面 | `pane.chat.actions` の中。終了済みでも使える。サブエージェントの会話・アシスタント専用画面には出さない（DEC-20261212-branch-from-message） |
| `pane.chat.thinking` | 「思考」 | 切替（開閉） | 押す → 中身を開く | |
| `pane.chat.sys` | 「-- … --」 | 表示 | — | CLI のシステムの行 |
| `pane.chat.cmd` | 「コマンド」「スキル」の行 | 表示 | スキル名を押す → ライブラリのスキル | スラッシュコマンド・スキルを呼んだ行 |
| `pane.chat.tool` | ツールの札 | 切替（開閉） | 見出しを押す → 入力・差分・出力を開く。Bash の見出しにホバー → 元のコマンド | 印は ✓ 完了・✗ エラー・… 実行中・! 承認待ち。小さな編集と TODO は最初から開く。Bash の見出しは呼出に添えた目的の1行、なければ先頭の `cd …;` を省いたコマンド（DEC-20261215-group-tool-calls）。ほかのツールは入力から作る「何をしたか」の文（例「README.md を読む（10–50行）」「「Usage」を docs で探す」。DEC-20261218-tool-card-headings） |
| `pane.chat.toolgroup` | ツールのまとまり（目的の見出し＋「Bash 4・Read 1」） | 切替（開閉） | 押す → 中のツールの札・思考を並べて出す／たたむ | 見出しは中の Bash の目的を重ねずに「 · 」でつなぎ、なければ先頭の札の見出し。ツール名と件数は後ろに薄く（DEC-20261218-tool-card-headings）。続けて呼んだツールが2件以上のとき（間の思考も入れる。サブエージェント・スキルの札は入れない）。実行中・承認待ちのツールがある間と、いま動いている最後のまとまりは開く。押して開閉したらその後は自動で変えない。エラーは ✗n、差分は +n −n の合計。⌘F・トレイで中の項目に移ると開く（DEC-20261215-group-tool-calls） |
| `pane.chat.tool.stat` | +n −n | 表示 | — | 差分があるとき |
| `pane.chat.tool.heavy` | ≈n | バッジ | ホバー → 結果がそのまま会話に入った量 | 結果が大きいとき |
| `pane.chat.tool.bg` | 「バックグラウンドで実行中」「…で完了」「…で失敗」「…で停止」 | バッジ | — | バックグラウンドで動かしたコマンド（DEC-20261212-background-work-wording） |
| `pane.chat.tool.copy` | 「コマンドをコピー」「入力をコピー」「出力をコピー」 | ボタン | 押す → クリップボードへ | 枠にホバー・フォーカスしたとき（DEC-20261205-copy-chat-code） |
| `pane.chat.agent` | サブエージェントの札 | 切替（開閉） | 押す → 依頼・結果を開く | 種類・バックグラウンドなら状態つきの印（「バックグラウンドで実行中」など。DEC-20261212-background-work-wording）・モデル・ツールの回数・ctx・経過 |
| `pane.chat.agent.log` | 「サブエージェントの会話を見る」 | ボタン | 押す → その会話を中に出す（`conversation_agent_read`） | 会話ログがなければ説明の文 |
| `pane.chat.skill` | スキルの札 | 表示 | スキル名を押す → ライブラリのスキル | |
| `pane.chat.tray` | いま動いているもの | 表示 | 行を押す → 会話のその呼出へスクロール | 作業中・サブエージェント・バックグラウンドの作業があるとき。応答が終わってもバックグラウンドで動いていれば「応答は完了・バックグラウンドでn件実行中」。行ごとの印は付けない（DEC-20261212-background-work-wording） |
| `pane.chat.jump` | 「↓ 最新へ」 | ボタン | 押す → 最下部へ | 最下部にいないとき |
| `pane.chat.drop` | 「添付」 | 表示 | ファイルを落とす → 入力欄の添付へ | 稼働中にファイルを持ってきたとき |
| `pane.chat.file-choose` | 「… の候補（n件）」 | ダイアログ | 候補を押す → 開く | ファイルの参照に候補が複数あるとき（`sessions/chat/fileLink.tsx` › `useFileLink`。作業フォルダにない参照はリンクにしない。DEC-20261127-open-chat-file-refs・DEC-20261128-link-only-existing-files・DEC-20261129-file-viewers） |

### 決めていただくことの帯（Decision strip） `pane.ask-bar`

任せた作業（DEC-20261226-hand-off）で決めてほしいことがあるときに、まとめ役の会話の入力欄の上に出します。ここでは答えず、決める画面（`pane.work`）を重ねて出します。

| 項目 | 内容 |
| --- | --- |
| コード | `src/features/executions/ExecutionPanel.tsx` › `WorkAskBar`。置いているのは `ChatView.tsx` |
| データ | `executions_active` のうち、このセッションがまとめ役のもの |
| 出る条件 | チャット表示で、進め方・質問・工程の承認・できあがりの返事を待っているか、止まっているとき。会話がまだ読めないときも出す。CLI の承認カードがあれば、そちらを先に出す。担当・まとめ役が止まっただけのときは出さない |
| 関連 | DEC-20261226-hand-off |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.ask-bar.text` | 「決めていただくこと」＋問い | 表示 | ホバー → 問いの全文 | |
| `pane.ask-bar.open` | 「見て決める」 | ボタン | 押す → このペインに `pane.work` を重ねる。重ねて見ている会話の中なら、進み具合へ戻る | |

### 任せた作業（Handed-off work） `pane.work`

任せた作業の「決めていただくこと」と「進み具合」を、会話のペインに重ねて出します（DEC-20261226-work-sheet）。覆うのは見出しより下だけで、後ろの会話は動き続けます。ほかのペイン・タブ・ショートカットは使えます。中身は 04-task.md の `task.ask`・`task.managed` と同じ部品です。

| 項目 | 内容 |
| --- | --- |
| コード | `src/features/executions/WorkSheet.tsx` › `WorkSheet`・`PaneSheet`・`Talk`。置いているのは `RunPane.tsx`。開く・閉じるは `src/features/executions/sheet.ts` › `openWork`・`showSheet`・`closeSheet`。見た目は `executions.css` の `.pane-sheet` |
| 部品 | `ui.Button`・`ui.Loading`・`ui.ErrorBox`・`ui.Empty`・`ChatView` |
| データ | `task.ask`・`task.managed` と同じ。会話は `session_list`・`attention_list`・`conversation_read` |
| 出る条件 | 見出しの `pane.guide.managed`・`pane.ask-bar`・ホームの「見て決める」「様子を見る」・サイドメニュー・対応待ちからの移動・通知で開いたとき |
| 状態 | ペインごとに持ち、タブを移っても残る。ペインを閉じると消える（保存しない）。狭いペイン（640px 以下）では余白なしで覆う |
| 関連 | DEC-20261226-work-sheet・DEC-20261226-hand-off |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.work.title` | タスク名／見ている会話の「まとめ役」「工程n 担当の名前」 | 表示 | — | |
| `pane.work.task` | 「タスクを開く」 | ボタン（控えめ） | 押す → タスク詳細 | 進み具合のとき |
| `pane.work.close` | × | ボタン | 押す・外側を押す・Esc → 閉じて、会話の入力欄へ戻る | 入力中の Esc は入力欄から抜けるだけ。ダイアログやメニューが開いていれば、そちらを先に閉じる |
| `pane.work.asking` | 「後ろの会話が、承認か入力を待っています」・「会話に戻る」 | 帯・ボタン | 押す → 閉じる | 後ろの会話が承認か入力を待っているとき |
| `pane.work.talk` | まとめ役・担当の会話 | 表示 | 読む・承認や質問に答える・続きを頼む | 工程の「会話」などを押したとき。このペインの会話を選んだときは、重ねたものを閉じる。終わった会話は「終了」などの状態を下に出す |
| `pane.work.talk.back` | 「← 進み具合」 | ボタン（控えめ） | 押す・Esc → 進み具合へ戻る。見ていた所は残る | 会話のとき |
| `pane.work.talk.pane` | 「ペインで開く」 | ボタン（控えめ） | 押す → その会話をペインで開く | 会話のとき。端末・変更を見るときに使う |
| `pane.work.talk.terminal` | 「端末をペインで開く」 | ボタン | 押す → 端末表示にして、ペインで開く | 会話ログがまだないとき（端末は1か所にしか出せない） |
| `pane.work.talk.beside` | 「この会話は隣のペインにも出ています。続きは、そちらの入力欄から頼めます」 | 表示 | — | 同じ会話が、見えているペインにもあるとき。重ねた側には入力欄を出さない |

### 承認カード（Approval card） `pane.approval`

承認・質問・計画の確認に、端末へ切り替えずに答えるカードです。入力欄の上に出ます。端末の承認画面も同時に出ていて、先に答えた方が使われます（DEC-20261130-chat-approvals-questions・DEC-20261202-plan-approval-in-chat）。出た直後の 0.6 秒は押せません（前の確認の続きのクリックが当たらないように）。

| 項目 | 内容 |
| --- | --- |
| コード | `ApprovalCard.tsx` › `ApprovalCard`（目印：`.approval-card`）。読めないときの帯は `ChatView.tsx` の `.chat-approval` |
| 部品 | `ui.Button`・`ui.Markdown`・`ui.Spinner`・`comments/Comments.tsx` › `CommentChips` |
| データ | `approval_pending`・`approval_answer` |
| 出る条件 | チャット表示で、答えを待つ確認があるとき。先頭の1件だけを出す |
| 状態 | 答えを送っている間は「CLIへ渡しています」。`approval_pending` を読めないときは、要約と端末のボタン（`>_`）だけの帯（`pane.approval.fallback`） |
| 関連 | DEC-20261130-chat-approvals-questions・DEC-20261202-plan-approval-in-chat・DEC-20261204-markdown-comments |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.approval.kind` | 「承認待ち」「質問」「計画の確認」 | 表示 | — | 承認ならツール名とパスも |
| `pane.approval.more` | 「ほかn件」 | 表示 | — | 2件以上待っているとき |
| `pane.approval.raw` | 「原文」／「整えて表示」 | ボタン | 押す → 計画の表示を切り替える | 計画のとき。整えると見えない部分があれば最初から原文 |
| `pane.approval.body` | 中身 | 表示 | 計画の文字を選ぶ → コメント | 計画・コマンド・差分・項目・質問 |
| `pane.approval.option` | 質問の選択肢 | 切替（ラジオ・チェック） | 選ぶ → 答えに入れる | 「複数選択可」のときはチェック |
| `pane.approval.other` | 「その他（自由入力）」 | 入力欄 | 書く → 自由な答え | 質問ごとに1つ |
| `pane.approval.allow` | 「許可」 | ボタン（主） | 押す → この1回だけ許可 | ツールの承認のとき |
| `pane.approval.deny` | 「拒否」 | ボタン | 押す → 伝える欄を開く | ツールの承認のとき |
| `pane.approval.plan-auto` | 「承認して編集を自動で許可」 | ボタン（主） | 押す → 計画を承認し、編集を確認なしで進める | 計画のとき |
| `pane.approval.plan-ask` | 「承認して毎回確認」 | ボタン | 押す → 計画を承認し、編集のたびに確認する | 計画のとき |
| `pane.approval.plan-fix` | 「直してもらう」 | ボタン | 押す → 伝える欄を開く | 計画のとき。計画にコメントを付けても開く |
| `pane.approval.answer` | 「答える」 | ボタン（主） | 押す → 選んだ答えを送る | 質問のとき。全部に答えるまで押せない |
| `pane.approval.reason` | 伝える欄 | 入力欄 | 書く → 拒否・直す理由 | 拒否・直してもらうを押したとき。空なら止めて待つ |
| `pane.approval.send-deny` | 「拒否して止める」／「拒否して伝える」 | ボタン（危険） | 押す → 拒否を送る | 伝える欄に書いたかで文言が変わる |
| `pane.approval.send-fix` | 「止める」／「伝えて計画を続ける」 | ボタン | 押す → 計画を拒否し、伝えることがあれば渡す | 計画のとき |
| `pane.approval.back` | 「戻る」 | ボタン | 押す → 伝える欄を閉じる | |
| `pane.approval.term` | `>_` | ボタン | 押す → 端末表示に切り替える（「今後も許可」などはこちら） | CLI の画面でしか答えられないときは目立つ色。ホバー → 「端末で答える」（DEC-20261212-merge-status-into-input） |
| `pane.approval.fallback` | 「承認待ち」「入力待ち」の帯 | 表示 | `>_` を押す → 端末表示 | `approval_pending` を読めないとき |

### 入力欄（Composer） `pane.composer`

CLI へ送る文を書く欄です。Enter で送信、⇧Enter で改行します。IME の変換中は送りません。送った文は端末へ貼り付けて Enter を送ります。書きかけの文と添付は、表示の切替やペインの移動では消えません（アプリの実行中だけ保持）。

| 項目 | 内容 |
| --- | --- |
| コード | `Composer.tsx` › `Composer`（目印：`.composer`）。モデル・権限モードは `SessionControls.tsx`、円は `context/CtxMeter.tsx`、↑↓ の履歴は `promptHistory.ts` |
| 部品 | `ui.ComposerAddButton`・`ui.SendButton`・`ui.StopButton`・`ui.Spinner`・`comments/Comments.tsx` › `CommentChips` |
| データ | `session_send_prompt`・`session_attachment_*`・`session_slash_commands`・`session_subagents`・`prompt_suggestion_get`・`session_mode_get`・`session_mode_set` |
| 出る条件 | 稼働中のとき。終わったセッションでは出さず、円だけを右下に残す |
| 状態 | 承認・入力の待ちの間は送れない（送ろうとすると「承認待ち・入力待ちに答えてから送ってください」。書いた文は残る）。コメントとコマンドは一緒に送れない。端末に画面を開くコマンド（/help・/model など）を送ったら端末表示に切り替える。セッションのペインでは、状態行の切替・状態・経過・中断を下の行へまとめ、状態行は出さない（`RunPane` が `ChatBar` を渡す。アシスタントは渡さない。DEC-20261212-merge-status-into-input） |
| 関連 | DEC-20261128-chat-slash-commands・DEC-20261128-chat-image-input・DEC-20261202-switch-model-and-mode・DEC-20261204-markdown-comments・DEC-20261205-mention-subagents・DEC-20261205-chat-file-attachments・DEC-20261210-context-size-breakdown・DEC-20261212-merge-status-into-input・DEC-20261224-input-history |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.composer.text` | 「メッセージ」 | 入力欄 | Enter → 送信。⇧Enter → 改行。空の欄か文の先頭で ↑ → 前に送った指示を入れる（続けて ↑↓ でたどり、最後は書きかけに戻る。DEC-20261224-input-history）。画像・ファイルを貼り付け → 添付 | 次の指示の候補があれば薄い字で出す |
| `pane.composer.slash` | スラッシュコマンドの候補 | 一覧 | 先頭に / を打つ → 候補。↑↓ で選び、Tab で補完、Enter で補完（引数がなければ送信）、Esc で閉じる | 「端末」の札は、端末に画面を開くもの |
| `pane.composer.mention` | サブエージェントの候補 | 一覧 | @ を打つ → 候補。Tab・Enter → `@agent-<名前>` を入れる（送らない） | `run.features.subagentMentions` が true のとき（今は Claude Code。DEC-20261205-mention-subagents・DEC-20261212-feature-based-ui） |
| `pane.composer.atts` | 添えるもの | 表示 | — | 画面の文脈（アシスタント）・コメント・添付があるとき |
| `pane.composer.att` | 添付の札 | 表示 | × を押す → 外す | ホバー → 名前と大きさ |
| `pane.composer.view` | 吹き出し・`>_` のアイコン | 切替 | 押す・⌃` → 表示を切り替える | セッションのペイン（DEC-20261212-merge-status-into-input）。状態行の `pane.status.view` と同じ |
| `pane.composer.state` | 状態の点・状態 | 表示 | ホバー → 状態・取得元・理由・更新時刻 | セッションのペイン。待ちがあればアンバーの点だけ（すぐ上に承認カードか「承認待ち」の帯が出る。文字はホバー・読み上げ。DEC-20261223-group-sidebar-sessions）。プロセスの状態も `pane.status.proc` と同じ条件で並べる。幅 440px 以下では点だけ（DEC-20261212-merge-status-into-input） |
| `pane.composer.elapsed` | 経過 | 表示 | — | セッションのペイン。幅 560px 以下では隠す（DEC-20261212-merge-status-into-input） |
| `pane.composer.add` | 「＋」 | ボタン | 押す → 添付を選ぶ | `run.features.fileAttachments` が true なら画像とファイル（今は Claude Code）、ほかは画像だけ（DEC-20261212-feature-based-ui）。1回の上限あり |
| `pane.composer.suggest` | 「Tabで候補を入力」 | 表示 | Tab → 候補を入力欄に入れる（送らない） | 候補があるとき。材料は直近6件・各1200文字以内、長い発言は冒頭と末尾を残す（DEC-20261212-suggestion-long-replies） |
| `pane.composer.model` | モデル | 選択／表示 | 選ぶ → `/model <別名>` を送る | モデルを切り替えられるセッション（`session_mode_get` の `modelSwitch`。今は Claude Code だけ）で選択を出す。切り替えられないセッション（Codex など）はモデル名を文字で出す（DEC-20261212-merge-status-into-input。状態行をまとめたため）。読み込み中・取得の失敗では出さない（DEC-20261212-model-picker-when-switchable）。応答中・承認待ちの間は押せない。モデルが分かるまで出さない（DEC-20261223-hide-unknown-input-values） |
| `pane.composer.effort` | effort | 選択 | 選ぶ → `/effort <値>`（low・medium・high・xhigh・max）を送る | `pane.composer.model` と同じ条件（モデルを切り替えられるセッション）。表示はこの画面で送った値、なければ起動時の `--effort`、どちらもなければ「effort 既定」（端末で変えた値は出さない。DEC-20261223-hide-unknown-input-values）。応答中・承認待ちの間は押せない（DEC-20261218-reasoning-effort） |
| `pane.composer.mode` | 権限モード | 選択 | 選ぶ → Shift+Tab を送って、着いたことを確かめながら切り替える | 切り替えられる CLI のときだけ出す（DEC-20261202-switch-model-and-mode）。今のモードが分かるまで出さない（DEC-20261223-hide-unknown-input-values） |
| `pane.composer.ctx` | コンテキストの円 | ボタン | 押す → `pane.ctx-pop` | ホバー → 今の量。まだ測れていなければその旨。色は目安で変わる |
| `pane.composer.send` | 送信 | ボタン | 押す・Enter → 送る | 待ちの間・空のときは押せない。送っている間は「送信中」。応答中・待ちの間に入力が空なら `pane.composer.stop` に替わる |
| `pane.composer.stop` | 中断（丸に■） | ボタン | 押す → Ctrl-C を送る（CLI 本来の中断） | セッションのペインで、応答中・承認待ち・入力待ちで入力が空のとき。文字を入れると送信に戻る（DEC-20261212-merge-status-into-input） |
| `pane.composer.force` | 「強制終了」 | ボタン（危険） | 押す → `pane.force` | セッションのペインで、止めている途中（stopping）のとき（DEC-20261212-merge-status-into-input） |

### コンテキストの内訳（Context popover） `pane.ctx-pop`

入力欄の円を押すと開く内訳です。今の量は status line（Claude Code）か会話ログ（Codex）の実測で、累積のトークンではありません（DEC-20261210-context-size-breakdown）。今の中身の帯と、応答ごとの推移のホバーは会話ログの分析です（DEC-20261212-context-trend-analysis）。

| 項目 | 内容 |
| --- | --- |
| コード | `context/CtxMeter.tsx` › `CtxPopover`（目印：`.ctx-pop`） |
| データ | `run.context`・会話ログの `ctxPoints`・`context_analysis`（開いたときと応答が増えたとき）・`run.ctxFirstTokens`・`ctxPeakTokens`・`ctxCompactions`・`ctxEstimate`・`argvPublic`（自動で圧縮する量・再開か）・`contextWarnTokens` |
| 状態 | 外を押すか Esc で閉じる |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.ctx-pop.now` | 今の量／窓・割合 | 表示 | — | |
| `pane.ctx-pop.breakdown` | 「今の中身（概算）」の帯と凡例 | 表示 | ホバー → 種類の数え方 | 会話ログを分析できたとき。凡例は多い4つ。DEC-20261212-context-trend-analysis |
| `pane.ctx-pop.spark` | 応答ごとの推移 | グラフ | ホバー → その応答の時刻・量・増え方・依頼・その前に入ったもの（上位3つ、概算）を下の `pane.ctx-pop.step` に出す | 縦の目盛り。点線は圧縮、横線は目安（最大の1.6倍以内のとき）。再開ではこの起動の始まりに縦線 |
| `pane.ctx-pop.step` | 応答の内訳 | 表示 | — | ホバーしていなければ最後の応答。DEC-20261212-context-trend-analysis |
| `pane.ctx-pop.table` | 「起動時」（再開なら「再開時」）「会話の始まり」「起動時に読む指示」「最大」「圧縮」「自動で圧縮する量」「目安（設定）」 | 表示 | — | 取れたものだけ。目安には「あと〜」を添える。会話の始まりは再開のとき、起動時に読む指示は再開でないとき。圧縮はフックと会話ログの多いほう。自動で圧縮する量は Claude Code のとき |
| `pane.ctx-pop.usage` | 「このセッションの合計（上の量とは別）」：トークン・推定費用 | 表示 | ホバー → 取れない理由・「CLI報告の推定費用。確定請求ではありません」 | セッションのペインのとき（状態行の tok・推定を移した。DEC-20261212-merge-status-into-input）。取れないときは「—」 |
| `pane.ctx-pop.subs` | サブエージェントの量 | 表示 | — | サブエージェントがあるとき（上の量には足さない） |
| `pane.ctx-pop.analysis` | 「分析」 | ボタン | 押す → `pane.ctx-analysis` | DEC-20261212-context-trend-analysis |
| `pane.ctx-pop.continue` | 「新しいセッションで続ける」 | ボタン | 押す → `pane.continue` | 目安を超えたら主ボタンの色 |

### 端末（Terminal） `pane.term`

| 項目 | 内容 |
| --- | --- |
| コード | `terminal/TerminalView.tsx` › `TerminalView`（xterm.js）。登録は `terminal/registry` |
| 出る条件 | 表示の切替が「端末」のとき。チャットで会話ログがまだないときも |
| 状態 | つなげないときは「出力なし：…」。フォーカス中の Ctrl-C などは CLI へ渡す |

### 終了の帯（Ended bar） `pane.ended`

| 項目 | 内容 |
| --- | --- |
| コード | `RunPane.tsx` › `RunPane` の `.ended-bar` |
| 出る条件 | プロセスが終わったとき（exited・failed・lost） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.ended.text` | 「終了（コード n）」／「切断（アプリの再起動前）」 | 表示 | — | lost のときは切断の文 |
| `pane.ended.resume` | ▶ | ボタン（主） | 押す → 開始ダイアログ（同じ会話・同じ作業フォルダ）。ホバー → 「再開」（DEC-20261212-merge-status-into-input） | `run.features.resume` が true のとき（能力 resume が false でなく、CLI のセッション ID がある。DEC-20261212-feature-based-ui） |
| `pane.ended.new` | ＋ | ボタン | 押す → 開始ダイアログ（新しい会話）。ホバー → 「新規」（DEC-20261212-merge-status-into-input） | |

### 状態行（Status line） `pane.status`

ペインの下端の行です。今の状態と消費が一目で分かるようにします。チャット表示で入力欄が出ているときは出さず、中身を入力欄の下の行（`pane.composer`）と内訳（`pane.ctx-pop.usage`）へまとめます（DEC-20261212-merge-status-into-input）。

| 項目 | 内容 |
| --- | --- |
| コード | `RunPane.tsx` › `RunPane` の `.statusbar`、ctx のホバーは `ctxTitle` |
| 部品 | `ui.StatusDot`・`ui.Button` |
| データ | `run.processState`・`activityState`・`activitySource`・`context`・`usage`・`cliCost`・`startedAt`・`endedAt`・`session_stop`。ctx は入力欄の円と同じ値（`effectiveGauge`：status line の値、なければチャット表示が知らせた会話ログの量。DEC-20261212-same-context-value） |
| 出る条件 | 端末表示のとき、終わったセッション、チャット表示で会話ログがまだない（端末を出している）とき |
| 状態 | `compact` のときは CLI・経過を隠し、「推定」の字を省く |
| 関連 | DEC-20261126-chat-view・DEC-20261202-consistent-workspace-background・DEC-20261205-context-estimate-and-measure・DEC-20261205-context-gauge-warning・DEC-20261205-continue-in-new-session・DEC-20261212-merge-status-into-input |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.status.view` | 吹き出し・`>_` のアイコン | 切替 | 押す・⌃` → 表示を切り替える | ホバー → 「チャット表示」「端末表示」（DEC-20261212-merge-status-into-input） |
| `pane.status.state` | 状態の点・状態 | 表示 | ホバー → 取得元・理由・更新時刻 | 待ちがあれば「承認待ち」（アンバー） |
| `pane.status.proc` | プロセスの状態 | 表示 | — | 稼働中以外で、状態と違う文のとき。シグナルで終わったらその名前 |
| `pane.status.cli` | CLI・モデル | 表示 | — | `compact` では隠す |
| `pane.status.ctx` | 「ctx …」 | 表示／ボタン | ホバー → 今の量・起動時・最大・圧縮・目安。目安を超えたら押せる → `pane.continue` | 取れないときは「—」。Codex は、チャット表示で会話ログを一度読むまで「—」（DEC-20261212-same-context-value） |
| `pane.status.tok` | 「tok …」 | 表示 | ホバー → 取れない理由（取れれば OpenTelemetry の実測） | 取れないときは「—」、一部だけなら「一部」 |
| `pane.status.cost` | 「推定」＋金額（$） | 表示 | ホバー → 「CLI報告の推定費用。確定請求ではありません」 | 取れないときは「—」 |
| `pane.status.elapsed` | 経過 | 表示 | — | `compact` では隠す |
| `pane.status.interrupt` | ■ | ボタン | 押す → Ctrl-C を送る（CLI 本来の中断） | 稼働中のとき。ホバー → 「中断（Ctrl-Cを送る）」（DEC-20261212-merge-status-into-input） |
| `pane.status.force` | 「強制終了」 | ボタン（危険） | 押す → `pane.force` | 止めている途中（stopping）のとき |

### 強制終了の確認（Force quit） `pane.force`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.force` | 「強制終了しますか？」 | ダイアログ | 「強制終了」→ `session_stop`（force）。「キャンセル」→ 閉じる | 本文「CLIは保存処理を行えません。」 |

### 活動履歴（Activity） `pane.activity`

依頼ごとに、ツールの呼び出し・承認を待った時間・所要時間・応答の1行目を時刻順に並べます。新しい依頼が上です（DEC-20261126-activity-history-per-request・DEC-20261206-activity-history-in-menu）。

| 項目 | 内容 |
| --- | --- |
| コード | `ActivityPanel.tsx` › `ActivityPanel`・`AgentTree`・`ActivityTimeline`・`TurnCard`・`StepRow` |
| 部品 | `ui.Modal`（wide） |
| データ | `run_activity`・`conversation_agents` |
| 状態 | 会話ログがなければその理由。0件は「なし」。多いときは「ほか n」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.activity.agents` | 「サブエージェント・バックグラウンドの作業」 | 表示 | — | あるとき。種類・モデル・ツールの回数・ctx・所要時間 |
| `pane.activity.turn` | 「依頼n」 | 切替（開閉） | 押す → 中のステップを開く | 本文がなければ「（本文なし）」 |
| `pane.activity.step` | ステップの行 | 表示 | — | ツール・対象・失敗/拒否・承認を待った時間・所要時間・変更行数 |
| `pane.activity.reply` | 「応答: …」 | 表示 | ホバー → 最後の応答の1行目であること | |

### 詳細（Details） `pane.details`

起動の詳細と連携の状態です。docs/20 §2 の言葉（cwd・PID・hooks など）は、ここでだけ出します。

| 項目 | 内容 |
| --- | --- |
| コード | `RunPane.tsx` › `InfoPanel`、文脈は `context/RunContext.tsx` › `RunContext` |
| 部品 | `ui.Modal`（wide）・`ui.KV`・`ui.Pill`・`ui.Hint` |
| データ | `run`・`integration_diagnose`・`run_context` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.details.launch` | cwd・「引数」・PID・native session・「比較基準」・「開始」・「終了」 | 表示 | — | native session が取れなければ「未取得」 |
| `pane.details.integration` | 「連携」：hooks・status line・OTel | バッジ | — | 使っていればティール |
| `pane.details.diagnose` | 受け取った数・ヒント | 表示 | — | `integration_diagnose` が返したとき |
| `pane.details.tokens` | 「トークン」：入力・キャッシュ読取・キャッシュ書込・出力・入力全体・合計 | 表示 | — | 取れたとき。導出した値は「（導出）」 |
| `pane.details.cost` | 「推定費用」 | 表示 | ホバー → status line の値で、OpenTelemetry とは合算しない | status line の費用があるとき |
| `pane.details.context` | 「文脈」：起動時（再開時）・最大・今・圧縮、読まれた指示ファイル、大きかったツールの出力 | 表示 | — | DEC-20261205-context-review |

### コンテキストの分析（Context analysis） `pane.ctx-analysis`

会話ログから、コンテキストがどう増えたかを見る画面です（DEC-20261212-context-trend-analysis）。量は応答ごとの実測、何が入ったかは文字数からの概算です。

| 項目 | 内容 |
| --- | --- |
| コード | `RunPane.tsx`（`ctxOpen`）、`context/RunContext.tsx` › `RunContext`（`analysis`）、`context/ContextAnalysis.tsx` › `AnalysisDetail`・`BreakdownBar`・`StepChart` |
| 部品 | `ui.Modal`（wide）・`ui.KV`・`ui.Hint` |
| データ | `run_context`・`context_analysis`・`contextWarnTokens` |
| 状態 | 会話ログを読めない・大きすぎる（64MB）ときは理由だけ |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.ctx-analysis.summary` | 「文脈」：起動時（再開時）・最大・今・圧縮 | 表示 | — | status line・フックの値がなければ分析で補う（再開では起動時・最大は補わない） |
| `pane.ctx-analysis.breakdown` | 「今の中身（概算）」の帯と凡例 | 表示 | ホバー → 数え方 | 最後の圧縮の後。実測の増え方に合わせる |
| `pane.ctx-analysis.chart` | 応答ごとの推移 | グラフ | ホバー → その応答の内訳 | `pane.ctx-pop.spark` と同じ |
| `pane.ctx-analysis.start` | 「会話の始まり」（指示ファイルなど＋CLI本体など） | 表示 | ホバー → 何が入っているか | CLI本体などは再開でなく、見積もりがあるとき |
| `pane.ctx-analysis.cache` | 「キャッシュ」：読み込んだ割合・作成・なし | 表示 | ホバー → 低いと遅く、利用枠も多く使う | |
| `pane.ctx-analysis.output` | 「応答・出力」 | 表示 | — | |
| `pane.ctx-analysis.requests` | 「依頼ごと」の表：依頼・増えた・応答・ツール・時間・いちばん大きく入ったもの | 表 | ホバー → 大きく入ったもの上位3つ | 新しい50件。増えた量は5k以上で注意、20k以上で警告の色。途中で圧縮したら ↺ |
| `pane.ctx-analysis.compactions` | 「圧縮」：前 → 後（空いた量） | 表 | — | 圧縮があるとき |
| `pane.ctx-analysis.repeats` | 「繰り返し」：同じファイルを読んだ・同じコマンドを動かした回数と量 | 表 | ホバー → 結果はそのたびに会話に入る | 2回以上・量があるもの。上位5 |
| `pane.ctx-analysis.subagents` | 「サブエージェント」：使った・返した | 表 | ホバー → 親に入るのは返した結果だけ | あるとき |
| `pane.ctx-analysis.loads` | 読まれた指示ファイル・大きかったツールの出力 | 表 | — | `pane.details.context` と同じ |

### 新しいセッションで続ける（Continue in a new session） `pane.continue`

引き継ぎメモを最初のメッセージにして、同じタスク・作業フォルダで新しいセッションを始めます。CLIを変更でき、同じCLIを選んだときだけ元のエージェントを引き継ぎます（DEC-20261205-continue-in-new-session・DEC-20261212-handoff-between-clis）。

| 項目 | 内容 |
| --- | --- |
| コード | `context/ContinueDialog.tsx` › `ContinueDialog`。要求は `context/continuation.ts` › `continuationRequest` |
| 部品 | `ui.Modal`・`ui.Field`・`ui.Toggle`・`ui.Button` |
| データ | `session_handoff_draft`・`session_plan_launch`・`session_launch` |
| 状態 | 起動できたら、このペインを新しいセッションに差し替える。メモを送れないCLIでは起動せず、失敗時は元を止めない。CodexにはタスクのClaude用モデル・権限モードを渡さない |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.continue.cli` | 「CLI」 | 選択欄 | Claude Code／Codexを選ぶ | 通常は元のCLI、切り替えメニューからは別のCLIが初期値。起動中は選べない |
| `pane.continue.estimate` | 今の会話 → 引き継ぎメモの量 | 表示 | — | 今の量が分かるとき。分からなければ説明の文 |
| `pane.continue.note` | 「引き継ぎメモ」 | 入力欄 | 書き直す | 下書きを読み込んで入れる |
| `pane.continue.stop-old` | 「元のセッションを止める」 | 切替 | 入れる → 起動できたら元に終了を送る | 元が稼働中のとき |
| `pane.continue.launch` | 「起動」／「切り替えて続ける」 | ボタン（主） | 押す → 選んだCLIで起動 | 元と別のCLIなら「切り替えて続ける」。メモが空・読み込み中・起動中は押せない |
| `pane.continue.cancel` | 「キャンセル」 | ボタン | 押す → 閉じる | |

### 会話の途中から分岐（Branch from here） `pane.fork`

| 項目 | 内容 |
| --- | --- |
| コード | `context/ForkDialog.tsx` › `ForkDialog`。要求は `context/fork.ts` › `forkRequest`、元へ戻るボタンは `RunPane.tsx` |
| 部品 | `ui.Modal`・`ui.Field`・`ui.Button` |
| データ | `session_fork_draft`・`session_plan_launch`（`forkSource`）・`session_launch`、`session_list` の `forkedFromRunId`・`forkedFromItemId` |
| 状態 | 読み込み中はLoading、失敗はErrorBox。元の会話を残し、分岐先を右に並べる（ペイン上限・元を閉じた場合はタブ）。同じタスク・フォルダを共有し、元の停止・ファイルの巻き戻しはしない。起動中は閉じる・編集・二重起動を防ぐ。失敗時は入力を保持 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.fork.cli` | 「CLI」 | 選択欄 | Claude Code／Codexを選ぶ | 最初は元と同じ。CLIを変えると元のエージェントを渡さない |
| `pane.fork.scope` | 引き継ぐ範囲・作業フォルダの説明 | 表示 | — | 選択地点までの発言をテキストで渡す。思考・ツールの結果・画像・CLI内部の状態は含めない |
| `pane.fork.omitted` | 省略の件数・推定したログ | 表示 | — | 古い発言の省略・発言の短縮・画像・古いログの範囲外・ログの推定があるとき |
| `pane.fork.text` | 「引き継ぐ会話と依頼」 | 入力欄 | 下書きを直し、分岐後の依頼を追記 | 選択した発言も含めて役割付きの引用を読み込む |
| `pane.fork.count` | 文字数／20,000文字 | 表示 | — | Unicodeコードポイントで数える。超過はalert |
| `pane.fork.launch` | 「分岐を開く」 | ボタン（主） | 押す → 新しいセッション | 読み込み中・空・20,000文字超過・起動中は無効。メッセージを送れないCLIでは起動しない |
| `pane.fork.cancel` | 「キャンセル」 | ボタン | 閉じる | 起動中は無効 |
| `pane.head.fork-source` | 「分岐元のチャットを開く」 | ボタン | 元が表示されていれば移動、なければ開く | 分岐元が残るチャットの見出しに表示。再開後も来歴を保持 |

## 右パネル

ワークスペースの右端に、フォーカス中のセッションの変更と Git の操作を出します（「ファイル」に切り替えると作業フォルダのツリー。[05-workspace.md](05-workspace.md) の `ws.side.files`。DEC-20261221-workspace-files-tab）。ファイルを押すと「変更」ペインに差分だけを出し、一覧を重ねません。同じ会話のタブにある差分ペインを優先して再利用し、別タブにしかない場合はそこへ移ります（DEC-20261205-right-panel-and-changes-pane・DEC-20261212-changes-list-and-diff）。同じ一覧と Git の操作は、変更レビューの一覧画面とシェルのペインの右にも出ます（[07-viewers.md](07-viewers.md)）。

### 対象（Target） `pane.side.target`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.side.target` | 色・セッション名・プロジェクト・ブランチ | 表示 | ホバー → 作業フォルダのパス | |

### タスクのアーカイブ（Task archive） `pane.side.archive`

| 項目 | 内容 |
| --- | --- |
| コード | `ChangesPanel.tsx` の `head`、`tasks/TaskArchive.tsx` › `TaskArchiveActions` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.side.archive.task` | 「タスク」＋タスク名 | リンク | 押す → タスク詳細 | |
| `pane.side.archive.button` | 「アーカイブ」／「戻す」 | ボタン | 押す → アーカイブのダイアログ（04-task.md）／戻す | アーカイブ済みなら「アーカイブ済み」のバッジと「戻す」 |

### 変更の一覧（Changes） `pane.side.changes`

| 項目 | 内容 |
| --- | --- |
| コード | `ChangesPanel.tsx` › `ChangesPanel`（`onPick` あり）・`FileList`（目印：`.filelist`・`.repo-changes`） |
| 部品 | `ui.Button`・`ui.Pill`・`ui.ErrorBox`・`ui.Loading`・`GitBar.tsx` › `ConfirmModal` |
| データ | `git_changes`・`git_op`（stage・unstage・discard）・`open_in_app` |
| 状態 | 読み込み中・失敗（再試行）。未コミットの変更がなければ「未コミットの変更なし」。コミット済みの差分は既定で折りたたむ。リポジトリを読めなければアンバーの帯と、件数に一部未取得の表示（全件失敗なら「未コミットの変更を確認できません」） |
| 関連 | DEC-20261127-editor-pane・DEC-20261130-wording-and-visuals・DEC-20261205-right-panel-and-changes-pane・DEC-20261212-changes-list-and-diff |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.side.changes.count` | 「未コミット n ファイル」／「未コミットの変更なし」 | 表示 | ホバー → 比較基準・リポジトリの数・確認した時刻。件数は未コミットだけ | |
| `pane.side.changes.refresh` | 更新 | ボタン | 押す → 読み直す | ホバー → 最後に確認した時刻 |
| `pane.side.changes.repo` | リポジトリの見出し | 表示 | ホバー → 比較基準 | 複数のリポジトリのとき。変更のないものは「変更なし n」にたたむ |
| `pane.side.changes.stage-all` | 「ステージ n/m」・＋・− | ボタン | ＋ → 全部ステージ。− → 全部ステージを外す | ホバー → 「すべてステージ」「ステージをすべて解除」（DEC-20261212-merge-status-into-input） |
| `pane.side.changes.file` | ファイルの行 | 行 | 押す → 「変更」ペインで選んだ差分だけを見る。同じ対象のペインを再利用 | 「大きい」「競合」のバッジ |
| `pane.side.changes.file.tag` | 状態の札（? ・ステージ済み・未ステージ） | ボタン | 押す → その種類の差分を見る | |
| `pane.side.changes.file.stage` | ステージ | ボタン | 押す → ステージ | 競合なら「解消したらステージ」 |
| `pane.side.changes.file.unstage` | ステージを解除 | ボタン | 押す → 解除（変更は残る） | ステージ済みのとき |
| `pane.side.changes.file.discard` | 破棄 | ボタン（危険） | 押す → 確認のあと破棄。未追跡はゴミ箱へ | |
| `pane.side.changes.file.view` | 読みやすく表示する | ボタン | 押す → ファイルの表示（07-viewers.md） | 表示できる種類のとき |
| `pane.side.changes.file.edit` | エディタで開く | ボタン | 押す → yoke のエディタ。⌥クリック → 外部のエディタ | |
| `pane.side.changes.committed` | 「コミット済み n ファイル」の一覧 | 折りたたみ・行 | 開く → 比較基準とファイルの一覧。ファイルを押す → 基準からの差分を見る | 作業フォルダ作成時などの比較基準からコミット済みの差分があるとき。既定で閉じる。今回のタスク以外の過去の変更も含む |

### 本線で試している帯（Main test strip） `pane.main-test`

本線で試している間、チャット・端末のどちらの表示でも見出しのすぐ下に出す帯です。Git の操作バーの帯（`pane.side.git.main-test`）と同じ部品です（DEC-20261212-shell-beside-chat）。

| 項目 | 内容 |
| --- | --- |
| コード | `mainTest.tsx` › `MainTestNotice`・`useMainTests`・`useMainTestActions`（目印：`.main-test-notice`） |
| データ | `main_test_repos`（リポジトリごとの状態と本線のシェルの対象 `main:<作業場所>[\|<リポジトリ>]`。`mainTests` の変更で読み直す）・`main_test_start`・`main_test_end` |
| 状態 | 操作中はボタンを押せない。失敗はトースト。本線の名前はフォルダ名だけを出し、パスはホバー |
| 関連 | DEC-20261203-try-on-main-clone・DEC-20261212-shell-beside-chat |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.main-test.text` | 「本線で試しています：…」など | 表示 | ホバー → 本線のパス・戻せない理由 | 本線で試しているとき。本線のクローンのセッションでは「…を持ち込み中・戻す先 …」 |
| `pane.main-test.shell` | 「本線のシェル」 | ボタン | 押す → 本線のクローンのシェルを右に開く（開いていればそこへ移る） | 作業フォルダのセッションのとき |
| `pane.main-test.refresh` | 「最新を持ち込む」／「こちらに置き換える」 | ボタン | 押す → 確認のあと、今の状態に置き換える | 本線が移っていないとき |
| `pane.main-test.end` | 「本線を戻す」／「記録だけ消す」 | ボタン | 押す → 確認のあと元のブランチへ戻す。本線が移っていれば記録だけ消す | |

### Git の操作（Git bar） `pane.side.git`

| 項目 | 内容 |
| --- | --- |
| コード | `GitBar.tsx` › `GitBar`（目印：`.gitbar`）・`CommitBox`・`GitLog`・`BranchDialog`・`RefDialog`。帯は `mainTest.tsx` › `MainTestNotice`、確認は `ConfirmModal.tsx` › `ConfirmModal` |
| 部品 | `ui.Button`・`ui.Pill`・`ui.Spinner`・`ui.Modal`・`workspace/PaneTools` › `PaneMenu` |
| データ | `git_repo_state`・`git_op`・`git_log`・`git_branches`・`main_test_status`・`main_test_start`・`main_test_end` |
| 状態 | 操作中は「…を実行中…」で、ほかは押せない。失敗は赤い文。結果はトースト |
| 関連 | DEC-20261203-try-on-main-clone（本線で試す）・DEC-20261212-shell-beside-chat（帯をチャットにも出す。本線のシェルのペインから見たときは本線のクローンの状態） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `pane.side.git.branch` | ブランチ名 ▾ | ボタン | 押す → ブランチのダイアログ | ホバー → 同期の状態・upstream |
| `pane.side.git.fetch` | 雲に↓のアイコン | ボタン | 押す → `fetch --prune` | origin がないと押せない。ホバー → 「fetch」と最後の取得（DEC-20261212-merge-status-into-input） |
| `pane.side.git.pull` | ↓（遅れていれば ↓n） | ボタン | 押す → fast-forward だけの pull | upstream がないと押せない。ホバー → 「pull」（DEC-20261212-merge-status-into-input） |
| `pane.side.git.push` | ↑（進んでいれば ↑n） | ボタン | 押す → push（初回は upstream にする）。既定のブランチへは確認 | 進んでいれば主ボタンの色。ホバー → 「push」（DEC-20261212-merge-status-into-input） |
| `pane.side.git.more` | 「Gitのほかの操作」 | メニュー | 押す → 下の項目 | |
| `pane.side.git.more.main-test` | 「本線で試す」 | メニュー項目 | 押す → 確認のあと、本線のクローンへ持ち込む | 本線でなく、持ち込み中でないとき |
| `pane.side.git.more.pull-rebase` | 「pull（rebase）」 | メニュー項目 | 押す → rebase で pull | |
| `pane.side.git.more.force-push` | 「強制push」 | メニュー項目（危険） | 押す → 確認のあと `--force-with-lease` | |
| `pane.side.git.more.stash` | 「stash」 | メニュー項目 | 押す → 未追跡を含めて stash | |
| `pane.side.git.more.merge` | 「merge」「rebase」 | メニュー項目 | 押す → 相手を選ぶダイアログ | |
| `pane.side.git.more.log` | 「履歴を表示」／「履歴を隠す」 | メニュー項目 | 押す → 直近50件のコミットを出す | push していないものはアンバー |
| `pane.side.git.more.amend` | 「amend」 | メニュー項目 | 押す → コミットの欄を amend で開く | コミットの欄を出す所だけ |
| `pane.side.git.agents` | 「エージェント稼働中 n」 | バッジ | ホバー → 同時の操作で衝突しうること | 同じリポジトリでエージェントが動いているとき |
| `pane.side.git.main-test` | 本線で試している帯 | 表示 | 「最新を持ち込む」／「こちらに置き換える」・「記録だけ消す」・「本線を戻す」 | 本線で試しているとき |
| `pane.side.git.op` | merge・rebase などの途中の帯 | 表示 | 「続ける」→ 続ける。「中止」→ 確認のあと中止 | 途中で止まっているとき。競合が残っていれば「続ける」は押せない |
| `pane.side.git.commit` | 「コミットメッセージ」・amend・「コミット n」 | 入力欄・ボタン | ⌘Enter・押す → コミット | ステージがあるときか amend のとき。押せない理由はホバー |
| `pane.side.git.stash-list` | 「stash n」 | 切替（開閉） | 「戻す」「適用」「削除」（削除は確認） | stash があるとき |
| `pane.side.git.branch-dialog` | 「ブランチ」 | ダイアログ | 「新規」：名前・分岐元・「作成」。「切替」：検索して押す | 別の作業フォルダで開いているブランチは「使用中」で押せない。今のは「現在」 |
| `pane.side.git.ref-dialog` | 「… へ merge」「… を rebase」 | ダイアログ | 相手を選ぶ → 実行 | |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. Codex のセッションでも、Claude Code のモデルの選択が出る**（DEC-20261212-model-picker-when-switchable で直した。`modelSwitch` が true のときだけ出す）。`SessionControls` の見出しのコメントと `switchModes.ts` は「Claude Codeのみ」だが、`Composer` はモデルの選択をいつも出す。選択肢は `MODEL_ALIASES`（fable・opus・sonnet）なので、Codex に `/model opus` を送れてしまう。権限モードの選択は `supported` で隠している。
- [x] **2. 状態行の ctx と入力欄の円が、違う値を見ている**（DEC-20261212-same-context-value で直した。`RunPane` が1つの値を作り、状態行と円の両方に使う）。状態行は `run.context`（status line）だけを見る。円は `effectiveGauge` で、status line がなければ会話ログの量（Codex）を使う。Codex では、状態行が「ctx —」なのに円には量が出ることがある。
- [x] **3. 「消す」の失敗が分からない**（DEC-20261212-toast-failed-actions で直した。失敗はトースト）。承認待ちの帯・エラーの帯の「消す」は `attention_dismiss` の失敗を受けない（トーストも出ない）。ホームの「消す」は失敗をトーストで出す。
- [x] **4. ボタンに「…」が付いている**（DEC-20261213-consistent-terms で直した。「拒否」「直してもらう」）。承認カードの「拒否…」「直してもらう…」。docs/20 §3 は「ボタンは短い動詞。…を付けない」。
- [ ] **5. 「新しいセッションで続ける」の入口が3つある**。⋯メニュー・状態行の ctx・円の内訳。入口ごとに出る条件が違う（状態行は目安を超えたときだけ押せる）。意図どおりか確かめる。
- [x] **6. 画面が CLI の名前で機能を分けている**（DEC-20261212-feature-based-ui で直した。Rust が能力から決めた `run.features` で分ける）。終了の帯の「再開」は `adapter === "claude_code"`、入力欄の添付の種類とサブエージェントの候補も `claude` で分けている。CLAUDE.md の「AgentAdapterごとの差分を閉じ込める」「capability を false/unknown に落とす」に照らすと、能力の値で分けるのが筋。
