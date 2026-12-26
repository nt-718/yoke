# アプリの枠（App shell） `app`

アプリの枠は、どの作業を見ているかと、次に移動する場所を示します。会話の内容に入る前に、左のナビゲーション・上のタブ・下の状態行の役割を押さえます。

## 画面から読む

![アプリの枠の参考画面：領域と操作を確認する](../screenshots/2026-12-20-workspace.jpg)

1. 左は画面とセッションの入口、上はワークスペースのタブです。
2. 右パネルはフォーカス中の対象に追従します。別の会話の情報と混ぜません。
3. 閉じる・ウィンドウを隠す・アプリを終了する操作で、CLIの寿命がどう違うか確認します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。どの画面にも出る枠の部品です。ページはすべてワークスペースのタブ・ペインの中に出ます（DEC-20261203-everything-in-tabs）。

| 項目 | 内容 |
| --- | --- |
| ルート | すべて |
| コード | `src/app/App.tsx` › `App`。`app/navigation/Sidebar.tsx` › `Nav`・`NavRail`・`WorkItem`。キー操作は `app/shortcuts/useShortcuts.ts`。ほかに `app/ContextMenu.tsx`・`app/Penguin.tsx`・`features/hints/Hints.tsx`・`features/workspace/InterruptedBar.tsx`。キーは `shared/keymap.ts` |
| 入口 | アプリの起動。前回のタブを戻す。タブがなければ、最後の画面がページならそのページ、タブを全部閉じて終わっていれば遊び場（`ws.play`）、初回はホーム（DEC-20261203-everything-in-tabs・DEC-20261224-penguin-playground） |
| データ | `project_list`・`session_list`（選んだプロジェクト・お気に入り）・`task_list`・`attention_list`・`proposal_list`・`interrupted_list`・`settings_get`。画面の状態は `useUi`（`app/navigation/store.ts`） |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 共通レイアウト。DEC-20261127-side-menu-icons・DEC-20261127-less-screen-duplication・DEC-20261128-assistant-and-proposals・DEC-20261129-side-menu-collapsed-icons・DEC-20261129-quit-confirmation・DEC-20261201-resume-interrupted-sessions・DEC-20261202-penguin-status-icon・DEC-20261203-everything-in-tabs・DEC-20261205-remove-key-target-indicator・DEC-20261205-show-branch-and-folder・DEC-20261205-favorite-tasks・DEC-20261205-quick-open-recents・DEC-20261206-narrow-window-panels・DEC-20261206-open-single-waiting・DEC-20261206-keyboard-only-operation・DEC-20261210-dashboard-visual-hierarchy |

## 領域の並び

```text
アプリ
├ サイドメニュー app.nav（隠すと細い列 app.rail）
│ ├ 上端 app.nav.brand         … 開閉・ペンギン・戻る/進む
│ ├ 画面の一覧 app.nav.screens
│ ├ プロジェクトの選択 app.nav.project
│ ├ 対応待ち・お気に入り・稼働中・終了・未着手のタスク app.nav.sections
│ │ └ セッションの行 app.nav.item
│ ├ 新しい作業 app.nav.new-work
│ └ 幅の境界 app.nav.resizer
├ 本体
│ ├ 途切れたセッションの帯 app.interrupted
│ └ ワークスペース（05-workspace.md）
├ アシスタント（13-assistant.md）
└ ステータスライン app.status

重ねて出すもの：コマンドパレット・クイックオープン app.palette・キー一覧 app.keys・ヒント app.hints・右クリックのメニュー app.context・終了の確認 app.quit・トースト app.toast
```

## 領域

### サイドメニュー（Side menu / Explorer） `app.nav`

画面の一覧と、選んだプロジェクトのセッション・タスクを並べる左の列です。j/k・↑↓ で行を移り、Enter で開きます（vim キーが有効のとき）。

