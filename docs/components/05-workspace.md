# ワークスペース（Workspace） `ws`

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。ペインの中身は種類ごとに別のファイルに書きます。セッションは [06-session.md](06-session.md)、ファイル・シェル・タスク・変更・ページは [07-viewers.md](07-viewers.md) です。

| 項目 | 内容 |
| --- | --- |
| ルート | `{ screen: "workspace" }`・`{ screen: "session", id }` |
| コード | `src/features/workspace/Workspace.tsx` › `Workspace`・`TabBar`・`ArrangeControl`・`Overview`・`TabView`・`LayoutView`・`Divider`・`PaneSlot`・`PanePicker`・`PageChips`・`EmptyWorkspace`・`RunCard`・`SideResizer`。操作は `actions.ts`・`layout.ts`・`store.ts`・`dnd.ts` |
| 入口 | サイドメニューの「ワークスペース」。セッション・タスク・変更・ファイル・ページを「開く」とここに入る |
| データ | `session_list`（開いているセッション。10秒ごとにも読み直す）・`attention_list`・`shell_list`（3秒ごと）。レイアウトは `useWorkspace`（保存される） |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S03。DEC-22・27・55・105・119・127・132・133・135・139・160・163・169 |

## 領域の並び

```text
ワークスペース
├ タブ列 ws.tabs
│ ├ タブ ws.tabs.tab（繰り返し）
│ ├ 新しいタブ
│ ├ 並べ方 ws.arrange
│ └ 右パネルの開閉
├ 本体
│ ├ タブ表示：選んだタブの分割 ws.split
│ │ └ ペイン ws.pane（中身はセッション・シェル・エディタ・ページなど）
│ │   └ ペインの共通操作 ws.pane-tools
│ ├ 一覧表示：複数のタブを格子に並べる ws.overview … 列・行の境目 ws.overview.divider
│ └ タブがないとき ws.empty
├ 右パネル ws.side                 … 中身は 06-session.md（セッション）・07-viewers.md（シェル）
└ 閉じる前の確認 ws.close-confirm

ほかの画面に出すもの：開く場所のメニュー ws.open-menu
別のウィンドウ：タブの別ウィンドウ ws.window（タブ列と本体だけ）
```

## 領域

### タブ列（Tab bar） `ws.tabs`

チャットや文書のファイル参照を⌘クリックすると、ファイル表示の新しいタブを開いてそこへ移ります。同じファイルが表示中でも新しいタブを作り、元のペインを差し替えません（DEC-186）。

開いているタブの並びです。タブにはセッション・シェル・ページなどのペインが1つ以上入ります。タブの見出しは、フォーカス中のペイン（なければ最初のセッション）で決まります。タブ列の空いた所はウィンドウを動かす所にもなります。

