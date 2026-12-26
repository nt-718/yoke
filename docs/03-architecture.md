# アーキテクチャ

画面は作業の入口、Rustホストは実行と保存の管理、CLIはモデルとの対話を担当します。まずこの3つの役割を押さえ、その後でプロセス境界・起動・観測・保存の流れを読み進めてください。

[English](03-architecture.en.md)

## 全体像：画面・ホスト・CLI

![画面から限定IPCでホストを呼び、ホストがCLIとローカル保存を管理する全体像](diagrams/system-overview.svg)

| 層 | 担当すること | 境界 |
| --- | --- | --- |
| 画面（React / xterm.js） | 入力・会話・端末・変更の表示 | ファイルやCLIを直接操作せず、限定IPCを呼ぶ |
| ホスト（Tauri / yoke-core） | 起動・停止・PTY・状態判定・保存 | 実行中のプロセスを画面のペインと別に保持する |
| CLI（Claude Code / Codex） | モデルとの対話・認証・ツールの実行 | 別プロセスで動き、CLI自身の設定で通信する |

**読み分ける3本の経路**：端末の入力・出力はPTY、状態と使用量は構造化された観測、管理データはSQLiteとMarkdownへ流れます。端末の文字列から「承認待ち」や「成功」を推測しません。モデルループと認証は既存CLIが担当します。

## 詳細な構成を読む前に

