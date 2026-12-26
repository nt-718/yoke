---
status: accepted
date: 2026-11-25
amended-by: [DEC-20261128-prune-weak-features]
---

# DEC-20261125-worktree：worktree

## Context and Problem Statement

AC-13

## Decision Outcome

採用：「worktreeの作成先をアプリ管理ディレクトリに限定し、削除は `--force` なしの `git worktree remove` で行う」。

作成先はアプリ管理ディレクトリ（`~/Library/Application Support/app.yoke.desktop/real/worktrees/…`）に限定。削除は `git worktree remove`（--forceなし）で、稼働中run・変更・未追跡があれば事前に止める。ブランチは削除しない
