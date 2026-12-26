# プロジェクト（Projects） `proj`

プロジェクトは対象のリポジトリ・作業フォルダ・タスクをまとめる場所です。写真はタスクのタブを開いたデモで、フォルダの登録とタスクの管理を分けて読めます。

## 画面から読む

![プロジェクトの参考画面：領域と操作を確認する](../screenshots/2026-12-20-project.jpg)

1. タブでタスク・課題・ファイル・文脈・設定を切り替えます。
2. タスクの行から詳細や会話へ移動し、「新しい作業」で次の依頼を作ります。
3. プロジェクトのアーカイブと、元の作業ファイルの削除は区別します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。プロジェクトの一覧・詳細（タブ）と、プロジェクト・作業フォルダを作るダイアログを書きます。タスクの作成は共通の「新しい作業」（[14-dialogs.md](14-dialogs.md)）、タスク詳細は [04-task.md](04-task.md) です（DEC-20261212-unify-new-work）。

| 項目 | 内容 |
| --- | --- |
| ルート | `{ screen: "projects" }`・`{ screen: "project", id }` |
| コード | `src/features/projects/Projects.tsx` › `Projects`・`ProjectDetail`・`ProjectSettings`。`ProjectRepos.tsx` › `StartFromFolder`・`CreateProject`・`ProjectRepoSettings`。`UnitPanel.tsx` › `UnitPanel`・`CreateUnit`・`UnitPlanView`・`MoveUnit`・`RemoveUnit`。`WorktreePanel.tsx`・`IssuesPanel.tsx`・`ProjectFiles.tsx`・`ProjectEditor.tsx`・`context/ContextPanel.tsx` |
| 入口 | サイドメニューの「プロジェクト」・g p・クイックオープン・ダッシュボードの「プロジェクトを作成」 |
| データ | `project_list`・`project_get`・`task_list`・`project_sources`・`project_plan`・`project_create`・`project_update`・`project_archive`・`project_restore`・`project_set_base`・`project_add_repos`・`project_remove_repo`・`unit_*`・`project_set_home`・`context_check`・`shell_list` |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S02。DEC-20261127-start-from-issue・DEC-20261127-issues-in-app・DEC-20261127-archive-instead-of-status・DEC-20261128-prune-weak-features・DEC-20261129-project-files-tab・DEC-20261129-view-text-files・DEC-20261129-project-page-editor・DEC-20261203-read-only-main-clone・DEC-20261204-single-header-row・DEC-20261205-instruction-file-diagnosis・DEC-20261213-archive-projects |

## 領域の並び

```text
プロジェクトの一覧 proj.list
├ 見出し行（アーカイブ済み・作成）
└ 一覧の表（行を押すと詳細）

プロジェクトの詳細 proj.detail
├ 見出し行 proj.detail.head       … 作業フォルダ・ブランチ・リポジトリの数・外部アプリ・変更・新しい作業
├ 作業フォルダの案内 proj.detail.unit-notice
└ タブ
  ├ タスク proj.tasks
  ├ 課題 proj.issues
  ├ ファイル proj.files
  ├ エディタ proj.editor
  ├ 作業フォルダ proj.units
  ├ 旧作業フォルダ proj.worktrees
  ├ 文脈 proj.context
  └ 設定 proj.settings              … リポジトリ・基本

ダイアログ：新しいプロジェクト proj.create・新しい作業フォルダ proj.create-unit・作業フォルダを移す proj.move-unit・作業フォルダを片付ける proj.remove-unit・アーカイブの確認 proj.archive
```

## 領域

### プロジェクトの一覧（Project list） `proj.list`

