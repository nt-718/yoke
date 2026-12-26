# ダッシュボード（Dashboard） `dash`

ダッシュボードは、いま人が対応する必要のある作業を選ぶ入口です。上の件数、対応待ち、レビュー待ち、セッション一覧の順に、操作と移動先を対応させます。

## 画面から読む

![ダッシュボードの参考画面：領域と操作を確認する](../screenshots/2026-12-20-dashboard.jpg)

1. 対応待ちは承認や入力へ、レビュー待ちは変更の確認へ進みます。
2. 初回・読み込み・失敗・未取得は、それぞれ別の状態です。
3. 稼働や応答終了を、タスクの自動完了として扱いません。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。

| 項目 | 内容 |
| --- | --- |
| ルート | `{ screen: "dashboard" }` |
| コード | `src/features/dashboard/Dashboard.tsx` › `Dashboard`。セッションの分け方は `groups.ts`、絞り込みは `filters.ts`。Rust は `crates/yoke-core/src/app/usage.rs` › `dashboard_query` |
| 入口 | サイドメニューの「ダッシュボード」。状態行の「対応待ち」（`app/navigation/screens.ts` › `openAttention` → `scrollToAttention`）。ワークスペースのページペイン（`app/pages.tsx` › `renderPage`。DEC-20261203-pages-in-tabs） |
| データ | `project_list`・`agent_list`・`dashboard_query`（期間・プロジェクト・CLI）・`task_list`（`awaiting: true`・プロジェクト・CLI）・`context_recent`（`limit: 8`・プロジェクト・CLI）・`settings_get`。`useNowAll`（いまの動き） |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S01。DEC-20261126-cli-missing-guidance・DEC-20261127-less-screen-duplication・DEC-20261127-archive-instead-of-status・DEC-20261128-stress-free-usability・DEC-20261128-prune-weak-features・DEC-20261130-resumed-runs-one-row・DEC-20261202-live-activity-in-overview・DEC-20261205-context-review・DEC-20261210-dashboard-visual-hierarchy・DEC-20261212-dashboard-waiting-consistency・DEC-20261212-today-by-timezone・DEC-20261213-dashboard-filters |

## 領域の並び

```text
ダッシュボード
├ 初回の案内 dash.first        … プロジェクトが0件のときは、これ（と CLI の案内）だけを出す
├ 絞り込み dash.filter          … プロジェクト・CLI（ページ全体に効く）
├ CLI の案内 dash.cli-notice
├ 読み込み・失敗 dash.load
├ 件数カード dash.metrics       … 対応待ち・レビュー待ち・稼働中
├ 左の列
│ ├ 対応待ち dash.attention
│ ├ 管理実行の確認待ち dash.managed
│ ├ レビュー待ち dash.review
│ └ セッション dash.sessions     … 期間はここにある
└ 右の列
  └ 重い会話 dash.heavy
```

ページの見出し（h1）は読み上げ用だけで、画面には出しません。

## 領域

### 初回の案内（First run） `dash.first`

プロジェクトが1つもないとき、絞り込みや空のカードを出さず、次にすること1つだけを示します（DEC-20261128-stress-free-usability）。

