---
status: accepted
date: 2026-11-25
---

# DEC-20261125-estimated-cost：推定費用

## Context and Problem Statement

実機でOTel $0.503 と status line $0.478 が異なる値になることを確認。料金が未確認のため捏造しない

## Decision Outcome

採用：「OTelの推定費用を日別集計に使い、status lineの費用はrunごとのsnapshotとして別表示し合算しない」。理由：実機でOTelとstatus lineが異なる値になることを確認し、料金が未確認のため捏造しないため。

OTelの `claude_code.cost.usage` を「CLI報告の推定費用」として日別集計に使い、status lineの `cost.total_cost_usd` はrunごとのsnapshot（セッション累計）として別表示し合算しない。アプリ独自の料金表は構造のみ用意し、初期値は空（金額を計算しない）
