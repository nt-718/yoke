---
status: accepted
date: 2026-12-05
amends: [DEC-20261128-default-model]
amended-by: [DEC-20261212-handoff-between-clis, DEC-20261218-auto-mode-without-confirm]
related: [DEC-20261128-stress-free-usability, DEC-20261129-confirm-agent-rule-changes, DEC-20261202-switch-model-and-mode]
---

# DEC-20261205-task-agent-model-mode：タスクにエージェント・モデル・権限モードを残し、起動に使う（スキーマ v14）

## Context and Problem Statement

ユーザーのメモ「タスク作成時にモデルなどを初期設定できるように」（2026-12-05 に見直し、方針はお任せ。Codex は対象外）。

これまで：新しい作業の「開始」はプロジェクトの既定のエージェントで起動し、タスクごとにモデルを変えるには、起動ダイアログでエージェントを選ぶか、起動後に `/model` を送るしかなかった（起動ダイアログにもモデルの欄はない）。権限モード（計画から始める等）は起動時に選べなかった。

確認：導入済みの Claude Code 2.1.335 のヘルプに `--permission-mode <mode>` がある。

## Considered Options

- タスクにエージェント・モデル・権限モードを残し、起動に使う（前回の選択は覚えず、権限モードは CLI の引数で渡す）（採用）
- 前回の選択を覚えて次の新しい作業の既定にする
- 権限モードを `--settings` の `permissions.defaultMode` で渡す

## Decision Outcome

採用：「タスクにエージェント・モデル・権限モードを残し、起動に使う（前回の選択は覚えず、権限モードは CLI の引数で渡す）」。理由：タスクごとにモデルを変えるには起動ダイアログでエージェントを選ぶか起動後に `/model` を送るしかなく、権限モードは起動時に選べなかったため。

**タスクに残す**：`tasks.launch_json`（スキーマ v14）に `{profileId, model, permissionMode}`。空・null の項目は既定。そのタスクの起動では2回目以降も使う。会話の再開は今まで通り起動時の設定（snapshot）のまま。

**起動の計画**（`session_plan_launch`）：
- エージェント：要求に `profileId` のキーがなければタスクのもの（アーカイブ・削除されていれば使わない）。画面の起動ダイアログは、タスクのエージェントを初期値にする。
- モデル：起動時の指定 > **タスク** > エージェント > 設定の既定 > CLI の既定（`modelSource: "task"`）。
- 権限モード：起動時の指定 > タスク。Claude Code の `--permission-mode` をエージェントの追加の引数に入れる（もとの `--permission-mode` は置き換える）。エージェントの引数が確認を省く指定（`--dangerously-skip-permissions` など）なら入れずに注意を出す。Codex では使わない（情報の注意）。
- 選べるモード：default・acceptEdits・plan・auto（確認をすべて省く bypassPermissions は保存も指定もできない）。auto は DEC-20261129-confirm-agent-rule-changes の「権限を緩める」注意になり、新しい作業の「開始」でも起動内容の確認を挟む。

**画面**：
- 新しい作業：要約の行に「起動 エージェント · モデル · モード」（既定は「既定のモデル（sonnet）」のように中身も出す）。押すと詳細が開き、エージェント・モデル（既定・fable・opus・sonnet）・権限モードを選ぶ。作成時にタスクへ保存する。既定は毎回同じ（前回の選択は覚えない）。
- タスク詳細：タスクの欄に同じ3つ。「保存」で名前・依頼文と一緒に保存する。
- 起動ダイアログのプレビュー：モデルと権限モードの行。
- エージェントが Codex のときは、モデル・モードの欄を出さず、保存もしない。

**yoke-cli**（DEC-20261128-cli-skill-management）：`task update --agent --model --mode`（指定した項目だけ変える。`""` で既定。エージェントは名前でもよい）、`session plan|launch --model --mode`。

### Confirmation

- Rust：`domain::task_launch`（値の確認・既定の扱い・bypass を断る、JSON は既定を書かない、引数の置き換え）、結合テスト `task_launch_settings_apply_to_launches`（保存・一覧、タスクのエージェント・モデル・モードで起動の計画、起動時の指定が先、エージェントを外してもタスクのモデル、auto の注意、不正な値を断る、null で既定、yoke-cli の部分更新と `session plan --mode`）、スキーマ v14 の移行。`cargo test --workspace`、clippy、fmt。
- フロント：`taskLaunch.test.ts`（欄の値・保存する値・Codex・要約）。型検査、check:i18n、vitest 全件。
- fixture の CLI（`fake-claude.sh`・`fake-claude-loop.sh`）のヘルプに実物と同じ `--permission-mode` を足し、受け取ったモードを `PERMISSION_MODE[...]` と出すようにした。
- GUI（別の識別子のデバッグ版・仮のデータ）：新しい作業の要約に既定が出ること、opus・計画（plan）を選ぶと要約が変わること、「開始」で確認を挟まずに起動し、起動の引数に `--model opus` と `--permission-mode plan`、CLI に `PERMISSION_MODE[plan]` が届くこと、タスク詳細に選んだ値が残ること、起動ダイアログのプレビューにモデルと権限モードが出ること。

## Pros and Cons of the Options

### 前回の選択を覚えて次の新しい作業の既定にする

- 悪い点：何が使われるかが毎回変わり、予想しにくい（U3）。

### 権限モードを `--settings` の `permissions.defaultMode` で渡す

- 悪い点：yoke の一時設定（hooks）と混ざり、利用者の設定（`permissions.defaultMode`）を上書きしているように見えて紛らわしい。

## More Information

- 変更する判断：[DEC-20261128-default-model](DEC-20261128-default-model.md) のモデルの優先順（タスクのモデルを足す）
- 関連：DEC-20261128-stress-free-usability（新しい作業の1行の要約）、DEC-20261129-confirm-agent-rule-changes（権限を緩める引数の注意）、DEC-20261202-switch-model-and-mode（起動後のモデル・モードの切り替え）

### Unverified Points and Constraints

- 実物の Claude Code を `--permission-mode` 付きで起動したところ（ヘルプにあることだけ確認）。
- 起動後に端末やチャットでモードを変えても、タスクの設定は変わらない（次の起動はタスクの設定で始まる）。
- スキーマ v14 にしたデータは、これより前の yoke では開けない。