| 項目 | 内容 |
| --- | --- |
| コード | `Projects.tsx` › `Projects` |
| 部品 | `ui.PageHead`・`ui.Card`・`ui.Empty`・`ui.Pill`・`ui.Button`・`ui.ErrorBox`・`ui.Loading` |
| データ | `project_list`（`includeArchived`） |
| 状態 | 読み込み中・失敗（再試行）。0件は「プロジェクトなし」と「プロジェクトを作成」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.list.archived` | 「アーカイブ済み」 | 切替 | 入れる → アーカイブしたプロジェクトも出す（DEC-20261213-archive-projects） | |
| `proj.list.create` | 「作成」 | ボタン（主） | 押す → 新しいプロジェクトのダイアログ（`proj.create`）。作ると詳細へ | |
| `proj.list.row` | プロジェクトの行 | 行 | 押す → プロジェクトの詳細 | |
| `proj.list.row.name` | 名前・タグ | 表示 | — | 「アーカイブ済み」「フォルダなし」のバッジ（切替と同じ言葉。DEC-20261213-consistent-terms・DEC-20261213-oss-release-docs） |
| `proj.list.row.folder` | 「フォルダ」 | 表示 | ホバー → 作業フォルダのパス | 作業フォルダがあればそのパス |
| `proj.list.row.repos` | 「リポジトリ」 | 表示 | ホバー → リポジトリの一覧 | |
| `proj.list.row.counts` | 「タスク」「レビュー待ち」「稼働中」 | 表示 | 見出しのホバー → 数え方 | |

### 見出し行（Project header） `proj.detail.head`

プロジェクトの名前はタブ（並ぶときはペインの見出し）に出すので、ここには出しません（DEC-20261204-single-header-row）。

| 項目 | 内容 |
| --- | --- |
| コード | `Projects.tsx` › `ProjectDetail` の `PageHead`（目印：`.page-meta`） |
| 部品 | `ui.Branch`・`ui.Pill`・`workspace/PaneTools` › `OpenInMenu`・`workspace/ViewOpenMenu` |
| データ | `project_get`（homeUnit・git・repos・unaddedRepos） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.detail.head.home` | 作業フォルダのパス・ブランチ | 表示 | ホバー → 作業フォルダの説明 | 既定の作業フォルダがあるとき。なければフォルダのパスと Git の状態（±n） |
| `proj.detail.head.repos` | 「n リポジトリ」・「リポジトリなし」・「未追加 n」 | 表示・バッジ | ホバー → リポジトリの一覧 | |
| `proj.detail.head.open-in` | 外部アプリで開く ▾ | ボタン | 押す → 既定のエディタで開く。▾ → アプリを選ぶ | フォルダがあるとき |
| `proj.detail.head.changes` | 「変更」 ▾ | ボタン | 押す → 変更レビューを開く（`ws.open-menu`） | リポジトリがあるとき |
| `proj.detail.head.new-work` | 「新しい作業」 | ボタン（主） | 押す → 共通の新しい作業のダイアログ（このプロジェクト） | リポジトリがない場合もタスクだけ作成できる（DEC-20261212-unify-new-work） |

### アーカイブの案内（Archived notice） `proj.detail.archived-notice`

アーカイブしたプロジェクトの詳細だけに出します（DEC-20261213-archive-projects）。

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.detail.archived-notice` | 「アーカイブしたプロジェクトです。…」 | 案内 | — | `archivedAt` があるとき。見出し行とタスクの「新しい作業」は押せない。作業フォルダの案内は出さない |
| `proj.detail.archived-notice.restore` | 「戻す」 | ボタン | 押す → `project_restore`。結果はトースト | |

### 作業フォルダの案内（Working folder notice） `proj.detail.unit-notice`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.detail.unit-notice.text` | 「既定の作業フォルダがありません…」／「本線のクローンを直接使っています…」 | 表示 | — | 既定の作業フォルダがなく、リポジトリがあり、アーカイブしていないとき |
| `proj.detail.unit-notice.see` | 「作業フォルダを見る」 | ボタン | 押す → 作業フォルダのタブ | 作業フォルダが1つ以上あるとき |
| `proj.detail.unit-notice.create` | 「作業フォルダを作成」 | ボタン | 押す → `proj.create-unit`（既定にする） | |