| 項目 | 内容 |
| --- | --- |
| コード | `app/navigation/Sidebar.tsx` › `Nav`（目印：`nav.nav`・`[data-nav-scope="explorer"]`）。節の分け方は `navSessions.ts` › `navSections` |
| 部品 | `ui.Button`・`ui.Pill`・`ui.StatusDot`・`ui.Branch`・`ui.NavIcon`・`sessions/activity/NowLine`・`tasks/FavoriteToggle` |
| データ | `project_list`・`session_list`（選んだプロジェクト、または全部で60件。アーカイブを除く）・`session_list`（お気に入り）・`task_list`・`settings_get`（`contextWarnTokens`）・`useNowAll`。折りたたみは localStorage `yoke.ui.explorer.collapsed` |
| 出る条件 | サイドメニューを開いているとき（⌘B で開閉） |
| 状態 | プロジェクトがないときは画面の一覧の下に「セッションなし」。プロジェクトを選んでいなければ、稼働中の多いプロジェクトを使う |
| 関連 | DEC-20261127-side-menu-icons・DEC-20261129-side-menu-collapsed-icons・DEC-20261202-live-activity-in-overview・DEC-20261205-show-branch-and-folder・DEC-20261205-favorite-tasks・DEC-20261210-dashboard-visual-hierarchy・DEC-20261223-group-sidebar-sessions |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.nav.toggle` | サイドメニューを隠す／表示 | 切替 | 押す・⌘B → 開閉 | 開いていても隠していても左上の同じ位置 |
| `app.nav.mascot` | ペンギン | 表示 | ホバー → 全体の状態（作業中・承認・入力待ち・応答終了・状態不明・稼働なし）と稼働数 | 飾り。動きで状態を見せる。視差効果を減らす設定では動かさない（DEC-20261202-penguin-status-icon） |
| `app.nav.back` | 戻る | ボタン | 押す・⌘[・マウスの戻る → 前の画面 | 戻れないときは押せない。ホバー → 戻る先の画面名 |
| `app.nav.forward` | 進む | ボタン | 押す・⌘]・マウスの進む → 次の画面 | 同上 |
| `app.nav.screens` | 画面の一覧（ホーム・ワークスペース・プロジェクト・使用量・ライブラリ・エージェント・自動化・設定） | ボタン | 押す・⌃⌘1〜8・g＋文字 → その画面。⌘クリック・中ボタン・タブ列へドラッグ → 新しいタブに開く | 今の画面を強調 |
| `app.nav.screens.unsaved` | 「未保存」 | バッジ | ホバー → 画面を移っても残っていること | その画面に未保存の編集があるとき |
| `app.nav.project` | 「すべてのプロジェクト」／プロジェクト名 | 選択 | 起動時は「すべてのプロジェクト」。選ぶ → 下の節を、そのプロジェクトのものにする | プロジェクトが1つ以上 |
| `app.nav.section` | 「対応待ち」「お気に入り」「稼働中」「終了」「未着手のタスク」＋件数 | 切替（開閉） | 押す → 折りたたむ／開く（この端末に保存） | それぞれ1件以上のとき。分け方はホームの表と同じ。対応待ちの見出しはアンバー。お気に入りも、待っている間は「対応待ち」に出す（DEC-20261223-group-sidebar-sessions）。未着手のタスクはプロジェクトを選んだときに6件まで |
| `app.nav.item` | セッションの行 | 行 | 押す・Enter → そのセッションへ。⌘クリック → 右に分割して開く | タスクごとに最新のセッション（待っているセッションがあればそれ。DEC-20261223-group-sidebar-sessions）。任せた作業は、担当が動いていても、動いているまとめ役があればそれを出し、作業全体の状態で「対応待ち」「稼働中」に分ける（`navSessions.ts` › `rowGroup`。DEC-20261226-task-orchestration・DEC-20261226-hand-off）。返事を待っている間は、押すとまとめ役の会話に `pane.work` を重ねる（DEC-20261226-work-sheet）。ワークスペースに表示中なら左に線 |
| `app.nav.item.title` | セッション名・タスク名 | 表示 | — | セッションに名前があれば2行目にタスク名 |
| `app.nav.item.fav` | ★ | ボタン | 押す → お気に入りに入れる／外す | DEC-20261205-favorite-tasks |
| `app.nav.item.state` | 状態の点・状態・CLI | 表示 | — | 動いている間は状態の代わりにいまの動き。任せた作業のまとめ役は「2/6 デザイナーが作業中」「あなたの返事を待っています」など（DEC-20261226-hand-off） |
| `app.nav.item.busy` | 人のアイコン＋n・回る矢印＋n | バッジ | ホバー → 実行中のサブエージェント・バックグラウンドの作業の数 | 動いているとき。両方あれば両方（DEC-20261212-background-work-wording） |
| `app.nav.item.ctx` | 会話の量の細い線 | 表示 | ホバー → 今の会話の量 | 稼働中で、量が分かるとき。色は目安で変わる |
| `app.nav.item.place` | プロジェクト・ブランチ | 表示 | ホバー → プロジェクト・作業フォルダ・ブランチ・作成時のブランチ | 「すべてのプロジェクト」のとき・お気に入りの行か、ブランチが分かるとき |
| `app.nav.idle-task` | 未着手のタスクの行 | 行 | 押す → タスク詳細 | |
| `app.nav.empty` | 「セッションなし」 | 表示 | — | セッションが1件もないとき・プロジェクトがないとき |
| `app.nav.new-work` | 「新しい作業 ⌘N」 | ボタン | 押す・⌘N → 新しい作業のダイアログ（選んでいるプロジェクトで。選んでいなければダイアログが決める。DEC-20261212-new-work-dialog） | |
| `app.nav.resizer` | サイドメニューの幅 | 境界（separator） | ドラッグ → 幅を変える。ダブルクリック・Home → 元の幅。←→ → 少しずつ | DEC-20261127-side-menu-icons |

### 細い列（Nav rail） `app.rail`

サイドメニューを隠したときに残す列です。画面のアイコンと「新しい作業」だけを、開いているときと同じ位置に残します（DEC-20261129-side-menu-collapsed-icons）。

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.rail.toggle` | サイドメニューを表示 | 切替 | 押す・⌘B → 開く | |
| `app.rail.back` | 戻る・進む | ボタン | `app.nav.back`・`app.nav.forward` と同じ | |
| `app.rail.screens` | 画面のアイコン | ボタン | `app.nav.screens` と同じ | 名前・キーはツールチップ。未保存の点を角に出す |
| `app.rail.new-work` | 新しい作業（＋） | ボタン | 押す・⌘N → 新しい作業のダイアログ（選んでいるプロジェクトで。DEC-20261212-new-work-dialog） | |

