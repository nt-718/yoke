# タスク詳細・アーカイブ（Task） `task`

タスクは依頼の内容と、そこから始まる複数の会話をまとめます。見出しの操作、セッション、依頼と起動設定を上から順に確認します。

## 画面から読む

![タスク詳細・アーカイブの参考画面：領域と操作を確認する](../screenshots/2026-12-20-task.jpg)

1. 「頼むこと」はタスクの管理情報です。会話の送信履歴とは別です。
2. 起動の既定と、起動時に解決したセッションのsnapshotを分けます。
3. 編集の保持・保存時の競合・アーカイブ後の戻し方を確認します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。タスクの作成は共通の「新しい作業」（`dlg.new-work`）に統一しました（DEC-20261212-unify-new-work）。作成と開始のダイアログは [14-dialogs.md](14-dialogs.md) です。

| 項目 | 内容 |
| --- | --- |
| ルート | `{ screen: "task", id }`。ワークスペースのペイン `{ view: { type: "task" } }` でも同じ部品を出す（DEC-20261126-non-terminal-panes） |
| コード | `src/features/tasks/TaskDetail.tsx` › `TaskDetail`。`TaskArchive.tsx` › `TaskArchiveActions`・`ArchiveDialog`。`LaunchFields.tsx` › `LaunchSelects`。`FavoriteToggle.tsx` › `FavoriteToggle` |
| 入口 | プロジェクトのタスクのタブ・サイドメニューの未着手のタスク・ダッシュボードのレビュー待ち・セッションの見出し・クイックオープン |
| データ | `task_get`・`task_update`（読んだときの版を条件にする）・`project_get`・`open_external`。書きかけは `useWorkspace.taskDrafts`（ペインごと） |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S02・S03。DEC-20261126-non-terminal-panes・DEC-20261126-keep-drafts-and-selection・DEC-20261126-review-to-done・DEC-20261126-request-as-first-message・DEC-20261127-archive-instead-of-status・DEC-20261129-memory-proposals・DEC-20261129-assistant-screen-control・DEC-20261204-single-header-row・DEC-20261205-task-agent-model-mode・DEC-20261205-favorite-tasks・DEC-20261212-live-work-plan |

## 領域の並び

```text
タスク詳細
├ 見出し行 task.head           … プロジェクト・アーカイブ・★・開く・自動化・開始
├ 未保存の帯 task.unsaved
├ 左：計画 task.plan            … 今・残り・済み（作業フォルダで動いたタスク）
├ 左：セッション task.sessions
├ 左：ブックマーク task.bookmarks … このタスクの全会話の印を付けた発言
├ 右：タスク task.form         … タスク名・頼むこと・成果物リンク・起動の設定・保存
└ 右：プレイブック task.playbook … 作成時に写した段・終わりの条件

ダイアログ：アーカイブ task.archive・開始ダイアログ（14-dialogs.md）
```

## 領域

### 見出し行（Task header） `task.head`

タスク名はタブと「タスク名」の欄に出すので、見出しには出しません（DEC-20261204-single-header-row）。

| 項目 | 内容 |
| --- | --- |
| コード | `TaskDetail.tsx` › `TaskDetail` の `PageHead` |
| 部品 | `ui.PageHead`・`ui.Button`・`workspace/ViewOpenMenu` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `task.head.project` | プロジェクト名 | リンク | 押す → プロジェクトの詳細 | |
| `task.head.archive` | 「アーカイブ」／「アーカイブ済み」「戻す」 | ボタン | 押す → `task.archive`／戻す | アーカイブ済みならバッジと「戻す」 |
| `task.head.fav` | ★ | 切替 | 押す → お気に入りにする（サイドメニューの先頭に出す）／外す | DEC-20261205-favorite-tasks |
| `task.head.open` | 「開く」 ▾ | ボタン | 押す → このタスクをワークスペースに開く。▾ → 新しいタブ・右に分割・下に分割 | |
| `task.head.automation` | 「自動化」 | ボタン | 押す → 自動化の画面で、このタスクを対象にした新しい自動化を開く | ホバー → 例（定時に起動・応答が終わったら続きを頼む） |
| `task.head.start` | 「開始」 | ボタン（主） | 押す → 開始ダイアログ | 「新しい作業」で作った直後や、設定から戻ったときは自動で開く（DEC-20261129-assistant-screen-control） |

### 未保存の帯（Unsaved notice） `task.unsaved`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `task.unsaved.badge` | 「未保存」 | バッジ | — | 書きかけがあるとき |
| `task.unsaved.conflict` | 「別の画面で更新」 | バッジ | — | 読んだあとに別の所で保存されたとき |
| `task.unsaved.reload` | 「読み直す」 | ボタン | 押す → 確認のあと、書きかけを捨てて読み直す | 同上 |

