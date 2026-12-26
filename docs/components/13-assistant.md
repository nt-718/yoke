# アシスタント（Assistant） `asst`

アシスタントは、現在見ている作業を文脈として渡し、yokeの操作を相談するパネルです。写真はデモのためCLIを起動しない状態で、案の流れは別の図で確認します。

## 画面から読む

![アシスタントの参考画面：領域と操作を確認する](../screenshots/2026-12-20-assistant.jpg)

1. パネルの開閉と、会話runの起動・停止を分けます。
2. 変更案は人がカードで確認・編集してから反映し、提案元が勝手に適用しません。
3. 利用枠、渡す文脈、失敗や渡しそびれた依頼の扱いを確認します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。アシスタントは yoke を操作する AI で、アプリの右端のパネルに出します。中身は「yoke 操作」エージェントで起動した普通の Claude Code のセッションで、yoke が自分でモデルを呼ぶことはありません（docs/16・DEC-20261128-assistant-and-proposals）。アシスタントは Claude Code だけです（Codex は対象外。ユーザーの判断）。

| 項目 | 内容 |
| --- | --- |
| ルート | なし（どの画面でも右端に出す） |
| コード | `src/features/assistant/AssistantPanel.tsx` › `AssistantPanel`・`ContextChip`・`StartComposer`・`ModelPicker`・`Proposals`・`ProposalCard`・`ProposalForm`・`MemoryForm`・`PanelResizer`。状態は `assistant/store.ts`、文脈は `assistant/context.ts`。操作の確認は `features/control/ControlConfirm.tsx` › `ControlConfirmHost` |
| 入口 | ⇧⌘I・ステータスラインの「アシスタント」・コマンドの「表示: アシスタント」。ほかの画面の「アシスタント」「メモリに残す」ボタン（入力欄に依頼を入れる） |
| データ | `assistant_state`・`assistant_start`・`attention_list`・`conversation_read`・`session_stop`・`settings_update`（`assistantModel`）・`proposal_list`・`proposal_edit`・`proposal_apply`・`proposal_apply_memory`・`proposal_reject`・`proposal_handoff`・`profile_list` |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/16。DEC-20261128-assistant-and-proposals・DEC-20261129-memory-proposals・DEC-20261129-confirm-agent-rule-changes・DEC-20261129-assistant-add-project・DEC-20261129-prepare-diff-review・DEC-20261206-narrow-window-panels・DEC-20261213-assistant-penguin |

## 領域の並び

```text
アシスタント
├ 見出し asst.head            … ペンギン・名前・状態・隠す
├ 操作の行 asst.bar           … モデル・エージェントの設定・チャット/端末・停止
├ 操作できない帯 asst.no-control
├ 渡しそびれた依頼 asst.pending
├ 変更案 asst.proposals
│ └ 変更案のカード asst.proposal
├ 本体
│ ├ 起動前の入力欄 asst.start   … ペンギン・対象のチップ・頼むこと・送信・再開
│ ├ チャット（06-session.md の pane.chat・pane.composer と同じ部品）
│ └ 「ワークスペースで表示中」
└ 幅の境界 asst.resizer

ダイアログ：操作の許可 asst.control（yoke-cli からの操作の確認）
```

パネルを開いただけでは起動しません（利用枠を使うため）。幅が足りないときは、右パネルと後から開いた方だけを出します（DEC-20261206-narrow-window-panels）。

## 領域

### 見出しと操作の行（Head and bar） `asst.head`・`asst.bar`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `asst.head.penguin` | ペンギン | 表示 | — | 起動中だけ。アシスタントの run の状態で動く（作業中・承認・入力待ち・応答終了・状態不明）。読み上げない飾り。視差効果を減らす設定では動かさない（DEC-20261213-assistant-penguin） |
| `asst.head.title` | 「アシスタント」（エージェントのアイコン付き） | 表示 | — | |
| `asst.head.state` | 状態の点・状態 | 表示 | — | 待ちがあれば「承認待ち」 |
| `asst.head.hide` | アシスタントを隠す | ボタン | 押す・⇧⌘I → 隠す | |
| `asst.bar.model` | 「モデル」（既定のモデル・別名・その他） | 選択・入力欄 | 選ぶ → 設定に保存。「その他」→ 名前を書く | 稼働中なら「モデルは次の起動から使います」。使えない文字は断る |
| `asst.bar.agent` | エージェントの設定 | ボタン | 押す → エージェントの画面（役割の指示・追加の引数） | |
| `asst.bar.view` | 吹き出し・`>_` のアイコン | 切替 | 押す → 表示を切り替える | 起動しているとき。ホバー → 「チャット表示」「端末表示」（DEC-20261212-merge-status-into-input） |
| `asst.bar.stop` | 「停止」 | ボタン（危険） | 押す → 停止（中断→猶予→終了） | 稼働中のとき |