### 途切れたセッションの帯（Interrupted sessions） `app.interrupted`

yoke の終了・クラッシュで止まったセッションを、まとめて再開する帯です。依頼は送らず、会話の続きを開くだけです（DEC-20261201-resume-interrupted-sessions）。

| 項目 | 内容 |
| --- | --- |
| コード | `workspace/InterruptedBar.tsx` › `InterruptedBar`（目印：`.interrupted-bar`）。文は `interrupted.ts` |
| データ | `interrupted_list`・`interrupted_resume`・`interrupted_dismiss` |
| 出る条件 | 再開できるものがあるとき。どの画面でも本体の上に出す |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.interrupted.text` | 「途切れたセッション n件」＋名前 | 表示 | ホバー → 詳しい一覧 | |
| `app.interrupted.resume` | ▶ | ボタン（主） | ホバー → 「すべて再開」（DEC-20261212-merge-status-into-input）。押す → まとめて再開。前のセッションを出していたペインは新しいものに替える。結果はトースト | 再開中は押せない |
| `app.interrupted.dismiss` | 消す（×） | ボタン | 押す → 帯を消す（1つずつの再開はできる） | |

### ステータスライン（Status line） `app.status`

ウィンドウの下端の行です（VS Code のステータスバーに当たる）。キーの受け先（NORMAL など）は出しません（DEC-20261205-remove-key-target-indicator）。

| 項目 | 内容 |
| --- | --- |
| コード | `app/window/StatusLine.tsx` › `StatusLine`・`AssistantToggle`（目印：`footer.statusline`・`.sl-item`）。いまの場所は `workspace/place.ts` |
| データ | `attention_list`（承認・入力の数）・稼働数・`proposal_list`（確認待ちの変更案）・`usePlace` |
| 出る条件 | いつも |
| 関連 | DEC-20261128-assistant-and-proposals・DEC-20261205-remove-key-target-indicator・DEC-20261205-show-branch-and-folder・DEC-20261206-narrow-window-panels・DEC-20261206-open-single-waiting |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.status.place` | いまの場所（色・名前・ブランチ） | ボタン | 押す → そのセッションへ | 最後にフォーカスしたセッションがあるとき。ホバー → 詳しい場所 |
| `app.status.demo` | 「DEMO」 | 表示 | ホバー → デモ用の架空データであること | デモのとき |
| `app.status.live` | 「稼働 n」 | ボタン | 押す → ワークスペース | |
| `app.status.attention` | 「対応待ち n」 | ボタン | 1件なら押す → その場面（会話か、任せた作業の決める画面。まとめ役の会話に重ねる `pane.work`）を開く。2件以上 → ホームの対応待ち | 1件以上で「!」と強調。件数は、承認・入力の要求と、任せた作業の問いの合計（DEC-20261226-hand-off）。全プロジェクトの件数はここだけに出す（DEC-20261223-group-sidebar-sessions） |
| `app.status.showcmd` | 入力途中のキー | 表示 | — | g などを打った直後の1.5秒 |
| `app.status.assistant` | 「アシスタント n」 | 切替 | 押す・⇧⌘I → アシスタントを開閉。幅が足りずに隠れていれば、右パネルの代わりに出す | 確認待ちの変更案があれば件数と強調 |

