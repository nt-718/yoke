---
status: accepted
date: 2026-12-12
amends: [DEC-20261127-less-screen-duplication]
amended-by: [DEC-20261213-oss-release-docs, DEC-20261226-hand-off]
---

# DEC-20261212-dashboard-waiting-consistency：ダッシュボードの「対応待ち」は、件数と一覧を同じ対象・同じ絞り込みで出す

## Context and Problem Statement

公開前の Issue #6（設計書 docs/components/02-dashboard.md 点検メモ 1）。件数カード（`kpis.attention`）は開いている承認・入力の要求だけを数え、プロジェクト・CLI で絞っていた。一覧（`dashboard_query` の `attention`）は `attention_list(false)` をそのまま使い、エラーなども含めて絞らずに出していた。そのため、プロジェクトで絞ると件数は0なのに一覧が出る、エラーだけのときは件数が0で押せないのに一覧はある、ということが起きていた。

## Considered Options

- 件数も一覧も、開いている承認・入力の要求をプロジェクト・CLI で絞って出す（採用）
- 件数にエラーも足す

## Decision Outcome

採用：「件数も一覧も、開いている承認・入力の要求をプロジェクト・CLI で絞って出す」。理由：アプリのほかの所が「対応待ち＝承認・入力」で数えているため。

ダッシュボードの「対応待ち」は、件数も一覧も **開いている承認・入力の要求** を、**プロジェクト・CLI で絞って** 出す。

- Rust に `attention_open_filtered(project, adapter)` を足し、`dashboard_query` の `attention`（一覧）とし、`kpis.attention` の値はその件数にした。同じ結果から作るので、ずれない。件数を切り詰めないよう LIMIT は付けない。
- 対象を承認・入力にそろえたのは、アプリのほかの所（サイドバー・状態行の件数、タスクの `open_attention`、IPC 契約の `attention_list` の説明、件数カードの取得元「承認/入力要求」）が「対応待ち＝承認・入力」で数えているため。
- `attention_list`（IPC）は変えない。セッションのペインのエラー表示や ⌘J（次の対応待ち）は、これまでどおりエラーも使う。

### Consequences

- 良い点：件数と一覧を同じ結果から作るので、ずれない。

### Confirmation

- Rust（fixture）：`dashboard_attention_count_matches_list`：2つのプロジェクト（Claude Code・Codex）に承認・入力・エラー・消した承認を置き、絞り込みなし・プロジェクト・CLI・両方で、一覧の中身と件数が一致し、エラーと消したものが入らないこと。エラーは `attention_list` には残ること。

## Pros and Cons of the Options

### 件数にエラーも足す

- 悪い点：サイドバー・状態行の件数（承認・入力だけ）とダッシュボードの件数が、絞り込みなしでも違う値になる。

## More Information

- 変更する判断：DEC-20261127-less-screen-duplication の一部（ダッシュボードの対応待ちの一覧にエラーも出す）

### Unverified Points and Constraints

- GUI での実機の確認（絞り込みを変えたときのカードと一覧）はしていない。
- エラーはダッシュボードの一覧に出なくなった。エラーに気づく入口は、セッションのペインと ⌘J になる。
