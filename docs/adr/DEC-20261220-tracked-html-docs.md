---
status: accepted
date: 2026-12-20
amends: [DEC-20261220-html-docs]
related: [DEC-20261220-illustrated-docs]
amended-by: [DEC-20261226-append-free-docs]
---

# DEC-20261220-tracked-html-docs：閲覧用のHTML一式をdocs/htmlに保存し、原稿と一緒にGitで管理する

## Context and Problem Statement

ユーザーの指摘：HTMLで作り直す依頼に対して、リポジトリのdocsにはMarkdownしか見当たらない。DEC-20261220-html-docsの構成ではHTMLをGit管理外のdist/docsへ生成しており、mainを取得しても閲覧用のHTMLは含まれていなかった。

## Decision Outcome

採用：閲覧用のHTML・画像・スタイル・検索索引をdocs/htmlへ保存し、Gitで管理する。docs/index.htmlを入口にし、取得後はビルドやサーバー起動なしでブラウザから開けるようにする。

- 編集用のMarkdown・Mermaid・撮影情報は維持する。原稿を直したらdocs:buildでHTMLを更新し、両方を同じコミットに含める。
- docs:buildとdocs:devの出力先をdocs/htmlへ変更する。アプリのビルド先distと分離し、生成済みHTMLを原稿の探索・変更監視に取り込まない。
- check:docs:siteは一時ディレクトリに作った結果と、保存済みファイルの内容・一覧を比較する。差があれば失敗し、検査そのものでは保存済みHTMLを書き換えない。
- HTML内の文書リンクは同梱HTMLへ向ける。編集用原稿と実装コードの参照はGitHubへ向け、閲覧用フォルダへMarkdownを重複コピーしない。

### Consequences

- mainにHTML本体が含まれ、HTMLだけを取り出しても本文・図・写真・検索を利用できる。
- HTMLの保存によりリポジトリの容量と差分は増える。文書を直す際は保存済みHTMLの更新も必要になる。

### Confirmation

HTMLの参照・図・写真の既存検査に加え、保存済みファイルの欠落・変更・古いファイルの残存と、生成物を原稿へ再取り込みしないことを検査する。最終の結果は実装状況に記録する。

## More Information

HTMLの入口、[編集手順](../site/README.md)、実装状況。

### Unverified Points and Constraints

編集用のMarkdownを廃止する変更ではない。HTMLの内容確認はユーザーが行う。公開ホスティングは今回の変更に含まない。