### タブ（Tabs） `proj.detail.tabs`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.detail.tabs` | 「タスク」「課題」「ファイル」「エディタ」「作業フォルダ」「旧作業フォルダ」「文脈」「設定」 | タブ | 押す・⌥⌘[ ] → そのタブ | 選んだタブはプロジェクトごとに覚える。「作業フォルダ」はリポジトリがあるとき、「旧作業フォルダ」は以前の方式のものがあるとき。エディタが動いていれば「エディタ ●」 |

### タスク（Tasks） `proj.tasks`

| 項目 | 内容 |
| --- | --- |
| コード | `Projects.tsx` › `ProjectDetail`（`tab === "tasks"`） |
| データ | `task_list`（`archived: false` か `"all"`） |
| 状態 | 0件は「タスクなし」と「新しい作業」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.tasks.archived` | 「アーカイブ済み」 | 切替 | 入れる → アーカイブしたタスクも出す | DEC-20261127-archive-instead-of-status |
| `proj.tasks.create` | 「新しい作業」 | ボタン | 押す → `dlg.new-work`（このプロジェクト） | 見出し行・空の一覧も同じ画面。作業場所を後で選ぶこともできる（DEC-20261212-unify-new-work） |
| `proj.tasks.row` | タスクの行 | 行 | 押す → タスク詳細 | アーカイブしたものは薄く、「アーカイブ済み」のバッジ |
| `proj.tasks.row.cols` | 「タスク名」「セッション」「状況」「更新」 | 表示 | — | 状況は「対応待ち n」「稼働中 n」のバッジ |

### 課題（Issues） `proj.issues`

プロジェクトの GitHub リポジトリ（gh）と、設定した Backlog のプロジェクトの課題・PR を読みます。取得だけで、課題の更新はしません。本文は信頼しない表示データです（DEC-20261127-issues-in-app）。

| 項目 | 内容 |
| --- | --- |
| コード | `IssuesPanel.tsx` › `IssuesPanel` |
| データ | 課題の一覧・詳細の IPC（gh・Backlog）・`ai_work_load_shell_env`（BACKLOG_API_KEY を読み込む） |
| 状態 | 0件は「課題なし」。Backlog の API キー・スペース・プロジェクトキーがないときは、その旨と次の操作。デモでは使えない |
| 関連 | DEC-20261127-start-from-issue・DEC-20261127-issues-in-app |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.issues.source` | GitHub／Backlog | 切替 | 選ぶ → 取得元を変える | |
| `proj.issues.repo` | 「リポジトリ」 | 選択 | 選ぶ → そのリポジトリの課題 | GitHub のとき |
| `proj.issues.kind` | 課題／PR | 切替 | 選ぶ → 種類を変える | GitHub のとき |
| `proj.issues.backlog-project` | 「Backlogのプロジェクト」 | 選択 | 選ぶ → そのプロジェクトの課題 | Backlog のとき |
| `proj.issues.keys` | プロジェクトキーの編集・「保存」 | ボタン・入力欄 | 押す → キーの欄を開く。書いて「保存」 | Backlog のとき |
| `proj.issues.state` | 「状態」（未完了・完了・すべて） | 選択 | 選ぶ → 絞る | |
| `proj.issues.mine` | 「自分の担当」 | 切替 | 入れる → 自分の担当だけ | |
| `proj.issues.search` | 「検索」 | 入力欄 | 書く → 絞る | |
| `proj.issues.refresh` | 「再取得」 | ボタン | 押す → 読み直す | |
| `proj.issues.load-key` | 「読み込む」 | ボタン | 押す → ログインシェルの設定から BACKLOG_API_KEY を読む（値は保存しない） | キーがないとき |
| `proj.issues.row` | 課題の行 | 行 | 押す → 右に詳細 | |
| `proj.issues.browser` | 地球のアイコン | ボタン | 押す → 課題をブラウザで開く。失敗はトースト（DEC-20261212-toast-failed-actions） | 詳細。ホバー → 「ブラウザで開く」（DEC-20261212-merge-status-into-input） |
| `proj.issues.start` | 「新しい作業」 | ボタン | 押す → 課題の題名と URL を入れて新しい作業を開く | 詳細 |
| `proj.issues.ask` | 「アシスタント」 | ボタン（主） | 押す → アシスタントの入力欄に依頼を入れる（送信は人） | 詳細 |
| `proj.issues.tasks` | 関係するタスク | リンク | 押す → タスク詳細 | その課題で作ったタスクがあるとき（「作業あり」） |

