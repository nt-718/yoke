# 複数の画面から開くダイアログ（Dialogs） `dlg`

複数の画面から開くダイアログをまとめています。写真は「新しい作業」で依頼を書いた例で、作成・開始を押す前の入力を示します。

## 画面から読む

![複数の画面から開くダイアログの参考画面：領域と操作を確認する](../screenshots/2026-12-20-new-work.jpg)

1. 入口が違っても、同じ操作には同じダイアログを使います。
2. 作成と開始では、タスクだけを登録するかCLIまで起動するかが異なります。
3. 作業場所・起動設定の折りたたみ、未導入の案内、確認で戻る操作を点検します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。1つの画面からしか開かないダイアログは、その画面のファイルに書きます。新しいプロジェクト・作業フォルダは [03-projects.md](03-projects.md)、アーカイブは [04-task.md](04-task.md)、新しいセッションで続ける・強制終了は [06-session.md](06-session.md)、閉じる前の確認は [05-workspace.md](05-workspace.md)、終了の確認は [01-app-shell.md](01-app-shell.md)、アシスタントの操作の確認は [13-assistant.md](13-assistant.md)、確認ダイアログの共通部品は [00-shared.md](00-shared.md) です。タスクを作る画面は下記「新しい作業」に統一しています（DEC-20261212-unify-new-work）。

| 項目 | 内容 |
| --- | --- |
| コード | `src/features/projects/NewWork.tsx` › `NewWork`。`LaunchDialog.tsx` › `LaunchDialog`・`CliSetup`・`LaunchPreview`・`InitialPromptNotice`。`sessions/RenameSession.tsx` › `RenameSessionHost`・`openRenameSession`。`viewer/FilePicker.tsx` › `FilePickerHost`・`viewer/filePickerStore.ts` › `openFilePicker` |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S02・主な操作フロー。DEC-20261126-information-priority・DEC-20261126-cli-missing-guidance・DEC-20261126-request-text-handoff・DEC-20261126-new-work・DEC-20261126-request-as-first-message・DEC-20261127-start-from-issue・DEC-20261128-stress-free-usability・DEC-20261129-ai-entry-and-library・DEC-20261129-file-viewers・DEC-20261129-assistant-screen-control・DEC-20261205-task-agent-model-mode |

## 領域の並び

```text
新しい作業 dlg.new-work            … ⌘N・サイドメニュー・ワークスペース・プロジェクト・課題から
開始ダイアログ dlg.launch          … タスク詳細の「開始」「再開」・セッションの「再開」「新規」
├ CLI の案内 dlg.launch.cli
└ 起動内容の確認 dlg.launch.preview
セッションの名前 dlg.rename        … ⋯メニュー・タブのダブルクリック
ファイルを選ぶ dlg.file-picker     … ⋯の「ファイル」・右クリックの「ファイルを開く」・コマンド
```

## 領域

### 新しい作業（New work） `dlg.new-work`

タスクと、その作業場所を1画面で用意します。タスク名は頼むことの1行目から自動で付け、名前だけの登録もできます。「作業場所」で開始時に選ぶ・既定のフォルダ・新しく作るを選べます。タスクだけを先に作る場合は、フォルダやブランチを作りません。書きかけはどの入口から開いても復元し、作ったときだけ消えます（DEC-20261126-new-work・DEC-20261128-stress-free-usability・DEC-20261212-unify-new-work）。

**最初のプロジェクト**（DEC-20261212-new-work-dialog）：ボタン・⌘N・細い列・右クリック・空のペイン・タブがないときの入口は、どれも `app/navigation/store.ts` › `openNewWorkForSelected` で開き、サイドメニューで選んでいるプロジェクトだけを渡します。渡さなかったとき（選んでいない・「すべて」）は、書きかけのプロジェクト→稼働中のセッションが多いもの（`newWorkDraft.ts` › `defaultProjectId`。サイドメニューの既定と同じ）→一覧の先頭の順で決めます。プロジェクト・課題の画面と、アシスタント・CLI からの依頼は、その対象のプロジェクトを渡します。

