# エージェント（Agents） `agent`

エージェントは、誰がどのように進めるかを決める設定です。写真は「先生」の振る舞いの例を選んだ、未保存の作成フォームです。

## 画面から読む

![エージェントの参考画面：領域と操作を確認する](../screenshots/2026-12-20-agents.jpg)

1. 名前・概要・振る舞いを先に決め、CLIと実行設定を選びます。
2. プロジェクトの決まりを読む設定と、そのエージェントだけの知識を分けます。
3. 検証してから保存し、起動済みのsnapshotへ暗黙に適用しません。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。エージェント（内部の名前はプロファイル）は、「誰がやるか」を決める起動の設定で、振る舞い（役割の指示）・CLI・モデル・追加の引数・計測をまとめます。プロジェクトの決まりとスキルはリポジトリから読み、エージェントだけに持たせる知識はたたんで置きます（DEC-20261219-agents-behavior-knowledge-project）。役割の指示はそのセッションだけに渡し、リポジトリには書き込みません（DEC-20261127-agent-role-instructions）。

| 項目 | 内容 |
| --- | --- |
| ルート | `{ screen: "profiles" }` |
| コード | `src/features/agents/Agents.tsx` › `Agents`・`AgentDetail`・`ProfileEditor`・`InstructionsField`・`AgentHistory`・`UsageMark`。振る舞いの例は `agents/behaviors.ts`。解決した内容の表は `agents/resolved.tsx` › `ResolvedTable` |
| 入口 | サイドメニューの「エージェント」・g f・クイックオープン・プロジェクトの「文脈」のリンク |
| データ | `profile_list`・`profile_template`・`profile_get`・`profile_check`・`profile_save`・`profile_archive`・`profile_restore`・`agent_usage`・`knowledge_list`・`skill_list`・`tool_list`・`settings_get`・`session_list`（`profileId`） |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S07・docs/08。DEC-20261126-keep-drafts-and-selection・DEC-20261127-agent-role-instructions・DEC-20261205-auto-compact-threshold・DEC-20261205-reinject-first-request・DEC-20261210-keep-links-on-agent-import・DEC-20261219-agents-behavior-knowledge-project |

## 領域の並び

```text
エージェント
├ 見出し行 agent.head            … アーカイブ済み・ひな形・作成
├ 左：一覧 agent.list
└ 右：詳細 agent.detail
  ├ タブ「設定」 agent.form       … 振る舞いの例・アイコン・名前・概要・振る舞い（役割の指示）・CLI・モデル・追加の引数・読み込む文脈・自動で圧縮する量・計測・このエージェントだけに持たせる知識（ルール/メモリ・スキル・ツール）
  │ ├ 検証の結果 agent.check
  │ └ 版 agent.revisions
  └ タブ「履歴」 agent.history
```

編集中の内容は画面を移っても残します（DEC-20261126-keep-drafts-and-selection）。

## 領域

### 見出し行（Head） `agent.head`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `agent.head.archived` | 「アーカイブ済み」 | 切替 | 入れる → アーカイブしたものも出す | |
| `agent.head.template` | 「ひな形」 | ボタン | 押す → yoke-cli で yoke を操作する Claude Code のエージェントのひな形を、新しいエージェントの欄に入れる（保存は人） | |
| `agent.head.create` | 「作成」／「作成中」 | ボタン（主） | 押す → 新しいエージェントの欄 | 書きかけがあれば「作成中」 |

### 一覧（List） `agent.list`

| 項目 | 内容 |
| --- | --- |
| データ | `profile_list` |
| 状態 | 0件は「なし」。選んでいなければ右に「未選択」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `agent.list.item` | エージェントの行（アイコン・名前・概要・CLI） | 行 | 押す → 右に詳細 | 「アーカイブ済み」「未保存」 |
| `agent.list.item.last` | 最後の起動 | 表示 | ホバー → 最後に起動した時刻 | まだ起動していなければその旨 |

### 設定（Settings form） `agent.form`

