---
status: accepted
date: 2026-12-12
---

# DEC-20261212-same-context-value：ペインの状態行の ctx と入力欄の円は、同じ値を出す

## Context and Problem Statement

公開前の Issue #8（設計書 06-session 点検メモ 2）。同じセッションのコンテキストの量を、状態行（`pane.status.ctx`）と入力欄の円（`pane.composer.ctx`）が別の元から読んでいた。状態行は `run.context`（status line）だけを見ていた。円は `effectiveGauge` で、status line の値がなければ会話ログの量（Codex の token_count。DEC-20261210-context-size-breakdown）を使っていた。そのため Codex の終わったセッションをチャット表示で開くと、状態行は「ctx —」なのに、すぐ上の円には量が出ていた。

## Considered Options

- ペインが ctx の値を1つだけ作り、状態行・円・ホバー・色に使う（採用）
- Rust の `session_list` で、会話ログの量を `run.context` に足す

## Decision Outcome

採用：「ペインが ctx の値を1つだけ作り、状態行・円・ホバー・色に使う」。理由：状態行と円が別の元から読んでいたため、Codex の終わったセッションでは状態行が「ctx —」なのに円には量が出ていたため。

ペイン（`RunPane`）が ctx の値を1つだけ作り、状態行・円・ctx のホバー・目安の色のすべてに使う。

- 値は `effectiveGauge(run.context, 会話ログの最後の量, 窓)`。status line の値（Claude Code）があればそれを、なければ会話ログの量（Codex）を使う。
- 会話ログを読むのはチャット表示（`ChatView`）なので、`ChatView` が最後の量と窓を `onConvCtx` で `RunPane` に知らせ、`RunPane` が作った値を `gauge` で `ChatView` に渡す。値には run の ID を付け、別の run の値は使わない。
- 最後の量の取り方は `lastCtxTokens`（`context/gauge.ts`。圧縮の印は除く）にまとめた。
- `gauge` を渡さない呼び出し（アシスタントの欄）は、これまでどおり `ChatView` の中で同じ式で作る。

### Confirmation

- Web（unit）：`gauge.test.ts`：`lastCtxTokens`（圧縮の印を飛ばす・空）と、status line がない Codex でも、会話ログの量から状態行の文が出ること。
- 部品のテストの仕組み（jsdom）はないので、`RunPane`・`ChatView` のつなぎは型検査と目視のコードの確認だけ。

## Pros and Cons of the Options

### Rust の `session_list` で、会話ログの量を `run.context` に足す

- 悪い点：会話ログの読み込みと run の一覧の更新の時期が違うため、画面の中で一時的に値がずれる。
- 悪い点：status line の値（実測）と会話ログの量の区別が API から消える。

## More Information

### Unverified Points and Constraints

- GUI での実機の確認（Codex のセッションで、状態行と円が同じ値を出すか）はしていない。
- Codex は、チャット表示で会話ログを一度読むまで、状態行は「—」のまま（端末表示だけで使うと会話ログを読まない）。一度読めば、端末表示に替えても最後に知った値を出す。
- 「新しいセッションで続ける」の画面（`ContinueDialog`）は、まだ `run.context` だけを見ている（範囲外）。