| 項目 | 内容 |
| --- | --- |
| コード | `NewWork.tsx` › `NewWork`（目印：`.newwork-summary`）。書きかけは `newWorkStore.ts`、名前の自動生成は `newWorkDraft.ts` |
| 部品 | `ui.Modal`（wide）・`ui.Field`・`ui.Hint`・`ui.Pill`・`ui.Button`・`projects/ProjectRepos` › `StartFromFolder` |
| データ | `project_list`・`project_get`・`playbook_list`・`project_repo_branches`・`docs_pick_files`・`unit_plan`・`unit_create`・`unit_attach_docs`・`unit_attach_issues`・`task_create`・`task_update`・`session_plan_launch`・`session_launch`・`execution_start`（管理実行のとき。`executions/start.ts` › `startPlan`） |
| 状態 | 計画に問題があれば、下の行に理由をアンバーで出して作れない。確認が要る点があれば「続けて作成」「続けて開始」になる。作成中は「作成中…」、入力・両方の実行ボタン・閉じる操作を止める。プロジェクトの取得失敗は表示し、切替中は前の作業場所で作らない |
| 関連 | DEC-20261126-new-work・DEC-20261126-request-as-first-message・DEC-20261127-start-from-issue・DEC-20261128-stress-free-usability・DEC-20261129-ai-entry-and-library・DEC-20261205-task-agent-model-mode・DEC-20261212-unify-new-work・DEC-20261212-new-work-dialog・DEC-20261216-playbooks |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dlg.new-work.by` | 「入力：…」 | 表示 | — | アシスタント・課題などが中身を入れたとき |
| `dlg.new-work.no-project` | 「プロジェクトなし」・「プロジェクトを作成」 | 表示・ボタン | 押す → 新しいプロジェクト | プロジェクトがないとき |
| `dlg.new-work.playbook` | 「プレイブック」 | 選択 | 選ぶ → 頼むことが空ならひな形、エージェントが既定ならプレイブックのエージェントを入れる。作成時にタスクへ写す（DEC-20261216-playbooks） | プレイブックが1件以上あるとき。「使わない」も選べる |
| `dlg.new-work.request` | 「頼むこと」 | 入力欄 | 書く | タスク名か頼むことのどちらかが必要 |
| `dlg.new-work.where` | 作業場所の要約の行 | 切替（開閉） | 押す → 詳しい欄を開く／たたむ | プロジェクト・作業フォルダ・ブランチを1行で |
| `dlg.new-work.launch` | 「起動」の要約の行 | 切替（開閉） | 押す → 同上 | エージェント・モデル・権限モード・effort を1行で |
| `dlg.new-work.no-repo` | 「リポジトリ未選択」 | 表示 | — | 新しいフォルダを作り、複数リポジトリから選んでいないとき |
| `dlg.new-work.title` | 「タスク名」 | 入力欄 | 書く | 空なら頼むことの1行目 |
| `dlg.new-work.docs` | 「資料」・「追加」 | ボタン | 押す → ファイルを選び、作業フォルダの config/docs/ にコピーする（原本は変えない） | 選んだ資料を名前と大きさで並べ、外せる。作業場所を開始時に選ぶときは追加できない |
| `dlg.new-work.project` | 「プロジェクト」 | 選択 | 選ぶ | |
| `dlg.new-work.unit` | 「作業場所」 | 選択 | 「開始時に選ぶ（タスクだけ作成）」・既定のフォルダ・「＋ 新しく作る」 | 既定はプロジェクトの作業フォルダ、なければ新規。リポジトリなしなら開始時に選ぶ。資料・課題の写しがあると後回しにできない |
| `dlg.new-work.repo` | 「リポジトリ」 | 切替（チェック） | 選ぶ | 新しく作るとき |
| `dlg.new-work.branch` | 「ブランチ」 | 入力欄 | 書く | 新しいフォルダのとき。空なら自動。あれば「既存」のバッジ |
| `dlg.new-work.base` | 「分岐元」 | 選択 | 選ぶ | 新しいフォルダ・ブランチのとき。既定が分からなければ「分岐元を選んでください」 |
| `dlg.new-work.details` | 「詳細」：「作業フォルダ名」・「origin から取得」 | 切替（開閉）・入力欄 | 開いて書く | |
| `dlg.new-work.managed` | 「任せる」：「始める前に進め方を見る」「できあがりを見てから完了」「担当に頼むたびに確認」 | 切替 | 入れる → まとめ役のAIが計画し、関連する工程は同じ担当にまとめて任せられる。確認は起動ごとで、合格後に続ける工程も見せる。中の3つは確認の入れ方 | 既定はオフ（通常の起動）。オンにした直後は3つともオフ。リポジトリのないプロジェクトは登録したフォルダで始める。`features/executions/ManagedFields.tsx` › `ManagedFields`（DEC-20261226-task-orchestration・DEC-20261226-hand-off）。そのつど聞く操作（main へのマージ・push・公開・削除・外への送信）を下に1行で出す |
| `dlg.new-work.review` | 「起動内容を確認」 | 切替 | 入れる → 「開始」で開始ダイアログを出す | |
| `dlg.new-work.agent` | エージェント・モデル・権限モード・effort | 選択・入力 | モデルは候補外の名前も入力できる（`LaunchSelects`。04-task.md の `task.form.*` と同じ） | |
| `dlg.new-work.plan` | 計画（作成先・リポジトリごとのブランチ・方法） | 表示 | — | 同じブランチを開いている作業フォルダがあれば「共有」 |
| `dlg.new-work.assistant` | 「アシスタント」 | ボタン | 押す → 書いた内容をアシスタントの入力欄に入れて閉じる（送信は人） | 計画に問題がないとき |
| `dlg.new-work.create` | 「作成」／「続けて作成」 | ボタン | 押す → 作るだけ（起動しない）。タスク詳細へ | 作業場所が開始時の選択ならタスクだけ。名前も頼むことも空・問題あり・プロジェクトの切替中は押せない |
| `dlg.new-work.start` | 「開始」／「続けて開始」 | ボタン（主） | 押す → 作って起動する（確認が要る点がなければ開始ダイアログを省く） | 「起動内容を確認」または作業場所が開始時の選択なら開始ダイアログを出す |

### 開始ダイアログ（Launch dialog） `dlg.launch`

エージェント・CLI・作業フォルダ・頼むこと・連携を選び、起動の計画を確かめてから起動します。CLI が見つからなければ、その場で検出・指定でき、設定へ寄り道しても元の作業へ戻れます（DEC-20261126-information-priority・DEC-20261126-cli-missing-guidance）。連携は既定のままで使えるので、詳細にまとめます。

| 項目 | 内容 |
| --- | --- |
| コード | `LaunchDialog.tsx` › `LaunchDialog`・`CliSetup`・`LaunchPreview`・`InitialPromptNotice`・`integrationSummary`。文脈の見積もりは `context/ContextEstimate.tsx` |
| 部品 | `ui.Modal`・`ui.Field`・`ui.Toggle`・`ui.KV`・`ui.Pill`・`ui.Button` |
| データ | `agent_list`・`profile_list`・`worktree_list`・`project_get`・`unit_list`・`settings_get`・`task_get`・`session_plan_launch`・`session_launch`・`execution_start`（管理実行のとき）・`agent_register_manual` |
| 状態 | 見出しは「開始」か「再開」。検出中は「検出中…」。起動中は「起動中…」。CLI がないと開始できない |
| 関連 | DEC-20261126-information-priority・DEC-20261126-cli-missing-guidance・DEC-20261126-request-text-handoff・DEC-20261126-request-as-first-message・DEC-20261201-resume-interrupted-sessions・DEC-20261205-task-agent-model-mode |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dlg.launch.agent` | 「エージェント」 | 選択 | 選ぶ | 説明があれば下に。「（なし）」も選べる。プロジェクトの CLAUDE.md とスキルを読まないエージェントなら、その旨を下に出す（DEC-20261219-agents-behavior-knowledge-project） |
| `dlg.launch.name` | 「名前」 | 入力欄 | 書く → タブに出す名前 | 空ならタスク名 |
| `dlg.launch.cli` | 「CLI」 | 表示 | ホバー → 実行ファイルのパスとバージョン | 診断に失敗していれば「診断エラー」 |
| `dlg.launch.policy` | 「エージェントの設定」：「前回と同じ」「今の設定」 | 選択 | 選ぶ → 再開のとき、前回の設定を使うか今のものを使うか | 再開のとき |
| `dlg.launch.unit` | 「作業フォルダ」 | 選択 | 選ぶ。「＋ 新規」→ 新しく作る。「本線のクローン」も選べる | 既定のものに「・既定」。下にリポジトリごとのブランチ |
| `dlg.launch.main-notice` | 「本線のクローンで作業します…」・「作業フォルダを作成」 | 表示・ボタン | 押す → 新しい作業フォルダ | 本線のクローンを選んだとき |
| `dlg.launch.managed` | 「任せる」 | 切替 | `dlg.new-work.managed` と同じ | 再開のときは出さない。オンの間は「頼むことを送る」を外せない（DEC-20261226-task-orchestration） |
| `dlg.launch.send` | 「頼むことを送る」 | 切替 | 入れる → 最初のメッセージとして送る | 既定はオン。再開では送らない（DEC-20261126-request-as-first-message） |
| `dlg.launch.request` | 頼むこと | 表示・入力欄 | ホバー → タスク詳細で編集できること。空なら書ける | |
| `dlg.launch.integ` | 連携（詳細）：「承認待ち・応答終了」「コンテキスト・利用枠」「トークン・推定費用」「計測を yoke へ送る」 | 切替 | 入れる・外す。「計測」のホバー → この起動だけに使うこと、最初の値は設定の「CLI」の既定、エージェントを選ぶとエージェントの計測を使うこと | エージェントを選ばないときだけ。要約を「オン」「オフ」か欄の名前の並び（「／」区切り）で出す。仕組みの名前（hooks など）は欄の補足だけ（DEC-20261213-consistent-terms） |
| `dlg.launch.statusline` | 既存の status line の扱い：「既存の表示を残す」「既存があれば使わない」 | 選択 | 選ぶ | コンテキスト・利用枠をオンにしたとき |
| `dlg.launch.estimate` | 文脈の見積もり | 表示 | — | 起動時に読む指示の量 |
| `dlg.launch.cancel` | 「キャンセル」 | ボタン | 押す → 閉じる | |
| `dlg.launch.review` | 「確認」 | ボタン | 押す → 起動の計画を出す（`dlg.launch.preview`） | |
| `dlg.launch.start` | 「開始」／「再開」 | ボタン（主） | 押す → 起動する。確認のあとは「開始」 | CLI がない・検出中は押せない |

