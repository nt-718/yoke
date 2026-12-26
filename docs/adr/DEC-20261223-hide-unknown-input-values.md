---
status: accepted
date: 2026-12-23
amends: [DEC-20261202-switch-model-and-mode, DEC-20261218-reasoning-effort]
related: [DEC-20261212-model-picker-when-switchable, DEC-20261212-merge-status-into-input]
---

# DEC-20261223-hide-unknown-input-values：入力欄の下に、まだ分からない値を仮の文字で出さない

## Context and Problem Statement

最新の Claude Desktop と UX を比べ、ユーザーが「2~5の対応をして下さい。」と頼んだうちの1件（ほかは DEC-20261223-reopen-closed-tabs・DEC-20261223-group-sidebar-sessions・DEC-20261223-diff-line-comments）。

チャットの入力欄の下には、モデル・effort・権限モードの選択が並ぶ（DEC-20261202-switch-model-and-mode・DEC-20261218-reasoning-effort）。値がまだ分からないとき、「モデル不明」「effort」「モード不明」と出していた。「モデル不明」「モード不明」は押せず、役に立たない文字だけが残る。「effort」は、起動時に `--effort` を指定していても項目名のままで、今の設定が分からなかった。

## Considered Options

- モデル・モードは分かるまで出さず、effort は「送った値 → 起動時の指定 → 既定」を出す（採用）
- 3つとも、分かるまで出さない
- 「不明」のまま、押せない理由を書き足す

## Decision Outcome

採用：「モデル・モードは分かるまで出さず、effort は『送った値 → 起動時の指定 → 既定』を出す」。理由：分からないモデル・モードはもともと切り替えられないので、隠しても失う操作がない。effort は値が分からなくても `/effort` を送れるので、選択は残す必要がある。

- **モデル**：名前が分かるまで出さない。
- **権限モード**：`session_mode_get` の `mode` が null の間は出さない。分かっているが切り替えられないモード（bypassPermissions など）は、これまでどおり値を見せて押せなくする。
- **effort**：この画面で送った値、なければ起動の引数の `--effort`、どちらもなければ「effort 既定」。`session_mode_get` に `effort` を足し、記録してある起動の引数（`argv_public_json`）から読む。
- **幅**：選択の幅は、いちばん長い選択肢ではなく、いまの値に合わせる（`field-sizing: content`）。幅 440px 以下では▾を隠し、その分も値に使う。

### Consequences

- 良い点：並ぶのは実際の値だけになる。起動時に指定した effort が見える。
- 悪い点：会話ログを読めるまでの間に選択が1〜2個増えるので、並びが少し動く。
- 悪い点：「既定」が実際にどの値かは出せない（CLI が知らせない）。

### Confirmation

- cargo test：`launched_effort_reads_both_forms`（`--effort x`・`--effort=x`・値なし・使えない値）、`plan_approval_mode_is_shown_until_the_log_records_a_mode`（指定がなければ null）。
- vitest：`switchModes.test.ts`（effort の優先順、モードを出す条件）。
- 画面（ヘッドレス Chrome、IPC は差し替え）：モード不明では「Opus・effort 既定」だけ、分かると「effort high・計画（plan）」、bypassPermissions は値だけ出ること。

## More Information

### Unverified Points and Constraints

- 端末で `/effort` を打って変えた値は、これまでどおり分からない。
- 実アプリ（WKWebView）では確かめていない。`field-sizing` が使えない WebKit では、いちばん長い選択肢の幅になる。
