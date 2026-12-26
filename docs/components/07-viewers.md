# ファイル・シェル・ページのペイン（Viewer panes） `view`

ビューアは、ファイルや差分を会話の隣で読み、必要な場所へ移動するための画面です。写真は撮影用の架空リポジトリで、会話と未ステージの差分を並べた例です。

## 画面から読む

![ファイル・シェル・ページのペインの参考画面：領域と操作を確認する](../screenshots/2026-12-20-changes.jpg)

1. ファイル表示、変更レビュー、ページ、シェルは役割と閉じたときの動作が異なります。
2. 差分では比較基準、staged・unstaged・untrackedの区別を確認します。
3. 表示した内容をHTMLとして実行せず、巨大・binary・読取失敗を別表示にします。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。セッション以外のペインの中身と、チャット・ファイルで共通に使う検索・コメントを書きます。ペインの枠と共通操作（⋯・最大化・閉じる）は [05-workspace.md](05-workspace.md) の `ws.pane-tools` にあります。

| 項目 | 内容 |
| --- | --- |
| ルート | ペインの中身 `{ view: { type: "file" | "changes" | "task" | "page" } }`・`{ shell }` |
| コード | `src/features/workspace/ViewPane.tsx` › `ViewPane`・`PaneBar`・`PageViewPane`。`workspace/ShellPane.tsx` › `ShellPane`・`ShellSide`。`features/viewer/*`・`features/find/*`・`features/comments/*` |
| 入口 | 変更の一覧のファイル・チャットのファイルの参照・⋯の「ファイル」「シェル」「エディタ」・空のペイン・サイドメニューの⌘クリック |
| データ | `file_view`（読み取りだけ。書き換えられたら読み直す）・`git_changes`・`git_diff`・`shell_list` |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S03。DEC-20261126-non-terminal-panes・DEC-20261127-editor-pane・DEC-20261129-file-viewers・DEC-20261129-safe-html-view・DEC-20261129-view-text-files・DEC-20261201-chat-terminal-search・DEC-20261203-pages-in-tabs・DEC-20261204-markdown-comments・DEC-20261204-single-header-row・DEC-20261205-copy-chat-code |

## 領域の並び

```text
ファイルのペイン view.file
├ 見出し（アイコン・ファイル名・⋯・最大化・閉じる）
├ ファイルの帯 view.file.bar      … 戻る・種類・大きさ・コメントの送り先・原文・ブラウザ・編集・Finder
└ 中身：Markdown view.md／CSV view.csv／PDF view.pdf／画像 view.image／HTML view.html／テキスト view.code

変更レビューのペイン view.changes   … 一覧、または選んだファイルの差分 view.diff（一覧に戻れる）
タスクのペイン                       … 04-task.md
ページのペイン view.page             … 中身は各ページのファイル
シェル・エディタのペイン view.shell
└ 右パネル view.shell-side

共通：検索バー view.find・コメント view.comment
```

## 領域

### ファイルのペイン（File view） `view.file`

作業フォルダの中のファイルを、読み取り専用で見るペインです。Markdown・CSV・PDF・画像・HTML は整えて見せ、ほかの文字のファイルは行番号を付けてそのまま見せます（DEC-20261129-file-viewers・DEC-20261129-safe-html-view・DEC-20261129-view-text-files）。エージェントやエディタが書き換えたら、自動で読み直します。

