# yoke — 開発指示

アプリ名は **yoke**（仕様の仮称 Agent Harbor）。今の振る舞いは仕様（docs/）と実装、判断の理由と確認した範囲は `docs/adr/DEC-*.md`（MADR形式）にある。判断は全部読まず、`npm run decisions -- <語>` で当たるものを探す（未確認の事項は `--unverified`）。受け入れ条件の検証結果は `docs/11-acceptance-results.md`。

このリポジトリは実装済みのmacOS向けデスクトップアプリです。開発環境・データ分離・検証は CONTRIBUTING.md、資料の入口は docs/INDEX.md。回答・ドキュメントは日本語を基本とし、利用者向けの文言は日英をそろえます。

## 読む順番と優先関係

1. `README.md` と `docs/00-product-and-scope.md`。
2. `docs/01-functional-requirements.md` と `docs/02-screens-and-flows.md`。
3. `docs/03-architecture.md`〜`docs/09-security-and-operations.md`。
4. `docs/10-implementation-plan.md`、`docs/11-acceptance-and-testing.md`、`docs/14-ipc-contract.md`。
5. `contracts/`、`examples/`。

ユーザーの最新指示を優先する。現在の振る舞いは実装と採用済みの最新ADRに照らして確認し、変更時は要件・受け入れ条件・ドメイン/データ契約・画面仕様も同じ変更で更新する。後のADRで置き換えられた初期仕様を再実装しない。図と生成文書は元のコード・マイグレーション・Mermaidソースに従って更新する。外部CLIの実際の機能は、確認した公式仕様・インストール済みバージョンを優先する。解消した差分は `docs/adr/DEC-YYYYMMDD-短い名前.md` に1件1ファイルで残す（形式は `docs/adr/TEMPLATE.md`）。一覧への追記はしない。

## 実装対象

- macOS 14以降・Apple Siliconを初期対象。Tauri 2 / Rust / React / TypeScript / Vite / xterm.js / SQLiteを使用。
- Node.jsは `.node-version`、Rustは `rust-toolchain.toml`、依存はlockfileに従う。Pythonの文書検証依存は requirements-dev.txt に固定する。
- 作業を worktree に分けるときは `npm run worktree:new -- <名前>` で作る。場所は `~/dev/worktrees/yoke-<名前>/yoke` に固定し、`git worktree add` でリポジトリの隣や中に作らない（DEC-20261226-worktree-location）。
- 既存の機能を起点に変更する。R0〜R3は初期開発の履歴で、最初から作り直さない。
- CLIはユーザーが導入・認証したものを使用。モデルループや独自OAuthは作らない。
- macOS専用機能は境界を分ける。Linux環境で検証しただけならmacOSで成功したと報告しない。

## 実装原則

- 純粋な状態判定・usage集計・設定解決と、PTY・ファイル・Git・通知等の副作用を分ける。
- AgentAdapterごとの差分を閉じ込める。ビューからCLI固有のログや設定を直接読まない。
- コマンドは実行ファイル＋引数配列で起動し、ユーザー入力を `sh -c` に埋め込まない。
- PTY出力の正規表現だけで「承認待ち」「成功」「タスク完了」を確定しない。
- プロセス終了、応答終了、ユーザーが判断したタスク完了を別々に表現する。
- 未取得値はnull/unknown。モック値を実データとして表示しない。デモは明示モードに限定する。
- アカウント集計をローカルのセッション集計へ足さない。累積カウンタを毎回加算しない。
- 実測されたトークン量、推定費用、定額プランの利用枠、確定請求を混同しない。
- 既存の指示・スキル・メモリは原本を尊重。書込前に差分と適用先を表示し、競合を検出する。
- 編集は原子的に保存し、修復用の履歴を残す。既存のフックやstatus lineを黙って置き換えない。
- Tauri側に限定的なドメインコマンドを実装する。WebViewに汎用的なファイル/シェル実行APIを公開しない。
- 差分・Markdown・端末出力は信頼しない表示データ。HTMLとして実行しない。
- 利用者が押した操作の IPC の失敗は捨てない。`src/shared/notify.ts` の `notifyOnFail(call(...))`・`.catch(toastError)` でトーストに出す（`.catch(() => {})`・catch なし・`e.message` は使わない。DEC-20261212-toast-failed-actions）。
- 画面を変えたら、コンポーネント設計書（`docs/components/`）の当たるページも同じ変更で直す。`node tools/checks/check-components.mjs --changed` で見直す設計書を出し、`npm run check:components` を通す（DEC-20261212-keep-component-docs-current）。
- 利用者に見える文言（AIやファイルに渡す文も）は日英を並べて書く：TypeScript は `tr("設定", "Settings")`、Rust は `tr!`・`trf!`。文言を判定に使わない。`npm run check:i18n` を通す（書き方は `docs/19-english-plan.md`）。

## 進め方

1. 環境とフォルダ内容を確認し、依存関係と互換性を検証する。
2. 変更の判断・確認・未確認は、その判断の記録（`docs/adr/`）と PR に書く。複数の変更が末尾に書き足す形のファイルは作らない。
3. 変更対象の操作を端から端まで確認し、当たる仕様・契約・設計書も更新する。
4. `npm run check`・`npm run lint:rust` と、変更に必要なビルド・手動確認を実施する。文書だけなら check:docs・test:tooling を通す。`docs/html/` は生成物で、Git に入れない（読むときは `npm run docs:dev`）。
5. CLIが未導入/未認証なら、その導線と代替の再現可能なアダプタfixtureを作る。ユーザーの契約を要する実通信を成功扱いにしない。
6. CLIのバージョンで機能が欠けるときはcapabilityをfalse/unknownに落とし、理由を画面と判断の記録へ残して独立した機能の実装を続ける。
7. 実装完了時に起動方法、検証済み項目、未検証項目、既知の制約を短く報告する。

コア機能を無言で将来対応へ移さない。実装判断で進められる事項は仮定を記録して進める。外部公開、既存worktreeの破壊的削除、他人への送信は実装作業と分ける。

## 公開と機密情報

- 実会話・他プロジェクトの原文・認証値をリポジトリに加えない。ローカルの退避物は `.private/` に置き、公開候補の検査は `npm run check:public`。
- 開発起動は `npm run dev` の `.dev-data/` を使う。配布版の実データを確認作業に使わない。
- 既存の開発履歴をそのまま公開しない。公開用は `npm run export:public` で作る履歴を含まないソース。手順は docs/21-open-source-release.md。