### ファイル（Files） `proj.files`

設定されている場所（基準フォルダ・リポジトリ・CLI の指示や設定）と、その中のツリーです。ファイルは右に読み取り専用で出します（DEC-20261129-project-files-tab・DEC-20261129-view-text-files）。

| 項目 | 内容 |
| --- | --- |
| コード | `ProjectFiles.tsx` › `ProjectFiles`、ツリーの行は `TreeView.tsx` › `TreeChildren`（ワークスペースの右パネルの「ファイル」と共用。DEC-20261221-workspace-files-tab）、表示は `viewer/FileView.tsx`（07-viewers.md） |
| 状態 | フォルダの中身は開いたときに読む。多いと「以下省略」。空は「空のフォルダ」。作業フォルダの外へのリンクは開けない |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.files.place` | 「場所」の見出し | 表示 | — | 基準フォルダ・リポジトリ・CLI の指示や設定 |
| `proj.files.node` | フォルダ・ファイルの行 | 行 | 押す → フォルダを開く／ファイルを右に表示 | .gitignore の対象は薄く |
| `proj.files.open-ws` | 「ワークスペースで開く」 | ボタン | 押す → ファイルのペインで開く | |
| `proj.files.finder` | 「Finderで表示」 | ボタン | 押す → Finder | |
| `proj.files.close` | 「表示を閉じる」 | ボタン | 押す → 右の表示を閉じる | |

### エディタ（Editor） `proj.editor`

基準フォルダ・リポジトリを、ユーザーのエディタ（nvim/vim）でページの中に開きます。画面を移っても動き続けます（DEC-20261129-project-page-editor）。

| 項目 | 内容 |
| --- | --- |
| コード | `ProjectEditor.tsx` › `ProjectEditor` |
| データ | `shell_list` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.editor.where` | 「エディタで開く場所」 | 選択 | 選ぶ → 開く場所 | |
| `proj.editor.open` | 「開く」／↻ | ボタン | 押す → エディタを開く。開き直すときは ↻（ホバー → 「開き直す」（DEC-20261212-merge-status-into-input）） | タブを押したとき自動で開く |
| `proj.editor.state` | 「動作中」「保存済み」「終了」 | 表示 | — | |
| `proj.editor.to-ws` | ◫ | ボタン | ホバー → 「ワークスペースで…」（DEC-20261212-merge-status-into-input）。押す → ワークスペースのペインへ移る（セッションやシェルと並べて使う） | |
| `proj.editor.quit` | 「終了」 | ボタン | 押す → エディタを終える（未保存があれば確認） | |

### 作業フォルダ（Working folders） `proj.units`

このプロジェクトの作業フォルダ（git worktree のまとまり）です。作るのは「新しい作業」の方式に一本化しました（DEC-20261128-prune-weak-features・DEC-20261203-read-only-main-clone）。

