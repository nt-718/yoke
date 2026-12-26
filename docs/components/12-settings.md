# 設定（Settings） `set`

設定は、一般・表示・CLI・データ・診断のタブに分かれます。項目名から探す検索と、個別の設定がどの範囲へ効くかを一緒に確認します。

## 画面から読む

![設定の参考画面：領域と操作を確認する](../screenshots/2026-12-20-display.jpg)

1. 写真は言語と配色の設定です。OSに合わせる設定と明示指定を区別します。
2. モデル・作業場所・外部アプリの既定と、タスク固有の設定を区別します。
3. CLI診断、保存先、バックアップの操作は、適用先と失敗時の案内まで確認します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。タブは「一般」「表示」「CLI」「データ」「診断」で、よく変えるものを先に置きます。タブの右の検索欄で、全部のタブの項目名・説明から探せます（DEC-20261206-settings-search）。設定は項目ごとに、変えたときに保存します（保存ボタンはありません）。

| 項目 | 内容 |
| --- | --- |
| ルート | `{ screen: "settings" }`・`{ screen: "settings", id: "cli" }` など（id はタブ） |
| コード | `src/features/settings/Settings.tsx` › `Settings`・`SettingsSearchResults`・`ReturnBanner`・`GeneralSettings`・`KeyboardSettings`・`ExternalAppSettings`・`AiWorkSettings`・`DisplaySettings`・`AppearanceSettings`・`CliSettings`・`CliExtraSettings`・`YokeCliSettings`・`DataSettings`・`DiagSettings`・`useSettings`。キーの欄は `HotkeyField.tsx`、スマホのカードは `PhoneSettings.tsx` › `PhoneSettings`。文字の欄は `src/features/settings/TextSetting.tsx` › `TextSetting` |
| 入口 | サイドメニューの「設定」・⌘,・g ,・ダッシュボードと開始ダイアログの「設定」（CLI のタブ） |
| データ | `settings_get`・`settings_update`・`agent_list`・`agent_detect`・`agent_select`・`agent_register_manual`・`external_apps`・バックアップ・保持期間・診断・受信の IPC |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S07・docs/09。DEC-20261126-information-priority・DEC-20261126-cli-missing-guidance・DEC-20261127-side-menu-icons・DEC-20261127-issues-in-app・DEC-20261129-side-menu-collapsed-icons・DEC-20261130-restore-archived-agents・DEC-20261205-context-gauge-warning・DEC-20261205-reinject-first-request・DEC-20261206-settings-search |

## 領域の並び

```text
設定
├ 元の作業へ戻る帯 set.return
├ タブ・検索 set.tabs
├ 一般 set.general     … 作業フォルダ・モデル・文脈・通知・スマホ・キーボード・アプリ・アプリ連携・課題・次の指示の候補
├ 表示 set.display     … 表示（言語・配色・表示倍率・透過・ぼかし・タイトルバー）・端末
├ CLI set.cli          … CLI の検出・能力・利用枠・計測の既定・追加の PATH・yoke-cli
├ データ set.data      … 保持期間・バックアップ・復元
└ 診断 set.diag        … モード（実データ・デモ）・診断・受信・隔離したイベント
```

## 領域

### 元の作業へ戻る帯（Return banner） `set.return`

CLI が見つからないときに、開始ダイアログから設定へ寄り道した場合に出します（DEC-20261126-information-priority・DEC-20261126-cli-missing-guidance）。

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `set.return.state` | 「CLI 準備完了」／「CLI 未設定」 | 表示 | — | 寄り道してきたとき |
| `set.return.back` | 「戻る」 | ボタン | 押す → 元のタスクへ戻り、開始ダイアログを開き直す | |
| `set.return.close` | 戻る案内を閉じる（×） | ボタン | 押す → 帯を消す | |

### タブ・検索（Tabs and search） `set.tabs`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `set.tabs` | 「一般」「表示」「CLI」「データ」「診断」 | タブ | 押す・⌥⌘[ ] → そのタブ | 検索中は「すべてのタブから」に替わる |
| `set.tabs.search` | 「設定を検索」 | 入力欄 | 書く → 全部のタブの項目名・説明から探す | DEC-20261206-settings-search |
| `set.tabs.result` | 検索の結果（タブごと）・「このタブを開く」 | ボタン | 押す → そのタブを開く | |

