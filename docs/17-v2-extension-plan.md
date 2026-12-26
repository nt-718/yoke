# V2 拡張計画：CLIの追加・API・MCP・vim・キャラクター

このページは保留中のV2構想です。CLI追加・API・MCP・エディタ・キャラクター表現の境界を検討する資料で、ここにある案を現行機能として案内しません。

## 先に押さえること

- 状態は保留です。使いやすさの見直しを優先した判断を維持します。
- CLIの定義、接続方法、観測の段階は別の軸として検討します。
- 採用する案は実装前に新しいADRと受け入れ条件へ落とします。

## 保留中の拡張案の位置づけ

![保留中の拡張案の位置づけ](diagrams/v2-boundaries.svg)

読み方：点線は検討対象を表します。実装の順番や提供時期を確約する図ではありません。

作成：2026-11-28（同日にユーザーの指示で改訂）。状態：**保留**（2026-11-28、ユーザーの判断で使いやすさの見直しを優先。[18-usability-plan.md](18-usability-plan.md)）。V1（R0〜R3）と、それまでの実装時の判断の上に積む。実装時の判断は docs/adr/ に1件1ファイル（ADR形式）で残す。

## 0. 位置づけ

並行実行・worktree・差分レビュー・端末の内蔵は、公式アプリ（Codex app、Claude Code デスクトップ）やサードパーティ（Conductor、Superset、Emdash、Nimbalyst など）で当たり前の機能になった（2026-11 調査）。V2 では**ユーザー体験で独自性を出す**。軸は次の2つ。

1. **自分の道具の中でエージェントを扱う**：ユーザー自身の nvim/vim と TUI ツールをそのまま使い、エディタとエージェントを双方向につなぐ（§5）。
2. **エージェントをキャラクターにする**：名前・見た目・口調・状態の表情・経歴・装備で、エージェントを「チームの一員」として扱えるようにする（§6）。キャラクターの表情や台詞は、根拠のある状態と事実だけから作る。V1 の「推測しない・正直に計測する」をキャラクターの表現と一体にする。

その土台として、CLI の自由な追加（§2）、API の利用（§3）、MCP の差分の吸収（§4）を用意する。PR は作成と gh の利用だけ（§7）。課題トラッカーは現状のまま（DEC-20261127-start-from-issue/DEC-20261127-issues-in-app）。

### V1 から引き継ぐ原則（変えない）

- 実行ファイル＋引数配列で起動し、`sh -c` を使わない。WebView に汎用のファイル・シェルAPIを出さない。
- PTY出力の正規表現で状態を確定しない。未取得は null/unknown。
- 外部へ出る操作（push、PR作成、APIへの送信）は、何を送るかを示して確認してから行う。
- 画面の操作は yoke-cli にも用意する（DEC-20261128-cli-skill-management）。
- 差分、Markdown、チャット、APIの応答は信頼しない表示データとして扱う。

### 方針の変更（ユーザーの指示、2026-11-28）

次の2点を変える。実装の前に DEC として記録する。

- **「独自のモデルループは作らない」**：yoke が直接モデルAPIを呼ぶ機能を追加する（§3.2）。ただし範囲は限る。APIのエージェントに渡す道具は yoke の操作（読取と変更案）だけにし、ファイルの編集やシェルの実行は渡さない。コードを書く作業は、これまでどおり CLI のエージェントが行う。
- **「アプリ自身はユーザーデータをクラウドへ送信しない」**：API を有効にした場合に限り、ユーザーが選んだ操作の内容をモデルの提供元へ送る。送る内容は事前に表示し、送信中であることを画面に示す。既定では無効にする。

## 1. 用語

DEC-20261127-agent-role-instructions で、画面上の「エージェント」はプロファイル＋役割の指示を指すことにした。Claude Code・Codex などの CLI そのものは **CLI定義**（内部名 `agent_cli`）と呼んで区別する。API で動くものは「APIの接続」と呼ぶ。