### CLI の案内（CLI setup） `dlg.launch.cli-setup`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dlg.launch.cli-setup.detect` | 「再検出」 | ボタン（主） | 押す → CLI を探し直す | 押している間は「検出中…」 |
| `dlg.launch.cli-setup.manual` | 「場所を指定」 | ボタン | 押す → 実行ファイルを選んで登録（`agent_register_manual`） | |
| `dlg.launch.cli-setup.text` | 「… が見つかりません」 | 表示 | — | |
| `dlg.launch.cli-setup.other` | もう一方の CLI の名前（「Codex」など） | ボタン | 押す → 見つかっている別の CLI に切り替える | 別の CLI があるとき |
| `dlg.launch.cli-setup.settings` | 「設定」 | ボタン | 押す → 設定の「CLI」へ。戻ると開始ダイアログを開き直す | |
| `dlg.launch.cli-setup.install` | 「インストール ↗」 | リンク | 押す → 公式の案内をブラウザで開く | |

### 起動内容の確認（Launch preview） `dlg.launch.preview`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dlg.launch.preview.main` | 「作業フォルダ」「リポジトリ」「比較基準」「名前」「エージェント」「モデル」「権限モード」「effort」「役割の指示」「自動で圧縮」「会話」 | 表示 | — | 取れたものだけ |
| `dlg.launch.preview.prompt` | 「頼むこと」：送る（n文字）／送らない理由 | 表示 | — | |
| `dlg.launch.preview.knowledge` | 「知識」「ツール」 | 表示 | — | 選んでいるとき |
| `dlg.launch.preview.managed` | 「必要なとき読む資料」 | 表示 | — | 任せるときで、目次に載せる資料があるとき（DEC-20261226-task-orchestration） |
| `dlg.launch.preview.details` | 「詳細」：「実行ファイル」「引数」・「連携」・「能力の解決」 | 切替（開閉） | 押す → 開く | 圧縮の後に依頼を戻すなら「圧縮の後に依頼を戻す」のバッジ |