### 一般（General） `set.general`

| 項目 | 内容 |
| --- | --- |
| コード | `Settings.tsx` › `GeneralSettings`・`KeyboardSettings`・`ExternalAppSettings`・`AiWorkSettings` |
| 部品 | `ui.Card`・`ui.Field`・`ui.Toggle`・`ui.Hint`・`TextSetting` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `set.general.roots` | 「作業フォルダ」：「本線の置き場」・追加 | 入力欄・ボタン | 書く／押す → 本線の置き場にフォルダを足す | 設定 `sourceRoots` |
| `set.general.units-root` | 「作成先」 | 入力欄 | 書く（絶対パスか ~/ から） | 作業フォルダを作る所 |
| `set.general.guide` | 「作業場所の案内をエージェントに渡す」 | 切替 | 入れる・外す | |
| `set.general.model` | モデル（CLI ごと） | 選択・入力欄 | 選ぶ | エージェントにモデルがないときに使う。空は「CLIの既定」 |
| `set.general.ctx-warn` | 「文脈」：「会話の量の目安（トークン）」 | 入力欄 | 書く | 既定 200,000。状態行・円・重い会話の色に使う（DEC-20261205-context-gauge-warning） |
| `set.general.agentless-context` | 「エージェントなしで読み込む文脈」 | 選択 | 選ぶ（「選んだものだけ」「リポジトリの設定も」「すべて」） | 既定は「リポジトリの設定も」。設定 `agentlessCliContext`。今の値の説明はホバー（DEC-20261212-agentless-repo-settings） |
| `set.general.autocompact` | 「自動で圧縮する量」 | 入力欄・選択 | 書く | CLI ごとの意味はホバー（DEC-20261205-reinject-first-request） |
| `set.general.notify` | 「通知」：「macOS通知」「承認待ち」「入力待ち」「異常終了」「利用枠」 | 切替 | 入れる・外す | macOS 通知を切ると下は押せない |
| `set.general.quota` | 「しきい値（%）」「古い値（分）」 | 入力欄 | 書く | 利用枠の通知・「古い値」の判断 |
| `set.general.phone` | 「スマホ」：「スマホから使う」 | 切替 | 入れる → スマホの画面を配り始める（設定 `remoteEnabled`） | 既定はオフ。動いていれば開く場所を出す（スマホで開く名前がなければ「いまはこの Mac の中からだけ開けます」）。待ち受けられなければ理由をアンバーで（DEC-20261224-phone-remote） |
| `set.general.phone.link` | 「外出先のスマホからも開けるようにする」：Tailscale の3つの手順（「入手する ↗」・コマンドとコピー・「この名前で開く」・「スマホで開く名前」） | 表示・ボタン・入力欄 | 「この名前で開く」→ 見つけた Mac の名前を設定 `remotePublicHost` に入れる | 済んだ段は番号を ✓ に。すべて済めば手順を消し、開く場所とコピーだけを出す。入っていない・つながっていない・別のものを開いている・確かめられない、を段の下に出す。コマンドの下に、Mac の名前が公開の証明書の記録に載ることをアンバーで出す。Funnel でインターネットに公開されていれば赤で（DEC-20261224-phone-over-tailscale） |
| `set.general.phone.register` | 「スマホを登録」 | ボタン | 押す → 合言葉と、登録の画面を開く QR を出す。「やめる」で消す | 動いているとき。5分で消える。QR はスマホで開く名前があるとき |
| `set.general.phone.request` | 登録の確認（端末の名前・4桁の番号）：「登録する」「断る」 | ボタン | 「登録する」→ その端末から使えるようにする | スマホが合言葉を入れたとき |
| `set.general.phone.device` | 登録した端末の行（名前・「最後に使用」・「未使用」・「通知オン」）・「解除」 | 表示・ボタン | 押す → 確認のあと、その端末から使えなくする | |
| `set.general.keyboard` | 「キーボード」：「vim キー」・「キー一覧」 | 切替・ボタン | 切り替える。「キー一覧」→ キー一覧 | |
| `set.general.hotkey` | 「yoke を呼ぶキー」 | キーの欄 | 押す → 組み合わせを登録（Esc でやめる） | どのアプリからでも効く。対応待ちがあれば移り、なければ表示／非表示。未設定なら「未設定」 |
| `set.general.app` | 「アプリ」：「タイムゾーン」「閉じても動かし続ける」 | 入力欄・切替 | 書く・切り替える | タイムゾーンは日別の集計の区切り |
| `set.general.apps` | 「アプリ連携」：「エディタ」「ターミナル」「ペインのエディタ」「実行ファイル」「シェル・エディタのペイン」 | 選択・入力欄・切替 | 選ぶ・書く | ペインのエディタが使えなければ理由をアンバーで |
| `set.general.issues` | 課題：BACKLOG_API_KEY・BACKLOG_SPACE の読み込み・「Backlogのスペース」 | ボタン・入力欄 | 押す → ログインシェルの設定から読む（値は保存しない） | 読めたかをバッジで（DEC-20261127-issues-in-app） |
| `set.general.suggest` | 次の指示の候補：「候補を出す」「候補のモデル」 | 切替・入力欄 | 入れる → Claude Code のチャットで次の指示の候補を出す | 候補ごとに短いモデル呼び出しが1回あり、利用枠・料金を使う（ホバー） |

