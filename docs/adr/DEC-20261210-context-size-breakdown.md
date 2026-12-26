---
status: accepted
date: 2026-12-10
amends: [DEC-20261205-context-estimate-and-measure, DEC-20261205-context-gauge-warning]
amended-by: [DEC-20261212-context-trend-analysis]
related: [DEC-20261205-auto-compact-threshold, DEC-20261205-continue-in-new-session, DEC-20261205-context-review, DEC-20261210-show-subagents-and-background]
---

# DEC-20261210-context-size-breakdown：コンテキストの量を入力欄の右下に出す・依頼ごとの増え方と重い出力の印・Codex の量

## Context and Problem Statement

ユーザーのメモ（memo.md、2026-12-10）：「各チャットでどれぐらいコンテキストを使ったかが右下かどこかに表示されるようにしたい」。提案（入力欄の右下の円・内訳・依頼ごとの増え方・推移・サイドメニューのバー・サブエージェントの量）に対して「全てお願いします」。

これまで：今の量は status line の `context_window.current_usage`（Claude Code）から測り、ペインの下の状態の行に `ctx 182.3k · 18%` と小さく出していた（DEC-20261205-context-estimate-and-measure/DEC-20261205-context-gauge-warning）。チャットの入力欄の近くにはなく、どの依頼で増えたかも分からなかった。Codex は status line がないため量を出していなかった。

確認した環境：
- Claude Code 2.1.341 の会話ログの応答の行には `message.usage`（`input_tokens`・`cache_creation_input_tokens`・`cache_read_input_tokens`）がある。1つの応答は内容ごとに複数の行に分かれ、どの行にも同じ `message.id` と usage が付く。CLI が作った応答（API を呼んでいない）は 0。圧縮の行（`compact_boundary`）には `compactMetadata.preTokens`。
- Codex の会話ログ（rollout）の `event_msg` の `token_count` に `info.last_token_usage.input_tokens`（キャッシュ分を含む）と `info.model_context_window`。

## Considered Options

- 応答ごとの実測を会話ログから記録し、入力欄の右下・依頼ごとの増え方・重い出力の印に出す（採用）
- 依頼ごとの増え方を、ツールの出力・発言の文字数の合計で見積もる
- ペインの下の ctx を入力欄の右下へ移す

## Decision Outcome

採用：「応答ごとの実測を会話ログから記録し、入力欄の右下・依頼ごとの増え方・重い出力の印・サイドメニューに出す」。理由：今の量はペインの下に小さく出るだけで、どの依頼で増えたかも分からず、Codex は量を出していなかったため。

**応答ごとの量**（`adapters/transcript.rs`）：応答を作ったときの入力の量（input＋cache_creation＋cache_read）を、応答の ID ごとに1回記録する（`ctx_points`。最大2000点）。その応答の最初の項目に `ctx` を付ける。圧縮の境目は圧縮前の量で記録し、境目の行に `compact` を付ける。Codex は `token_count` の `last_token_usage.input_tokens` を同じように記録し、窓の大きさ（`ctxWindow`）も持つ。`conversation_read` は点を160個に間引いて返す（圧縮の境目と最初・最後は残す）。

**入力欄の右下**（`CtxMeter`）：円の目盛りと割合（なければ量）。色は ctx と同じ目安（70%・目安の量で注意、90%で警告。DEC-20261205-context-gauge-warning）。押すと内訳：今の量／窓・割合、推移の折れ線（圧縮の境目に点線、目安の量に線）、起動時・起動時に読む指示の見積もり（DEC-20261205-context-estimate-and-measure）・最大・圧縮の回数・自動で圧縮する量（起動の引数の `--autocompact`。なければ「CLIの既定」）・目安、サブエージェントの量（それぞれ別のコンテキスト。上の量には足さない）、「読まれたファイル・重い出力」（ペインの詳細。DEC-20261205-context-review）・「新しいセッションで続ける」（DEC-20261205-continue-in-new-session）。終わったセッションでは、入力欄の代わりに右下に同じものを出す。
- 量は status line の値（Claude Code）を優先し、なければ会話ログの最後の量と窓（Codex）から作る。
- ペインの下の ctx（端末表示でも見える）は残す。

**依頼ごとの増え方**：ユーザーの発言の右に `+12.3k`。前の依頼の最後に測った量から、この依頼の最後に測った量までの差（最初の依頼は、最初に測った量から）。圧縮があったら圧縮の後から数え直す。測れない・増えていない依頼には出さない。5k 以上は注意、20k 以上は警告の色。

**重い出力の印**：ツールの結果の全文（表示用に省略する前）から概算トークン（DEC-20261205-context-estimate-and-measure と同じ数え方）を出し、5k 以上なら `≈8.2k` をカードに出す。そのまま会話に入った量の目安。

**サイドメニュー**：動いているセッションの行の下に、今の量の細いバー（色は目安と同じ）。

### Confirmation

- unit（Rust）：`transcript::tests::claude_context_points_per_response`（同じ応答で1回・0は数えない・圧縮の境目）、`codex_token_count_gives_context`、`context_estimate::tests::thin_indices_keeps_edges_and_marks`、ツールの結果の量（`claude_agent_and_background_calls`）。
- unit（TypeScript）：`agentsView.test.ts`（依頼ごとの増え方・圧縮の後・`--autocompact` の読み取り・折れ線）、`gauge.test.ts`（Codex の量・円の割合）。
- デモ（run-demo-3）の会話に応答ごとの量を足した。

## Pros and Cons of the Options

### 依頼ごとの増え方を、ツールの出力・発言の文字数の合計で見積もる

- 悪い点：応答ごとの実測があるので、見積もりより実測の差を使う（出力のツール結果はさらに重い出力の印で示す）。

### ペインの下の ctx を入力欄の右下へ移す

- 悪い点：端末表示のときに見えなくなる。

## More Information

- 変更する判断：[DEC-20261205-context-estimate-and-measure](DEC-20261205-context-estimate-and-measure.md)・[DEC-20261205-context-gauge-warning](DEC-20261205-context-gauge-warning.md) の一部（ペインの下の ctx に加えて、入力欄の右下と内訳を出す）
- 関連：DEC-20261205-auto-compact-threshold（自動で圧縮する量）、DEC-20261205-continue-in-new-session（新しいセッションで続ける）、DEC-20261205-context-review（文脈の振り返り）、DEC-20261210-show-subagents-and-background

### Unverified Points and Constraints

- GUI での表示（円・内訳・折れ線・サイドメニューのバー）は、この作業では確かめていない（型検査・単体テストまで）。
- 依頼ごとの増え方は、次の応答を作るまで、最後の応答の出力の分が入らない（実測は応答を作るときの入力の量のため）。
- Claude Code の「CLIの既定」の自動で圧縮する量の値は分からない（CLI が外に出していない）。
- 会話ログの大きな初回の読み込みで古い部分を省いたときは、省いた部分の点はない。
- 重い出力の量は文字数からの概算で、画像は数えない。