| 項目 | 内容 |
| --- | --- |
| コード | `Workspace.tsx` › `TabBar`・`tabSummary`（目印：`.wtabs`・`.wtab`） |
| 部品 | `ui.StatusDot`・`ui.Icon`・`ui.NavIcon` |
| データ | `useWorkspace`（tabs・active・seen）・`session_list`・`attention_list` |
| 出る条件 | いつも |
| 状態 | ドラッグ中は、落とす先にすき間の縦線か、タブの強調を出す（DEC-132） |
| 関連 | DEC-22・DEC-132・DEC-139・DEC-160・DEC-163 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.tabs.tab` | タブ | タブ | 押す・Enter・Space → そのタブへ。⌘1〜8・⌘9（最後）でも移る。ダブルクリック → セッションの名前のダイアログ。中ボタン → 閉じる。ドラッグ → 並べ替え | ホバー → タブの中のセッション・シェル・ページの一覧 |
| `ws.tabs.tab.stripe` | プロジェクトの色 | 表示 | — | |
| `ws.tabs.tab.state` | 状態の点 | 表示 | — | 承認待ち・入力待ち（アンバー）・エラー（赤）・作業中（ティール）・応答終了・稼働中・終了の順に強いものを出す。待ちは「承認待ち n」「入力待ち n」と分けて出し、両方あれば「承認待ち n・入力待ち m」。何もないタブは「空のタブ」（DEC-195） |
| `ws.tabs.tab.title` | タブの名前 | 表示 | — | お気に入りのタスクなら★を前に付ける。名前はセッション名・「タスク · …」「変更 · …」・ファイル名・ページ名・「シェル」「エディタ」・「新しいタブ」 |
| `ws.tabs.tab.count` | 「＋n」 | 表示 | — | ペインが2つ以上のとき |
| `ws.tabs.tab.badge` | 承認・入力の待ちの数 | バッジ | ホバー → タブの状態（「承認待ち n」「入力待ち n」など） | 承認・入力の待ちがあるとき。数は両方を合わせたもの |
| `ws.tabs.tab.new` | 未確認の印 | 表示 | ホバー → 「未確認の更新（応答終了・承認待ちなど）があります」 | 見ていないタブで、応答終了・承認待ちなどになったとき |
| `ws.tabs.tab.close` | タブを閉じる（×） | ボタン | 押す → タブの全ペインを閉じる。セッションは止めない | 未保存の編集・動いているシェルがあれば確認（`ws.close-confirm`） |
| `ws.tabs.add` | 新しいタブ（＋） | ボタン | 押す・⌘T → 空のペインのタブを開く | |
| `ws.tabs.drop` | 落とす先 | 表示 | サイドメニュー・ページの項目を落とす → すき間なら新しいタブ、タブの上ならそのタブに足す | |
| `ws.tabs.side` | 右パネルを表示／隠す | 切替 | 押す → 右パネルを開閉。幅が足りずに隠れているときは、アシスタントを隠して前に出す | DEC-160 |

### 並べ方（Arrange） `ws.arrange`

タブ表示と、複数のタブを同時に見る一覧表示を切り替えます。タブはそのまま残るので、タブ表示に戻せば元どおりです。

| 項目 | 内容 |
| --- | --- |
| コード | `Workspace.tsx` › `ArrangeControl`（目印：`.seg-icons`）・`Overview`・`OverviewDivider`（目印：`.wov-divider`）。並べ方の計算は `layout.ts` › `overviewRows`・`overviewSizes` |
| データ | `useWorkspace` の arrange・aspect（本体の縦横比）・overview（列・行の比率。DEC-206） |
| 状態 | 一覧は最大 `MAX_OVERVIEW_TABS` タブ |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.arrange.tab` | 「タブ表示」 | 切替 | 押す → 選んだタブだけを出す | |
| `ws.arrange.auto` | 「一覧（自動）」 | 切替 | 押す → 縦横比に合わせて横・縦・格子に並べる | |
| `ws.arrange.row` | 「一覧（横）」 | 切替 | 押す → 横一列に並べる | |
| `ws.arrange.col` | 「一覧（縦）」 | 切替 | 押す → 縦一列に並べる | |
| `ws.overview.divider` | 列・行の境目 | 区切り（ドラッグ） | ドラッグ → 隣り合うタブの大きさを変える。ダブルクリック・Home → 均等。矢印キー → 少しずつ動かす | 一覧表示でタブが2つ以上のとき。最終行が埋まらないときは、列の境目を最終行の手前で止める。ホバー → 「ドラッグでタブの大きさを変更（ダブルクリックで均等）」。列・行の数が変わると均等に戻る（DEC-206） |

### 分割とペイン（Splits and panes） `ws.split`

タブの中は、ペインを横・縦に分けて並べます。ペインを押すかフォーカスすると、そのペインがフォーカス中になり、右パネルが追従します。