```
エージェント（キャラクター：名前・見た目・口調・役割・装備）
  ├ 動かす先：CLI定義（claude_code / codex / gemini / cursor_agent …）
  │            └ 接続：CLIのログイン / APIキー / Bedrock / Vertex / 互換URL（§3.1）
  └ または：APIの接続（yoke が直接呼ぶ。§3.2）
タスク → セッション → run
```

## 2. CLI を自由に追加する

### 2.1 連携の段階

| 段階 | 方法 | 得られるもの |
| --- | --- | --- |
| L0 | 定義ファイルだけ（PTYで起動） | 起動・入力・停止・終了コード、worktree、差分、タスク。状態は「不明（プロセスのみ）」 |
| L1 | 通知フック（注入方法を定義に書く） | 定義で宣言したイベント（応答終了・承認要求など）。bridge 経由で受ける |
| L2 | ACP（Agent Client Protocol） | 構造化セッション（承認要求・ツール呼出・終了理由）。チャット表示（DEC-20261126-chat-view）で扱う |
| L3 | 組込みアダプタ（Rust） | 現在の Claude Code（hooks/status line/OTel）と Codex（app-server） |

ACP の仕様（v2 はドラフト）と各 CLI の対応状況は、実装時に公式ドキュメントと導入済みのバージョンで確認する。

### 2.2 定義ファイル

保存先は `<mode>/agent-clis/<id>.toml`。**ファイルが原本**で、DB は索引と capability だけを持つ。組込みの Claude Code と Codex も同じ形の定義を持ち、L3 の部分だけ Rust で補う。

```toml
id = "gemini"
name = "Gemini CLI"
executable = "gemini"
search_paths = ["~/.local/bin", "/opt/homebrew/bin"]
version_args = ["--version"]

[launch]
args = []
prompt = { mode = "flag", flag = "-i" }          # arg | flag | none（DEC-20261126-request-as-first-message）
model = { args = ["--model", "{model}"] }
resume = { args = ["--resume", "{session_id}"] }

[knowledge]
project_instructions = "GEMINI.md"
skills_dir = ".gemini/skills"

[mcp]                                             # §4 の読取・書込・注入に使う
files = [{ scope = "user", path = "~/.gemini/settings.json", format = "json", key = "mcpServers" }]
session = { args = ["--mcp-config", "{mcp_config_file}"] }

[auth]                                            # §3.1。接続方法ごとに渡す env の名前
api_key_env = "GEMINI_API_KEY"

[observe]
level = "acp"
acp = { args = ["--experimental-acp"] }
```

**安全の規則**
- プレースホルダは引数1つ分の値として置き換える。シェルは介さない。未知のプレースホルダや空の値は起動前にエラーにする。
- 定義の取り込み・変更の際は、解決した絶対パス、引数配列の例、env、書込先をプレビューする。
- capability は、定義に書いてあるだけでは true にしない。検出と実際の受信で確定し、それまでは unknown とする。

### 2.3 コードの変更

- `domain::types::Adapter`（2値の enum、20ファイル・約135か所）を `AgentCliId`（文字列の newtype）と `AgentCliRegistry` に置き換える。DB の列はすでに文字列なので、移行はほぼ不要。
- docs/05 の `AgentAdapter` の port を trait にし、`BuiltinClaude`・`BuiltinCodex`・`ManifestAdapter`・`AcpAdapter` が実装する。
- 同梱する定義例：`cursor_agent`（導入済みのため実機で確認できる）、`gemini`、`opencode`（未導入のため fixture で確認）。

## 3. API

### 3.1 CLI を API キー等で動かす（接続）

エージェントごとに「接続」を選べるようにする。CLI 本来の認証の仕組みを、環境変数で切り替えるだけにする。

| 接続 | Claude Code | Codex | 備考 |
| --- | --- | --- | --- |
| CLIのログイン（既定） | そのまま | そのまま | 現在の動作 |
| APIキー | `ANTHROPIC_API_KEY` | `OPENAI_API_KEY`（またはCLIの指定方法） | キーは Keychain に置き、子プロセスの env にだけ渡す |
| Bedrock / Vertex | `CLAUDE_CODE_USE_BEDROCK` 等＋AWS/GCPのプロファイル | — | 認証情報はユーザーの AWS/GCP 設定を使う。yoke は読まない |
| 互換URL | `ANTHROPIC_BASE_URL` | `model_providers`（`-c` で指定） | 社内プロキシ・ローカルモデルなど |

