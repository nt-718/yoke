# 開発・貢献の手順

最初の準備、変更、対応する資料、検証、結果の記録を順に進めます。コマンドの一覧だけでなく、何を確かめる検査なのかを分けて読んでください。

## 開発の流れをつかむ

![開発の流れをつかむ](docs/diagrams/development-loop.svg)

- 通常利用のデータと開発用データを分け、fixtureで再現できる確認を先に用意します。
- 画面・IPC・DB・文言の変更に対応する資料を、同じ変更で更新します。
- 文書の変更はcheck:docs・test:tooling、製品の変更は必要なビルドと実機の操作まで確認します。

[English](CONTRIBUTING.en.md)

## 環境を準備する

アプリのビルドと実機確認にはmacOS 14以降・Apple Siliconが必要。Node.jsは [.node-version](.node-version)、Rustは [rust-toolchain.toml](rust-toolchain.toml) に合わせる。Xcode Command Line Tools（`xcode-select --install`）、Python 3.9以降を用意する。

```bash
npm ci
python3 -m venv .venv
.venv/bin/python3 -m pip install -r requirements-dev.txt
npm run dev
```

`npm run dev` はチェックアウト内の `.dev-data/` を使う。通常利用の `~/Library/Application Support/app.yoke.desktop/` とは分かれ、worktreeごとに独立する。保存先を変えるときは `YOKE_DATA_DIR` に絶対パスを指定する。実データを開発やfixtureの確認に使わない。

画面を見るだけなら、設定 → 診断 → モードでデモへ切り替える。CLIを試す場合は自分のClaude Code / Codexを導入・認証する。自動テストは架空のCLIを使い、モデルを呼ばない。

開発版をyoke-cliから操作するときも同じ保存先を渡す。

```bash
YOKE_DATA_DIR="$PWD/.dev-data" target/debug/yoke-cli status
```

## 変更と検証

一括検証には [verification/lean/lean-toolchain](verification/lean/lean-toolchain) の Lean 4.37.0 も必要。Elan を使う場合は `elan toolchain install leanprover/lean4:v4.37.0` で準備する。Lean は開発検証の依存で、配布アプリには組み込まない。

```bash
npm run check          # Leanの証明・Rustとの比較・型・文言・設計書・Web/Rust・文書/Schema/ER/図
npm run lint:rust      # fmt・clippy
npm run build:web     # Webの製品ビルド
```

文書だけの変更は `npm run check:docs` と `npm run test:tooling`。Pythonの依存がないとSchema検証は失敗する。CIも同じ依存を導入して検証する。GitHubの `Checks` workflowがPRとmainへの変更を検査する。実CLIの通信・macOSの操作はfixtureでの成功と分けて報告する。

活動状態・承認要求・ツール完了・通知の判定を変えたときは、`npm run check:lean`（証明・公理監査・カーネル再検査）、`npm run test:lean-gates`（不正な証明の拒否）、`npm run test:conformance`（本番RustとLeanの比較）を通す。対象の性質・実行方法・比較ケース・未対応の範囲は [検証のREADME](verification/lean/README.md)。CIではUbuntuでFV-A01〜14の証明と `lake check`、macOSでRustとの比較と必須hookの実行件数を確認する。

## 文書の更新

閲覧用のHTMLはGit管理される `docs/html/` に保存し、[docs/index.html](docs/index.html) をブラウザで開いて読める。`npm run docs:dev`（`http://127.0.0.1:4174/`）でも確認できる。Markdown原稿を編集したら `npm run docs:build` でHTMLを更新し、原稿とHTMLを同じコミットに含める。`check:docs:site` は保存済みのHTML・画像・検索索引と再生成結果が一致するか検査し、ファイルを書き換えない。構成・日英の対応・写真と図の更新方法は [HTMLドキュメントの手順](docs/site/README.md)。

- 現在の振る舞いは [docs/INDEX.md](docs/INDEX.md) の各資料に書く。判断の理由は [ADR](docs/13-decisions-and-open-questions.md) に残す。矛盾を見つけたらコードと採用済みの最新ADRを照合し、元の仕様ページも同じ変更で直す。
- IPCを変えたら `npm run docs:generate` で [Tauriの引数一覧](docs/generated/tauri-commands.md) を更新し、[IPC契約](docs/14-ipc-contract.md) の意味・戻り値も直す。
- 画面を変えたら `node tools/check-components.mjs --changed` で対象を調べ、[コンポーネント設計書](docs/components/INDEX.md) を更新する。点検メモを閉じたら `npm run docs:generate` で未解決一覧を更新する。
- 図は `docs/diagrams/*.mmd` を編集し、`npm run docs:diagrams` でSVGへ反映する。Chrome / Chromiumが必要（`CHROME_BIN` で指定可）。構文とソース/SVGの対応は `npm run check:docs` が検査する。
- DBを変えたらマイグレーションとERのMermaidソース、補助テーブル一覧を同じ変更で更新する。検査器は適用後の列・PK・FK・一意制約・多重度を照合する。
- 利用者に見える文は日英を並べる（TypeScriptの `tr`、Rustの `tr!` / `trf!`）。[文言の規約](docs/19-english-plan.md) を参照。

## 提案・不具合・セキュリティ

通常の不具合は [Issues](https://github.com/nt-718/yoke/issues) に、再現手順・期待した結果・OS/CLIの版・匿名化した最小例を添える。実会話、認証値、他プロジェクトのソース、個人のパスを添付しない。脆弱性は [SECURITY.md](SECURITY.md) の非公開の窓口を使う。

変更のPRには問題と変更後の振る舞い、検証結果、未確認の範囲を書く。貢献したコードと文書は [MIT License](LICENSE) で配布される。

## 公開用ソース

このリポジトリの履歴は、過去ログを含まない書き出したソースから始まる。公開前の開発リポジトリ（非公開）から履歴を持ち込まない。変更ごとに `npm run check:public` を通す。扱いは [公開後の開発](docs/21-open-source-release.md#公開後の開発dec-198) を参照する。
