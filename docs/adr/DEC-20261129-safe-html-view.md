---
status: accepted
date: 2026-11-29
amends: [DEC-20261129-file-viewers]
amended-by: [DEC-20261130-html-plugins]
---

# DEC-20261129-safe-html-view：HTMLファイルをスクリプトを動かさずに表示する

## Context and Problem Statement

ユーザーの依頼「htmlファイルもプレビューできるようにしたい」。エージェントが作る報告書・画面の試作などのHTMLを、yokeの中で見たい。一方で、実装原則は「差分・Markdown・端末出力は信頼しない表示データ。HTMLとして実行しない」「WebViewに汎用的なファイル/シェル実行APIを公開しない」。HTMLの中身もエージェントや外部から来た信頼しないデータとして扱う。

## Considered Options

- スクリプトを動かさない sandbox の iframe に、下ごしらえした HTML を `srcdoc` で渡す（採用）
- iframe の中のクリックを親で受けて、相対リンクを同じペインで開く
- Shadow DOM へ直接描く
- アプリの CSP の `frame-src` を開く

## Decision Outcome

採用：「スクリプトを動かさない sandbox の iframe に、下ごしらえした HTML を `srcdoc` で渡す」。理由：HTMLの中身もエージェントや外部から来た信頼しないデータとして扱い、「HTMLとして実行しない」「WebViewに汎用的なファイル/シェル実行APIを公開しない」という実装原則を守るため。

**種類**：ファイル表示（DEC-20261129-file-viewers）に HTML（html・htm、5MBまで）を足す。読み取りの検証（作業フォルダの中だけ・symlink の先も同じ種類・大きさの上限）は従来と同じ `file_view` を使う。選択画面・プロジェクトのファイルタブ・変更レビュー・チャットの参照からも、ほかの種類と同じく開ける（行の指定があればエディタ）。

**描き方**：`sandbox="allow-same-origin"`（allow-scripts なし）の iframe に `srcdoc` で渡す。渡す前に DOMParser（スクリプトの実行も読み込みもしない）で下ごしらえする。
- `script` を取り除く。`meta http-equiv`（refresh・CSP の上書き）・`base`・入れ子の枠（iframe・object・embed）も取り除く。
- 文書の先頭に CSP `default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; media-src data:; form-action 'none'; base-uri 'none'` を入れる。アプリの CSP（`frame-src 'none'` を含む）も重なる。
- 作業フォルダの中の画像（相対パス）は `file_view` で読んで data URL に埋め込む（60件まで）。外部の画像・スタイルシートは読み込まない。作業フォルダの中のスタイルシートも今は読まない。
- リンクは yoke の中では開かない（`href` を外し、行き先を title で見せる）。ページ内リンク（`#…`）は残す。
- 止めたもの（スクリプト・外部の読み込み・表示できない画像等・リンク）の件数を、表示の上に1行で出す。
- `allow-same-origin` は、ファイルが書き換わって読み直したときにスクロール位置を戻すため。文書側でスクリプトが動かないので、文書からアプリへは何もできない。
- 背景は白（多くのHTMLは白地を前提にしている）。「原文」で文字のまま見られ、「（エディタ）で編集」もできる。

**既定のアプリで開く**：スクリプトも含めて見たいとき用に、HTMLファイルの表示にだけ「既定のアプリで開く」を出す。許可リストのアプリに `default`（`/usr/bin/open <ファイル>`、種類 `default`）を足し、`plan_open_in_app` で「HTMLファイルで、symlink の先もHTML」のときだけ許す（`.command`・`.app` などを実行させない）。設定画面・「開く」メニューは種類で絞っているので、`default` は出ない。

**yoke-cli**：DEC-20261129-file-viewers と同じく用意しない（`yoke-cli screen file` は HTML も同じ検証で開ける）。

### Consequences

- 良い点：文書側でスクリプトが動かないので、文書からアプリへは何もできない。
- 悪い点：外部の画像・スタイルシートと、作業フォルダの中のスタイルシートは読み込まない。リンクは yoke の中では開かない。

### Confirmation

- WKWebView（macOS 15.4.1）の検証用の小さなプログラム：`frame-src 'none'` の下で `srcdoc` の sandbox iframe が描けること、文書内の style が効くこと、文書のスクリプトが動かないこと、外部へのリンクで移動しないこと、スクリプト無効の文書に親から付けたリスナーが動かないこと。
- 同じ検証用プログラムで、実装の `prepareHtml`（htmlPrepare.ts を esbuild で束ねたもの）をアプリと同じCSPの下で動かし、試験用の report.html（script・SVG内のscript・onclick・meta refresh・外部CSS/画像・相対画像・相対CSS・iframe・form・各種リンク）を描いた：スクリプトは動かず（title・表示・背景が変わらない）、文書内の style と相対画像は表示、外部・相対CSSは読み込まず、4秒後も移動していない、標準モード。描画をスナップショットで目視。
- Rust：`kind_is_decided_by_extension`、`builds_argv_without_shell`（既定のアプリ）、結合 `file_view_reads_only_supported_files_inside_the_workspace`（HTML・HTMLに見せかけた symlink）、`open_in_app_validates_paths_and_session_list_filters_run_ids`（既定のアプリはHTMLファイルだけ）。
- vitest：種類の判定、HTMLの中の参照の分類、CSP にスクリプト・接続の許可がないこと。

## Pros and Cons of the Options

### iframe の中のクリックを親で受けて、相対リンクを同じペインで開く

- 悪い点：WKWebView では、スクリプトが無効の文書に親から付けたリスナーも動かない（確かめた）。文書側に橋渡しのスクリプトを入れると allow-scripts が要り、守りが CSP だけになる。

### Shadow DOM へ直接描く

- 悪い点：アプリと同じ文書に入るため、無害化の漏れがそのまま危険になる。描き方もページと変わる。

### アプリの CSP の `frame-src` を開く

- 悪い点：開く必要がない。`srcdoc` は `frame-src 'none'` のままで表示できることを WKWebView で確かめた。

## More Information

- 変更する判断：DEC-20261129-file-viewers（ファイル表示の種類）の一部

### Unverified Points and Constraints

- DOMParser での下ごしらえは vitest（node 環境）では確かめていない（上の WKWebView の検証用プログラムでだけ確認）。
- yoke 本体のペインでの表示・「既定のアプリで開く」・書き換え時のスクロール位置の保持は未確認（この実行環境に画面収録・アクセシビリティの許可がなく、検証用ビルドで `yoke-cli screen file` で開けたことまで）。
- ページ内リンク（`#…`）が sandbox の中で動くかは、検証用プログラムでは確かめきれていない。
- できないこと：スクリプトで描く内容（グラフ・SPA など）、外部の CSS・フォント・画像、作業フォルダの中のスタイルシート、リンク先を開くこと。これらは「既定のアプリで開く」で見る。
- 既定のアプリは macOS で .html に関連付けられたアプリ（通常はブラウザだが、エディタのこともある）。