- 環境変数の名前と CLI の挙動（例：API キーがあるとき Claude Code が確認を求めるか、`--bare` の扱い。DEC-20261128-agent-only-knowledge）は、実 CLI で確認してから capability にする。
- **計測の表示を変える**：API キーで動かした run は「従量（API）」とし、サブスクリプションの利用枠（status line の rate_limits、Codex のアカウント情報）とは結び付けない。費用は CLI が報告する推定費用（Claude の status line・OTel）を出し、確定請求とは呼ばない。
- 引数・起動プレビュー・ログ・DB にキーの値を出さない。表示するのは「Keychain: <参照名>」だけにする。

### 3.2 yoke が直接モデルAPIを呼ぶ

**用途（段階順）**
1. **下書き・要約**：課題からの下書き（DEC-20261127-start-from-issue。現在は CLI の `ai_print`）、PR の本文、セッションの要約。ツールを使わない1回の呼び出し。
2. **APIのアシスタント**：アシスタント（DEC-20261128-assistant-and-proposals）を API でも動かせるようにする。道具は yoke の操作だけ（§4.3 の yoke MCP と同じ表を使い、読取はその場で実行、書込・実行は変更案にする）。
3. **キャラクターとしての会話**：キャラクター（§6）に話しかけて、状況（自分のタスク・状態・経歴）を尋ねる。道具は読取だけ。

**渡さないもの**：ファイルの読み書き、シェル、任意のURLの取得。コードを書く作業は CLI のエージェントが行う。

**Anthropic（最初に実装する）**：Rust には公式の SDK がないため、Messages API（`POST /v1/messages`）を HTTPS で直接呼ぶ（reqwest＋SSE）。
- モデル：既定は `claude-opus-5-5`。設定で選べるようにし、一覧は Models API（`GET /v1/models`）から取る。日付付きの ID は作らない。
- 思考：`claude-opus-5-5` は常に adaptive thinking（無効化は 400 になる）。`output_config.effort` を明示する（このモデルの既定は `medium`）。下書きは `low`、アシスタントは `medium` から始める。
- 拒否への対処：既定で `fallbacks: "default"`（beta `server-side-fallback-2026-07-01`）を付ける。応答の `model` と `usage.iterations` から、実際に応答したモデルを記録する。設定で外せるようにする。
- ツール：`strict: true`、`tool_choice` は `auto`（`any`/`tool` の強制は 400 になる）。同じ応答に複数の `tool_use` があれば、結果は1つの user メッセージにまとめて返す。失敗は `is_error: true` で返す。`stop_reason` の `tool_use`・`pause_turn`・`max_tokens`・`refusal` をそれぞれ処理し、`refusal` では `content` を使わない。往復の回数と会話ごとのトークンに上限を設ける。
- ストリーミング：既定でストリーミングにする。ツールの入力は、実行前にスキーマで検証する。
- キャッシュ：`tools` と固定の `system` を先頭に置き、`cache_control` を付ける。画面の文脈など毎回変わるものは、その後ろ（会話中の system メッセージまたは user の内容）に置く。`usage.cache_read_input_tokens` でキャッシュが効いているか確かめる。
- 計測：応答の `usage`（`input_tokens`・`output_tokens`・`cache_creation_input_tokens`・`cache_read_input_tokens`）を、メッセージ ID ごとに冪等に保存する。系列の出所は `api_direct` とする。費用は価格表（版と取得日を持ち、ユーザーが上書きできる）から出した**推定**とし、CLI の集計やサブスクリプションの利用枠とは合算しない。
- 送る内容：送信の前に、文脈として何を送るかを表示する。差分やファイルの内容は、ユーザーが添えたときだけ送る。

**OpenAI など他の提供元**：provider の trait を置き、Anthropic の後に追加する。仕様は各提供元の公式ドキュメントで確認して実装する。