### 操作できない帯・渡しそびれた依頼（Notices） `asst.no-control`・`asst.pending`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `asst.no-control` | 「yoke を操作できません（制御ソケットなし）」 | 表示 | — | 制御ソケットが使えないとき |
| `asst.pending.text` | ほかの画面から入れた依頼の文 | 表示 | — | 入力欄がまだない間（起動前・最初の会話の前・ワークスペースで表示中）だけ。入力欄に入れたら消える |
| `asst.pending.copy` | ⧉ | ボタン | 押す → クリップボードへ | ホバー → 「コピー」（DEC-20261212-merge-status-into-input） |
| `asst.pending.discard` | 「取消」 | ボタン | 押す → 依頼を捨てる | |

### 起動前の入力欄（Start composer） `asst.start`

| 項目 | 内容 |
| --- | --- |
| コード | `AssistantPanel.tsx` › `StartComposer`・`ContextChip`。ペンギンは `app/Penguin.tsx` › `AssistantPenguin`（絵は `app/mascot.ts` › `buddyFrames`） |
| 状態 | 送ると Claude Code を起動し、CLI の利用枠を使う。会話が始まらなかったら、依頼を入力欄に戻す |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `asst.start.penguin` | 手を振るペンギン・「何をしましょうか？」 | 表示 | — | 起動前で、起動できるとき。読み上げない飾り（DEC-20261213-assistant-penguin） |
| `asst.start.context-add` | 「＋ 対象」 | ボタン | 押す → 今見ている対象（差分・ファイル・タスクなど）を送信時に添える | 添えていないとき |
| `asst.start.context` | 「対象」・依頼の対象の選択・外す | 選択・ボタン | 選ぶ → 添える対象を変える。× → 添えない | 添えているとき。画面の名前と対象を1行で |
| `asst.start.input` | 「頼むこと」 | 入力欄 | Enter → 送信（起動する） | |
| `asst.start.send` | 送信 | ボタン | 押す → 起動して最初の依頼として送る | 空なら押せない。起動中は busy の文 |
| `asst.start.resume` | 「再開」／「続きで送る」 | リンク | 押す → 前回の会話を開く（書いた文があれば続きとして送る） | 前回の会話があるとき |

### 変更案（Proposals） `asst.proposals`・`asst.proposal`

アシスタント・エージェントが出し、人が確かめて適用する変更です。反映・却下は人がここで押します。

