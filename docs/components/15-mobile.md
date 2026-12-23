# スマホの画面（Phone） `mb`

スマホのブラウザで開く、操作だけの画面です。エージェントは Mac で動き、ここには登録した端末だけが入れます（DEC-230）。写真は架空のデータです。

## 画面から読む

![スマホの画面：一覧、会話と承認、新しい作業の確認](../screenshots/2026-12-24-phone.jpg)

1. 左は一覧です。承認・質問を待っているものが先頭に並びます。
2. 中央は会話です。下の帯に、いま答えることか、指示を書く欄のどちらか1つが出ます。
3. 右は新しい作業の確認です。ここで見せた内容のとおりに始まります。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

| 項目 | 内容 |
| --- | --- |
| ルート | アプリ本体とは別の入口 `mobile.html`。`#/`（一覧）・`#/run/<ID>`（会話）・`#/new`（新しい作業）。`src/mobile/model.ts` › `parseRoute` |
| コード | `src/mobile/MobileApp.tsx` › `MobileApp`、`PairScreen.tsx` › `PairScreen`、`RunList.tsx` › `RunList`、`RunScreen.tsx` › `RunScreen`、`ChatLog.tsx` › `ChatLog`、`NewWorkScreen.tsx` › `NewWorkScreen`。通信は `src/mobile/http.ts`、見た目は `src/mobile/mobile.css` |
| 入口 | スマホのブラウザ（Tailscale の https の名前。DEC-231）。オン・オフと端末の登録は設定の「スマホ」（[12-settings.md](12-settings.md) `set.general.phone`） |
| データ | `app_info`・`session_list`・`attention_list`・`conversation_read`・`approval_pending`・`approval_answer`・`session_send_prompt`・`session_stop`・`project_list`・`project_repo_branches`・`profile_list`・`work_preview`・`work_start`（docs/14「スマホの画面の口」） |
| 参考画面 | [撮影時点を明記した写真](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S08・docs/09。DEC-101・230・231 |

言葉は Mac の yoke の設定に、明暗はスマホの設定に合わせます。押せるものは 44px 以上の高さにします。

## 領域の並び

```text
スマホの画面
├ 端末の登録 mb.pair          … 登録していないときだけ
├ つながらないときの帯 mb.offline
├ 一覧 mb.list
├ 会話 mb.run
└ 新しい作業 mb.new
```

## 領域

### 端末の登録（Register） `mb.pair`

登録していない端末・解除した端末では、この画面だけを出します。

| 項目 | 内容 |
| --- | --- |
| コード | `PairScreen.tsx` › `PairScreen`（目印：`.mb-pair`） |
| 部品 | `ui.Field`・`ui.Button`・`ui.Spinner` |
| 状態 | 合言葉が違う・切れた・Mac で断られたときは、理由を出して最初に戻る |
| 関連 | DEC-230 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `mb.pair.code` | 「合言葉」 | 入力欄 | 書く（大文字と区切りは自動） | QR で開いたら入っていて、「合言葉は入っています」と出す（DEC-231） |
| `mb.pair.name` | 「この端末の名前」 | 入力欄 | 書く | 端末の種類から候補を入れておく。Mac の確認・一覧・操作の記録に出る |
| `mb.pair.ask` | 「登録を頼む」 | ボタン（主） | 押す → Mac に登録の確認を出す | 合言葉が8文字そろうまで押せない |
| `mb.pair.check` | 4桁の番号・「Mac での操作を待っています」 | 表示 | — | 頼んだ後。Mac にも同じ番号が出る |
| `mb.pair.cancel` | 「やめる」 | ボタン | 押す → 合言葉の入力へ戻る | 頼んだ後 |

### つながらないときの帯（Offline） `mb.offline`

| 項目 | 内容 |
| --- | --- |
| コード | `MobileApp.tsx` › `MobileApp`（目印：`.mb-offline`） |
| 状態 | 自動でもつなぎ直し、つながれば消える。下の画面と書きかけは残す |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `mb.offline.retry` | 「つなぎ直す」 | ボタン | 押す → すぐに確かめる | Mac の yoke につながらないとき |

### 一覧（List） `mb.list`

| 項目 | 内容 |
| --- | --- |
| コード | `RunList.tsx` › `RunList`。分け方は `src/mobile/model.ts` › `splitRuns` |
| 部品 | `ui.Pill`・`ui.Empty`・`ui.ErrorBox`・`ui.Loading` |
| 状態 | 空は「セッションはまだありません」。アシスタントは出さない。新しい60件まで |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `mb.list.new` | 「新しい作業」 | リンク | 押す → `mb.new` | |
| `mb.list.section` | 「対応待ち」「稼働中」「最近」と件数 | 表示 | — | 1件以上あるものだけ |
| `mb.list.row` | セッションの行（状態〔質問・計画の確認は「承認待ち」と分ける〕・時刻・名前・プロジェクト・ブランチ・エージェント） | 行 | 押す → `mb.run` | 名前がエージェント名のままなら、タスク名を出す（`src/mobile/model.ts` › `runName`） |
| `mb.list.row.ask` | 求められていること（1行。許可する操作・質問の文・計画の見出し） | 表示 | — | 対応待ちのとき |

### 会話（Conversation） `mb.run`

| 項目 | 内容 |
| --- | --- |
| コード | `RunScreen.tsx` › `RunScreen`、会話の並びは `ChatLog.tsx` › `ChatLog` |
| 部品 | `ui.Markdown`・`ui.SendButton`・`sessions/ApprovalCard.tsx` › `ApprovalCard`（Mac と同じ承認カード）。まとめ方は `sessions/toolGroups.ts`、長い依頼は `sessions/longText.ts` |
| 状態 | 直近120項目まで。それより前は「これより前の会話は Mac で見られます」。会話がまだなければ理由を出す。画像は枚数だけ |
| 関連 | DEC-101・DEC-121・DEC-222・DEC-230 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `mb.run.back` | 一覧へ戻る（←） | リンク | 押す → `mb.list` | |
| `mb.run.interrupt` | 「中断」 | ボタン | 押す → Ctrl-C を送る | 稼働中 |
| `mb.run.quit` | 「終了」→「CLI を終了しますか？」「終了する」「やめる」 | ボタン | もう一度「終了する」を押す → CLI を終了する | 稼働中。「終了」と同じ位置には「やめる」を置く |
| `mb.run.log` | 依頼・返答・ツール（まとめて1行。押すと開く）・「思考」 | 表示・切替（開閉） | 押す → 中身を開く | ツールの失敗は赤で件数 |
| `mb.run.latest` | 「↓ 最新へ」 | ボタン | 押す → いちばん下へ移り、新しい発言についていく | 上へ送ったとき |
| `mb.run.approval` | 承認カード（承認・質問・計画） | ボタン・入力欄 | Mac の承認カードと同じ（[06-session.md](06-session.md)） | 答えを待っているとき。出てから0.6秒は押せない |
| `mb.run.terminal` | 「Mac の端末で答えてください」 | 表示 | — | 端末でしか答えられない確認のとき |
| `mb.run.compose` | 「指示を書く」・送信 | 入力欄・ボタン | 書いて押す → 送る | 対応待ちでないとき。断られたら理由を出し、文は残す |
| `mb.run.readonly` | 「このCLIは承認待ちを確かめられないため、スマホからは送れません（見る・止めるだけ）」 | 表示 | — | Codex など |

### 新しい作業（New work） `mb.new`

| 項目 | 内容 |
| --- | --- |
| コード | `NewWorkScreen.tsx` › `NewWorkScreen`。名前とブランチの付け方は `projects/newWorkDraft.ts`（Mac と同じ） |
| 部品 | `ui.Field`・`ui.Button` |
| 状態 | プロジェクトがなければ「プロジェクトがありません。Mac で作ってください」。書きかけは一覧へ戻っても残る |
| 関連 | DEC-125・DEC-184・DEC-230 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `mb.new.request` | 「頼むこと」 | 入力欄 | 書く | 1行目がタスク名になる |
| `mb.new.project` | 「プロジェクト」 | 選択 | 選ぶ | 最初は稼働中のセッションが多いもの |
| `mb.new.repo` | 「使うリポジトリ」 | 切替（チェック） | 選ぶ | 既定の作業フォルダがなく、リポジトリが複数のとき |
| `mb.new.agent` | 「エージェント」（「プロジェクトの既定」ほか） | 選択 | 選ぶ | |
| `mb.new.review` | 「内容を確かめる」 | ボタン（主） | 押す → 始める内容を出す（まだ何も作らない） | 頼むことと場所が決まるまで押せない。英数字1語だけの依頼は、理由を出して断る（CLI のコマンドと間違われるため） |
| `mb.new.shown` | 始める内容（「タスク」「プロジェクト」「場所」「ブランチ」「エージェント」「頼むこと」と注意） | 表示 | — | |
| `mb.new.edit` | 「直す」 | ボタン | 押す → 入力へ戻る | |
| `mb.new.start` | 「開始」 | ボタン（主） | 押す → 作って起動し、`mb.run` を開く | 権限を緩めるエージェントでは出さず、「スマホからは始められません。Mac で確かめてください」と理由を出す |
| `mb.new.held` | 起動しなかった理由・「一覧へ」 | 表示・リンク | 押す → `mb.list` | タスクは作ったが、起動の直前に注意が出たとき |

## 点検メモ

- [ ] **1. 使わない端末の部品も読み込む**。ツールのまとめ方を Mac と共有しているため、xterm などを含む約 890KB の JavaScript を読む。回線が細いと最初の表示が遅い。
