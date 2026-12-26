---
status: accepted
date: 2026-11-25
---

# DEC-20261125-status-line：status line

## Context and Problem Statement

docs/05の既存status line保護

## Decision Outcome

採用：「既存のstatusLineがあれば、bridgeが同じstdinを渡して表示を保つ」。理由：既存のstatus lineを保護するため（docs/05）。

既存のstatusLineがある場合は、bridgeが同じstdinを `/bin/sh -c "$YOKE_STATUSLINE_COMMAND"` に渡して表示を保つ（コマンド文字列は補間しない）。「連携しない」も選べる