| 項目 | 内容 |
| --- | --- |
| コード | `UnitPanel.tsx` › `UnitPanel` |
| データ | `unit_list`・`project_set_home`・`unit_check_remove`・`unit_import` |
| 状態 | 0件は「作業フォルダなし」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.units.create` | 「作成」 | ボタン | 押す → `proj.create-unit` | ホバー → 作成先 |
| `proj.units.row` | 作業フォルダの行（「名前」「ブランチ」「今やること」「作成」） | 行 | — | 既定のものに「既定」のバッジ。リポジトリごとのブランチ、「フォルダなし」 |
| `proj.units.make-home` | 「既定にする」 | ボタン | 押す → このプロジェクトの既定にする | 既定でないとき |
| `proj.units.move` | 「移す」 | ボタン | 押す → `proj.move-unit` | |
| `proj.units.open-in` | 外部アプリで開く | ボタン | 押す → 既定のエディタ。▾ → アプリを選ぶ | |
| `proj.units.changes` | 「変更」 ▾ | ボタン | 押す → 変更レビュー | |
| `proj.units.remove` | 「片付ける」 | ボタン | 押す → `proj.remove-unit` | |
| `proj.units.import` | 未登録の作業フォルダ・「読み込む」 | ボタン | 押す → このプロジェクトに登録する（ファイルは変えない） | 作成先に未登録のものがあるとき |

### 旧作業フォルダ（Old working folders） `proj.worktrees`

以前の方式（DEC-20261125-worktree）で作った worktree の一覧と削除です。新しくは作りません。

| 項目 | 内容 |
| --- | --- |
| コード | `WorktreePanel.tsx` › `WorktreePanel` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.worktrees.row` | 行（「場所」「ブランチ」「基準」「状態」） | 行 | — | 「変更あり」「稼働中」「フォルダなし」 |
| `proj.worktrees.delete` | 「削除」 | ボタン（危険） | 押す → 確認のあと削除（ブランチは残る） | 変更・未追跡・稼働中のものは削除しない |

### 文脈（Context） `proj.context`

CLI が自分で読む指示ファイルの大きさと、見直しの候補です。直すときは yoke が中身を作り、差分と注意を見せてから、元の中身を残して保存します（DEC-20261205-instruction-file-diagnosis）。

| 項目 | 内容 |
| --- | --- |
| コード | `context/ContextPanel.tsx` › `ContextPanel` |
| データ | `profile_list`・`context_check`・`context_fix_plan`・`context_fix_apply` |
| 状態 | 指示ファイルがなければ「CLI が読む指示ファイルはありません」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.context.agent` | 「エージェント」 | 選択 | 選ぶ → そのエージェントで起動したときの読み込みで数える | 「エージェントなし（設定の既定）」も選べる（設定 `agentlessCliContext` で数える。DEC-20261212-agentless-repo-settings） |
| `proj.context.file` | 指示ファイルの行（「ファイル」「トークン」「読み込み」） | 行 | 押す → ワークスペースで開く | 「起動時」「条件つき」「読まない」「Git で共有しているファイル」「大きい」 |
| `proj.context.finding` | 見直しの候補（「大きな節」「ファイル間の重複」「見つからない取り込み」など） | 表示 | — | |
| `proj.context.fix` | 「直す」 | ボタン | 押す → 直し方のダイアログ（差分・注意）。「重複を消す」「取り込みを消す」「ライブラリへ移す」などを確かめて保存 | 直せる候補のとき |
| `proj.context.agent-link` | 「エージェントの「読み込む文脈」で見る」 | リンク | 押す → エージェントの画面 | |

### 設定（Settings） `proj.settings`

| 項目 | 内容 |
| --- | --- |
| コード | `ProjectRepos.tsx` › `ProjectRepoSettings`（リポジトリ）・`Projects.tsx` › `ProjectSettings`（基本） |
| 部品 | `ui.Card`・`ui.Field`・`ui.Button`・`ui.Modal`・`ui.Pill` |
| データ | `project_set_base`・`project_remove_repo`・`project_add_detected`・`project_add_repos`・`project_update`・`project_archive`・`project_restore`・`profile_list` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.settings.base` | 「基準フォルダ」 | 表示 | ホバー → CLAUDE.md・.claude/ の置き場であること | なければ「なし」 |
| `proj.settings.base-change` | 「変更」 | ボタン | 押す → フォルダを選んで基準フォルダにする | |
| `proj.settings.base-remove` | 「外す」 | ボタン | 押す → 基準フォルダを外す | 基準フォルダがあるとき |
| `proj.settings.repo` | リポジトリの行（「リポジトリ」「場所」） | 行 | — | 「フォルダなし」 |
| `proj.settings.repo-remove` | 「外す」 | ボタン | 押す → プロジェクトから外す（ファイルは変えない） | |
| `proj.settings.repo-detected` | 「未追加」のリポジトリ | ボタン | 押す → 追加する | 見つかった未追加のものがあるとき |
| `proj.settings.repo-add` | 「追加」 | ボタン | 押す → フォルダを選び、「リポジトリを追加」のダイアログで選んで追加 | |
| `proj.settings.name` | 「表示名」 | 入力欄 | 書く | |
| `proj.settings.tags` | 「タグ」 | 入力欄 | 書く（カンマ区切り） | |
| `proj.settings.adapter` | 「既定のCLI」 | 選択 | 選ぶ（未設定・Claude Code・Codex） | |
| `proj.settings.agent` | 「既定のエージェント」 | 選択 | 選ぶ | |
| `proj.settings.save` | 「保存」 | ボタン（主） | 押す → `project_update`。結果はトースト | 読んだときの版を条件にする |
| `proj.settings.archive` | 「アーカイブ」 | ボタン（危険） | 押す → `proj.archive` | アーカイブしていないとき |
| `proj.settings.restore` | 「戻す」 | ボタン | 押す → `project_restore`。結果はトースト | アーカイブ済みのとき（DEC-20261213-archive-projects） |

