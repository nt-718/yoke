---
status: accepted
date: 2026-12-15
amended-by: [DEC-20261223-message-action-bar]
related: [DEC-20261205-copy-chat-code, DEC-20261212-branch-from-message]
---

# DEC-20261215-copy-reply：チャットの返答（AIの出力）を丸ごとコピーできるようにする

## Context and Problem Statement

ユーザーの依頼「チャット画面でAIの出力をコピーできる機能を追加したい」。コードブロックとツールの入出力はコピーできた（DEC-20261205-copy-chat-code）が、返答そのものを丸ごとコピーする方法がなく、文字を選んで ⌘C するしかなかった。選んでコピーすると、たたんだ見出しの中身が抜け、Markdown の書式（見出し・箇条書き・コード）も失われる。

## Considered Options

- 返答の右上（分岐のボタンと同じ場所）に「返答をコピー」を出し、Markdown の原文をコピーする（採用）
- 表示している文（書式を落としたテキスト）をコピーする
- 会話全体をまとめてコピーするボタンを1つ置く

## Decision Outcome

採用：「返答の右上に「返答をコピー」を出し、Markdown の原文をコピーする」。理由：返答ごとに使いたい場面が多く、原文ならたたんだ節も書式もそのまま他へ貼れるため。

**ボタン**：返答（`pane.chat.reply`）にホバー・フォーカスしたとき（タッチでは常時）、右上の操作の列（`.msg-actions`）に出す。「ここから分岐」（DEC-20261212-branch-from-message）があるときはその上に縦に並べる。アシスタント専用画面・サブエージェントの会話のように分岐がない画面でも出す。押すと1.5秒「✓（コピーしました）」に変わり、その間はホバーを外しても見えたまま。失敗したときだけトーストで知らせる（DEC-20261205-copy-chat-code の `CopyButton` を使い回す）。

**コピーする文**：会話ログの返答の原文（Markdown）をそのまま。表示上たたんだ見出しの中身も入る。

**本文に混ぜない**：DEC-20261205-copy-chat-code と同じく記号は CSS の `::before` で描くので、⌘F の検索とコメントの選択に入らない。

### Consequences

- 良い点：返答を書式ごと他のエディタや Issue に貼れる。
- 悪い点：返答の右側に、ボタン1つ分の余白が常にできる（分岐のない画面でも）。

### Confirmation

- 型検査、check:i18n、check:components、vitest 全件（`npm run check`）。

## Pros and Cons of the Options

### 表示している文をコピーする

- 悪い点：たたんだ節が抜け、見出し・箇条書き・コードの区切りが失われる。

### 会話全体をまとめてコピーする

- 悪い点：返答1つだけを使いたいときに、要らない部分を消す手間が増える。

## More Information

### Unverified Points and Constraints

- アプリ本体（WKWebView）での表示・ホバー・クリップボードへの書き込みは見ていない。
- ダークの配色・英語の画面では見ていない。