### コマンドパレット・クイックオープン（Palette） `app.palette`

画面・セッション・タスク・プロジェクトへ移り、文字を入れると作業フォルダのファイルも探すクイックオープン（⌘P・⌘K。DEC-20261221-quick-open-files）と、操作を探すコマンドパレット（⇧⌘P・:・F1）です。先頭に > か : を打つとコマンドに切り替わります。あいまい一致で並べ、一致した文字を強調します。

| 項目 | 内容 |
| --- | --- |
| コード | `app/palette/CommandPalette.tsx` › `Palette`（目印：`.palette`）。一致は `shared/keymap.ts` › `fuzzyMatch` |
| 部品 | — |
| データ | `session_list`・`task_list`・`project_list`・最近開いたもの（DEC-20261205-quick-open-recents）・`file_view_list`（文字を入れてから。フォーカス中のペインの作業フォルダ、なければ選んでいるプロジェクト。一致は `viewer/quickFiles.ts` › `matchFile`） |
| 状態 | 一致がなければ「一致なし」。お気に入り → 最近開いたもの → 元の順。補足や英語の語だけに一致したものは後ろ。ファイルは名前に一致すれば画面・セッションと同じ強さ、パスだけの一致はその下。探せなければ「ファイルを探せません：理由」 |
| 関連 | DEC-20261205-favorite-tasks・DEC-20261205-quick-open-recents・DEC-20261206-keyboard-only-operation・DEC-20261221-quick-open-files |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.palette.input` | 「移動先・ファイル」（探す作業フォルダがないときは「移動先」）／「コマンド」 | 入力欄 | 書く → 絞る。↑↓・⌃N⌃P・⌃J⌃K → 選ぶ。Enter → 開く・実行。⌘Enter → 右に分割して開く（ファイルは新しいタブ）。Esc → 閉じる | |
| `app.palette.goto` | 移動先の行（画面・セッション・タスク・プロジェクト） | 行 | 押す・Enter → 開く | 補足に種類・プロジェクト・ブランチ・CLI・状態。お気に入りは「★」 |
| `app.palette.file` | ファイルの行（名前） | 行 | 押す・Enter → ファイルのペインで開く（会話の右。ファイルのペインがあれば差し替え）。⌘押す・⌘Enter → 新しいタブ | 文字を入れたときだけ。補足に「ファイル・フォルダ」（外のリポジトリは名前を前に） |
| `app.palette.command` | コマンドの行 | 行 | 押す・Enter → 実行 | 右にキー |

コマンドの種類（ラベルの頭）は次のとおりです。

| 頭 | 主なコマンド |
| --- | --- |
| 作業 | 新しい作業 |
| ワークスペース | 新しいタブ・右に分割・下に分割・ペインの最大化／戻す・次のタブ・前のタブ・タブを左へ移動・タブを右へ移動・次の対応待ちへ・終了済みのペインを閉じる・閉じたタブを開き直す・シェル・ファイルを表示・タブ表示・一覧表示（自動・横・縦）・チャット／端末・このページを新しいタブで開く・このページを右に分割して開く |
| 表示 | サイドメニュー・アシスタント・タイトルバー・背景の透過・言語 |
| 移動 | サイドメニュー・ページの前のタブ・ページの次のタブ・対応待ち・戻る・進む |
| 画面 | 各画面・スキル・ツール・メモリ |
| ヒント・ヘルプ・設定 | 画面の項目をキーで押す・キー一覧・vim キーのオン／オフ |

### キー一覧（Keyboard shortcuts） `app.keys`

| 項目 | 内容 |
| --- | --- |
| コード | `app/shortcuts/KeyHelp.tsx` › `KeyHelp`。中身は `shared/keymap.ts` › `keyHelp` |
| 部品 | `ui.Modal`（wide）・`ui.Pill` |
| 出る条件 | ? を押したとき・コマンドの「ヘルプ: キー一覧」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.keys.off` | 「vim キー：オフ」 | バッジ | — | 1文字のキーを切っているとき |
| `app.keys.group` | 「全体」「一覧」「ワークスペース」「チャットの入力欄」「パレット」 | 表示 | — | キーと説明の表 |

