# 使用量（Usage） `usage`

使用量の画面は、各値の取得元と集計範囲を保ったまま比較する場所です。上部の合計、日別、内訳、セッション、アカウント情報の順に読みます。

## 画面から読む

![使用量の参考画面：領域と操作を確認する](../screenshots/2026-12-20-usage.jpg)

1. ローカル観測とアカウント履歴・利用枠を別系列として表示します。
2. 「未取得」「一部」「古い値」は0や確定値へ置き換えません。
3. 絞り込みとタイムゾーンを確認し、表示対象の範囲をそろえて比較します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。実測したトークン・CLI が報告した推定費用・アカウントの利用枠は、それぞれ別の値として出し、足し合わせません（docs/06）。

| 項目 | 内容 |
| --- | --- |
| ルート | `{ screen: "usage" }` |
| コード | `src/features/usage/Usage.tsx` › `Usage`・`GroupTable`・`AccountHistory`。日別のグラフと利用枠は `src/features/usage/UsageCharts.tsx` › `DailyChart`・`QuotaList`。Rust は `crates/yoke-core/src/app/usage.rs` › `usage_query` |
| 入口 | サイドメニューの「使用量」・g u・クイックオープン |
| データ | `project_list`・`usage_query`（期間・プロジェクト・CLI・モデル）・`quota_list`・`codex_account_refresh` |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S04・docs/06。DEC-20261128-stress-free-usability・DEC-20261128-prune-weak-features・DEC-20261212-today-by-timezone |

## 領域の並び

```text
使用量
├ 絞り込み usage.filter          … 開始日〜終了日・プロジェクト・CLI・モデル
├ 読み込み・失敗
├ 合計のカード usage.totals      … 入力・キャッシュ読取・キャッシュ書込・出力・合計・推定費用
├ 日別 usage.daily
├ CLI・モデル・プロジェクトの表 usage.group
├ セッション usage.sessions
├ アカウント履歴 usage.account
└ 利用枠 usage.quota
```

## 領域

### 絞り込み（Filters） `usage.filter`

| 項目 | 内容 |
| --- | --- |
| コード | `Usage.tsx` › `Usage` の `PageHead` |
| データ | 画面の中だけ（`useState`）。既定は今日までの7日。「今日」は設定のタイムゾーンの日付（`shared/today.ts` › `useToday`。DEC-20261212-today-by-timezone）。日付を選び直すまでは、設定の読み込みに合わせて既定を直す |
| 状態 | ページを離れると既定に戻る |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `usage.filter.from` | 「開始日」 | 入力欄（日付） | 選ぶ | 終了日より後は選べない |
| `usage.filter.to` | 「終了日」 | 入力欄（日付） | 選ぶ | 開始日より前は選べない |
| `usage.filter.project` | 「すべてのプロジェクト」 | 選択 | 選ぶ → 絞る | アカウント履歴・利用枠には効かない |
| `usage.filter.cli` | 「すべてのCLI」 | 選択 | 選ぶ → 絞る | Claude Code・Codex（コードに固定） |
| `usage.filter.model` | 「すべてのモデル」 | 選択 | 選ぶ → 絞る | 選択肢は計測したことのあるモデル |

### 合計のカード（Totals） `usage.totals`

| 項目 | 内容 |
| --- | --- |
| コード | `Usage.tsx` › `Usage` の `.metrics`。`metrics.ts` › `usageMetrics` と共有の `MetricCard` |
| データ | `usage_query` の `total` |
| 状態 | ホバーで取得元・範囲・計測件数・品質を示す。部分計測はバッジ、値がなければ「未取得」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `usage.totals.input` | 「入力」 | カード | ホバー → キャッシュを除く入力。yoke で起動したセッションの実測 | |
| `usage.totals.cache-read` | 「キャッシュ読取」 | カード | ホバー → 正確な数 | |
| `usage.totals.cache-write` | 「キャッシュ書込」 | カード | 同上 | |
| `usage.totals.output` | 「出力」 | カード | 同上 | |
| `usage.totals.total` | 「合計」 | カード | ホバー → キャッシュを含む入力＋出力。内訳が欠けると未取得 | |
| `usage.totals.cost` | 「推定費用」 | カード | ホバー → 「CLIが報告した推定。確定請求ではありません」 | |

### 日別（Daily） `usage.daily`

