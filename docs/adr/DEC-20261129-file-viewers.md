---
status: accepted
date: 2026-11-29
amends: [DEC-20261127-open-chat-file-refs]
amended-by: [DEC-20261129-project-files-tab, DEC-20261129-safe-html-view, DEC-20261129-view-text-files, DEC-20261202-frontmatter-table, DEC-20261212-cmd-click-new-tab, DEC-20261221-quick-open-files]
---

# DEC-20261129-file-viewers：Markdown・CSV・PDF・画像を読みやすく表示する（ファイル表示）

## Context and Problem Statement

ユーザーの依頼「ファイルを開いて中身を見るとき、markdown や pdf、csv などが見やすいようになっていれば嬉しい」。Yoke だけで作業を済ませられるかの確認で出た要望。これまでファイルを開く先は nvim/vim のペイン（DEC-20261127-editor-pane）か外部エディタだけで、PDF・画像は yoke の中で見られなかった。機能の拡充は保留中（docs/18）だが、ユーザーの最新の指示を優先する。画面やナビは増やさず、既存のペインと導線に足す。

## Considered Options

- 読み取り専用のペイン「ファイル」で、Markdown・CSV・PDF・画像を読みやすく表示する（PDF は pdf.js）（採用）
- WKWebView の PDF 表示を iframe で使う
- CodeMirror 等の編集画面を作る

## Decision Outcome

採用：「読み取り専用のペイン「ファイル」で、Markdown・CSV・PDF・画像を読みやすく表示する」。理由：これまでファイルを開く先は nvim/vim のペインか外部エディタだけで、PDF・画像は yoke の中で見られなかったため。

**ペイン「ファイル」**：読み取り専用。種類は Markdown（md・markdown・mdx）、CSV（csv・tsv）、PDF、画像（png・jpg・jpeg・gif・webp・svg）だけ。編集は「nvimで編集」、PDF・画像は「Finderで表示」。

**開き方**
- チャットのファイル参照：クリックで、上の種類はファイル表示（Markdown・CSV に行の指定があればエディタの該当行）、ほかはエディタ。⌥クリックは常にエディタ、⌘クリックは外部エディタ。日本語のファイル名と `../` も参照とみなす（実在の確認は従来どおり yoke 側）。
- 変更レビューのファイルの行（◉）、ペインの「⋯」→「ファイルを見る…」、コマンドパレット「ファイルを見る」（範囲は [DEC-20261129-project-files-tab](DEC-20261129-project-files-tab.md) で広げた）。選択画面は新しいファイルから並べ、あいまい一致で絞り込む。
- 置き場所：表示中の同じファイル → 今のタブのファイル表示（差し替え） → 空きペイン → 右に分割。ペインを増やし続けない。文書内のリンクは同じペインで開き、戻れる。配置は再起動後も復元する。

**表示**
- Markdown：1行の幅の上限・行間・見出しの大きさをチャットとは別にする。文書からの相対リンク・見出しへのリンク・作業フォルダ内の画像に対応。HTMLは解釈せず、外部の画像は読み込まない。frontmatter は畳む。
- CSV：見出しと行番号を固定し、見える行だけ描く。絞り込み・並べ替え（表示だけ。ファイルは変えない）、数値は右寄せ、セルの全文。文字コードは BOM → UTF-8 → Shift_JIS、区切りは `,`・タブ・`;` を判定。10万行・200列まで。
- PDF：pdf.js（pdfjs-dist 6.5.438 の legacy ビルド）を開いたときだけ読み込み、近くのページだけ描く。ページ送り・拡大・文字の選択。PDF内のスクリプト・フォーム・リンクは扱わない。
- 「原文」で文字のまま表示。2秒ごとに変更を確かめ、書き換わったら読み直す。削除されたら、最後の内容を残して知らせる。

**安全**：IPC は `file_view`・`file_view_list` だけ。受け取るのは登録済みの作業フォルダのIDと相対パスで、作業フォルダの外・symlink での脱出・別の種類への別名・フォルダ・中身と拡張子の不一致・大きすぎるもの（Markdown 2MB、CSV 10MB、PDF 40MB、画像 20MB）は断る。WebView に汎用のファイル読取は出さない。中身は DB・ログに残さない。SVG は `<img>` の data URL で表示する（スクリプトは動かない）。

**CSP**：`connect-src` に `'self'` を足す（pdf.js が同梱の文字対応表・標準フォントを読むため。外部へは接続できない）。`frame-src`・`object-src` は `'none'` のまま。WebAssembly は許可せず、pdf.js は JavaScript 版の復号を使う。

**yoke-cli**：同じ操作は用意しない。画面の配置の操作であり（DEC-20261128-cli-skill-management の対象外）、ファイルの中身は CLI から直接読める。

### Confirmation

- Rust：単体2件（種類・中身の照合）、結合 `file_view_reads_only_supported_files_inside_the_workspace`。
- vitest：文字コード・CSV・相対リンク・並べ替え・配置と復元・参照の判定。
- 実機（検証用の別identifierのデバッグビルド、macOS 15.4.1、AX操作とウィンドウの撮影）：選択画面、Markdown（表・画像・frontmatter・HTMLの無視・外部画像を読まない）、見出しへの移動、文書リンクと戻る、自動更新、削除の表示、Shift_JISのCSV 5万行と並べ替え、PDF 30ページ（埋め込みなしの日本語フォント・標準フォント）のページ送りと拡大、壊れたPDF、画像、再起動後の復元、ライト／ダーク（PDFはライトのみ）。

## Pros and Cons of the Options

### WKWebView の PDF 表示を iframe で使う

- 悪い点：`frame-src` を開くことになる。

### CodeMirror 等の編集画面を作る

- 悪い点：DEC-20261127-editor-pane のとおり、編集は利用者の nvim で行う。

## More Information

- ステータスの補足：採用（種類は [DEC-20261129-safe-html-view](DEC-20261129-safe-html-view.md) でHTML、[DEC-20261129-view-text-files](DEC-20261129-view-text-files.md) でそのほかの文字のファイルを追加。frontmatter の表示は [DEC-20261202-frontmatter-table](DEC-20261202-frontmatter-table.md)、⌘クリックの開き先は [DEC-20261212-cmd-click-new-tab](DEC-20261212-cmd-click-new-tab.md) で変更）
- 変更する判断：DEC-20261127-open-chat-file-refs（チャットのファイル参照のクリック先）の一部

### Unverified Points and Constraints

- 実機でのチャットからのクリック、⌥／⌘クリック、選択画面と CSV の絞り込みの入力、CSV のセルの全文、PDF の文字の選択、「nvimで編集」「Finderで表示」。
- macOS 14（Safari 17 系の WebView）。JPEG 2000・JBIG2 を含む PDF、数十MBの PDF。
- できないこと：PDF の中の検索・リンク・フォーム・パスワード付き、Markdown の数式・Mermaid・コードの色付け、CSV の編集。
- `.gitignore` の対象は選択画面に出ない（チャットの参照からは開ける）。空白を含むパスはチャットの参照としては拾わない。
- アプリの大きさが約5MB増える（pdf.js 本体・文字対応表・標準フォント）。