図と構成は2026-12-12時点の実装に対応する。データの所有関係は [ER図](04-data-and-events.md#er図)、イベントの保存・集計は [観測データのフロー](04-data-and-events.md#観測データのフロー) を参照。図はSVGで表示できる。編集用のMermaidソースを併記する。

## 技術アーキテクチャ図

外側の枠はWebViewとTauriホストのプロセス境界を表す。`yoke-core` はTauriホスト内で動くライブラリ。CLI・bridge・app-server・yoke-cliは別プロセスで動く。矢印は主な呼び出し・データの向き。

![architecture](diagrams/architecture.svg)

[SVGを拡大](diagrams/architecture.svg) / [Mermaidソース](diagrams/architecture.mmd)

Claude Codeのhooks・status line・OTLPは、yokeから起動したrunに紐づける。Codexのapp-serverはTUIとは別プロセスで、利用枠・履歴をアカウント単位で読む。アカウントの値をPTYのrunへ割り当てない。CLIの機能差はcapabilityとして扱う。

`yoke-cli` の受信口は `<データルート>/control.sock`。観測用HTTP受信口とは別で、同一ユーザーの確認に加え、管理下のrunからの操作は制御トークンと権限判定を通す。詳しくは [CLI制御](15-cli-control-plan.md)。

実装の入口： [Tauriホスト](../src-tauri/src/lib.rs)、[Core / UiSink](../crates/yoke-core/src/app/mod.rs)、[アダプタ](../crates/yoke-core/src/adapters/mod.rs)、[DB](../crates/yoke-core/src/persistence/db.rs)。

## 採用構成

| 領域 | 実装 | 責務 |
| --- | --- | --- |
| Desktop | Tauri 2 | ウィンドウ、IPC、macOS通知、限定capability |
| UI | React + TypeScript + Vite | 画面、入力、クライアント表示状態 |
| Terminal | @xterm/xterm + fit addon | 表示、選択、端末入力。PTYを直接持たない |
| Host | Rust / std::thread / crossbeam-channel | PTY、CLI子プロセス、Git、ファイル、収集器、バックグラウンド処理 |
| PTY | portable-pty | PTYペア、サイズ、入出力 |
| Persistence | SQLite / rusqlite | タスク、セッション、イベント、usage、知識索引。単一接続をMutexで保護しWALを使用 |
| Search | SQLite FTS5（利用可能な場合） | 知識の全文検索索引 |
| Metadata | serde / UUID / SHA-256 | 契約・識別・競合判定 |
| CLI連携 | yoke-bridge / yoke-cli | 観測用HTTPへの転送 / 制御ソケット経由の操作 |
| 表示言語 | yoke-i18n / src/shared/i18n/index.ts | Rust・CLIと画面の日本語・英語 |

依存ライブラリの版は [package.json](../package.json)・[Cargo.lock](../Cargo.lock) を参照。認証はユーザーが導入したCLIに任せ、アプリ独自のOAuthやモデルループは持たない。

## 実装ディレクトリ

```text
src/
  app/                        画面の骨組み・メニュー・終了制御
  features/                   各画面・ワークスペース・チャット・端末
  mobile/                     スマホの画面・HTTP通信
  shared/                     api/・ui/・notifications/・theme/・i18n/。デスクトップ専用の app/ や features/ に依存しない
src-tauri/src/                lib.rs で起動と登録、commands/ でIPCを処理、window.rs で外観・メニュー・終了を管理
crates/
  yoke-core/src/
    app/                      Coreとユースケース。sessions/・git/・maintenance/・control/ に機能別の処理
    domain/                   純粋な状態判定・集計・設定のモデル
    adapters/                 PTY・CLI・Git・ファイル・受信口
    persistence/              SQLite接続・migrations/（実DBの定義）
  yoke-bridge/src/             hooks / status lineの転送ヘルパー
  yoke-cli/src/                起動中のアプリを操作するCLI。args.rs で引数を定義し、commands/ で実行、display/ で表示
  yoke-i18n/src/               表示言語・文言のマクロ
scripts/                      開発・ビルドの補助
tools/
  docs/・checks/・release/      文書生成・検査・公開用ソースの検査と出力
  lib/・tests/                 共通処理とNodeテスト。Pythonテストは検査対象と同じ checks/ に置く
docs/                         仕様・設計・ADR
contracts/                    正規化イベントのJSON Schema
```

## 依存方向

ビュー→IPCクライアント→Tauriコマンド→`yoke-core::app`。appがdomainの判定・adaptersの副作用・persistenceの保存を組み合わせる。domainはTauri/SQLite/CLIの実行に依存しない。

CLIごとの差は `adapters/claude.rs`・`adapters/codex.rs` 等に置き、セッション起動の調整は `app/sessions.rs` が担当する。プロセスは共通のSupervisor、DB接続はDbが所有する。コアからのUI通知は `UiSink` を介し、Tauri側が実装する。

## 起動と端末のデータフロー

![session-launch](diagrams/session-launch.svg)

[SVGを拡大](diagrams/session-launch.svg) / [Mermaidソース](diagrams/session-launch.mmd)

図は起動成功時の経路。起動に失敗したrunは `failed` と理由を保存する。`requestId` は `operation_requests` で重複実行を防ぐ。ペインを閉じる・出力購読を解除する操作ではCLIを停止せず、停止は別コマンドで行う。

実装： [起動計画](../crates/yoke-core/src/app/sessions/plan.rs)・[起動](../crates/yoke-core/src/app/sessions/launch.rs)・[入出力](../crates/yoke-core/src/app/sessions/io.rs)、[Supervisor](../crates/yoke-core/src/adapters/pty.rs)、[画面側の端末保持](../src/features/terminal/registry.ts)。

## 表示と保存のデータフロー図

![display-data-flow](diagrams/display-data-flow.svg)

[SVGを拡大](diagrams/display-data-flow.svg) / [Mermaidソース](diagrams/display-data-flow.mmd)

端末出力はSQLiteに全量保存しない。チャットはCLI自身のログを読み、アプリ内ではメモリにキャッシュする。プロンプト本文も端末送信の履歴としては保存しないが、タスクの依頼文や、知識の版履歴など、yokeで管理する文はDBに保存する。原本の配置と保存範囲は後述の「保存の所有権」を参照。

チャット入力もPTYへ送る。Claude Codeで対応している承認・質問は例外で、画面の `approval_answer` → Coreのメモリ上の回答 → bridgeの `/v1/decision` 取得 → hook応答の経路でCLIへ返す。CLIの画面出力から承認結果を推測しない。

実装： [会話ログの読取・送信](../crates/yoke-core/src/app/conversation.rs)、[ChatView](../src/features/sessions/chat/ChatView.tsx)、[承認処理](../crates/yoke-core/src/app/approvals.rs)、[bridge](../crates/yoke-bridge/src/main.rs)。

## 実行プロセスとPTY

V1のSupervisorはRustホスト内に置く。各runはPTYと子プロセス群、入力writer、出力reader、終了監視、bounded queueを持つ。画面を移動しても保持する。

PTY出力はバイト列としてチャネルで渡し、xterm側でUTF-8分割を正しく処理する。1 read=1文字列とみなしてlossy変換しない。端末のANSI列をMarkdownへ変換しない。

バッチ送信とbackpressureを持たせ、遅い描画で無制限にメモリを増やさない。入力は明示的に選択したrunだけへ渡す。kill対象は管理しているプロセス群のみ。

## 状態とイベント

PTY output経路と、状態/usageの構造化経路を分離する。出力を全量SQLiteへ保存しない。構造化イベントはschema検証→出典/対応runを検証→冪等保存→投影更新→UI通知。

UIは `domain:changed`（cursor・entity・id）を受け取ったら、該当するsnapshotをIPCで再取得する。通知自体にレコードの差分は載せない。初回表示でもsnapshotを取得する。rendererの再描画だけで起動/停止が発火しないよう、起動requestにidempotency keyを持つ。実装は [IPCクライアント](../src/shared/api/ipc.ts)・[useQuery](../src/shared/api/useQuery.ts)。

## 収集器

Claude用bridgeはhooks/status lineのJSONを受け取り、ローカルの認証済み受信口へ渡す。OTelは公式OTLPを受ける。独自JSONイベントの受信口とOTLP endpointを混同しない。

受信口は127.0.0.1上の動的ポート。短命のrun別トークンを要求する。OTLP/HTTP protobufを初期対象にし、成熟したprotobuf定義を使う。JSON対応は仕様通り実装する場合に追加する。

スマホの画面（DEC-20261224-phone-remote）は、これとは別の受信口（127.0.0.1の固定ポート、既定はオフ）が配る。登録した端末だけが、許可表にある操作を呼べる。スマホへは、利用者が導入した Tailscale がこのポートへ中継する（DEC-20261224-phone-over-tailscale）。詳しくは [保存・権限・障害対応](09-security-and-operations.md#スマホの画面)。

既存OTel転送先がある場合は置き換えを避け、明示的な連携方針を提示する。複数宛先が必要ならCollectorを将来拡張とし、未実装の二重転送を主張しない。

## 保存の所有権

SQLite：管理メタデータ、イベント、集計、版情報。知識の本文：アプリ管理Markdownまたは明示登録した既存ファイル。どちらを原本とするかsource_kindで一意に決め、二重マスターを作らない。

既定の保存先は `~/Library/Application Support/app.yoke.desktop/`。その下の `real/` と `demo/` にDB・管理ファイルを分ける。`YOKE_DATA_DIR` はこの基準フォルダを変更する。

| 保存先（各モードのデータルートからの相対パス） | 内容 |
| --- | --- |
| `yoke.sqlite` | 管理メタデータ・観測・usage・知識索引・版履歴 |
| `knowledge/`・`skills/` | アプリ管理の本文・スキル |
| `runtime/` | run別の一時設定・連携用ファイル |
| `worktrees/` | アプリ管理のGit worktree（作業フォルダは指定した配置先も使う） |
| `backups/` | DBバックアップ・復旧用データ |
| `control.sock` | 起動中のアプリを操作するUnixドメインソケット |

CLIの会話ログ・既存の指示・スキル・ツールの原本は、それぞれ元の場所を参照する。`knowledge_revisions.body` は復旧用の本文履歴で、現在の本文の原本とは区別する。検索用の `knowledge_fts` はFTS5が利用できる場合に作る派生索引。

アプリ管理Markdownを外部編集しても検出し、DB索引を更新する。DBの投影と本文の更新は世代/復旧journalを用いてクラッシュ後に整合を取る。

## V2への境界

daemon/remote supervisorを差し替えられるportを用意するが、V1から分散システムにしない。CLI adapterと知識export adapterは分離する。将来のapp-serverネイティブ画面はPTYビューと別の表示実装にできる。

## 図の更新

IPC・プロセス・CLI連携・保存先の境界を変更したら、対応する `docs/diagrams/*.mmd` と実装へのリンクも更新し、`npm run docs:diagrams` でSVGを再生成する。`npm run check:docs` が図の構文とソース/SVGのhashを照合する。イベント契約やDBの関係が変わる場合は [データモデルとイベント](04-data-and-events.md) のフロー・ER図も合わせて見直す。