| 項目 | 内容 |
| --- | --- |
| コード | `Workspace.tsx` › `TabView`・`LayoutView`・`Divider`・`PaneSlot`（目印：`.wsplit`・`.wdivider`・`.wpane`） |
| データ | `layout.ts` の木（split・pane） |
| 状態 | ペインの幅が 640px 以下なら `compact`（各ペインが情報を省く。DEC-119）。複数のペインがあるとき、フォーカス中のペインを枠で示す。最大化（⇧⌘↩）したペインだけを出すこともできる |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.split.divider` | 境界 | 境界（separator） | ドラッグ → 大きさを変える。ダブルクリック・Home → 均等。矢印 → 5% ずつ動かす | DEC-163 |
| `ws.pane` | ペイン | 枠 | 押す・フォーカス → フォーカス中にする | 中身は種類で決まる（下の表） |
| `ws.pane.missing` | 「セッションなし」 | 表示 | — | ペインのセッションが見つからないとき（読み込み中は「読み込み中」） |

ペインの中身と、その書き場所です。

| 中身 | コード | 書き場所 |
| --- | --- | --- |
| セッション | `sessions/RunPane.tsx` | [06-session.md](06-session.md) |
| シェル・エディタ（nvim/vim） | `workspace/ShellPane.tsx` | [07-viewers.md](07-viewers.md) |
| タスク・変更・ファイル・ページ | `workspace/ViewPane.tsx` | [07-viewers.md](07-viewers.md) |
| 空のペイン（開くものを選ぶ） | `Workspace.tsx` › `PanePicker` | `ws.picker`（下） |

自動で閉じるペインもあります。シェルで exit したペイン（終了コード 0・子プロセスなし）と、セッションが消えたペイン（バックアップの復元など）です。

### ペインの共通操作（Pane tools） `ws.pane-tools`

どのペインにもある見出しの右端の操作です。ペインの種類ごとの操作は、「⋯」メニューの上に足されます（セッションは `pane.menu`）。

| 項目 | 内容 |
| --- | --- |
| コード | `PaneTools.tsx` › `PaneTools`・`PaneMenu`（目印：`.pane-tools`・`.pane-menu`）。右クリックは `paneMenu.ts` › `usePaneMenu` |
| データ | `external_apps`・`open_in_app`・`shell_find`・`shell_open` |
| 状態 | メニューは画面の端で切れないよう body に出す。↑↓ で移り、Esc・Tab で閉じる |
| 関連 | DEC-55・DEC-105・DEC-119・DEC-133・DEC-174 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.pane-tools.more` | 「⋯」（ペインの操作） | ボタン | 押す → メニュー | |
| `ws.pane-tools.shell` | 「シェル」 | メニュー項目 | 押す・⌥⌘T → 作業フォルダでシェルを右に開く。このタブに同じフォルダで動いているシェルがあれば、そこへ移る（DEC-174） | 対象のフォルダがあるペイン |
| `ws.pane-tools.new-shell` | 「新しいシェル」 | メニュー項目 | 押す → いつも新しいシェルを右に開く | 同上 |
| `ws.pane-tools.editor` | エディタ（nvim・vim など、設定の名前） | メニュー項目 | 押す・⌥⌘E → 作業フォルダでエディタを右に開く | 同上 |
| `ws.pane-tools.file` | 「ファイル」 | メニュー項目 | 押す → ファイルを選ぶダイアログ（14-dialogs.md） | 同上 |
| `ws.pane-tools.app` | 外部アプリの名前（Cursor・Terminal・Finder など） | メニュー項目 | 押す → そのアプリで作業フォルダを開く | 使えるアプリだけ。エディタ → ターミナル → Finder の順 |
| `ws.pane-tools.copy` | 「パスをコピー」など | メニュー項目 | 押す → クリップボードへ | ペインが渡したとき |
| `ws.pane-tools.split-row` | 「右に分割」 | メニュー項目 | 押す・⌘D → 右に空のペイン | |
| `ws.pane-tools.split-col` | 「下に分割」 | メニュー項目 | 押す・⇧⌘D → 下に空のペイン | |
| `ws.pane-tools.zoom` | 最大化／元に戻す | ボタン | 押す・⇧⌘↩ → このペインだけを出す／戻す | 複数のペインがあるか、最大化しているとき |
| `ws.pane-tools.close` | ペインを閉じる（×） | ボタン | 押す・⌘W → 閉じる。エージェントのセッションは止めない（シェルは終了する） | 閉じるボタンを出さないペインもある（⌘W・タブの × では閉じられる） |
| `ws.pane-tools.context` | 右クリックのメニュー | メニュー | 右クリック → コピーの項目・「Finderで表示」 | |