| 項目 | 内容 |
| --- | --- |
| コード | `Dashboard.tsx` › `Dashboard` の先頭の分岐（目印：「プロジェクトなし」）。ボタンは `features/projects/ProjectRepos.tsx` › `StartFromFolder` |
| 部品 | `ui.Card`・`ui.Empty`・`ui.Button` |
| データ | `project_list` が0件 |
| 出る条件 | `project_list` を読めて、0件のとき |
| 関連 | DEC-20261128-stress-free-usability・DEC-20261203-read-only-main-clone |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.first.empty` | 「プロジェクトなし」 | 表示 | — | |
| `dash.first.create` | 「プロジェクトを作成」 | ボタン | 押す → プロジェクトの作成ダイアログ（`CreateProject`）。作ると、そのプロジェクトで「新しい作業」を開く | |

### 絞り込み（Filters） `dash.filter`

ページの上の行です。ここにある2つは、ページ全体（件数カード・対応待ち・レビュー待ち・セッション・重い会話）に同じように効きます。期間はセッション表だけに効くので、セッションのカードに置きます（`dash.sessions.range`。DEC-20261213-dashboard-filters）。

| 項目 | 内容 |
| --- | --- |
| コード | `Dashboard.tsx` › `Dashboard` の `PageHead`（目印：`.select-quiet`）。状態は `filters.ts` › `useDashboardFilters` |
| 部品 | `ui.PageHead` |
| データ | 画面の中だけの状態（`useDashboardFilters`。期間・並びも含む）。保存しない |
| 出る条件 | プロジェクトが1件以上 |
| 状態 | ページを離れて戻っても、アプリを閉じるまでは選んだまま（docs/02 S01「フィルタは画面内で保持する」。DEC-20261213-dashboard-filters） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.filter.project` | 「すべてのプロジェクト」 | 選択 | 選ぶ → 件数カード・対応待ちの一覧・レビュー待ち・セッション表・重い会話を絞る | 選択肢は `project_list` |
| `dash.filter.cli` | 「すべてのCLI」 | 選択 | 選ぶ → 件数カード・対応待ちの一覧・レビュー待ち（その CLI で起動したことのあるタスク）・セッション表・重い会話を絞る | 選択肢は Claude Code・Codex（コードに固定） |

### CLI の案内（CLI notice） `dash.cli-notice`

使える CLI が見つからないとき、作業を始める前に検出・設定へ進めるようにします（DEC-20261126-cli-missing-guidance）。

| 項目 | 内容 |
| --- | --- |
| コード | `Dashboard.tsx` › `CliNotice`（目印：`.notice-amber`・「Claude Code・Codexが見つかりません」） |
| 部品 | `ui.Icon`・`ui.Button` |
| データ | `agent_list`（`selected && exists` が1つもない）・`agent_detect` |
| 出る条件 | `agent_list` を読めて、選ばれていて実在する CLI が1つもないとき。初回の案内の上にも出る |
| 関連 | DEC-20261126-cli-missing-guidance |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.cli-notice.text` | 「Claude Code・Codexが見つかりません」 | 表示 | — | |
| `dash.cli-notice.detect` | 「検出」 | ボタン（主） | 押す → `agent_detect`。結果をトーストで出す（「CLIを検出しました」「CLIが見つかりませんでした」、失敗はエラー） | 押している間は「検出中…」 |
| `dash.cli-notice.settings` | 「設定」 | ボタン | 押す → 設定の「CLI」タブ | |

### 読み込み・失敗（Loading and errors） `dash.load`

| 項目 | 内容 |
| --- | --- |
| コード | `Dashboard.tsx` › `Dashboard`（`ErrorBox`・`Loading`） |
| 部品 | `ui.ErrorBox`・`ui.Loading` |
| データ | `dashboard_query` の `error`・`loading` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.load.error` | 失敗の枠 | 表示 | 「再試行」を押す → `dashboard_query` を読み直す | `dashboard_query` が失敗したとき。前のデータがあれば、その上に出す |
| `dash.load.loading` | 「読み込み中」 | 表示 | — | 最初の読み込みの間だけ（読み直しの間は前のデータを出したまま） |

### 件数カード（Metric cards） `dash.metrics`

急ぐものの件数です。押すと、その一覧へ移ります（docs/02 S01）。