### セッションの名前（Rename session） `dlg.rename`

yoke の中での表示名です。CLI には送りません。空にするとタスク名の表示に戻ります。

| 項目 | 内容 |
| --- | --- |
| コード | `sessions/RenameSession.tsx` › `RenameSessionHost`・`RenameDialog` |
| データ | `session_rename` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dlg.rename.input` | 「名前」 | 入力欄 | 書く。Enter → 保存 | |
| `dlg.rename.clear` | 「外す」 | ボタン | 押す → 名前を外してタスク名に戻す | 名前があるとき。ホバー → 「タスク名に戻します」 |
| `dlg.rename.save` | 「保存」 | ボタン（主） | 押す → 保存 | |
| `dlg.rename.cancel` | 「キャンセル」 | ボタン | 押す → 閉じる | |

### ファイルを選ぶ（File picker） `dlg.file-picker`

作業フォルダから、表示できるファイル（コード・設定を含む。DEC-20261221-quick-open-files）を探して開きます。新しいものから並べ、あいまい一致で絞ります（DEC-20261129-file-viewers）。⌘P のクイックオープンでも同じファイルを探せます。

| 項目 | 内容 |
| --- | --- |
| コード | `viewer/FilePicker.tsx` › `FilePickerHost`・`viewer/filePickerStore.ts` › `openFilePicker` |
| データ | `file_view_list`（新しい20,000件まで） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dlg.file-picker.search` | 「ファイル名で絞り込む」 | 入力欄 | 書く → 絞る。↑↓ → 選ぶ。Enter → 開く | |
| `dlg.file-picker.row` | ファイルの行 | 行 | 押す → ファイルのペインで開く | 種類・場所。多いときは「（新しい20,000件）」 |
| `dlg.file-picker.empty` | 「なし」 | 表示 | — | 一致がないとき |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. コードのコメントが古いボタン名のまま**（DEC-20261212-unify-new-work）。`NewWork.tsx` の先頭のコメントを「開始」に合わせた。
- [ ] **2. 「起動内容を確認」を入れても、もう1回「確認」を押す**。新しい作業で「起動内容を確認」を入れて「開始」を押すと、開始ダイアログが開く。計画（`dlg.launch.preview`）を見るには、そこでさらに「確認」を押す。
