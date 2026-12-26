---
status: accepted
date: 2026-11-25
---

# DEC-20261125-activity-state-mapping：活動状態の対応

## Context and Problem Statement

（記録なし）

## Decision Outcome

採用：「hooksのイベントを活動状態へ対応づける」。

SessionStart→unknown（セッション開始）、UserPromptSubmit→working、PreToolUse/PostToolUse→working、PermissionRequest→awaiting_approval（同じtool_name＋tool_input hashのPreToolUseの`tool_use_id`に紐付け）、PostToolUse(同じtool_use_id)で解決、Notification `permission_prompt` は同じrunでPermissionRequestを一度も受信していない場合だけ補完（weak）、`idle_prompt`は状態不明時のみ入力待ち、Stop→response_finished、StopFailure→エラー注意、SessionEnd→unknown、プロセス終了で未解決の注意はstale

### Confirmation

**実機で確認**：`--permission-mode manual` でBash実行を依頼→`tool:toolu_…` IDの承認待ち→承認→応答終了。2.1.248の既定permission modeではWriteは承認なしで実行された