### 計画（Plan） `task.plan`

このタスクの計画です（DEC-20261212-live-work-plan）。最新のセッションの作業フォルダにある `config/plans/<タスクID>.md` を、AI と人が書きます。yoke は読むだけで、10秒ごとに読み直します。

| 項目 | 内容 |
| --- | --- |
| コード | `RunGuidance.tsx` › `TaskPlan`・`PlanList`（`TaskDetail.tsx` から出す） |
| 部品 | `ui.Card`・`ui.KV` |
| データ | 最新のセッションの `run_guidance` の `plan`（10秒ごとと、entity `runs` の通知で再取得） |
| 出る条件 | 最新のセッションが作業フォルダで動いたとき（`plan` が null なら出さない） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `task.plan.file` | 計画のファイルのパス | 表示 | — | カードの右上 |
| `task.plan.now` | 「今」 | 表示 | — | 空なら「まだ」 |
| `task.plan.next` | 「残り（n）」 | 表示 | — | `[ ]` を付けて1行ずつ。空なら「なし」 |
| `task.plan.done` | 「済み（n）」 | 表示 | — | `[x]` を付けて1行ずつ。空なら「なし」 |
| `task.plan.missing` | 「ファイルがありません」 | 表示 | — | ファイルが消えたとき |

### セッション（Sessions） `task.sessions`

このタスクのセッションを、会話（セッション）ごとにまとめて出します。同じ会話の再開は1つにまとめます。

| 項目 | 内容 |
| --- | --- |
| コード | `TaskDetail.tsx` › `TaskDetail` の「セッション」カード（目印：`.attn`） |
| 部品 | `ui.Card`・`ui.Empty`・`ui.StatusDot`・`ui.Button`・`workspace/ViewOpenMenu` |
| データ | `task_get` の `sessions` |
| 状態 | 0件は「セッションなし」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `task.sessions.group` | 会話のまとまり（CLI・始めた時刻・×回数） | 表示 | — | |
| `task.sessions.resume` | 「再開」 | ボタン | 押す → 開始ダイアログ（同じ会話を再開） | `features.resume` が true で（DEC-20261212-feature-based-ui）、動いていないとき |
| `task.sessions.run` | 起動の行（状態・作業フォルダかブランチ・経過） | 行 | 押す → そのセッション | 待ちがあれば「承認待ち」 |
| `task.sessions.run.changes` | 「変更」 ▾ | ボタン | 押す → 変更レビューを開く | |

### ブックマーク（Bookmarks） `task.bookmarks`

このタスクのすべての会話（終わったものも）で、印を付けた発言を並べます（DEC-20261218-chat-bookmarks）。

| 項目 | 内容 |
| --- | --- |
| コード | `TaskDetail.tsx` › `TaskBookmarks`（目印：`.task-bookmark`）。`sessions/chat/bookmarks.ts` › `useBookmarks`・`useBookmarkJump` |
| 部品 | `ui.Card` |
| データ | `bookmark_list`（`taskId`）。`bookmark` の変更で読み直す |
| 出る条件 | 印が1件以上あるとき（0件ならカードごと出さない） |
| 関連 | DEC-20261218-chat-bookmarks |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `task.bookmarks.item` | 印の行（自分／AI・抜粋・会話の名前・時刻） | 行 | 押す・Enter → そのセッションを開いて、その発言へ移る | 発言が読み込んだ範囲の外なら、移らずに知らせる |

### タスク（Task form） `task.form`

