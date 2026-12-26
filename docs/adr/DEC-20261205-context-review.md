---
status: accepted
date: 2026-12-05
amended-by: [DEC-20261212-show-effective-instructions]
---

# DEC-20261205-context-review：文脈を振り返る（セッションの詳細とダッシュボードの「重い会話」）

## Context and Problem Statement

コンテキスト最適化の改善案 1c。手元の会話ログを集計して分かったこと（固定の量、長い会話、Bash・Read の出力が増える分の大半）を、毎回スクリプトで調べなくても見られるようにする。DEC-20261205-context-estimate-and-measure で起動時・最大・圧縮の回数・読み込まれた指示ファイルを記録するようにした。

## Considered Options

- 会話ログを決まった規則で数え、セッションの詳細とダッシュボードに出す（採用）
- 会話ログの全文をアシスタントに渡して分析させる

## Decision Outcome

採用：「会話ログを決まった規則で数え、セッションの詳細の「文脈」とダッシュボードの「重い会話」に出す」。理由：手元の会話ログを集計して分かったことを、毎回スクリプトで調べなくても見られるようにするため。

**セッションの詳細**（ペインの「⋯」→「詳細」）に「文脈」を足す：起動時（再開なら再開時）の実測と見積もり（DEC-20261205-context-estimate-and-measure。「＋CLI本体」）、最大、今、圧縮の回数、実際に読まれた指示ファイル（InstructionsLoaded。パス・読まれた理由・文字数）、大きかったツールの出力（上位 10 件。ツール・呼び方の要約・概算トークン）とツールごとの合計（上位 5 つ）。ツールの出力は Claude Code の会話ログ（jsonl）の tool_use と tool_result を組にして数える（`context_estimate::tool_outputs`。画像は数えない。64MB を超える・圧縮されたログは読まない）。

**ダッシュボードの「重い会話」**：最近 30 日で、最大の量が多いセッション（8 件。測れたものだけ、アシスタントは除く）。最大が目安（DEC-20261205-context-gauge-warning）以上ならオレンジ。押すとセッションを開く。測れたものがなければ出さない。

**IPC・CLI**：`run_context(runId)`・`context_recent({days?, limit?})`。yoke-cli `session context <runId>`・`context recent [--days] [--limit]`（読むだけ）。

### Confirmation

- Rust：`context_estimate::tool_outputs`（tool_use と結果の組・画像を数えない・要約・合計の順）。
- 結合テスト：`context_is_estimated_before_launch_and_measured_after`（起動時 25,000・最大 60,000・圧縮 1 回・読まれたファイル、最近の一覧、yoke-cli の `session context`・`context recent`）、`handoff_continues_in_a_new_session_in_the_same_folder`（会話ログの大きかった Bash の出力）。
- 型検査・check:i18n。
- GUI：ダッシュボードの「重い会話」（最大が目安以上はオレンジ）、セッションの詳細の「文脈」（起動時と見積もり・最大・今・圧縮・読まれた指示ファイル）。

## Pros and Cons of the Options

### 会話ログの全文をアシスタントに渡して分析させる

- 悪い点：利用枠を使い、内容を外へ送る。数えるだけなら決まった規則で足りる。

## More Information

### Unverified Points and Constraints

- Codex は会話ログの形が違うため、ツールの出力を数えない（起動時・最大も測れない）。
- サブエージェントの会話ログ（別ファイル）は数えない（メインの文脈に入らないため）。