**キー**：Keychain に置く（V1 で未実装だった Keychain をここで実装する）。CLI の OAuth トークンや CLI の認証ファイルは読まない（docs/05）。

## 4. MCP：CLIごとの差分を吸収する

Claude Code と Codex は、それぞれの設定に MCP サーバーを書けば使える。問題は次の4つ。

- **設定の場所と形式がCLIごとに違う**：Claude は `~/.claude.json`・`.mcp.json`（JSON、スコープは user/project/local）、Codex は `~/.codex/config.toml` の `[mcp_servers]`（TOML）。
- **書ける項目が違う**：トランスポート（stdio/HTTP）、env の展開、タイムアウト、ツールの絞り込み、OAuth。
- **認証は各CLIが別々に持つ**：リモートの MCP の OAuth トークンは CLI ごとに保存され、共有できない。
- **yoke の起動設定で見え方が変わる**：DEC-20261128-agent-only-knowledge の `selected`（エージェントの既定）では `--strict-mcp-config` を付けるため、**ユーザーが Claude に設定した MCP は使われない**。ここは現状の穴である。

### 4.1 共通のモデルと一覧

- 各 CLI の設定を読み取り専用で `McpServerSpec` に正規化する。項目は名前、トランスポート、command/args/cwd、env（値または参照）、url/ヘッダー（値または参照）、タイムアウト、ツールの許可/拒否、認証の種類（なし／env のトークン／CLIの OAuth）。出所（ファイル・スコープ・元の記述）も保持する。
- **一覧（マトリクス）**：行が MCP サーバー、列が CLI×スコープ。同一の判定は「トランスポート＋command の名前と args、または正規化した URL」で行う。各セルには次のどれかを表示する。
  - 設定あり
  - 差異あり（どの項目が違うかを表示）
  - なし
  - このCLIでは未対応（例：トランスポートが使えない）
- 「このエージェントで起動したときに実際に見える MCP」の列も付ける（DEC-20261128-agent-only-knowledge の文脈の設定を反映する）。

### 4.2 揃える

- 「Codex にも追加」「Claude の設定に合わせる」の操作を用意する。共通モデルから相手の形式へ変換し、**変換で落ちる項目は警告として表示する**（黙って捨てない）。
- 書き込みは次の順で選ぶ。
  1. **CLI 自身のコマンド**（例：`claude mcp add-json`、`codex mcp add`）。ネイティブの merge を CLI に任せられる。ヘルプで有無を確かめ、capability `mcpCliWrite` とする。
  2. コマンドがない場合はファイルを編集する。TOML は toml_edit でコメントを保つ。プレビュー、ハッシュによる競合の検出、履歴を残す原子的な保存を行う。`~/.claude.json` のように CLI が管理する大きなファイルは、コマンドがある限り直接編集しない。
- **秘密値**：元の設定に値が直接書かれていたら、伏せて表示する。写すときは「Keychain に移して env の参照にする」を勧め、値をそのまま写す場合は警告する。env の参照は yoke から起動した場合しか解決されないため、「yoke の外では使えない」と表示する。各 CLI が env の展開に対応しているか（`${VAR}`、トークン用の env の指定など）は、実 CLI で確認してから使う。
- **OAuth**：yoke は OAuth を行わない。「CLI で認証してください（例：Claude の `/mcp`、Codex の `codex mcp login <名前>`）」と表示する。CLI が状態を返す場合は、それを表示する。

### 4.3 エージェントに装備する（セッション単位）

- エージェントに MCP サーバーを紐付ける（キャラクターの「装備」、§6）。起動時の選択肢は「CLI の設定のまま」と「選んだものだけ」（`selected` の既定）の2つ。
- Claude：run 専用の一時ファイル（0600、終了時に消す）を `--mcp-config` で渡し、`--strict-mcp-config` を付ける。ツールの許可は `--allowedTools mcp__<サーバー>__…` に変換する（`selected` では個人の許可設定を読まないため）。
- Codex：`-c mcp_servers.<名前>.…` で起動時だけ上書きする。選ばなかったサーバーを止められるか（`enabled=false` など）は実 CLI で確認する。
- 秘密値は子プロセスの env にだけ渡す。

