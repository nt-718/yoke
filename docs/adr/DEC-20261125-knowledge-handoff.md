---
status: accepted
date: 2026-11-25
amended-by: [DEC-20261127-agent-role-instructions]
---

# DEC-20261125-knowledge-handoff：知識の受け渡し

## Context and Problem Statement

Codexに起動時注入の公式手段を確認できなかった

## Decision Outcome

採用：「Claudeには `--append-system-prompt` で知識を渡し、CodexはAGENTS.mdへのmanaged block反映だけにする」。理由：Codexに起動時注入の公式手段を確認できなかったため。

Claudeはプロファイルで選んだ知識を `--append-system-prompt` でそのセッションだけに渡す（配置済み扱い、読込確認ではない）。CodexはAGENTS.mdへのmanaged block反映のみ

### Consequences

- 悪い点：Claudeへの受け渡しは配置済み扱いで、読込確認ではない。

## More Information

- ステータスの補足：採用（一部を [DEC-20261127-agent-role-instructions](DEC-20261127-agent-role-instructions.md) で変更）