| 項目 | 内容 |
| --- | --- |
| コード | `Dashboard.tsx` › `Dashboard` の `.metrics`。Rust は `dashboard_query` の `kpis` |
| 部品 | `ui.MetricCard` ×3 |
| データ | `kpis.attention`（開いている承認・入力の要求。プロジェクト・CLI で絞る）・`kpis.reviewTasks`（確認待ちのタスク。プロジェクト・CLI で絞る。DEC-20261213-dashboard-filters）・`kpis.liveRuns`（プロセスが starting・running・stopping。プロジェクト・CLI で絞る） |
| 出る条件 | `dashboard_query` を読めたとき |
| 状態 | 値が null は「未取得」。`status` が partial・stale なら「部分計測」「古い値」のバッジ。0件のカードは押せない（右の「›」を出さない） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.metrics.attention` | 「対応待ち」 | カード | 押す・Enter・Space → 対応待ちの一覧（`dash.attention`）へスクロール | 1件以上で強調（`.metric-attn`） |
| `dash.metrics.review` | 「レビュー待ち」 | カード | 押す → レビュー待ちの一覧（`dash.review`）へスクロールし、1.2秒光らせる | |
| `dash.metrics.live` | 「稼働中」 | カード | 押す → ワークスペース | |
| `dash.metrics.*.tip` | カードのホバー | 表示 | ホバー → 押した先・取得元・範囲・計測・品質・注記 | |

### 対応待ち（Needs attention） `dash.attention`

承認・入力を求めているセッションの一覧です。件数カード（`dash.metrics.attention`）と同じ対象を、同じ絞り込み（プロジェクト・CLI）で出します（DEC-20261212-dashboard-waiting-consistency）。エラーはここに出さず、セッションの中に出します。受信箱はここに統合しました（DEC-20261127-less-screen-duplication）。答えるのはセッションの中で行います。

| 項目 | 内容 |
| --- | --- |
| コード | `Dashboard.tsx` › `Dashboard` の `#dashboard-attention`、1件は `AttentionItem`（`dashboard.css` の `.attn`。承認と入力だけを表示。DEC-20261226-dashboard-attention） |
| 部品 | `ui.Card`・`ui.Hint`・`ui.Pill`・`ui.Button` |
| データ | `dashboard_query` の `attention`（Rust の `attention_open_filtered`。開いている承認・入力の要求を、プロジェクト・CLI で絞る。件数カードはこの件数）・`attention_dismiss` |
| 出る条件 | 1件以上のとき。0件ならカードごと出さない（件数は件数カードにある） |
| 関連 | DEC-20261127-less-screen-duplication・DEC-20261210-dashboard-visual-hierarchy・DEC-20261212-dashboard-waiting-consistency |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.attention.title` | 「対応待ち」 | 表示 | ホバー → 「開いて、セッションの中で答えます。ここで消しても承認はされません」 | 右に件数（件数カードと同じ値） |
| `dash.attention.item` | 対応待ちの1件 | カード | 押す → そのセッション | |
| `dash.attention.item.kind` | 「承認待ち」「入力待ち」 | バッジ | — | アンバー |
| `dash.attention.item.name` | セッション名 | 表示 | — | 右に相対時刻 |
| `dash.attention.item.summary` | 要約 | 表示 | ホバー → 全文 | 要約があるとき |
| `dash.attention.item.source` | プロジェクト・CLI | 表示 | — | 通知から推定したものは「（通知由来・推定）」を付ける |
| `dash.attention.item.dismiss` | × | ボタン（控えめ） | 押す → `attention_dismiss`。CLI 側の承認の状態は変わらない。失敗はトースト | ホバー → 「消す」（DEC-20261212-merge-status-into-input） |
| `dash.attention.item.open` | 「開いて答える」 | ボタン（主） | 押す → そのセッション | |

### 管理実行の確認待ち（Managed tasks needing you） `dash.managed`

人の判断を待っている管理実行の一覧です。計画・成果物・完了の承認と、親への質問・一時停止を、CLI の権限の確認（`dash.attention`）と分けて出します（DEC-20261226-task-orchestration）。判断するのはタスク詳細の `task.managed` です。

| 項目 | 内容 |
| --- | --- |
| コード | `features/executions/WaitingList.tsx` › `WaitingList`。言葉は `features/executions/model.ts` › `waitingLabel` |
| 部品 | `ui.Card`・`ui.Hint`・`ui.Pill`・`ui.Button`・`ui.ErrorBox` |
| データ | `executions_waiting`（entity `executions`・`tasks` の通知で再取得） |
| 出る条件 | 1件以上のとき。プロジェクトの絞り込みだけが効く |
| 状態 | 読めなければ失敗の枠と「再試行」 |
| 関連 | DEC-20261226-task-orchestration |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.managed.title` | 「管理実行の確認待ち」 | 表示 | ホバー → CLI の権限の確認とは別であること | 右に件数 |
| `dash.managed.item` | 確認待ちの1件（待っているもの・タスク名・プロジェクト・止まった理由） | カード | 押す → タスク詳細 | |
| `dash.managed.item.open` | 「開く」 | ボタン（主） | 押す → タスク詳細 | |

