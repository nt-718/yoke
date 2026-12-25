# yoke

[English](README.en.md)

Claude Code・Codex CLIを、Macからプロジェクト・タスク単位で起動・管理するデスクトップアプリです。タブと分割ペインで会話を並べ、変更の確認、使用量、ルール・スキル・メモリ、エージェント、自動化を扱います。モデルの実行と認証には、導入済みのCLIを使います。

![デモ画面（2026-11-30撮影）](docs/screenshots/03-workspace-session.png)

画像は架空のデータを使った参考画面です。[撮影時点とほかの画像](docs/screenshots/README.md)。

## ソースから試す

macOS 14以降・Apple Silicon、Xcode Command Line Tools、Node.js（[.node-version](.node-version)）、Rust（[rust-toolchain.toml](rust-toolchain.toml)）が必要です。実際に使うClaude Code / Codexは別途導入・ログインしてください。

```bash
npm ci
npm run dev
```

開発起動はこのチェックアウトの `.dev-data/` を使います。通常利用の保存先とは分かれます。初回は「フォルダを選ぶ」から作業を登録し、依頼を書いて開始します。設定 → 診断 → モードで架空のデモデータも表示できます。

ローカル用のアプリを作るには `npm run build`。出力は `target/release/bundle/macos/yoke.app` です。署名・公証はしていません。

## 使い方と資料

図と写真を使ったHTMLドキュメントは [docs/index.html](docs/index.html) をブラウザで開いて読めます。HTML本体は [docs/html/](docs/html/) に保存し、Gitで管理しています。`npm run docs:dev` で `http://127.0.0.1:4174/` から読むこともできます。編集用のMarkdown原稿を更新したら、`npm run docs:build` でHTMLも更新します。

- [使い方・ショートカット・yoke-cli](docs/22-usage.md)
- [技術アーキテクチャ・データフロー図](docs/03-architecture.md) / [ER図](docs/04-data-and-events.md)
- [ドキュメント索引](docs/INDEX.md) / [判断記録](docs/13-decisions-and-open-questions.md)
- [開発・貢献・検証](CONTRIBUTING.md) / [脆弱性の報告](SECURITY.md)
- [公開用ソースとリリース](docs/21-open-source-release.md)

CLIの版や契約によって観測できる機能は変わります。未取得の値は0と区別し、アカウント全体の利用量をセッションの値に加算しません。応答終了・プロセス終了・タスクのアーカイブも分けています。

## データと権限

アプリ管理データはこのMac内のSQLite・Markdownに保存します。暗号化はしていません。通常利用の保存先は `~/Library/Application Support/app.yoke.desktop/` です。タスクの依頼文など登録した文は保存し、端末の全出力や端末送信の全履歴は保存しません。チャットはCLI自身の会話ログを読みます。CLIによるモデルサービスへの通信や、明示したGit・課題連携・スマホへの通知は各機能の設定に従います。

詳しくは [保存・権限・障害対応](docs/09-security-and-operations.md)。

## ライセンス

[MIT License](LICENSE)。配色と依存ライブラリの表記は [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) を参照してください。