### 空のペイン（Pane picker） `ws.picker`

新しいタブや分割で作ったペインで、何を開くかを選びます。

| 項目 | 内容 |
| --- | --- |
| コード | `Workspace.tsx` › `PanePicker`・`PageChips`（目印：`.picker`・`.picker-item`・`.page-chips`） |
| 部品 | `ui.Pill`・`ui.StatusDot`・`ui.Icon`・`ui.Button`・`ui.ErrorBox`・`ui.Loading` |
| データ | `session_list`（60件・アーカイブを除く）・`project_list`・`task_list` |
| 状態 | 読み込み中・失敗（再試行）。何もなければ「なし」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.picker.head` | 「開く」 | 表示 | 右端にペインの共通操作 | |
| `ws.picker.search` | 「検索」 | 入力欄 | 書く → 絞る。↑↓ → 選ぶ。Enter → 開く。Esc → このペインを閉じる | 開くと入力欄に移る |
| `ws.picker.pages` | ページのチップ（ダッシュボード・プロジェクト・使用量・ライブラリ・エージェント・自動化・設定） | ボタン | 押す → そのページをこのペインに開く | DEC-127 |
| `ws.picker.live` | 「稼働中」の行 | ボタン | 押す → そのセッションをこのペインに開く | 「表示中」のバッジ・状態・更新 |
| `ws.picker.recent` | 「最近」の行 | ボタン | 同上 | タスクごとに最新のセッション |
| `ws.picker.task` | 「タスク」の行 | ボタン | 押す → タスク詳細をこのペインに開く | |
| `ws.picker.changes` | 「変更」の行 | ボタン | 押す → 変更レビューをこのペインに開く | |
| `ws.picker.project-page` | 「プロジェクトのページ」の行 | ボタン | 押す → プロジェクトのページをこのペインに開く | |
| `ws.picker.shell` | 「シェル・エディタ」の対象 | ボタン | 左 → その作業フォルダでシェル。右 → エディタ | タブの中のセッションの作業フォルダと、プロジェクトのフォルダ |
| `ws.picker.new-work` | 「新しい作業」 | ボタン | 押す → 新しい作業のダイアログ（選んでいるプロジェクトで。DEC-192） | ホバー → 「起動したセッションはこの空きペインに開きます」（フォーカス中の空きペインに開く） |

### タブがないとき（Empty workspace） `ws.empty`

タブを全部閉じたときの画面です。動いているものを見渡す場所にもします（DEC-169）。

| 項目 | 内容 |
| --- | --- |
| コード | `Workspace.tsx` › `EmptyWorkspace`・`RunCard`（目印：`.ws-empty`・`.run-card`） |
| データ | `session_list`（稼働中だけ）・`useNowAll` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.empty.live` | 「稼働中 n」 | 表示 | — | 稼働中のセッションがあるとき。対応待ちを先に並べる |
| `ws.empty.card` | セッションのカード | ボタン | 押す → そのセッションを開く | 状態・CLI・名前・いまの動き・プロジェクト・ブランチ。待ちがあれば「開いて答える ›」 |
| `ws.empty.pages` | 「ページをタブで開く」のチップ | ボタン | 押す → そのページを新しいタブで開く | `ws.picker.pages` と同じ並び |
| `ws.empty.new-work` | 「新しい作業」 | ボタン（主） | 押す・⌘N → 新しい作業のダイアログ（選んでいるプロジェクトで。DEC-192） | |
| `ws.empty.new-tab` | 「新しいタブ」 | ボタン | 押す・⌘T → 空のペインのタブ | |
| `ws.empty.keys` | キーの一覧（⌘N・⌘T・⌘P・?） | 表示 | — | |

