---
status: accepted
date: 2026-12-18
amended-by: [DEC-20261223-hide-unknown-input-values]
related: [DEC-20261202-switch-model-and-mode, DEC-20261202-confirm-mode-switch, DEC-20261205-task-agent-model-mode, DEC-20261212-model-picker-when-switchable]
---

# DEC-20261218-reasoning-effort：推論の労力（effort）を、タスク・起動時・チャットで選べるようにする

## Context and Problem Statement

ユーザーのメモ「effort設定できるように」。タスクにはエージェント・モデル・権限モードを残して起動に使える（DEC-20261205-task-agent-model-mode）が、推論の労力（effort）は選べず、端末で `/effort` を打つしかなかった。

インストール済みの Claude Code 2.1.348 の `--help` で、起動の引数 `--effort <level>`（low・medium・high・xhigh・max）と、会話中の `/effort <level>` を確かめた。Codex CLI には同じ指定がない（`-c model_reasoning_effort` は設定の上書きで、yoke の起動の契約には入れない）。

## Considered Options

- タスクの起動設定に effort を足し、起動時は `--effort` で渡す。チャットからは `/effort` を送る（採用）
- エージェントの追加の引数に `--effort` を書いてもらう（今のまま）
- Codex でも設定の上書きで渡す

## Decision Outcome

採用：「タスクの起動設定に足す」。理由：モデル・権限モードと同じ場所で選べ、タスクごとに残る。CLI の正式な引数だけを使う。

**値**：`low`・`medium`・`high`・`xhigh`・`max`（大文字小文字は問わない）。ほかの値はタスクの更新で拒む。未指定は CLI の既定のまま。

**起動**：起動時の指定 > タスクの値。Claude Code なら引数に `--effort <level>` を足す。エージェントの追加の引数にすでに `--effort` があればそちらを使い、検出した CLI のヘルプに `--effort` がなければ渡さない（どちらも起動の確認に理由を出す）。Codex ではお知らせ（info）を出して渡さない。再開（起動時の snapshot）には当てない。起動の計画（`session_plan_launch`）は使う値を `effort` で返す。

**画面**：タスクの起動設定・起動の確認に「effort」の選択。チャットの入力欄の下（モデルの選択の隣、モデルを切り替えられるセッションだけ。DEC-20261212-model-picker-when-switchable）に effort の選択を置き、選ぶと `/effort <level>` を送る。CLI の今の値は読めないため、出すのはこの画面から送った値だけ（起動時の値・端末で変えた値は出さない）。

**yoke-cli**：`task update --effort <level>`（`""` で既定に戻す）・`session plan --effort <level>`（`session launch --yes` も同じ指定）。

### Consequences

- 良い点：タスクごとに effort を残し、起動とチャットの両方で変えられる。
- 悪い点：チャットの選択は CLI の今の値を表さない（送った値の表示）。Codex では選べない。

### Confirmation

- Rust：`domain::task_launch` の単体テスト（値の確かめ、`with_effort` の追加・追加の引数との重複・古い CLI）、結合テスト `task_launch_settings_apply_to_launches`（タスクの値と起動時の指定、Codex は渡さない）。fixture の fake-claude のヘルプに `--effort` を足した。
- vitest：taskLaunch・switchModes・automations のテスト。

## Pros and Cons of the Options

### エージェントの追加の引数に書いてもらう

- 悪い点：エージェント全体に効き、タスクごとに変えられない。チャットから変えられない。

### Codex でも設定の上書きで渡す

- 悪い点：設定キーは公式の起動引数でなく版で変わりうる。必要になったら capability として足す。

## More Information

### Unverified Points and Constraints

- 実際の Claude Code での `/effort` の着地（CLI が受け付けたか）は確かめていない（送るだけ。モデルの切替と同じく、CLI が知らせる値があれば後で合わせる）。
- 実通信での起動は確かめていない（fixture のみ）。