### ヒント（Hints） `app.hints`

画面の押せる物すべてに記号を出し、打つとそれを押します。各画面の部品には手を入れず、押せる物を DOM から探します（DEC-20261206-keyboard-only-operation）。

| 項目 | 内容 |
| --- | --- |
| コード | `features/hints/Hints.tsx` › `HintHost`・`toggleHints` |
| 出る条件 | f（入力欄の外）・⌘L（どこでも）・コマンドの「ヒント」 |
| 状態 | Esc でやめる |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.hints.label` | 記号 | 表示 | 打つ → 押す。⇧を押しながら打ち終える → ⌘クリック（新しいタブで開くなど）。⌥ → 右クリックのメニュー | ボタン・リンク・タブ・入力欄・指のカーソルの物など。端末は端末全体で1つ |

### 右クリックのメニュー（Context menu） `app.context`

WebView の標準のメニュー（再読み込みだけ）の代わりに、ワークスペースの操作を出します。入力欄の上では標準のメニュー（コピー・貼り付け）を残します。

| 項目 | 内容 |
| --- | --- |
| コード | `app/ContextMenu.tsx` › `ContextMenuHost` |
| 状態 | モーダルの上では出さない。端末の選択は端末から読む |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.context.copy` | 「コピー」 | メニュー項目 | 押す → 選んだ文字をコピー | 文字を選んでいるとき |
| `app.context.comment` | 「コメント」 | メニュー項目 | 押す → 選んだ文字にコメント（07-viewers.md） | コメントを付けられる所（DEC-20261204-markdown-comments） |
| `app.context.tab-window` | 「別ウィンドウで開く」／「メインのウィンドウに戻す」 | メニュー項目 | 押す → そのタブを新しいウィンドウへ移す／メインへ戻す（05-workspace.md `ws.window`） | タブの上。メインでは前者、別ウィンドウでは後者（DEC-20261218-tab-windows） |
| `app.context.reopen` | 「閉じたタブを開き直す」 | メニュー項目 | 押す・⇧⌘T → 最後に閉じたタブ・ペインを戻す | タブの上。閉じたものがあるとき（DEC-20261223-reopen-closed-tabs） |
| `app.context.pane` | ペインの項目（パスなどのコピー・「Finderで表示」） | メニュー項目 | 押す → その操作 | ペインの上（DEC-20261201-copy-path-branch-session） |
| `app.context.terminal` | 「ターミナルを開く（プロジェクトのルート）」 | メニュー項目 | 押す → 選んでいるプロジェクトのルートでシェル | プロジェクトがないときは「先にプロジェクトを登録してください」 |
| `app.context.new-work` | 「新しい作業」 | メニュー項目 | 押す → 新しい作業のダイアログ（選んでいるプロジェクトで。DEC-20261212-new-work-dialog） | |
| `app.context.open-file` | 「ファイルを開く」 | メニュー項目 | 押す → プロジェクトのルートでファイルを選ぶ | |
| `app.context.ws` | 「新しいタブ」「右に分割」「下に分割」 | メニュー項目 | 押す → その操作 | |
| `app.context.attention` | 「次の対応待ちへ」 | メニュー項目 | 押す → 次の対応待ち（会話か、任せた作業の決める画面） | |
| `app.context.palette` | 「コマンドパレット」 | メニュー項目 | 押す → コマンドパレット | |
| `app.context.reload` | 「再読み込み」 | メニュー項目 | 押す → 画面を読み直す | |

### 終了の確認（Quit） `app.quit`

⌘Q で、失うもの（稼働中のセッション・実行中のコマンド・未保存の編集）があるときだけ出します（DEC-20261129-quit-confirmation）。ウィンドウを閉じるだけでは、アプリは動き続けます。