### 右パネル（Right panel） `ws.side`

フォーカス中のペインに合わせて、変更と Git の操作を出す列です。

ファイルを押すと、会話と同じタブの「変更」ペインを優先して再利用します。差分が別タブにしかなければそこへ移り、ペイン上限で新しいタブを使う場合も差分を表示します。会話を最大化していた場合は解除し、選んだ差分が隠れないようにします。同じタブなら入力先は会話に保ちます（`layout.ts` › `openChangeBeside`、DEC-181）。

| 項目 | 内容 |
| --- | --- |
| コード | `Workspace.tsx` › `Workspace` の `aside.side`・`SideResizer`。中身は `sessions/RunPane.tsx` › `RunSide`・`workspace/ShellPane.tsx` › `ShellSide` |
| データ | `useWorkspace` の sideOpen・幅（保存される。既定 360px、260〜900px） |
| 出る条件 | 開いていて、フォーカス中のペインがセッションかシェルのとき。幅が足りなければ、アシスタントと後から開いた方だけを出す（DEC-160） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.side.resizer` | 右パネルの幅 | 境界（separator） | ドラッグ → 幅を変える。ダブルクリック → 元の幅。キーでも動かせる | |
| `ws.side.content` | 中身 | 表示 | — | セッションなら `pane.side.*`、シェルなら `view.shell-side.*` |

### 閉じる前の確認（Close confirm） `ws.close-confirm`

| 項目 | 内容 |
| --- | --- |
| コード | `CloseConfirm.tsx` › `CloseConfirmHost`、文言は `actions.ts` › `requestClosePanes` |
| 部品 | `ui.Modal`・`ui.Button` |
| 出る条件 | 未保存の編集（タスク・ファイル・エディタ）か、動いているシェルのあるペイン・タブを閉じるとき。プロジェクトのエディタでも使う |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.close-confirm` | 「未保存の編集を破棄して閉じますか？」／「シェルを終了しますか？」 | ダイアログ | 「破棄して閉じる」／「終了して閉じる」→ 閉じる。「キャンセル」→ 閉じない | 失うものを箇条書きで出す |

### 開く場所のメニュー（Open menu） `ws.open-menu`

タスク・変更などを、ほかの画面からワークスペースに開くボタンです。

