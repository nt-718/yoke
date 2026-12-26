---
status: accepted
date: 2026-12-18
amends: [DEC-20261215-group-tool-calls]
related: [DEC-20261126-chat-view]
---

# DEC-20261218-tool-card-headings：Bash 以外のツールの札にも「何をしたか」の見出しを出し、まとめた行に目的を出す

## Context and Problem Statement

ユーザーのメモ「cd以外はツールの目的が表示されていない？」。DEC-20261215-group-tool-calls で Bash の札の見出しを呼出に添えた目的（description）にしたが、Read・Edit・Grep などは目的を持たず、見出しは生の入力（JSON に近い1行）だった。また、続けて呼んだツールをまとめた行（DEC-20261215-group-tool-calls）はツール名を並べるだけだった。

Claude Code の transcript の `tool_use` には、Bash 以外に目的の欄がない（2.1.348 で確認）。

## Considered Options

- 札の見出しを、入力から作る「何をしたか」の文にし、まとめた行には Bash の目的を並べる（採用。ユーザーが「両方」を選んだ）
- まとめた行に、直前の AI の文を出す
- AI に目的を書かせる（指示の追加）

## Decision Outcome

採用：「入力から作る文＋まとめた行に目的」。理由：transcript に無い目的は作れないが、入力から「何をしたか」は確実に言える。AI への指示を足さない。

**札の見出し**（transcript の解析で `action` を作る。言語は yoke の表示言語）：Read「`README.md` を読む（10–50行）」（範囲がなければ「〜を読む」）、Write「〜を書く」、Edit・MultiEdit・NotebookEdit「〜を編集」、Grep「「パターン」を 場所 で探す」、Glob「パターン に合うファイルを探す」、WebFetch「URL を読む」、WebSearch「「語」をウェブで検索」、TodoWrite「TODO を更新（n件）」。パスは作業フォルダからの相対にする。見出しの順は、目的（Bash の description）> `action` > 生の入力（先頭の `cd` を除く）。

**まとめた行**：まとめた呼出の Bash の目的を重ねずに「 · 」でつなぎ、無ければ先頭の札の見出しを出す。ツール名は後ろに薄く残す。

**データ**：`ToolCall.action`（null 可）を足す。表示用の文で、判定には使わない。

### Consequences

- 良い点：どのツールでも、札を開かずに何をしたかが読める。
- 悪い点：目的（なぜ）は Bash 以外では出せない（入力から言える「何を」まで）。

### Confirmation

- Rust：transcript の単体テスト（各ツールの文・相対パス・日英）。
- vitest：toolGroups の `toolHeadline`・`groupHeadline`。
- GUI（fixture の会話ログ）：札の見出しが「README.md を読む（10–50行）」「「Usage」を docs で探す」「作業ツリーの状態を見る」、まとめた行が「作業ツリーの状態を見る　Read · Grep · Bash」と出た。

## Pros and Cons of the Options

### まとめた行に、直前の AI の文を出す

- 採らなかった理由：その文は札のすぐ上に出ていて、同じ文が2回並ぶ。ユーザーが選んだ見本からの変更で、報告でユーザーに伝える。

### AI に目的を書かせる

- 悪い点：CLI の振る舞いを変える指示になり、トークンを使う。書かれる保証もない。

## More Information

- 変更する判断：[DEC-20261215-group-tool-calls](DEC-20261215-group-tool-calls.md) の一部（札・まとめた行の見出し）