| 項目 | 内容 |
| --- | --- |
| コード | `UsageCharts.tsx` › `DailyChart`、グラフは `ui.StackedBars` |
| データ | `usage_query` の `daily`・`coverage` |
| 状態 | 計測がなければ「計測なし」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `usage.daily.title` | 「日別」 | 表示 | ホバー → タイムゾーン | |
| `usage.daily.coverage` | 「計測 n/m」 | バッジ | ホバー → 計測できたセッション／期間内のセッション | 計測できなかったセッションがあるとき |
| `usage.daily.bars` | 積み上げ棒（入力・キャッシュ読取・キャッシュ書込・出力） | 表示 | ホバー → その日の値 | 計測のない日は区別して描く |

### CLI・モデル・プロジェクトの表（Breakdowns） `usage.group`

| 項目 | 内容 |
| --- | --- |
| コード | `Usage.tsx` › `GroupTable` |
| データ | `usage_query` の `byAdapter`・`byModel`・`byProject` |
| 状態 | 0件は「なし」。合計が出せなければ「一部」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `usage.group.cli` | 「CLI」の表（入力・キャッシュ読取・キャッシュ書込・出力・合計・推定費用） | 表示 | — | 推定費用の列は値があるときだけ |
| `usage.group.model` | 「モデル」の表 | 表示 | — | 同上 |
| `usage.group.project` | 「プロジェクト」の表 | 表示 | — | 同上 |

### セッション（Sessions） `usage.sessions`

| 項目 | 内容 |
| --- | --- |
| コード | `Usage.tsx` › `Usage` の「セッション」カード |
| データ | `usage_query` の `runs` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `usage.sessions.title` | 「セッション」 | 表示 | ホバー → 観測した日に計上し、途中から計測したものはそれ以前を補わないこと | |
| `usage.sessions.row` | セッションの行（「タスク」「CLI」「モデル」「入力」「キャッシュ読取」「キャッシュ書込」「出力」「合計」「推定費用」） | 行 | 押す → そのセッション | 合計が出せなければ「一部」。推定費用の列は値があるときだけ |

### アカウント履歴（Account history） `usage.account`

| 項目 | 内容 |
| --- | --- |
| コード | `Usage.tsx` › `AccountHistory` |
| データ | `usage_query` の `accountHistory` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `usage.account.title` | 「アカウント履歴」 | 表示 | ホバー → アカウント全体の値で、ほかと合算せず、プロジェクト・モデルの絞り込みも効かないこと | |
| `usage.account.bars` | 総トークンの棒 | 表示 | — | ないときは「なし」（ホバー → Codex の app-server だけが提供すること） |

### 利用枠（Usage limits） `usage.quota`

| 項目 | 内容 |
| --- | --- |
| コード | `UsageCharts.tsx` › `QuotaList` |
| データ | `quota_list`・`codex_account_refresh` |
| 状態 | 取れていなければ「未取得」（ホバー → 取得元） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `usage.quota.title` | 「利用枠」 | 表示 | ホバー → 残り回数・残りトークンは推定しないこと | |
| `usage.quota.refresh` | 「取得」 | ボタン | 押す → Codex の利用枠を取り直す。結果はトースト | |
| `usage.quota.row` | 枠の行（名前・枠の長さ・使った割合・メーター・リセット・取得） | 表示 | ホバー → 取得元 | 80% 以上で注意、95% 以上で警告の色。古い値は「古い値」 |
| `usage.quota.codex` | 「Codexアカウント: …」 | 表示 | — | Codex のアカウントの状態・失敗 |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 「取得」の失敗の文の作り方が違う**（DEC-20261212-toast-failed-actions で直した。`toastError` で `errorMessage(e)` の文を出す）。利用枠の「取得」は `e.message` をトーストに出す。ほかの画面は `errorMessage(e)` を使う。IPC のエラーに `message` がないと、空か「undefined」と出るおそれがある。
- [x] **2. 合計のカードが共有の部品を使っていない**。6枚とも共通のカードで取得元・範囲・計測状況・品質を示す（DEC-20261226-screen-consistency）。
- [x] **3. 表ごとに出す列が違う**。内訳とセッションの表で入力・キャッシュ読取・キャッシュ書込・出力・合計の列を共通化した（DEC-20261226-screen-consistency）。
- [x] **4. 日付の基準**（DEC-20261212-today-by-timezone で直した。既定の日付も設定のタイムゾーンで決める）。開始日・終了日の既定は Mac の日付（`localDate`）で決め、集計は設定のタイムゾーンで数える（02-dashboard.md 点検メモ 10 と同じ）。