### 新しいプロジェクト（Create project） `proj.create`

本線の置き場のリポジトリから選び、プロジェクト名の作業フォルダも一緒に作ります。本線のクローンのブランチは変えません（DEC-20261203-read-only-main-clone）。

| 項目 | 内容 |
| --- | --- |
| コード | `ProjectRepos.tsx` › `CreateProject`。入口のボタンは `StartFromFolder` |
| 部品 | `ui.Modal`・`ui.Field`・`ui.Toggle`・`ui.Hint`・`ui.Button`・`UnitPanel.tsx` › `UnitPlanView` |
| データ | `project_sources`・`settings_get`・`settings_update`（置き場の追加）・`project_plan`・`unit_create`・`project_create` |
| 状態 | 「確認」で計画を出してから「作成」。作業フォルダを作るときは数分かかることがある |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.create.name` | 「名前」 | 入力欄 | 書く | |
| `proj.create.repos` | リポジトリの一覧 | 切替（チェック） | 選ぶ → プロジェクトに入れる | 本線の置き場が未設定ならその案内 |
| `proj.create.add-root` | 「置き場を追加」 | ボタン | 押す → フォルダを選び、設定の本線の置き場にも足す | |
| `proj.create.base` | 「基準フォルダ」 | 選択 | 選ぶ | 「なし」も選べる |
| `proj.create.with-unit` | 「作業フォルダを作る」 | 切替 | 入れる → 下の欄を出す | |
| `proj.create.slug` | 「作業フォルダ名」 | 入力欄 | 書く（英小文字・数字・- _ .） | 作成先のパスを下に出す |
| `proj.create.branch` | 「ブランチ」 | 入力欄 | 書く | 手元・origin にあれば開き、なければ作る |
| `proj.create.from` | 「分岐元」 | 入力欄 | 書く | 空なら既定のブランチ |
| `proj.create.fetch` | 「origin から取得」 | 切替 | 入れる → 先に fetch | |
| `proj.create.review` | 「確認」 | ボタン（主） | 押す → 計画を出す | 押している間は「取得中…」「確認中…」 |
| `proj.create.create` | 「作成」 | ボタン（主） | 押す → 作る。作ったあと新しい作業のダイアログ（ダッシュボードから）か詳細へ | 押している間は「作成中…」 |

### 新しい作業フォルダ（Create working folder） `proj.create-unit`

| 項目 | 内容 |
| --- | --- |
| コード | `UnitPanel.tsx` › `CreateUnit`・`UnitPlanView` |
| データ | `project_repos`・`project_repo_branches`・`unit_plan`・`unit_create` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.create-unit.name` | 「名前」 | 入力欄 | 書く（英小文字・数字・- _ .） | 作成先のパスを下に出す |
| `proj.create-unit.branch` | 「ブランチ」・「分岐元」・「origin から取得」 | 入力欄・切替 | 書く・入れる | 本線のクローンのブランチは切り替えない |
| `proj.create-unit.home` | 「このプロジェクトの既定にする」 | 切替 | 入れる → 作ったら既定にする | |
| `proj.create-unit.goal` | 「目的」「今やること」「課題キー」 | 入力欄 | 書く | 今やることが空ならエージェントが最初に確かめる |
| `proj.create-unit.repos` | リポジトリの一覧 | 切替（チェック） | 選ぶ。同じブランチが開かれていれば、コミットで開く（detached）を選べる | ホバー → 本線のクローンで開いているブランチ |
| `proj.create-unit.review` | 「確認」 | ボタン（主） | 押す → 計画（作成先・フォルダ・ブランチ・方法・基準）を出す | 名前が空・リポジトリなしでは押せない |
| `proj.create-unit.create` | 「作成」 | ボタン（主） | 押す → 作る | 「作成中…（数分かかることがあります）」 |