| 項目 | 内容 |
| --- | --- |
| コード | `ViewPane.tsx` › `ViewPane`（`type: "file"`）、中身は `viewer/FileView.tsx` › `FileView`（目印：`.file-code`）。種類は `viewer/model.ts` |
| 部品 | `ui.Button`・`ui.Loading`・`ui.MarkdownFile` |
| データ | `file_view`（`knownRev` で差分だけ）・`open_in_app` |
| 状態 | 読めなくなったら「ファイルなし（前回の内容）」か「…（前回の内容）」で前の内容を残す。空のファイルは「空」 |
| 関連 | DEC-20261129-file-viewers・DEC-20261129-safe-html-view・DEC-20261129-view-text-files・DEC-20261204-markdown-comments |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.file.head` | ファイル名 | 表示 | ホバー → パス | 右にペインの共通操作 |
| `view.file.back` | 前のファイルへ戻る | ボタン | 押す → 前に見ていたファイル（20件まで） | 文書の中のリンクで移ったとき |
| `view.file.meta` | 種類・大きさ・文字コード・更新 | 表示 | — | 文字コードは UTF-8 以外のときだけ |
| `view.file.dest` | コメントの送り先 | 選択 | 選ぶ → 送り先のセッションを変える | Markdown にコメントを付けたとき。ホバー → 「コメントは送り先の入力欄にあります」 |
| `view.file.dest-open` | » | ボタン | 押す → 送り先のセッションを開く | 同上 |
| `view.file.source` | `</>`（原文）／◉（プレビュー） | ボタン | 押す → 整えた表示と元の文字を切り替える | 整えて見せる種類のとき。ホバー → 「原文」「プレビュー」（DEC-20261212-merge-status-into-input） |
| `view.file.browser` | 地球のアイコン | ボタン | 押す → macOS で .html を開くアプリで開く（スクリプトも動く） | HTML のとき。ホバー → 「ブラウザで開く」（DEC-20261212-merge-status-into-input） |
| `view.file.edit` | ✎ | ボタン | 押す → yoke のエディタ（nvim/vim）で開く | ホバー → 「編集」（DEC-20261212-merge-status-into-input） |
| `view.file.finder` | フォルダのアイコン | ボタン | 押す → Finder でそのファイルを選んだ状態で開く | どの種類のファイルでも、編集の隣にいつも出す（DEC-20261218-reveal-in-finder）。読めないときは失敗の文の横にも出す。ホバー → 「Finder で表示」（DEC-20261212-merge-status-into-input） |

### Markdown（Markdown） `view.md`

| 項目 | 内容 |
| --- | --- |
| コード | `FileView.tsx` › `MarkdownDoc`、表示は `ui.MarkdownFile`。画像は `DocImage` |
| 状態 | HTML として解釈しない。作業フォルダの外の画像・外部の画像は「[画像: …（外部の画像は読み込みません）]」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.md.link` | ファイルの参照・見出しへのリンク | リンク | 押す → 同じペインで開く／見出しへ移る。⌥クリック → エディタ。ファイルの⌘クリック → 新しいタブで開く | 作業フォルダにないものはリンクにしない。⌘クリックは元の表示・戻る履歴を保ち、表示中のファイルも別のタブに開く（DEC-20261212-cmd-click-new-tab） |
| `view.md.frontmatter` | frontmatter の表 | 表示 | — | 先頭に frontmatter があるとき（DEC-20261202-skill-preview） |
| `view.md.comment` | 選んだ文字へのコメント | — | 文字を選ぶ → 「コメント」（`view.comment`） | 稼働中のセッションがあるとき |

### CSV（CSV） `view.csv`

見出しと行番号を固定し、見える行だけを描きます。絞り込み・並べ替えは表示だけで、ファイルは変えません。

| 項目 | 内容 |
| --- | --- |
| コード | `viewer/CsvView.tsx` › `CsvView` |
| 状態 | 0行は「空」。引用符が閉じていなければ「引用符が閉じていません」。絞り込んで0件は「一致なし」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.csv.filter` | 「絞り込み」 | 入力欄 | 書く → 行を絞る | |
| `view.csv.header` | 「1行目は見出し」 | 切替 | 入れる・外す → 1行目を見出しにする | |
| `view.csv.sort` | 列の見出し | ボタン | 押す → その列で並べ替える（押すたびに ▲・▼） | 数の列は数として並べる |
| `view.csv.cell` | セル | 行 | 押す → 中身を下に開き、その行を色付けする。「セルの内容を閉じる」で閉じる | 選んだ行は行番号ごと色を変える |

### PDF（PDF） `view.pdf`

pdf.js を要るときに読み込み、画面の近くのページだけを描きます。PDF の中のスクリプト・フォーム・外部リンクは扱いません。

| 項目 | 内容 |
| --- | --- |
| コード | `viewer/PdfView.tsx` › `PdfView`（遅れて読み込む） |
| 状態 | 読み込み中は「PDFを読み込み中」。壊れていれば「PDFが壊れているため表示できません。」。パスワード付きは表示しない |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.pdf.prev` | 「前のページ」 | ボタン | 押す → 前のページ | |
| `view.pdf.next` | 「次のページ」 | ボタン | 押す → 次のページ | |
| `view.pdf.zoom-out` | 「縮小」 | ボタン | 押す → 小さく | |
| `view.pdf.zoom-in` | 「拡大」 | ボタン | 押す → 大きく | |
| `view.pdf.fit` | 「幅に合わせる」 | ボタン | 押す → ペインの幅に合わせる | |