### レビュー待ち（Needs review） `dash.review`

セッションが終わったか、応答を終えたタスクです。差分の確認とアーカイブまで、ここから進めます（DEC-20261127-archive-instead-of-status）。

| 項目 | 内容 |
| --- | --- |
| コード | `Dashboard.tsx` › `ReviewList`（目印：`.review-item`）。アーカイブは `features/tasks/TaskArchive.tsx` › `TaskArchiveActions` |
| 部品 | `ui.Card`・`ui.Hint`・`ui.Button`・`ui.Pill`・`ui.Branch` |
| データ | `task_list`（`awaiting: true`、プロジェクト・CLI で絞る。CLI は、その CLI で起動したことのあるタスク。DEC-20261213-dashboard-filters）。確認待ち＝セッションがあり、作業中の起動がないタスク（docs/14） |
| 出る条件 | 1件以上のとき |
| 状態 | 件数カードから来たときは1.2秒光る（`.flash`） |
| 関連 | DEC-20261126-review-to-done・DEC-20261127-archive-instead-of-status |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.review.title` | 「レビュー待ち」 | 表示 | ホバー → 「セッションが終了したか、応答を終えたタスク。アーカイブすると外れます」 | 右に件数 |
| `dash.review.item` | レビュー待ちの1件 | 行 | — | |
| `dash.review.item.title` | タスク名 | リンク | 押す → タスク詳細 | |
| `dash.review.item.meta` | プロジェクト・ブランチ・更新 | 表示 | — | ブランチは最新の起動に記録があるときだけ |
| `dash.review.item.changes` | 「変更を見る」 | ボタン | 押す → ワークスペースに変更レビューのペインを開く（置き場所は自動） | 最新の起動がないときは「—」 |
| `dash.review.item.live` | 「稼働中 n」 | バッジ | — | プロセスが動いているとき（応答を終えて待っている） |
| `dash.review.item.archive` | 「アーカイブ」 | ボタン | 押す → アーカイブのダイアログ（`ArchiveDialog`。`04-task.md` で書く） | |

### セッション（Sessions） `dash.sessions`

期間内のセッションを、状態ごとにまとめた表です（DEC-20261210-dashboard-visual-hierarchy）。同じセッションの再開は1行にまとめます（DEC-20261130-resumed-runs-one-row）。

| 項目 | 内容 |
| --- | --- |
| コード | `Dashboard.tsx` › `Dashboard` の `.dash-tbl`、1行は `SessionRow`。分け方は `groups.ts` › `groupSessions` |
| 部品 | `ui.Card`・`ui.Empty`・`ui.StatusDot`・`ui.Pill`・`sessions/activity/NowLine` |
| データ | `dashboard_query` の `sessions`（期間・プロジェクト・CLI で絞る。アーカイブしたタスクを除く）・`useNowAll` |
| 出る条件 | `dashboard_query` を読めたとき |
| 状態 | 0件は、理由に合わせた文と次の操作を1つ出す（`dash.sessions.empty`。DEC-20261213-dashboard-filters）。経過は、動いているセッションがあれば毎秒、なければ30秒ごとに進める（DEC-20261202-live-activity-in-overview） |
| 関連 | DEC-20261127-archive-instead-of-status・DEC-20261130-resumed-runs-one-row・DEC-20261202-live-activity-in-overview・DEC-20261210-dashboard-visual-hierarchy |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.sessions.range` | 「今日」「7日」「30日」 | 切替（ラジオ） | 選ぶ → セッション表の期間を変える（`dashboard_query` の `range`）。ほかのカードには効かない | 既定は「今日」。日付も 0:00 の境目も、設定のタイムゾーンで決める（`shared/today.ts` › `useToday`。DEC-20261212-today-by-timezone）。カードの見出しの右（DEC-20261213-dashboard-filters） |
| `dash.sessions.empty` | 0件の表示 | 表示 | プロジェクト・CLI で絞っているとき：「この絞り込みに合うセッションなし」＋「絞り込みを戻す」（押す → プロジェクト・CLI を「すべて」に）。絞っていなくて期間が「今日」「7日」：「今日のセッションなし」「この7日のセッションなし」＋「30日に広げる」。それ以外：「セッションなし」＋「新しい作業」（押す → 新しい作業のダイアログ。DEC-20261212-new-work-dialog） | 0件のとき（`filters.ts` › `sessionsEmptyKind`。DEC-20261213-dashboard-filters） |
| `dash.sessions.sort` | 「更新順」「トークン順」 | 選択 | 選ぶ → グループの中の並びを変える | 既定は「更新順」。トークン順では、取れない行が最後 |
| `dash.sessions.group-head` | 「対応待ち」「稼働中」「終了」＋件数 | 表示 | — | 行のあるグループだけを、この順で出す |
| `dash.sessions.row` | セッションの行 | 行 | 押す → そのセッション（開くのは最新の起動） | |
| `dash.sessions.row.task` | セッション名・プロジェクト名 | 表示 | ホバー → タスク名（セッションに名前を付けたとき） | |
| `dash.sessions.row.state` | 状態の点・状態 | 表示 | ホバー → 理由・取得元・更新時刻 | 開いている承認があれば「承認待ち」（アンバー）。いまの動きがあり、承認待ちでなければ点が脈打つ（`.dot-live`） |
| `dash.sessions.row.now` | いまの動き | 表示 | ホバー → 全文 | 動いているとき（DEC-20261202-live-activity-in-overview） |
| `dash.sessions.row.cli` | CLI・モデル | 表示 | — | モデルが分からなければ「—」 |
| `dash.sessions.row.elapsed` | 経過・「起動 n回」 | 表示 | ホバー（「起動 n回」）→ 数え方 | 「起動 n回」は2回以上のときだけ |
| `dash.sessions.row.tokens` | トークン | 表示 | ホバー → 取れない理由 | 取れないときは「—」、一部だけなら「一部」のバッジ |
| `dash.sessions.row.updated` | 更新 | 表示 | — | 相対時刻 |