### 作業フォルダを移す・片付ける・アーカイブ（Move / clean up / archive） `proj.move-unit`・`proj.remove-unit`・`proj.archive`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `proj.move-unit` | 作業フォルダを移す | ダイアログ | 「移す先」を選んで「移す」→ 登録先だけを変える（ファイル・ブランチはそのまま） | 移せる先がなければ「移せるプロジェクトなし」 |
| `proj.remove-unit` | 作業フォルダを片付ける | ダイアログ | 場所・設定の退避先・リポジトリごとの状態を見て「片付ける」 | 押している間は「片付けています…」。片付けられない理由があれば押せない |
| `proj.archive` | 「アーカイブしますか？」 | ダイアログ | 「アーカイブ」→ アーカイブしてプロジェクトの一覧へ（トーストで戻し方を案内）。「キャンセル」 | 本文「一覧・起動・ファイルの対象から外します。フォルダ・ファイル・Git・タスクの履歴は残り、あとで戻せます。」。エディタのタブに未保存があればアーカイブしない。稼働中のセッションがあれば失敗（トースト） |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 同じ状態に2つの言葉**（DEC-20261213-consistent-terms で直した。切替もバッジも「登録解除済み」にした。DEC-20261213-archive-projects で「アーカイブ済み」に改名）。一覧の切替は「解除済み」、行のバッジは「登録解除」。
- [x] **2. 「ブラウザ」の失敗を捨てている**（DEC-20261212-toast-failed-actions で直した。失敗はトースト）。課題の「ブラウザ」は `open_external` の失敗を `.catch(() => {})` で捨てる（トーストも出ない）。
- [x] **3. ホバーの説明に「git worktree」が地の文で出る**（DEC-20261213-consistent-terms で直した。「作業フォルダ（git worktree）」の補足の形にした）。新しいプロジェクトの「作業フォルダを作る」のホバーが「選んだリポジトリの git worktree をまとめて作り…」。docs/20 §1 はホバー・詳細でも「（git worktree）」の補足の形だけを許している。
- [x] **4. タスクの作り方が2つある**（DEC-20261212-unify-new-work）。見出し・タスク一覧・空の一覧の入口を「新しい作業」に統一。旧領域 proj.create-task とその子要素を廃止し、共通画面で作業場所を後で選ぶことも可能にした。