### 画像（Image） `view.image`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.image.toggle` | 実際の大きさ／画面に合わせる | ボタン | 押す → 切り替える | 壊れていれば「画像を表示できません（壊れている可能性があります）」 |

### HTML（HTML） `view.html`

中身は信頼しない表示データなので、スクリプトは動かしません。sandbox の iframe（allow-scripts なし）に渡し、外部への読み込みも止めます（DEC-20261129-safe-html-view）。

| 項目 | 内容 |
| --- | --- |
| コード | `viewer/HtmlView.tsx` › `HtmlView`。下ごしらえは `htmlPrepare.ts` |
| 状態 | 準備中は「HTMLを準備中」。取り除いたものがあれば「すべて動かすときは「ブラウザ」で開いてください」（ブラウザのボタンは地球のアイコン。DEC-20261212-merge-status-into-input） |

### テキスト（Code / text） `view.code`

| 項目 | 内容 |
| --- | --- |
| コード | `FileView.tsx` › `TextDoc`（目印：`.file-code`）。画像は `ImageDoc` |
| 状態 | 行番号付き。行を指定して開いたら、その行を強調してスクロールする |

### 変更レビューのペイン（Changes review） `view.changes`

セッション・作業フォルダの変更を見るペインです。選択がないときは右パネル（`pane.side.changes`）と同じ一覧を出します。右パネルかこのペインでファイルを選ぶと、そのファイルの差分だけを先頭に出し、一覧や Git の操作バーを重ねません。「一覧に戻る」で選択を外すと同じペインで一覧に戻ります（DEC-20261212-changes-list-and-diff）。ステータスの変更は人の判断で行います（DEC-20261126-review-to-done）。

