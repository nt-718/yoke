---
status: accepted
date: 2026-12-05
amended-by: [DEC-20261210-context-size-breakdown]
---

# DEC-20261205-context-gauge-warning：ペインの ctx に会話の量を出し、目安を超えたら色を変える

## Context and Problem Statement

コンテキスト最適化の改善案 3a。ペインの下の ctx は「文脈に占める割合（%）」だけだった。100万トークンの窓では、会話が 20万を超えても 20% と出て重さに気づけない。手元の会話ログ 25 件では 7 件が 20万を超え、1回も圧縮されていなかった（毎回すべてを読み直すため、長い会話ほど1回の応答が重い）。

## Considered Options

- ctx に会話の量と % を並べ、% か設定の目安を超えたら色を変える（採用）
- 量の目安をエージェントごとに持つ

## Decision Outcome

採用：「ctx に会話の量と % を並べ、% か設定の目安を超えたら色を変える」。理由：100万トークンの窓では、会話が 20万を超えても 20% と出て重さに気づけないため。

**表示**：ctx に今の会話の量（トークン。DEC-20261205-context-estimate-and-measure の `usedTokens`）と % を並べる（例 `ctx 182.3k · 18%`）。狭いペインでは量だけ。量が分からない（status line に current_usage がない・Codex）ときは今までどおり %。

**色**：% が 70 以上、または量が設定の「会話の量の目安」以上ならオレンジ、% が 90 以上なら赤。純粋関数 `ctxLevel`（`src/features/context/gauge.ts`）。

**ホバー**：今の量・割合・窓の大きさ、起動時と最大の量・圧縮の回数（DEC-20261205-context-estimate-and-measure）、目安。

**設定**：`contextWarnTokens`（既定 200,000。0 で量では判断しない。1万〜200万）。設定画面の「文脈」に置く。

ctx を押して何かを開く（区切る操作へ進む）のは DEC-20261205-continue-in-new-session で足す。

### Confirmation

- vitest `gauge.test.ts`（% と量の判定、目安 0、表示の形）。
- 結合テスト（`context_is_estimated_before_launch_and_measured_after` の続き）：既定 200,000、範囲外を断る、0 と 30万を保存できる。
- 型検査・check:i18n。
- GUI：目安を 2万にして fixture（25,000）を起動すると、ペインの ctx が「25.0k」のオレンジになり、ホバーに量・割合・目安。設定の「文脈」に目安と自動で圧縮する量。

## Pros and Cons of the Options

### 量の目安をエージェントごとに持つ

- 悪い点：設定が増える。

## More Information

### Unverified Points and Constraints

- 色の見え方（ダーク・ライト・各配色）は GUI でまとめて確かめる。
- Codex は量を測れないので % もない（今までどおり「—」）。