| 項目 | 内容 |
| --- | --- |
| コード | `app/window/QuitDialog.tsx` › `QuitDialog`。文は `app/quit.ts` › `quitText`・`blockerText` |
| 部品 | `ui.Modal`・`ui.Button` |
| データ | 終了を止めるもの（blockers）・未保存の下書き（`useDrafts`）・`window_hide`・`app_quit` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.quit.title` | 「yokeを終了しますか？」／「保存していない編集があります」 | 表示 | — | 失うものの種類で変わる |
| `app.quit.unsaved` | 「未保存の編集は失われます。」＋一覧 | 表示 | — | 未保存の編集があるとき |
| `app.quit.blockers` | 止まるものの一覧 | 表示 | — | 稼働中のセッション・実行中のコマンド・エディタの未保存。名前と理由 |
| `app.quit.cancel` | 「キャンセル」 | ボタン | 押す → 閉じる | 失うものが大きいときは主ボタンの色 |
| `app.quit.keep` | 隠して動かし続ける | ボタン | 押す → ウィンドウを隠す（`window_hide`） | |
| `app.quit.quit` | 「停止して終了」「保存せずに終了」など | ボタン（危険） | 押す → 終了（`app_quit`） | 失うものに合わせた文言 |

### トースト（Toasts） `app.toast`

| 項目 | 内容 |
| --- | --- |
| コード | `App.tsx` › `App` の `.toasts`、出し方は `shared/notifications/store.ts` › `toast` |
| 状態 | 4秒（エラーは8秒）で消える。押しても消える。自動化の結果もトーストで出す |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `app.toast` | トースト | 表示 | 押す → 消す | info・success・error で色が違う |

## キー（全体）

キー一覧（?）の「全体」「一覧」から、ここに関わるものです。ワークスペースのキーは [05-workspace.md](05-workspace.md)、入力欄のキーは [06-session.md](06-session.md) に書きます。

| キー | 結果 |
| --- | --- |
| ⌘P・⌘K | クイックオープン（文字を入れるとファイルも） |
| ⇧⌘P・:・F1 | コマンドパレット |
| ⌘N | 新しい作業 |
| ⌘B | サイドメニュー |
| ⇧⌘I | アシスタント |
| f・⌘L | ヒント |
| ⌘0 | サイドメニューへ移る（隠れていれば出す） |
| ⌘[・⌘] | 戻る・進む |
| ⌃⌘1〜8 | 画面 |
| ⌘, | 設定 |
| ? | キー一覧 |
| j・k・↓↑／gg・G／Enter・o・l | 一覧の次・前／先頭・末尾／開く |
| / | 画面の検索欄（なければクイックオープン） |
| Esc | 入力欄から抜ける・入力途中のキーを取り消す |
| g d・g w・g p・g u・g r・g s・g t・g m・g b・g f・g a・g , | ホーム・ワークスペース・プロジェクト・使用量・ルール・スキル・ツール・メモリ・プレイブック・エージェント・自動化・設定（`shared/keymap.ts` › `GO_KEYS`） |

⌘T・⇧⌘T・⌘D・⌘W・⌘J・⌘L・⇧⌘↩・⇧⌘[ ]・⌥⌘[ ] は macOS のメニューのショートカットです（`App.tsx` では扱いません）。

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 「新しい作業」の入口ごとに、最初のプロジェクトの決め方が違う**（DEC-20261212-new-work-dialog で直した。入口は `openNewWorkForSelected` にそろえ、既定はダイアログが1か所で決める）。サイドメニューのボタンは、選んでいるプロジェクト（選んでいなければ稼働中の多いもの）を渡す。⌘N・細い列・右クリックは、選んでいるものだけを渡す（選んでいなければ渡さない）。タブがないときのボタンは何も渡さない。空のペインの「新しい作業」はダイアログを開かずにプロジェクトの画面へ移る（05-workspace.md 点検メモ 1）。
- [ ] **2. 1文字のキーを切っても、キー一覧の多くは変わらない**。vim キーをオフにするとバッジが出るだけで、効かなくなるキー（j・k・g＋文字・f・/・?）も表に残る。
- [ ] **3. ステータスラインの「対応待ち」は、1件と2件以上で行き先が違う**（DEC-20261206-open-single-waiting）。ホバーの文で区別しているが、見た目は同じ。
