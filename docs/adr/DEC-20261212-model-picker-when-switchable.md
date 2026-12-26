---
status: accepted
date: 2026-12-12
amends: [DEC-20261202-switch-model-and-mode]
amended-by: [DEC-20261212-merge-status-into-input]
---

# DEC-20261212-model-picker-when-switchable：チャットのモデルの選択は、切り替えられるセッションだけに出す

## Context and Problem Statement

公開前の Issue #5（docs/components/06-session.md 点検メモ 1）：チャットの入力欄のモデルの選択（`pane.composer.model`）が、Codex のセッションでも出ていた。選択肢は `MODEL_ALIASES`（fable・opus・sonnet。Claude Code の別名）なので、Codex に `/model opus` を送れてしまう。`SessionControls` と `switchModes.ts` の見出しは「Claude Codeのみ」だが、権限モードの選択だけが `supported` で隠れていた。

## Considered Options

- `modelSwitch` を能力として返し、切り替えられるセッションだけにモデルの選択を出す（採用）
- Codex 向けの選択肢を出す

## Decision Outcome

採用：「`session_mode_get` の `modelSwitch` で、切り替えられるセッションだけにモデルの選択を出す」。理由：Codex のセッションでもモデルの選択が出ていて、Codex に `/model opus` を送れてしまったため。

**能力として返す**：`session_mode_get` に `modelSwitch`（`/model <Claude Code の別名>` で切り替えられるか）を足す。Claude Code は true、それ以外（Codex など）は false。画面は CLI の名前で分けず、この値で出し分ける（CLAUDE.md「AgentAdapterごとの差分を閉じ込める」）。

**画面**：`SessionControls` は `canSwitchModel(info)`（`switchModes.ts`）が true のときだけモデルの選択を出す。読み込み中・取得の失敗では出さない（権限モードの選択と同じ扱い。Claude Code のセッションでは開いた直後の一瞬だけ出ない）。Codex のセッションのモデル名は、これまでどおり状態行（`pane.status.cli`）で見られる。

### Consequences

- 悪い点：Claude Code のセッションでは、開いた直後の一瞬だけモデルの選択が出ない。

### Confirmation

- Rust（fixture）：`codex_sessions_report_no_model_switch`（Codex の run で `supported=false`・`modelSwitch=false`）、`plan_approval_mode_is_shown_until_the_log_records_a_mode` に Claude Code で `modelSwitch=true` の確認を足した。
- Web（unit）：`switchModes.test.ts` › `canSwitchModel`。

## Pros and Cons of the Options

### Codex 向けの選択肢を出す

- 悪い点：Codex の `/model` は対話の選択画面で、別名を引数に取る送り方が確かめられていない。必要になったら `modelSwitch` を CLI ごとの選択肢の一覧に広げる。

## More Information

- 変更する判断：DEC-20261202-switch-model-and-mode の一部（モデルの選択をいつも出していた点）

### Unverified Points and Constraints

- GUI での実機の確認（Codex のセッションで選択が消えること）はしていない。
