---
status: accepted
date: 2026-12-15
amended-by: [DEC-20261218-tool-card-headings]
related: [DEC-20261126-chat-view, DEC-20261201-chat-terminal-search, DEC-20261210-show-subagents-and-background]
---

# DEC-20261215-group-tool-calls：チャットで続けて呼んだツールを1行にまとめ、Bash の札の見出しを呼出に添えた目的の1行にする

## Context and Problem Statement

ユーザーの指摘「bashなどが多く、少しチャットが見にくくなっています」（チャットの画面写真つき）。ツールの呼出1回ごとに枠つきの札（`pane.chat.tool`）が1枚出るので、Bash が続くと札が返答の文と同じ重さで並ぶ。また Bash の札の見出しは生のコマンドで、先頭の `cd <作業フォルダ>;` が幅を取り、何をしたかが読めなかった。提案した4案（まとめる・見出しを目的にする・札を控えめにする・ツールを隠す切替）から、ユーザーが1と2を選んだ。

Claude Code の Bash の呼出の入力には、目的を書いた `description` が入る（会話ログの `tool_use.input.description`）。

## Considered Options

- 続けて呼んだツールを1行にまとめ、Bash の見出しを `description` にする（採用）
- 札を控えめに見せる（枠をなくし、文字を薄くする）
- 「ツールを隠す」の切替

## Decision Outcome

採用：「続けて呼んだツールを1行にまとめ、Bash の見出しを `description` にする」。理由：縦の長さが大きく減り、開かなくても何をしたかが読めるため（ユーザーが選んだ）。

**まとめる範囲**：返答・依頼の間に続けて並ぶツールの呼出が2件以上のとき、1つのまとまり（`pane.chat.toolgroup`）にする。間の思考も入れる。サブエージェント（DEC-20261210-show-subagents-and-background）とスキルの札は目立たせたいので入れず、並びもそこで切る。ツール1件だけ・思考だけはそのまま出す。サブエージェントの会話の中も同じ。

**見出し**：閉じたまとまりは「✓ Bash 4・Read 1・AskUserQuestion」の1行。名前は最初に出た順、2回以上なら回数。エラーがあれば ✗n、差分があれば +n −n の合計。

**開閉**：実行中・承認待ちのツールがある間と、セッションが動いている間の最後のまとまりは開いておく（いま何をしているかが見えるように）。押して開閉したら、その後は自動で変えない。⌘F の検索（DEC-20261201-chat-terminal-search）・いま動いているもののトレイ（DEC-20261210-show-subagents-and-background）で中の項目へ移ると開く。

**検索**：中の札は閉じている間も描いておき、`hidden` で隠す。`find/dom.ts` は隠した要素の中を画面の文として扱わず、ChatView が札の名前・見出し・コマンド・差分・出力を「画面に出ていない文」として渡す。

**Bash の見出し**：`transcript.rs` の `ToolCall` に `description`（任意。1行に縮める）を足し、札の見出しに出す。ないとき（Codex・`description` のない呼出）は、先頭の `cd <フォルダ>;`・`cd <フォルダ> &&` を省いたコマンド。元のコマンド（`title`）はホバーと、開いた中の入力に出す。`conversation_read` の項目の形は足しただけで、互換は保つ。

### Consequences

- 良い点：ツールが続く応答でも、返答の文が追いやすい。
- 良い点：Bash の札が、開かなくても何をしたかで読める。
- 悪い点：閉じている間は、まとまりの中の小さな編集・TODO（最初から開く札）が見えない。

### Confirmation

- vitest：`toolGroups.test.ts`（まとめる範囲・サブエージェントとスキルで切る・集計・見出しの cd の省き方・検索の文）。
- Rust：`claude_bash_description_is_kept_for_the_headline`、`claude_bash_error_and_duplicate_tool_use`（description がないとき None）。
- `npm run check`・`npm run lint:rust`。

## Pros and Cons of the Options

### 札を控えめに見せる

- 採らなかった理由：ユーザーが1と2を選んだ。まとめた後の見え方の調整として後で足せる。

### 「ツールを隠す」の切替

- 悪い点：何をしたかが見えなくなる。まとめれば要らない。

## More Information

### Unverified Points and Constraints

- アプリ本体（WKWebView）での表示・開閉・⌘F とトレイで開く動きは見ていない。
- ダークの配色・英語の画面では見ていない。
- `description` は AI が書く文なので、実際のコマンドと食い違うことがある（元のコマンドはホバーと開いた中で確かめる）。