### 表示（Display） `set.display`

| 項目 | 内容 |
| --- | --- |
| コード | `Settings.tsx` › `DisplaySettings`・`AppearanceSettings` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `set.display.language` | 「言語」 | 切替（ラジオ） | 選ぶ → 画面の言語を替える | |
| `set.display.theme` | 「配色」（システムに合わせる・ダーク・ライト） | 切替（ラジオ） | 選ぶ | |
| `set.display.design` | 「デザイン」（Iceberg・Solarized・Gruvbox・Catppuccin・Tokyo Night・Rosé Pine・Everforest・GitHub） | 切替（ラジオ。見本の色つき） | 選ぶ → すぐに配色を替える。見本にマウスを載せると出典 | DEC-20261128-color-themes-and-transparency・DEC-20261212-eight-color-themes |
| `set.display.zoom` | 「表示倍率」 | 選択 | 選ぶ | |
| `set.display.transparent` | 「背景を透過」・「ぼかす」 | 切替 | 入れる・外す | ぼかしは透過のとき |
| `set.display.titlebar` | 「タイトルバーを隠す」 | 切替 | 入れる → タイトルバーを隠し、空いた所でウィンドウを動かせる | DEC-20261129-side-menu-collapsed-icons |
| `set.display.term-font` | 「端末」：「フォントサイズ」（9〜28）・「フォント」 | 入力欄 | 書く | |
| `set.display.term-meta` | 「⌥ をメタキーにする」 | 切替 | 入れる・外す | |
| `set.display.term-sr` | 「スクリーンリーダー」 | 切替 | 入れる → 端末を読み上げに対応させる | |

### CLI（CLI） `set.cli`