### 4.4 yoke 自体を MCP サーバーにする

`yoke-cli mcp serve`（stdio）で、制御ソケット（DEC-20261127-yoke-cli-control-socket）の表を tools として公開する。
- 読取（セッションの一覧と状態、タスク、差分の要約、usage の要約、知識の検索）はその場で実行する。
- 書込・実行はすべて変更案（DEC-20261128-assistant-and-proposals）にする。
- どの CLI のエージェントからも yoke を操作できるようになる。§3.2 の API のアシスタントも同じ表を使う。

### 4.5 疎通確認

`initialize` → `tools/list` だけを実行して、ツールの一覧を表示する。ツールの呼び出しはしない。

## 5. vim/nvim と TUI ツール

DEC-20261127-editor-pane/DEC-20261127-editor-in-worktree/DEC-20261127-open-chat-file-refs で、ユーザーの nvim/vim をペインで開き、RPC でファイルを開く・未保存を数える・終了させるところまではできている。競合を見ると、Conductor や Superset は内蔵のエディタを持つか外部のエディタで開くだけで、nvim のプラグイン（エージェントを nvim の中へ持ち込む方向）はその逆の方向である。「エージェントの管理アプリが、ユーザー自身の nvim を双方向につなぐ」例は少ない（網羅的な調査ではない）。そこで、これを深める。

| ID | 機能 | 中身 |
| --- | --- | --- |
| V1 | **nvim からエージェントへ** | yoke が開いた nvim に、接続後に RPC でコマンドを定義する。ユーザーの設定ファイルは変えない。`:YokeSend`：選択範囲を「ファイル:行-行＋抜粋」として、選んだエージェントの入力欄へ貼る（Enter は送らない、DEC-20261126-request-text-handoff）。`:YokeAgents`：エージェントの一覧と状態を表示し、選ぶとそのペインへ移動する。`:YokeNext`：次の対応待ちへ移動する（⌘J と同じ） |
| V2 | **エージェントから nvim へ** | エージェントがファイルを変えたら（hooks の PostToolUse のファイルパス、または git の状態の変化）、そのファイルを開いている nvim で `checktime` を実行する。**バッファが未保存なら再読込せず、競合として知らせる**。エージェントが言及したファイルの行・テストの失敗・チャットのファイル参照を quickfix に送る（`:copen` で辿れる） |
| V3 | **差分を nvim で見る** | 変更レビューのファイルを、nvim の差分モードで開く。ユーザーの環境に diffview や fugitive があれば、それを使う設定も選べる |
| V4 | **TUI ツールのペイン** | エディタのペイン（DEC-20261127-editor-pane）を一般化し、lazygit・tig・yazi などを「ツール」として登録できるようにする（実行ファイル＋引数配列、作業フォルダで開く）。コマンドパレットと空きペインの候補に出す |
| V5 | **vim のキーをエージェント操作に広げる** | DEC-20261126-editor-style-controls の NORMAL のキーに、エージェントの操作（次の対応待ち・承認画面へ・ペインの移動）を足す。承認そのものは1キーで確定させない（誤操作を防ぐため、確認を挟む） |

vim（ソケットがない）では、V1・V2 は使えないと表示する。V3・V4 は使える。

## 6. エージェントをキャラクターにする

土台はすでにある：DEC-20261127-agent-profile-names（名前）、DEC-20261127-agent-role-instructions（役割の指示）、DEC-20261127-agent-icon-and-bio（アイコン・概要・経歴）。V2 では、これを「キャラクター」としての体験に仕上げる。

### 6.1 原則

- **表情・台詞・吹き出しは事実から作る**。状態は根拠のあるもの（hooks・ACP・app-server・プロセス）だけを使う。根拠がなければ「？」の表情にする。台詞はテンプレートに事実（ツール名・コマンド・終了コード・タスク名）を差し込んで作る。AI に台詞を作らせない（§3.2 の会話は別扱い）。
- **数値は飾らない**。トークン・費用・時間はキャラクター表示の中でも V1 と同じ表記にする。
- **オフにできる**。「キャラクター表示」を切ると、現在の表示に戻る。
- 見た目は、ユーザーの画像か、yoke が生成する図形のアバターを使う。既存の作品のキャラクターは同梱しない。画像は外部サービスで生成しない（ローカルに保存する）。