| 項目 | 内容 |
| --- | --- |
| コード | `TaskDetail.tsx` › `TaskDetail` の「タスク」カード、起動の設定は `LaunchFields.tsx` › `LaunchSelects`・`useLaunchContext` |
| 部品 | `ui.Card`・`ui.Field`・`ui.Button` |
| 状態 | 書きかけは画面を移っても残る（ペインごと。DEC-20261126-keep-drafts-and-selection） |
| 関連 | DEC-20261126-keep-drafts-and-selection・DEC-20261126-request-as-first-message・DEC-20261205-task-agent-model-mode・DEC-20261218-reasoning-effort |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `task.form.title` | 「タスク名」 | 入力欄 | 書く | |
| `task.form.request` | 「頼むこと」 | 入力欄 | 書く | 開始時に最初のメッセージとして送る |
| `task.form.links` | 「成果物リンク」 | 入力欄 | 書く（1行に1つ、http / https） | |
| `task.form.agent` | 「エージェント」 | 選択 | 選ぶ → 開始で使う | 「プロジェクトの既定（なし）」も選べる。プロジェクトの CLAUDE.md とスキルを読まないエージェントなら、その旨を下に出す（DEC-20261219-agents-behavior-knowledge-project） |
| `task.form.model` | 「モデル」 | 入力欄 | 候補から選ぶかモデル名を入力。空に戻せば既定 | 既定はエージェント、設定、CLIの順。Codexなら非表示 |
| `task.form.mode` | 「権限モード」 | 選択 | 選ぶ | auto を選ぶと注意書き「CLIが許可するかを判断します…」を出す。ここで選んだ auto だけでは「開始」に起動内容の確認を挟まない（DEC-20261218-auto-mode-without-confirm。エージェントの引数の auto は挟む） |
| `task.form.effort` | 「effort」 | 選択 | 選ぶ（既定・low・medium・high・xhigh・max）→ 起動で `--effort` を渡す | Claude Code のエージェントのとき（Codex では出さない。DEC-20261218-reasoning-effort） |
| `task.form.save` | 「保存」 | ボタン（主） | 押す → `task_update`。結果はトースト | 書きかけがないと押せない。保存中は「保存中…」 |
| `task.form.link` | 成果物リンク | リンク | 押す → ブラウザで開く。失敗はトースト（DEC-20261212-toast-failed-actions） | 保存したリンクがあるとき |

### プレイブック（Playbook） `task.playbook`

| 項目 | 内容 |
| --- | --- |
| コード | `TaskDetail.tsx` › `TaskPlaybook` |
| 部品 | `ui.Card`・`ui.Button` |
| 関連 | DEC-20261216-playbooks |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `task.playbook.name` | プレイブックの名前 | ボタン | 押す → ライブラリのプレイブックで開く（今の版） | 「新しい作業」でプレイブックを選んだタスク |
| `task.playbook.steps` | 作成時の段（版）・スキル・終わり | 表示 | — | 初めて作業フォルダで起動したときに計画の「残り」に入る |
| `task.playbook.done-when` | 「全体の終わり」 | 表示 | — | 全体の終わりの条件があるとき |

### アーカイブ（Archive） `task.archive`

タスクをサイドメニュー・作業一覧・ダッシュボードから外します。いつでも戻せます（DEC-20261127-archive-instead-of-status）。

| 項目 | 内容 |
| --- | --- |
| コード | `TaskArchive.tsx` › `TaskArchiveActions`・`ArchiveDialog` |
| 部品 | `ui.Modal`・`ui.Toggle`・`ui.Button`・`ui.Pill` |
| データ | `task_update`（`archived: true`）・`unit_check_remove`・`unit_remove` |
| 出る条件 | タスク詳細・ダッシュボードのレビュー待ち・右パネルの「アーカイブ」 |
| 関連 | DEC-20261127-archive-instead-of-status・DEC-20261129-memory-proposals |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `task.archive.remember` | 「メモリに残す」 | 切替 | 入れる → アーカイブのあと、アシスタントの入力欄に依頼を入れる（送信は人） | 利用枠を使うので既定はオフ |
| `task.archive.unit` | 「作業フォルダも片付ける」 | 切替 | 入れる → 作業フォルダも片付ける | 最新のセッションの作業フォルダがあるとき。確かめている間は「確認中…」、片付けられない理由があればアンバーで出して押せない |
| `task.archive.ok` | 「アーカイブ」 | ボタン（主） | 押す → アーカイブ | 押している間は「アーカイブしています…」 |
| `task.archive.cancel` | 「キャンセル」 | ボタン | 押す → 閉じる | |
| `task.archive.restore` | 「戻す」 | ボタン | 押す → アーカイブを戻す | アーカイブ済みのとき |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 成果物リンクを開く失敗が分からない**（DEC-20261212-toast-failed-actions で直した。失敗はトースト）。`open_external` を `catch` なしで呼ぶ。失敗してもトーストが出ず、未処理の Promise になる。
- [x] **2. 「再開」を CLI の名前で決めている**（DEC-20261212-feature-based-ui で直した。セッションペインと同じ `features.resume`）。`latest.adapter === "claude_code"`。セッションペインの終了の帯と同じ判定を別の所に書いている（06-session.md 点検メモ 6）。
- [ ] **3. タスクの見出しに状態（ステータス）がない**。docs/02 S02 はタスク詳細に「ステータス」を置くとしている。今の画面は、アーカイブ済みかどうかだけを出す（タスクのステータスの扱いは DEC-20261127-archive-instead-of-status でアーカイブに寄せた。docs/02 の記述が古い可能性）。