| 項目 | 内容 |
| --- | --- |
| コード | `Settings.tsx` › `CliSettings`・`CliExtraSettings`・`YokeCliSettings` |
| データ | `agent_list`・`agent_detect`・`agent_select`・`agent_register_manual`・利用枠・`codex_account_refresh`・yoke-cli の許可と記録 |
| 状態 | 検出中は「検出中」 |
| 関連 | DEC-20261126-information-priority・DEC-20261126-cli-missing-guidance・DEC-20261128-cli-skill-management |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `set.cli.detect` | 「検出」 | ボタン | 押す → CLI を探し直して診断する（「検出・診断しました」） | ホバー → GUI アプリの PATH は普段のシェルと違うことがあること |
| `set.cli.add` | 「＋ Claude Code」「＋ Codex」 | ボタン | 押す → 場所を指定して登録 | |
| `set.cli.row` | CLI の行（「使用する」・パス・バージョン・種別・状態） | 切替（ラジオ）・表示 | 選ぶ → その CLI を使う | 「手動」「CLIなし」など |
| `set.cli.caps` | 「能力」（対応・非対応・未確認） | 表示 | — | CLI の版で使える機能。欠けるものは false/unknown |
| `set.cli.quota` | 「利用枠」「アカウント」「Codexアカウント」・「取得」 | 表示・ボタン | 押す → 取り直す | 読み取り専用。セッションへは割り当てない |
| `set.cli.integ` | 計測の既定：「承認待ち・応答終了」「コンテキスト・利用枠」（既存の status line の扱い）「トークン・推定費用」 | 切替・選択 | 切り替える。カードの見出し「計測の既定」のホバー → エージェントを選ばない起動の既定で、開始ダイアログでその起動だけ変えられること、エージェントで起動するときはエージェントの計測を使うこと | エージェントを選ばない起動の既定（開始ダイアログの最初の値）。名前と補足は `shared/integration.ts`（DEC-20261213-consistent-terms） |
| `set.cli.path` | 追加の PATH：ログインシェルから読み込む・「追加のフォルダ」 | ボタン・入力欄 | 押す → ログインシェルの起動ファイルを動かして読む。書く（1行に1つ、絶対パス） | |
| `set.cli.yoke-cli` | yoke-cli：PATH への追加・「常に許可」・「最近の操作」 | ボタン・表示 | 「PATH に追加」→ シェルの設定に足す | 承認を代わりに行わないことの説明（DEC-20261128-cli-skill-management）。最近の操作には、スマホからの操作も端末の名前つきで並ぶ（DEC-20261224-phone-remote） |

### データ（Data） `set.data`

| 項目 | 内容 |
| --- | --- |
| コード | `Settings.tsx` › `DataSettings` |
| 状態 | データはこの Mac の中に、暗号化せずに保存する。端末の全出力・プロンプトの本文・API 応答の本文は保存しない（説明の文） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `set.data.retention` | 「保持期間」：「観測（日）」「日別の集計（日）」 | 入力欄 | 書く | 観測を消しても日別の集計は残る |
| `set.data.prune` | 「整理」 | ボタン | 押す → 確認（「期間を過ぎたデータを消しますか？」「消したデータは元に戻せません。」）のあと「消す」 | |
| `set.data.backup` | 「バックアップ」：「バックアップ（世代）」・「作成」 | 入力欄・ボタン | 押す → 今すぐ作る（「作成中…」「作成しました」） | 登録した既存のファイルは含まない |
| `set.data.restore` | バックアップの行・「復元」 | ボタン | 押す → 確認のあと置き換える（今のデータは退避する）。画面を再読み込みする | 「復元前」「更新前」などの種類 |

### 診断（Diagnostics） `set.diag`

| 項目 | 内容 |
| --- | --- |
| コード | `Settings.tsx` › `DiagSettings` |
| 状態 | 読み取りだけで、書き換えない |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `set.diag.mode` | 「モード」：「実データ」／「デモ」・「デモへ」「実データへ」 | 表示・ボタン | 押す → 確認（「モードの切替」）のあと切り替え、画面を読み直す | デモは架空のデータ（別の DB）で、CLI を起動しない |
| `set.diag.info` | 「診断」：バージョン・Claude Code の設定など | 表示 | 更新を押す → 読み直す | |
| `set.diag.received` | 「受信」：受信口・稼働中・停止・成功・拒否 | 表示 | — | 連携のイベントを受け取った数 |
| `set.diag.quarantine` | 「隔離したイベント」 | 表示 | — | 形の合わないイベント。なければ「なし」 |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [x] **1. 計測の3つの切替が4か所にある**（DEC-20261213-consistent-terms で直した。切替の場所は変えず、設定・エージェント・開始ダイアログの「計測」のホバーに、どこの値が使われるかを書いた）。設定の CLI・開始ダイアログ・エージェント・（エージェントの検証の結果）。どこの値が優先かを、画面だけでは読み取れない（エージェントの点検メモ 1 の言葉の違いも同じ所）。
- [ ] **2. このファイルは項目の粒度を粗く書いている**。設定は項目が多いので、カードごとにまとめた。キーの欄（`HotkeyField`）や、各項目のホバーの文までは書いていない。必要なら項目ごとに分ける。