### 6.2 機能

| ID | 機能 | 中身 |
| --- | --- | --- |
| C1 | **見た目** | アバター（ユーザーの画像／エージェントIDから決まる図形のアバター（SVG）／絵文字）、テーマ色、二つ名。タブ・ペイン・サイドメニュー・通知に出す |
| C2 | **表情** | 状態ごとに表情・ポーズを変える：作業中／承認待ち（手を挙げる）／応答終了（こちらを向く）／エラー（困り顔）／停止／不明（？）。図形のアバターは、表情の部品を差し替えて作る |
| C3 | **口調と台詞** | 口調のプリセット（丁寧・砕けた・簡潔など）とユーザーによる編集。通知、吹き出し、受信箱の文言を、そのキャラクターの口調のテンプレートで出す。例：「`npm test` を実行してもいいですか？」（PermissionRequest のコマンドを差し込む）。役割の指示に口調を含めるかどうかは別のスイッチにする（既定はオフ。作業の質に影響しうるため） |
| C4 | **詰所（ロビー）** | 全エージェントを並べて、状態を表情で一覧する画面。ダッシュボードの一部として置く。クリック（j/k＋Enter）でそのセッションへ移動する。対応待ちのキャラクターを前に出す |
| C5 | **装備** | スキル・ルール（知識）・MCP・CLI・モデル・接続を「装備」として1画面にまとめる。CLI ごとの制約（例：Codex はセッション単位のスキルを読み込めない＝DEC-20261128-agent-skills-per-session）を「このCLIでは装備できない」と表示し、起動時に実際に読み込まれるもの（DEC-20261128-agent-only-knowledge の文脈）を示す。CLI ごとの設定の差分（§4）が、ここで一目で分かるようにする |
| C6 | **経歴と称号** | 経歴（DEC-20261127-agent-icon-and-bio）に事実の記録を足す：担当したタスク・アーカイブした数・作成した PR・稼働日数。称号は事実に基づくもの（例：「初めての PR」）だけにし、成績の点数は付けない |
| C7 | **話しかける** | §3.2 の API で、キャラクターに自分の状況を尋ねられるようにする（読取だけ）。API が無効なら出さない |
| C8 | **キャラクターのカード** | エージェントのファイル（`agent import/export`）にアバター・口調を含めて、書き出し・取り込みできるようにする。秘密値は含めない |
| C9 | **案内役** | アシスタント（DEC-20261128-assistant-and-proposals）も1人のキャラクターとして扱う |

## 7. PR と gh

- **PR の作成だけ**：変更レビューの「PRを作成」で、push（DEC-20261127-git-in-app の確認つき）→ タイトルと本文（タスク名・依頼文・コミット。任意で §3.2 の下書き）→ プレビュー → `gh pr create`（下書きにするかを選べる、本文は `--body-file -`）。作成後は PR の URL をタスクに記録し、ブラウザで開けるようにする。PR の追跡・マージ・コメントは扱わない。
- **エージェントのセッションで gh を使えるようにする**：
  - 起動時の PATH に gh の場所を含める（`launch_path`。GUI から起動したときの PATH の差を吸収する）。
  - CLI 診断に `gh auth status`（読取のみ）を加える。
  - Claude の `selected`（DEC-20261128-agent-only-knowledge）では個人の許可設定を読まないため、エージェントの設定に「gh を許可」を用意し、`--allowedTools "Bash(gh:*)"` に変換する（書式は実 CLI で確認する）。
  - Codex のサンドボックスでネットワークが止まる設定の場合は、そのことを表示する。設定は自動では変えない。
- シェルのペインでは、ログインシェルの環境の gh をそのまま使える（DEC-20261125-shell-pane）。

## 8. 保留

前回の版の「並べて試す」「相互レビュー」「成績表」「検証ゲート」「利用枠に合わせた実行」「yoke パック」は保留にする（ユーザーの判断：独自性として弱い）。課題トラッカーの書込と Linear・Jira の追加も行わない。

