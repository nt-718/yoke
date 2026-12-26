---
status: accepted
date: 2026-12-05
---

# DEC-20261205-unused-skill-notice：エージェントのスキルと「必要なときだけ」の知識の使われ方を出し、未使用を知らせる

## Context and Problem Statement

コンテキスト最適化の改善案 4b。スキルや「必要なときだけ」の知識（DEC-20261205-layered-knowledge）は名前と説明だけが毎回文脈に入る。持たせても呼ばれないものは、その分だけ無駄になる。スキルの呼び出しは DEC-20261126-skill-usage-state から hook（Skill ツール）で記録しているが、エージェントに持たせたスキルはセッション専用のプラグインから `yoke-agent:<名前>` の名前で呼ばれるため、本体のスキルに結び付いていなかった。

## Considered Options

- スキル・知識の使われ方を数えて出し、未使用は知らせるだけにする（採用）
- 未使用を自動で外す

## Decision Outcome

採用：「スキル・「必要なときだけ」の知識の使われ方を数えて出し、未使用は知らせるだけにする」。理由：持たせても呼ばれないものは、その分だけ文脈の無駄になるため。

**数え方**：エージェントの直近 20 回の起動（Claude Code）のうち、起動時の snapshot にそのスキル（`skillRevisions`）・知識（`knowledgeLayers` の必要なときだけ）を持っていた起動だけを数え、その起動での呼び出しの回数を出す（後から足したものを未使用にしない）。持っていた起動が 3 回以上で呼び出しが 0 回なら「未使用」。

**結び付け**：Skill ツールの記録で `yoke-agent:` を外した名前でスキルを探す（記録の名前はそのまま残す）。知識のスキルは DEC-20261205-layered-knowledge の名前（`skill_name`）で照らす。

**画面**：エージェントの編集の「スキル」「ルール・メモリ」の各行に「呼ばれた回数/持っていた起動」、未使用はオレンジの「未使用」（ホバーで外すと文脈が減ることを説明）。持っていた起動がなければ出さない。

**IPC・CLI**：`agent_usage(id)`。yoke-cli `agent usage <名前>`（読むだけ）。

### Confirmation

- 結合テスト `agent_usage_counts_skill_calls_per_launch_that_had_them`：3 回の起動のうち 1 回で `yoke-agent:` 付きの名前でスキルと知識が呼ばれる → 使ったスキルは 1/3、使わないスキルは「未使用」、知識は 1 回、呼び出しが本体のスキルに結び付く、yoke-cli の `agent usage`。
- 型検査・check:i18n。
- GUI：エージェントの編集のスキルと知識の行に「0 / 2」（持っていた起動 2 回）。

## Pros and Cons of the Options

### 未使用を自動で外す

- 悪い点：まれにしか使わないが大事なスキルを消しうる。

## More Information

### Unverified Points and Constraints

- Codex はスキルの呼び出しを観測できないため数えない（DEC-20261126-skill-usage-state と同じ）。
- 「常に渡す」の層（共通・プロジェクト）の知識は、エージェントの画面では数えない（エージェントで選んだ知識だけ）。