### 重い会話（Heavy conversations） `dash.heavy`

会話の量が多かったセッションです。急がないので右の列に置きます（DEC-20261205-context-review・DEC-20261210-dashboard-visual-hierarchy）。

| 項目 | 内容 |
| --- | --- |
| コード | `Dashboard.tsx` › `HeavyConversations`（目印：`.dash-side`）。表は `features/context/RunContext.tsx` › `RecentContext` |
| 部品 | `ui.Card`・`ui.Hint` |
| データ | `context_recent`（最近30日・8件・最大の多い順。ページのプロジェクト・CLI で絞る。期間は使わない。DEC-20261213-dashboard-filters）・`settings_get` の `contextWarnTokens`（既定 200,000） |
| 出る条件 | 1件以上のとき。0件なら右の列ごと出さない |
| 関連 | DEC-20261205-context-review・DEC-20261210-dashboard-visual-hierarchy |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `dash.heavy.title` | 「重い会話」 | 表示 | ホバー → 数え方と、区切ると小さくなること | |
| `dash.heavy.window` | 「最近30日」 | 表示 | ホバー → 「期間の選択には合わせません」 | 見出しの右（DEC-20261213-dashboard-filters） |
| `dash.heavy.row` | 重い会話の行 | 行 | 押す → そのセッション | |
| `dash.heavy.row.session` | 「セッション」 | 表示 | — | セッション名（なければタスク名）・プロジェクト名 |
| `dash.heavy.row.first` | 「起動時」 | 表示 | — | 起動したときの会話の量 |
| `dash.heavy.row.peak` | 「最大」 | 表示 | — | 警告の値以上で強調（`.ctx-warn`） |
| `dash.heavy.row.compactions` | 「圧縮」 | 表示 | — | 回数 |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 「対応待ち」の件数と一覧がずれることがある**（DEC-20261212-dashboard-waiting-consistency で直した。一覧も承認・入力だけにし、件数と同じくプロジェクト・CLI で絞る）。件数（`kpis.attention`）は承認・入力だけを数え、プロジェクト・CLI で絞る。一覧（`attention_list(false)`）は、エラー・レビューも含めて絞らずに出す。例：プロジェクトで絞ると件数は0なのに一覧が出る。エラーだけのときは、件数が0で押せないのに一覧はある。
- [x] **2. 絞り込みの効く範囲がそろっていない**（DEC-20261213-dashboard-filters で直した。プロジェクト・CLI はページ全体に効かせ、期間はセッションのカードへ移した）。CLI はレビュー待ち（件数・一覧）に効かない。期間はセッション表だけに効く。画面では3つの選択がページ全体に効くように見える。
- [x] **3. 重い会話は絞り込みを使わない**（DEC-20261213-dashboard-filters で直した。プロジェクト・CLI で絞り、見出しの横に「最近30日」と出す）（最近30日・8件で固定）。期間の「30日」と並ぶので、絞り込みが効いていると取り違えやすい。
- [x] **4. 絞り込みはページを離れると戻る**（DEC-20261213-dashboard-filters で直した。「画面内で保持」を、アプリを閉じるまで覚えることと決めた）。docs/02 S01 の「フィルタは画面内で保持する」は、この動きのことか確かめる。
- [x] **5. 「セッションなし」に次の操作がない**（DEC-20261213-dashboard-filters で直した。0件の理由に合わせて「絞り込みを戻す」「30日に広げる」「新しい作業」を出す）。絞り込みで0件になったときも同じ文で、絞り込みを戻す導線がない（docs/02「空・失敗状態」は専用メッセージと次の操作を求める）。
- [ ] **6. 表の行に Tab で移れない**。セッション表と重い会話の行は `tr.click` で `tabIndex` がない。ヒント（f）では押せる。対応待ちの1件も、カード全体は Tab で選べない（中のボタンには届く）。
- [x] **7. ダッシュボードが使わない集計も受け取っている**。画面は作業件数・対応待ち・セッションだけを取得し、CLI用の使用量要約を分離した（DEC-20261226-screen-consistency）。
- [x] **8. ページと合わない場所にあるコード**。日別のグラフと利用枠は使用量の画面に移した（DEC-20261226-screen-consistency）。
- [x] **9. 件数カード「対応待ち」のホバーに「hooks」と出る**（DEC-20261213-consistent-terms で直した。取得元を「CLI からの承認・入力の要求（hooks）」、範囲・注記を計測の欄の名前で言う）。取得元が「hooks（承認/入力要求）」。docs/20 §2 は hooks を目的で言い換え、ホバーでも括弧書きの補足としてだけ使ってよいとしている。
- [x] **10. 「今日」の日付と境目の基準が違う**（DEC-20261212-today-by-timezone で直した。画面の日付も設定のタイムゾーンで決める）。画面は Mac の日付（`localDate`）を `range` に入れ、Rust は設定のタイムゾーン（既定 Asia/Tokyo）でその日の 0:00〜翌 0:00 を数える。Mac と設定のタイムゾーンが違うと、日付の変わり目の前後で「今日」が1日ずれる。