## 9. データの追加（目安）

| テーブル・設定 | 主な項目 |
| --- | --- |
| `agent_clis` | id, manifest_path, manifest_hash, builtin, enabled, observe_level, capabilities_json, checked_at |
| プロファイル（エージェント）の JSON | `connection`（login/api_key/bedrock/vertex/base_url と Keychain の参照名）、`mcp`（mode と server の一覧）、`character`（avatar・color・title・tone・tone_in_prompt）、`allowGh` |
| `mcp_inventory`（読取の索引） | cli, scope, source_path, name, spec_json, source_hash, read_at |
| `api_calls` | id, provider, model_requested, model_served, purpose, message_id, usage_json, est_cost_usd, price_table_ver, started_at |
| `api_conversations` | id, kind（assistant/character）, profile_id, messages_json の保存先, tokens_total |
| `task_links` | task_id, kind（pr）, url, created_at |
| 価格表 | `<mode>/pricing.json`（版・取得日・モデルごとの単価。ユーザーが上書きできる） |

アバターの画像は `<mode>/avatars/` に置き、DB にはファイル名とハッシュを持つ。

## 10. 段取り

1. **CLI定義の基盤（§2：L0・L1）**：`AgentCliId` への置き換え、定義ファイル、検出、設定画面「CLI」、yoke-cli `cli list/add/check`。cursor_agent で実機確認する。
2. **キャラクターの基本（C1・C2・C4）と nvim の双方向（V1・V2）**：体験の独自性を最初に形にする。C2 の表情は L3 の Claude/Codex で実際の状態から確認する。
3. **MCP の差分の吸収（§4.1〜4.3・4.5）**と**装備（C5）**：一覧・揃える・セッション単位の注入。DEC-20261128-agent-only-knowledge の穴を塞ぐ。
4. **API（§3.1 の接続、§3.2 の下書きとアシスタント）**、Keychain、計測（`api_direct`）。
5. **口調と台詞（C3）・経歴と称号（C6）・話しかける（C7）・カード（C8）**、**V3〜V5**、**PR の作成と gh（§7）**、**yoke の MCP サーバー（§4.4）**、**ACP（L2）**。

PR と gh は小さいため、どのフェーズに入れてもよい。先に欲しければ前倒しする。

## 11. 検証

- Rust 単体：定義ファイルの検証、引数の組み立て、MCP の正規化と相互変換（落ちる項目の警告）、秘密値がファイル・引数・ログに出ないこと、API の SSE の解釈（`tool_use`/`pause_turn`/`refusal`/`max_tokens`）、usage の冪等な保存と推定費用、キャラクターの表情の決定（状態→表情の純粋関数。根拠がなければ「？」）、台詞のテンプレート（事実の差し込みだけ）。
- 結合：fixture の汎用 CLI、fixture の ACP エージェント、fixture の MCP サーバー（`tools/list`）、Messages API の fixture サーバー（ストリーミング・ツールの往復・拒否・fallback の応答）、nvim の実 RPC（`:YokeSend` の貼り付け、`checktime` と未保存時の競合）。
- 実機：cursor-agent、Claude/Codex への MCP の注入、`claude mcp add-json`・`codex mcp add` の有無と結果（テスト用のスコープで行い、ユーザーの設定は変えない）、API キーでの CLI の起動。
- **API の実呼び出しは課金が発生するため、実施の前にユーザーに確認する**。契約が要るもの（Bedrock・Vertex など）は fixture で確認し、実機での成功とは報告しない。

## 12. 未決事項

1. §3.2 の API のエージェントの道具を、yoke の操作だけに限ってよいか（ファイルやシェルは渡さない）。
2. キャラクターの見た目の方向性（図形のアバター／ドット絵風／ユーザーの画像が中心）。
3. 口調を役割の指示（＝CLIへの指示）にも含める機能を用意するか（既定はオフの予定）。
4. API の提供元の優先順位（Anthropic の次は OpenAI でよいか）。
5. PR と gh を前倒しするか。