| 項目 | 内容 |
| --- | --- |
| コード | `ViewPane.tsx` › `ViewPane`（`type: "changes"`）、中身は `sessions/changes/ChangesPanel.tsx` › `ChangesPanel`（`onPick` なし）。差分は `ui.UnifiedDiff`、行へのコメントは `comments/DiffComments.tsx` › `DiffComments` |
| データ | `git_changes`・`git_diff`・`git_op`（stage_hunk・unstage_hunk・discard_hunk） |
| 状態 | 選んだファイルと差分の種類はペインごとに覚える。同じ対象の自動更新中は表示済みの差分を保ち、結果が届いてから更新する。別の作業場所・リポジトリ・ファイル・差分の種類に切り替えたら、前の差分とハンクの操作は隠す。差分を読めなければ失敗の枠 |
| 関連 | DEC-20261126-non-terminal-panes・DEC-20261126-review-to-done・DEC-20261205-right-panel-and-changes-pane・DEC-20261212-changes-list-and-diff・DEC-20261223-diff-line-comments |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.changes.list` | 変更の一覧・Git の操作 | — | `pane.side.changes.*`・`pane.side.git.*` と同じ | ファイルを選んでいないとき |
| `view.diff.back` | 「一覧に戻る」 | ボタン | 押す → 同じペインで一覧を出す | ファイルを選んでいるとき |
| `view.diff.refresh` | 更新 | ボタン | 押す → 選んだ差分を読み直す | ファイルを選んでいるとき |
| `view.diff.path` | 選んだファイルのパス | 表示 | — | |
| `view.diff.dest` | コメントの件数・送り先・» | 選択・ボタン | `view.file.dest`・`view.file.dest-open` と同じ | 差分にコメントを付けたとき（DEC-20261223-diff-line-comments） |
| `view.diff.open-in` | 外部アプリで開く ▾ | ボタン | 押す → 既定のエディタで開く。▾ → アプリを選ぶ | |
| `view.diff.kind` | 「ステージ済み」「未ステージ」「未追跡」「基準から」 | バッジ | — | |
| `view.diff.note` | ハンクの注記 | 表示 | — | ハンクの操作ができないときの理由 |
| `view.diff.hunk-stage` | ＋ | ボタン | 押す → このハンクだけステージ | 未ステージの差分。ホバー → 「この部分だけステージ」（DEC-20261212-merge-status-into-input） |
| `view.diff.hunk-discard` | ↺ | ボタン（危険） | 押す → 確認のあと、このハンクを作業ツリーから戻す | 未ステージの差分。ファイルの行の破棄と同じ記号（DEC-20261212-merge-status-into-input） |
| `view.diff.hunk-unstage` | − | ボタン | 押す → このハンクのステージを外す | ステージ済みの差分（DEC-20261212-merge-status-into-input） |
| `view.diff.hunk-open` | この位置をエディタで開く | ボタン | 押す → エディタのその行 | |
| `view.diff.comment` | 行へのコメント（吹き出し） | ボタン | 押す → その行に書く欄を開く（付けてある行なら直す） | 行にマウスを乗せたとき、行番号の左に1つ。稼働中のセッションがあるとき。書きかけの間は出さない（DEC-20261223-diff-line-comments） |
| `view.diff.body` | 差分 | 表示 | 文字を選ぶ → 「コメント」（`view.comment`） | 大きすぎる・バイナリ・途中までは、その旨を出す |

### ページのペイン（Page pane） `view.page`

ページ（ダッシュボード・プロジェクトなど）をペインに出します。ペインの中で押したリンクによるページの移動は、そのペインの中で行います（DEC-20261203-pages-in-tabs）。ページの見出し行（PageHead のボタン・絞り込み）は、ペインの見出しの行に入れます（DEC-20261204-single-header-row）。

| 項目 | 内容 |
| --- | --- |
| コード | `ViewPane.tsx` › `PageViewPane`・`PaneBar`、中身は `app/pages.tsx` › `renderPage` |
| データ | `project_list`・`task_get`（見出しとタブに名前を出すため） |
| 状態 | タブにペインが1つのときは、ペインの名前を出さず、ページの見出し行と ⋯ を1行にまとめる。並ぶときは名前・⋯・最大化・閉じるの行を上に置く |

### シェル・エディタのペイン（Shell / editor pane） `view.shell`

作業フォルダで、ユーザーのログインシェルかエディタ（nvim/vim）を開くペインです。ペインを閉じるとシェルも終わります（実行中のプロセスや未保存のファイルがあれば確認します）。

| 項目 | 内容 |
| --- | --- |
| コード | `workspace/ShellPane.tsx` › `ShellPane`、端末は `terminal/TerminalView.tsx` |
| 部品 | `ui.Pill`・`ui.StatusDot`・`ui.Button` |
| データ | `shell_list`（3秒ごと）・`shell_terminate_leftovers` |
| 状態 | アプリの再起動前のシェルは「終了（アプリの再起動前）」で開き直せる |
| 関連 | DEC-20261127-editor-pane |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.shell.kind` | 「シェル」「エディタ」 | バッジ | — | シェルは名前を括弧で添える（例：シェル（zsh））。狭いペインでもこれは消さない |
| `view.shell.label` | 名前・作業フォルダのパス | 表示 | ホバー → 名前とパス | |
| `view.shell.busy` | 前面のプロセス | 表示 | — | 動いているとき。エディタでは閉じる前に確認すること |
| `view.shell.ended` | 「終了（コード n）」 | 表示 | — | 終わったとき |
| `view.shell.leftover` | 「残り n を終了」 | ボタン（危険） | 押す → 確認のあと、残ったプロセスに終了を送る | 子プロセスが残ったとき |
| `view.shell.reopen` | ↻ | ボタン（主） | 押す → 同じ場所で開き直す | 終わったとき。ホバー → 「開き直す」（DEC-20261212-merge-status-into-input） |
| `view.shell.close` | × | ボタン | 押す → ペインを閉じる | 終わったとき。ホバー → 「閉じる」（DEC-20261212-merge-status-into-input） |
| `view.shell.state` | 「待機中」「実行中: …」「未保存 n」「保存済み」「終了」 | 表示 | — | 状態行 |
| `view.shell.interrupt` | ■ | ボタン | 押す → Ctrl-C を送る。失敗はトースト（DEC-20261212-toast-failed-actions） | シェルが動いているとき。ホバー → 「中断（Ctrl-Cを送る）」（DEC-20261212-merge-status-into-input） |
| `view.shell.quit` | 「終了」 | ボタン（危険） | 押す・⌘W → 終了してペインを閉じる | |