| 項目 | 内容 |
| --- | --- |
| コード | `AssistantPanel.tsx` › `Proposals`・`ProposalCard`・`ProposalForm`・`MemoryForm` |
| データ | `proposal_list`（30件）・`proposal_edit`（確認待ちの案を人が直す。DEC-20261129-prepare-diff-review）・`proposal_apply`・`proposal_apply_memory`・`proposal_reject`・`proposal_handoff` |
| 状態 | 反映すると、作業ならタスクを作り、起動するなら開始へ進む（変更案から来たことを「入力：変更案」で示す） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `asst.proposal.kind` | 「セッション」「タスク」「メモリ」 | バッジ | — | 案の種類 |
| `asst.proposal.facts` | 「プロジェクト」「場所」「リポジトリ」「作業フォルダ」「課題」「タスク」「頼むこと」 | 表示 | 「表示」／「隠す」→ 頼むことの全文 | 案の中身 |
| `asst.proposal.quota` | 「利用枠を使用」 | バッジ | ホバー → 反映するとセッションを起動すること | 起動する案のとき |
| `asst.proposal.title` | タスク名・頼むこと | 入力欄 | 書く → 欄を離れると案を直す | 作業の案で確認待ちのとき |
| `asst.proposal.agent` | エージェント | 選択 | 選ぶ → 案を直す | 「プロジェクトの既定（…）」も選べる |
| `asst.proposal.launch` | 「起動」・「頼むことを送る」・「差分を並べる」 | 切替（チェック） | 入れる・外す → 案を直す | |
| `asst.proposal.memory` | メモリの題名・本文・「エージェント」 | 入力欄・切替（チェック） | 書く・選ぶ → 反映でメモリを保存し、選んだエージェントに次の起動から渡す | メモリの案のとき。この作業をしたエージェントに「担当」 |
| `asst.proposal.edit` | 「編集」 | ボタン | 押す → 「新しい作業」に値を入れて開く（そこで直してから作る） | 作業の案のとき |
| `asst.proposal.reject` | 「却下」・「理由」・「戻る」 | ボタン・入力欄 | 押す → 理由の欄を出す。もう一度「却下」→ 却下 | |
| `asst.proposal.apply` | 「開始」「覚える」「作成」 | ボタン（主） | 押す → 反映する（案の種類と起動の有無で文言が変わる。`applyLabel`。起動するものは新しい作業・開始ダイアログと同じ「開始」。DEC-20261213-consistent-terms） | 押している間は「反映中…」 |

### 本体（Body） `asst.body`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `asst.body.loading` | 「読み込み中」 | 表示 | — | 状態を読む間 |
| `asst.body.chat` | チャット | — | `pane.chat.*`・`pane.composer.*` と同じ。送信時に画面の文脈を1行添える | 起動しているとき |
| `asst.body.in-ws` | 「ワークスペースで表示中」 | 表示 | — | アシスタントのセッションをワークスペースのペインで開いているとき |
| `asst.resizer` | アシスタントの幅 | 境界（separator） | ドラッグ → 幅を変える。ダブルクリック → 元の幅 | |

### 操作の許可（Control confirm） `asst.control`

yoke が起動したセッションの中から yoke-cli で、起動・送信・停止・再開、スキルの配置、エージェントやルールの変更、プロジェクトの追加、シェル・エディタ・外部アプリを開く操作をするときの確認です（docs/15・DEC-20261129-confirm-agent-rule-changes・DEC-20261129-assistant-add-project）。

| 項目 | 内容 |
| --- | --- |
| コード | `features/control/ControlConfirm.tsx` › `ControlConfirmHost` |
| 状態 | 時間切れ・閉じる・Esc は拒否になる |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `asst.control.title` | 「操作の許可」 | 表示 | — | |
| `asst.control.facts` | 「操作」「要求元」「タスク」「内容」「利用枠」 | 表示 | — | 操作の名前（セッションの起動・依頼の送信・スキルの配置 など） |
| `asst.control.allow` | 「許可」 | ボタン（主） | 押す → この1回を許可 | |
| `asst.control.always` | 「常に許可」／「開く操作を常に許可」 | ボタン | 押す → このエージェントからのその種類の操作を、以後確認しない | 起動などと、シェル・エディタ・外部アプリを開く操作は別に覚える |
| `asst.control.deny` | 「拒否」 | ボタン | 押す → 拒否 | |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 画面の名前の表が2つある**（DEC-20261213-consistent-terms で直した。アシスタント・サイドメニュー・未保存の一覧の名前を `layout.ts` › `PAGE_LABEL` から取る）。アシスタントの文脈の画面の名前（`AssistantPanel.tsx` の表：「プロジェクト一覧」「ルール・メモリ」など）と、ワークスペースのページの名前（`layout.ts` › `PAGE_LABEL`：「プロジェクト」「ライブラリ」）、サイドメニューの名前（`app/navigation/screens.ts` › `nav`）が別々にある。ライブラリを「ルール・メモリ」と呼ぶ所が残っている。
- [x] **2. 「作成して開始」と「開始」**（DEC-20261213-consistent-terms で直した。起動する案の主ボタンは「開始」（`kind: launch` も））。変更案の主ボタンは「作成して開始」。新しい作業の同じ動きのボタンは「開始」（14-dialogs.md）。
