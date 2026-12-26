---
status: accepted
date: 2026-11-29
amends: [DEC-20261127-yoke-cli-control-socket, DEC-20261128-assistant-and-proposals]
amended-by: [DEC-20261129-confirm-agent-rule-changes]
---

# DEC-20261129-memory-proposals：メモリ＝作業から分かった「覚えておくこと」。アシスタントが案を出し、人が承認して残す

## Context and Problem Statement

メモリとルールは、種類の名前が違うだけでエージェントへの渡り方は同じだった。実データはルール4件、メモリ0件。ユーザーは「メモリに役割を持たせる」を選び、渡し方は「承認時に渡す先を選ぶ」、きっかけは「ボタンを押したとき」とした。

## Decision Outcome

採用：「メモリは作業から分かった覚えておくことにし、アシスタントが変更案（`memory`）を出し、人が承認して残す」。理由：メモリとルールは種類の名前が違うだけでエージェントへの渡り方が同じで、ユーザーが「メモリに役割を持たせる」を選んだため。

- **変更案の種類 `memory`**（スキーマ v8。`proposals` の CHECK を変えるため表を作り直す）：プロジェクト、題名、本文（4000文字まで）、元になった runId、理由。`yoke-cli propose memory`。
- **承認**：アシスタントのパネルのカードで、題名・本文を直し、持たせるエージェントを選んで「覚える」を押す。その作業をしたエージェントを最初から選んでおく。選ばなければ保存だけ。反映の口（`proposal_apply_memory`）は画面だけで、制御ソケットには出さない。汎用の `proposal_apply` では反映できない（案は確認待ちのまま）。
- **保存**：メモリ（プロジェクトの範囲・確認済み・出典は run）。選んだエージェントの知識に足し、次の起動から渡る。起動の上限（60,000文字）を超えるなら持たせず注意にする（メモリは残る）。
- **自動では渡さない**：DEC-20261128-agent-only-knowledge（選んだ知識だけを読み込む）を守る。
- **きっかけ**：セッションの⋯メニュー「覚えることを頼む」と、タスクのアーカイブの「覚えることをアシスタントに頼む」（既定はオフ）。アシスタントの入力欄に依頼文を入れるだけで、送信は人（DEC-20261129-ai-entry-and-library）。会話の中身は入れず、ID だけを渡す。
- **承認を飛ばさせない**：セッション（AI）からの `knowledge import` は、メモリなら拒否する。それまでは承認なしで保存できた。ルールの登録と、人の操作は変えていない。
- 既存の「yoke 操作」エージェントはひな形の更新を受けないので、依頼文だけで進められるよう手順を含めた。

### Consequences

- 良い点：セッション（AI）からの `knowledge import` で、メモリを承認なしに保存できなくなる（それまでは保存できた）。

### Confirmation

- Rust 全テスト（yoke-core 221件）・fmt・clippy、`tsc`、vitest 156件。追加：`memory_proposal_is_saved_only_after_human_choice`、`v7_proposals_survive_the_rebuild`、`memoryAsk`。
- 実機（検証用ビルド、AX の操作だけ、fixture CLI、隔離したデータ）：案のカード → 題名を直す → エージェントを選ぶ →「覚える」→ メモリとエージェントの知識に入る → そのエージェントの起動で指示文に入る（プロセスの引数で確認）。作業したエージェントが最初から選ばれる。アーカイブから依頼文が帯に入る。

## More Information

- 変更する判断：DEC-20261127-yoke-cli-control-socket（`knowledge import`）・DEC-20261128-assistant-and-proposals（変更案の種類）の一部

### Unverified Points and Constraints

- 実際の Claude Code のアシスタントが会話を読んで案を出すまで（モデルの呼び出しが必要）。⋯メニューの実機操作。
- スキーマ v8 へ上げた後は、v7 までのアプリ（以前のビルド）は同じデータを開けない。上げる前の DB は自動でバックアップされる。
- ルールの直接の登録は AI からもできるまま。