### シェルの右パネル（Shell side） `view.shell-side`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.shell-side.target` | 「シェル」「エディタ」＋名前 | 表示 | ホバー → パス | |
| `view.shell-side.changes` | 変更の一覧・Git の操作 | — | `pane.side.changes.*`・`pane.side.git.*` と同じ（ファイルを押すと差分は一覧の中に出す） | 「変更」のとき。「ファイル」ではシェルの作業フォルダのツリー（05-workspace.md の `ws.side.files`。DEC-20261221-workspace-files-tab） |

### 検索バー（Find bar） `view.find`

チャットと端末で同じ見た目・同じキーの検索です（DEC-20261201-chat-terminal-search）。チャットでは、閉じているツールの出力・思考・たたんだ見出しの中にも一致を数え、移ったときに開きます。端末では、TUI の代替画面のときは見えている範囲だけを探します。

| 項目 | 内容 |
| --- | --- |
| コード | `find/FindBar.tsx` › `FindBar`、チャットは `find/ChatFind.tsx`、端末は `find/TermFind.tsx`、状態は `find/store.ts` |
| 出る条件 | ⌘F（フォーカス中のチャット・端末）。ほかの画面では、その画面の検索欄に移る |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.find.input` | 「検索」 | 入力欄 | Enter → 次。⇧Enter → 前。Esc → 閉じて元の場所へ | 一致の数を出す |
| `view.find.case` | 「大文字と小文字を区別」 | 切替 | 押す → 区別する／しない | |
| `view.find.regex` | 「正規表現」 | 切替 | 押す → 正規表現で探す | 式が誤っていれば「式の誤り」 |
| `view.find.prev` | 「前 (⇧↩)」 | ボタン | 押す → 前の一致 | |
| `view.find.next` | 「次 (↩)」 | ボタン | 押す → 次の一致 | |
| `view.find.close` | 「閉じる (Esc)」 | ボタン | 押す → 閉じる | |

### コメント（Comments） `view.comment`

Markdown か差分の文字を選んでコメントを付け、入力欄の本文と1通にまとめて送ります（引用＋コメントの一覧。DEC-20261204-markdown-comments）。チャットの返答・計画の確認カード・ファイル表示の Markdown・変更の差分で使えます。差分では行を指しても付けられ、消した行は「変更前の n 行目」と伝えます（DEC-20261223-diff-line-comments）。書く欄と「コメント」のボタンはアプリに1つです。

| 項目 | 内容 |
| --- | --- |
| コード | `comments/Comments.tsx` › `CommentHost`・`CommentChips`・`useCommentable`・`useCommentPaint`。まとめ方は `comments/model.ts`、置き場所は `comments/store.ts`、送り先（ファイル表示・差分）は `comments/dest.tsx` › `useCommentDest` |
| データ | 画面の中だけ（送るまでセッションごとの箱に置く） |
| 状態 | 付けた範囲を色で示す。送るか外すまで残る |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `view.comment.button` | 「コメント」 | ボタン | 押す → 書く欄を開く | 文字を選んだとき、そのそばに出す。ホバー → 「選んだ部分にコメントを付けます」 |
| `view.comment.input` | 書く欄 | 入力欄 | Enter → 決める。⇧Enter → 改行。Esc → やめる | 上に引用。差分では行番号も出す |
| `view.comment.save` | 「追加」／「保存」 | ボタン | 押す → コメントを付ける／直す | |
| `view.comment.cancel` | 「やめる」 | ボタン | 押す → 閉じる | |
| `view.comment.chip` | コメントの札 | 表示 | 押す → 直す。× → 外す | 入力欄の「添えるもの」・計画のカードに並べる |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. シェルの「中断」の失敗を捨てている**（DEC-20261212-toast-failed-actions で直した。失敗はトースト）。`ShellPane` の「中断」は `session_stop` の失敗を `.catch(() => {})` で捨てる。セッションの「中断」は失敗をトーストで出す。
- [x] **2. 「Finder」のボタンは英語のまま**（DEC-20261213-consistent-terms で、アプリの名前なので訳さないと決めた（変えていない））。ファイルの帯の「Finder」は `tr()` を通さない固定の文字（アプリの名前なので、意図どおりかもしれない）。ほかのボタンは「編集」「ブラウザ」と動詞・名詞の日本語。
