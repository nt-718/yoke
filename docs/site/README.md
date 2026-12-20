# HTMLドキュメントの編集と確認

閲覧するHTML本体は [docs/html/](../html/) に保存し、画像・スタイル・検索索引とともにGitで管理します。[docs/index.html](../index.html) をブラウザで開くと読めます。本文の編集用原稿はMarkdown、図はMermaid、画面写真は撮影条件の付いた原画像として保ち、原稿とHTMLを同じ変更で更新します。

## 原稿から閲覧までの流れ

![原稿から閲覧までの流れ](../diagrams/documentation-flow.svg)

- 本文と図を編集してHTMLを生成します。
- 内部参照・見出し・写真の撮影情報と表示を確認します。
- 共有や外部公開は、生成と検査が済んだ後の別の操作です。

閲覧用のHTMLはMarkdown原稿から生成する。原稿とHTMLを別々に編集しない。トップ・使い方・アーキテクチャと資料一覧は日英で用意し、仕様・計画・画面設計には要点・具体例・図解・写真を組み合わせる。技術資料の本文は日本語を基本とする。

## 起動・生成・検証

```bash
npm run docs:dev        # http://127.0.0.1:4174/（docs/の変更時に再生成。ブラウザは再読み込みする）
npm run docs:build      # docs/html/ に静的HTMLを保存（Git管理する）
npm run check:docs:site # 保存済みHTMLの一致、内部リンク・画像・見出し・IDの検査（書き換えなし）
npm run check:docs      # 既存のMarkdown・契約・図の検査も含む
npm run test:tooling
```

ポートを変える場合は `DOCS_PORT=4180 npm run docs:dev`。待受けは127.0.0.1に限定する。保存された `docs/html/index.html` は、ビルドやサーバーの起動なしで直接開ける。画像・スタイル・検索索引は同梱され、文書閲覧に外部サービスやCDNを使わない。原稿・実装コードへのリンクはGitHubへ移動する。

`docs/html/` は閲覧用の保存先で、アプリのビルドが作り直す `dist/` と分ける。直接の編集や手作業のファイル追加はせず、`docs:build` で更新する。再生成で不要になったHTMLや画像はこの保存先から取り除く。`check:docs:site` は一時ディレクトリに作った結果と、保存済みのファイルの内容・一覧を比較し、不足・変更・古いファイルの残存を検出する。公開先へのデプロイはこのコマンドに含めない。

## 原稿と表示の対応

| ページ | 日本語原稿 | 英語原稿 | HTML |
| --- | --- | --- | --- |
| トップ | [INDEX.md](../INDEX.md) | [INDEX.en.md](../INDEX.en.md) | `index.html` / `en/index.html` |
| 使い方 | [22-usage.md](../22-usage.md) | [22-usage.en.md](../22-usage.en.md) | `usage.html` / `en/usage.html` |
| アーキテクチャ | [03-architecture.md](../03-architecture.md) | [03-architecture.en.md](../03-architecture.en.md) | `architecture.html` / `en/architecture.html` |
| 資料一覧 | [guide-map.md](../guide-map.md) | [guide-map.en.md](../guide-map.en.md) | `documents.html` / `en/documents.html` |

共通ナビゲーション・表示文言・写真上の番号の位置は [config.mjs](config.mjs)、外観は [styles.css](styles.css)、検索・画像拡大・表と一覧の絞り込みは [client.js](client.js)。HTML生成と参照先の変換は [docs-site.mjs](../../tools/lib/docs-site.mjs)、保存済みファイルの更新・一致検査は [docs-output.mjs](../../tools/lib/docs-output.mjs)、分類・計画の状態・領域マップ・判断記録の案内は [docs-reading.mjs](../../tools/lib/docs-reading.mjs) が担当する。追加依存なしで既存のReact・react-markdown・remark-gfmを使用する。装飾は共通部品として追加し、本文の原稿を二重化しない。

ほかの原稿はパスを保った `reference/` 以下へ変換する。ドキュメント間のリンクはHTMLへ、画像・Mermaid原稿・撮影情報は同梱ファイルへ、コード・契約・ディレクトリのリンクはGitHubへ変換する。編集手順と2026-12-12の監査は明示した対象として含め、監査は過去の記録と表示する。AI向けの指示やスキル、非公開の作業資料・セッションログは生成対象に含めない。

## 内容を更新する

1. 対応するMarkdownを編集する。トップ・使い方・アーキテクチャの変更は日英をそろえる。見出しの変更は既存のアンカー参照も確認する。
2. 図は `docs/diagrams/*.mmd` を編集し、`npm run docs:diagrams` でSVGを更新する。
3. 写真を差し替えるときは [撮影日とデータの説明](../screenshots/README.md) と [manifest.json](../screenshots/manifest.json) の日付・寸法・実形式・日英の説明をそろえる。写真上へ番号を重ねる場合は `config.mjs` の注釈位置と本文の番号も対応させる。過去の画面を使う範囲は本文に明記する。`check:docs:site` が原画像のヘッダーと撮影情報を照合する。
4. `npm run docs:build` で保存済みHTMLを更新し、`check:docs` と `test:tooling` を通す。原稿と `docs/html/` の変更を一緒にコミットする。デスクトップ・狭い画面でナビゲーション、検索、画像拡大とキーボード操作を確認する。

原稿中の生HTMLは実行しない。写真と図を押すと拡大でき、原寸表示のボタンはキーボードでも操作できる。全文検索は初めて入力したときに同梱の索引を読む。資料一覧は分類・状態・キーワード、長い表はIDや名前で絞り込める。英語に未翻訳のリファレンスは日本語の資料として表示する。

判断記録の本文は過去の記録として保つ。HTMLの案内はMADRのstatus・date・amends・amended-by・relatedと実際の節から生成する。関連を置き換えとして描かず、別の節の本文を抜粋に借りない。画面の領域マップは原稿の見出しとアンカーから生成する。
