---
status: accepted
date: 2026-12-13
---

# DEC-20261213-dashboard-filters：ダッシュボードの絞り込みの効く範囲・保持・0件の表示をそろえる

## Context and Problem Statement

公開前の Issue #12（設計書の点検メモ：02-dashboard 2〜5）。ページの上に期間・プロジェクト・CLI が並んでいて、ページ全体に効くように見えるのに、実際は次のようにばらばらだった。

- CLI はレビュー待ち（件数カード・一覧）に効かない。
- 期間はセッション表だけに効く。
- 重い会話は、どれも使わない（最近30日・8件で固定）。期間の「30日」と並ぶので取り違えやすい。
- 絞り込みはページを離れると戻る（docs/02 S01「フィルタは画面内で保持する」とのずれ）。
- セッション表の0件は、絞り込みで0件のときも「セッションなし」だけで、次の操作がない（docs/02「空・失敗状態」）。

## Considered Options

- プロジェクト・CLI はページ全体に効かせ、期間はセッションのカードへ移し、絞り込みはアプリを閉じるまで保つ（採用）
- 期間もページ全体に効かせる
- 絞り込みを設定に保存する

## Decision Outcome

採用：「プロジェクト・CLI はページ全体に効かせ、期間はセッションのカードへ移し、絞り込みはアプリを閉じるまで保つ」。理由：ページの上の絞り込みがページ全体に効くように見えるのに、効く範囲がばらばらで、ページを離れると戻り、0件のときに次の操作がなかったため。

**効く範囲**：
- プロジェクト・CLI はページの上に置き、ページ全体（件数カード・対応待ち・レビュー待ち・セッション表・重い会話）に効かせる。
  - レビュー待ちの CLI は「その CLI で起動したことのあるタスク」（`projects.rs` › `USED_ADAPTER`）。`task_list` の filter に `adapter` を足し、件数カード `kpis.reviewTasks` も同じ条件で数える。
  - 重い会話は `context_recent` の request に `projectId`・`adapter` を足して絞る。
- 期間は「いま」のもの（対応待ち・レビュー待ち・稼働中）には意味がないので、セッションのカードの見出しの右へ移す。
- 重い会話は期間を使わず、見出しの右に「最近30日」と書く（ホバー：期間の選択には合わせない）。

**保持**：docs/02 S01 の「画面内で保持」は、ページを離れて戻ってもアプリを閉じるまでは選んだまま、と決めた。`features/dashboard/filters.ts` › `useDashboardFilters`（zustand。保存しない）に期間・プロジェクト・CLI・並びを置く。ダッシュボードを2つのペインで開いたときは同じ絞り込みになる。

**0件の表示**（`sessionsEmptyKind`）：
- プロジェクト・CLI で絞っている → 「この絞り込みに合うセッションなし」＋「絞り込みを戻す」（プロジェクト・CLI を「すべて」に。期間は残す）。
- 絞っていなくて期間が「今日」「7日」 → 「今日のセッションなし」「この7日のセッションなし」＋「30日に広げる」。
- それ以外 → 「セッションなし」＋「新しい作業」（DEC-20261212-new-work-dialog の入口）。

### Confirmation

- Rust（fixture）：`task_archive_hides_task_and_relaunch_restores`（`task_list` の `adapter` と `kpis.reviewTasks` が CLI で絞られる）、`context_is_estimated_before_launch_and_measured_after`（`context_recent` がプロジェクト・CLI で絞られる）。
- Web（unit）：`dashboard/filters.test.ts`（0件の理由の判定、絞り込みが残ることと `clearScope`）。

## Pros and Cons of the Options

### 期間もページ全体に効かせる

- 悪い点：対応待ち・稼働中は「いま」の状態で、期間で絞ると見落としが出る。

### 絞り込みを設定に保存する

- 悪い点：起動のたびに絞った状態から始まると、件数が少なく見えて取り違えやすい。

## More Information

### Unverified Points and Constraints

- GUI での実機の確認はしていない。
- タスクに Claude Code と Codex の両方の起動があると、どちらの CLI で絞ってもレビュー待ちに出る。