| 項目 | 内容 |
| --- | --- |
| コード | `Agents.tsx` › `ProfileEditor`・`InstructionsField` |
| 部品 | `ui.Card`・`ui.Field`・`ui.Toggle`・`ui.Hint`・`ui.Markdown`・`ui.Button` |
| 状態 | 保存しても起動済みのセッションには影響しない |
| 関連 | DEC-20261127-agent-role-instructions・DEC-20261205-auto-compact-threshold・DEC-20261205-reinject-first-request |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `agent.form.examples` | 「振る舞いの例」：「職人」「先生」「辛口レビュアー」「相談相手」 | ボタン | 押す → 名前・アイコン・概要・指示の欄に入れる（保存は人） | 新規のとき。指示を自分で書いたら押せない。自分で書いた名前などは残す |
| `agent.form.icon` | 「アイコン」 | 入力欄 | 書く（絵文字など） | |
| `agent.form.icon-choices` | アイコンの候補（イチゴ・モモ…タピオカ） | ボタン | 押す → アイコンに入れる | |
| `agent.form.name` | 「名前」 | 入力欄 | 書く | |
| `agent.form.summary` | 「概要」 | 入力欄 | 書く | 開始ダイアログでエージェントの下に出る |
| `agent.form.instructions` | 「振る舞い（役割の指示）」・「プレビュー」／「編集」 | 入力欄・ボタン | 書く。押す → 整えた表示と切り替える | ホバー → 働き方と話し方を書くこと、そのセッションだけに渡し、リポジトリには書き込まないこと |
| `agent.form.cli` | 「CLI」 | 選択 | 選ぶ（Claude Code・Codex） | |
| `agent.form.model` | 「モデル」 | 入力欄 | Claude Code は候補から選ぶか入力。Codex は入力 | 空なら設定の既定かCLIの設定。`ModelInput.tsx` を起動設定と共用 |
| `agent.form.args` | 「追加の引数」 | 入力欄 | 書く（1行に1つ） | 秘密の値は保存できない |
| `agent.form.cli-context` | 「読み込む文脈」（選んだものだけ・リポジトリの設定も・すべて） | 選択 | 選ぶ | 新規は「リポジトリの設定も」。Codex では絞れない（押せない）。ホバー → 読み込むもの |
| `agent.form.autocompact` | 「自動で圧縮する量」 | 入力欄 | 書く | ホバー → CLI ごとの意味 |
| `agent.form.integ` | 「計測」：「承認待ち・応答終了」「コンテキスト・利用枠」（既存の表示を残す・既存があれば使わない）「トークン・推定費用」 | 切替（開閉）・切替・選択 | 開いて切り替える。「計測」のホバー → 「このエージェントで起動するときに使います。設定の「CLI」の既定より優先します」 | 名前と補足は `shared/integration.ts`（DEC-20261213-consistent-terms） |
| `agent.form.own` | 「このエージェントだけに持たせる知識」（選んだ数） | 切替（開閉） | 押す → ルール・メモリ、スキル、ツールを開く。ホバー → どのエージェントでも効かせたいものの置き場所 | 選んだものがあれば初めから開く |
| `agent.form.knowledge` | 「ルール・メモリ」 | 切替（チェック） | 選ぶ → 起動時に渡す | なければ「なし」 |
| `agent.form.skills` | 「スキル」 | 切替（チェック） | 選ぶ → 起動時にこのセッションだけに読み込む（選ばないスキルを禁止するものではない） | 使ったかどうかの印（「未使用」など） |
| `agent.form.tools` | 「ツール」 | 切替（チェック） | 選ぶ → 名前・用途・呼び方・場所を起動時に渡す | 「ファイルなし」 |
| `agent.form.check` | 「検証」 | ボタン | 押す → `profile_check`。結果を `agent.check` に出す | |
| `agent.form.save` | 「保存」 | ボタン（主） | 押す → `profile_save`（読んだときの版を条件にする） | |
| `agent.form.discard` | 「未保存」・「破棄」 | ボタン | 押す → 書きかけを捨てる | 書きかけがあるとき |
| `agent.form.archive` | 「アーカイブ」／「戻す」 | ボタン | 押す → 確認のあとアーカイブ／戻す | |

### 検証の結果と解決した内容（Check result） `agent.check`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `agent.check.exe` | 実行ファイル（パスとバージョン） | 表示 | — | 「検証」のあと |
| `agent.check.issue` | 「エラー: …」「警告: …」 | 表示 | — | 不明なフラグ・CLI の違いなど |
| `agent.check.resolved` | 解決した内容の表（「モデル指定」「役割の指示」「知識」「スキル」「ツール」「読み込む文脈」「承認待ち・応答終了」「コンテキスト・利用枠」「トークン・推定費用」。計測の欄と同じ名前。DEC-20261213-consistent-terms） | 表示 | — | 「適用」「未適用」「起動時に読み込む」「配置で利用」など。スキルは「…で利用可 n/m件」 |

### 版（Revisions） `agent.revisions`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `agent.revisions` | 「版」 | 表示 | ホバー → 編集しても過去のセッションは変わらないこと | 保存済みのとき |

### 履歴（History） `agent.history`

このエージェントで起動したセッションの一覧です（DEC-20261210-keep-links-on-agent-import）。

| 項目 | 内容 |
| --- | --- |
| コード | `Agents.tsx` › `AgentHistory` |
| データ | `profile_get`・`session_list`（`profileId`・300件） |
| 状態 | 0件は「履歴なし」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `agent.history.stats` | 「起動」「タスク」「セッション」「稼働中」の数 | 表示 | — | |
| `agent.history.row` | 起動の行（「起動」「名前」「プロジェクト」「状態」「経過」・トークン） | 行 | 押す → そのセッション | yoke-cli で別のセッションから起動したものはその旨。トークンが取れなければ「—」か「一部」 |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 計測の3つの名前が、欄と検証の結果で違う**（DEC-20261213-consistent-terms で直した。名前を `shared/integration.ts` の1か所にし、検証の結果の表も欄と同じ名前にした）。設定の欄は「承認待ち・応答終了」「コンテキスト・利用枠」「トークン・推定費用」。検証の結果の表は「状態（承認待ち等）」「コンテキスト使用率・利用枠」「トークン計測」。開始ダイアログは設定の欄と同じ名前。
- [x] **2. モデルの入れ方が画面で違う**。起動設定と共通の候補付き入力欄で、一覧にないモデル名も表示・入力できる（DEC-20261226-screen-consistency）。
- [x] **3. 履歴の表のホバーに「hooks・OpenTelemetry」が地の文で出る**（DEC-20261213-consistent-terms で直した。「トークンを受け取れたセッションだけ（…OpenTelemetry）」と目的で言い、仕組みは補足に）。トークンの列の見出しのホバーが「hooks・OpenTelemetryで計測できたセッションだけ」。docs/20 §2 は目的で言い換え、補足だけに使うとしている。