| 項目 | 内容 |
| --- | --- |
| コード | `ViewOpenMenu.tsx` › `ViewOpenMenu`。開く処理は `actions.ts` › `openViewInWorkspace` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.open-menu.open` | 「開く」（呼ぶ側の名前） | ボタン | 押す → 置き場所を自動で決めて開く | |
| `ws.open-menu.where` | 開く場所 ▾ | メニュー | 「新しいタブ」「右に分割」「下に分割」 | |

### タブの別ウィンドウ（Tab window） `ws.window`

タブを新しいウィンドウへ移します。閉じるとタブはメインのウィンドウへ戻り、セッションは止めません。アプリを再起動すると、同じ位置に開き直します（DEC-210）。

| 項目 | 内容 |
| --- | --- |
| コード | `app/DetachedApp.tsx` › `DetachedApp`（目印：`.app-detached`）。`workspace/windows.ts` › `detachTab`・`returnTabToMain`・`startMainWindow`・`startTabWindow`。`layout.ts` › `detachTab`・`returnTabs`・`returnTab` |
| データ | `tab_window_open`・`tab_window_state`・`tab_window_sync`・`tab_window_return`・`tab_window_close`。メインのワークスペースの `windows`（タブ・前のタブ・位置と大きさ） |
| 出る条件 | メインのタブの右クリック「別ウィンドウで開く」（`app.context.tab-window`）。8つまで（超えると「別ウィンドウは8つまでです…」） |
| 状態 | サイドメニュー・ステータス行は出さない。見た目はメインと同じ設定。ウィンドウの題名は前のタブの名前。保存はメインだけが行う |
| 関連 | DEC-210 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `ws.window.tabs` | タブ列・本体 | 表示 | メインと同じ（`ws.tabs`・`ws.split`・`ws.pane-tools`）。⌘T・⌘W・⌃Tab・⌘1〜9・⌥⌘矢印も効く | |
| `ws.window.return` | 「メインのウィンドウに戻す」 | メニュー項目 | タブを右クリック → 押す → そのタブをメインへ戻す。最後のタブならウィンドウを閉じる | 別ウィンドウのタブの上 |
| `ws.window.close` | ウィンドウを閉じる（赤いボタン・⌘W） | 操作 | 閉じる → 中のタブをメインへ戻す。同じセッション・シェルがすでにメインにあれば、そのペインは戻さない | |

## キー

ワークスペースで効くキーです。キーの一覧（?）は [01-app-shell.md](01-app-shell.md) に書きます。

| キー | 結果 | コード |
| --- | --- | --- |
| ⌘T | 新しいタブ | `actions.ts` › `runWsCommand("new-tab")` |
| ⌘D・⇧⌘D | 右に分割・下に分割 | `split-row`・`split-col` |
| ⇧⌘↩ | 最大化・元に戻す | `zoom` |
| ⌘W | ペインを閉じる（最後の1つならタブ）。タブがなければ、別ウィンドウは閉じ、メインは隠す | `close`（ネイティブメニューは前にあるウィンドウへ送る。DEC-210） |
| ⌘1〜8・⌘9 | そのタブへ（⌘9 は最後） | `TabBar` |
| ⌃Tab・⌃⇧Tab・⇧⌘]・⇧⌘[ | 次・前のタブ | `next-tab`・`prev-tab`（タブの並べ替えは `move-tab-left`・`move-tab-right`。DEC-163） |
| ⌥⌘←→↑↓ | 隣のペインへ | `workspace/layout.ts` › `focusDirection`（キーは `App.tsx`） |
| ⌘J | 次の対応待ち | `next-attention` |
| ⌥⌘[・⌥⌘] | ページの中のタブ（ライブラリ・設定など）を移る | `next-page-tab`・`prev-page-tab`（DEC-163） |
| ⌥⌘T・⌥⌘E | シェル・エディタを開く | `shell`・`editor` |
| ⌃` | セッションのチャットと端末を切り替える | `yoke:toggle-run-view` |
| ⌘F | チャット・端末の検索（ほかの画面ではその画面の検索欄） | `find` |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 「新しい作業」の行き先が2通りある**（DEC-192 で直した。どちらもダイアログを開く）。タブがないときの「新しい作業」は、新しい作業のダイアログを開く（`openNewWork`）。空のペインの「新しい作業」は、プロジェクトの画面へ移る（`navigate({ screen: "projects" })`）。同じ名前で動きが違う。
- [x] **2. タブの状態の言葉が、ほかの所と違う**（DEC-195 で直した。「終了済み」を「終了」に、「セッション未選択」を「空のタブ」にした）。タブの状態は「終了済み」「承認待ち n」「セッション未選択」。ダッシュボード・状態行は「終了」「承認待ち」。docs/20 §1 の状態の言葉（作業中・承認待ち・入力待ち・応答終了・途切れた）にない「終了済み」がある。
- [x] **3. 入力待ちも「承認待ち」と数える**（DEC-195 で直した。タブの状態は「承認待ち n」「入力待ち n」と分ける。バッジの数は合わせたまま）。タブのバッジと状態は、承認と入力の待ちを合わせて「承認待ち n」と出す。セッションペインの帯は「承認待ち」「入力待ち」を分けて出す。
