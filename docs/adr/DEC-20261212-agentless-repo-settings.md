---
status: accepted
date: 2026-12-12
amends: [DEC-20261128-agent-only-knowledge]
---

# DEC-20261212-agentless-repo-settings：エージェントなしの起動は、既定でリポジトリの設定まで読み込む（Claude Code）

## Context and Problem Statement

ユーザーの依頼（2026-12-12）：yoke 経由と Cursor の Claude Code 拡張のコンテキストを比べた分析で、`cliContext=selected` のセッションは起動時の量が 33.0k、`all` のセッションは 43〜45k だった（約11k の差）。これを受けて「selected のほうを既定にして」と依頼された。

エージェントで起動したときは、すでに `selected` が既定だった（DEC-20261128-agent-only-knowledge）。`all` になっていたのは、エージェントを選ばずに起動したときだった。エージェントなしの起動を `selected` にすると、テーマの CLAUDE.md（「今やるのは TASK.md の1件だけ」）やリポジトリの CLAUDE.md（実装の規約）も読まなくなる。エージェントと違って、代わりに渡す知識もない。この点を示したうえで、ユーザーが `project` を既定にし、設定で変えられるようにする案を選んだ。

## Considered Options

- エージェントなしの起動の既定を `project` にし、設定で変えられるようにする（採用）
- `selected` を既定にする
- 設定を足さずに固定する

## Decision Outcome

採用：「エージェントなしの起動の既定を `project` にし、設定で変えられるようにする」。理由：`selected` にするとテーマやリポジトリの CLAUDE.md も読まなくなり、エージェントと違って代わりに渡す知識もないため。

**設定**：`agentlessCliContext`（`selected`・`project`・`all`。既定は `project`）を足した。知らない値は保存しない。読むときに未設定や不正な値があれば既定（`project`）を使う。画面は 設定 → 一般 →「文脈」の「エージェントなしで読み込む文脈」（`set.general.agentless-context`）。選択肢と説明は、エージェントの「読み込む文脈」と同じ部品（`context/cliContext.ts`）を使う。

**効く所**：
- エージェントなしの起動計画と起動（`session_plan_launch` / `session_launch`）。
- プロジェクトの「文脈」画面で「エージェントなし（設定の既定）」を選んだときの見積もり（`context_check`）。

Codex は絞れないので、`context_check` は `all` を返す。起動の引数は、DEC-20261128-agent-only-knowledge の `claude_context_args` と能力の確認（`--setting-sources`・`--strict-mcp-config` がヘルプにあるか）をそのまま使う。CLI が対応していなければ、これまでどおり `all` として扱う。

**変えないもの**：
- `default_profile_config` は、エージェントのファイルを取り込むときの土台でもある。こちらは `all` のまま残し、エージェントなしの起動の所だけで設定の値に替える。`context:` のないエージェントのファイルの取り込み結果は変わらない。
- 再開は、起動時の記録（snapshot）の値を使う。

**`project` で読まなくなるもの**：個人の `~/.claude/settings.json`（許可 allow・hooks・effort など）、個人とプラグインのスキル、MCP サーバー、auto memory。作業フォルダと親フォルダの CLAUDE.md・ルール、リポジトリの `.claude` の設定（`settings.json`・`settings.local.json` の許可を含む）とスキルは読む。ホームの `~/.claude/CLAUDE.md` も、親フォルダとして読まれる（DEC-20261205-context-estimate-and-measure）。

### Consequences

- 悪い点：`project` では、個人の `~/.claude/settings.json`（許可 allow・hooks・effort など）、個人とプラグインのスキル、MCP サーバー、auto memory を読まなくなる。

### Confirmation

- Rust（fixture）：
  - `agent_context_is_limited_to_selected_by_default`：エージェントなしの起動が、既定では `--setting-sources project,local --strict-mcp-config` と auto memory なしになる。設定で `selected`・`all` に変えると引数が変わる。知らない値は保存しない。
  - `context_is_estimated_before_launch_and_measured_after`：エージェントなしの見積もりが `project` になり、CLAUDE.md は起動時に読む扱いのまま。前回の実測も同じ文脈で引ける。
- Web（unit）：`cliContext.test.ts`（既定・知らない値・選択肢）。

## Pros and Cons of the Options

### `selected` を既定にする

- 悪い点：テーマやリポジトリの CLAUDE.md の指示が届かなくなる。

### 設定を足さずに固定する

- 悪い点：個人の許可や MCP が必要な人が戻せなくなる。

## More Information

- 変更する判断：DEC-20261128-agent-only-knowledge の一部（「エージェントなしの起動は `all`」）

### Unverified Points and Constraints

- 実物の Claude Code で、`project` の起動時の量が実際にどれだけ減るかは測っていない。分析の約11k は `selected` で測った値で、CLAUDE.md を読む分だけ `project` のほうが大きい。
- GUI での実機の確認（設定の選択・文脈の画面）はしていない。
- 個人の許可（allow）を読まなくなるので、エージェントなしのセッションで承認を求められる回数が増えることがある。必要なら、リポジトリの `.claude/settings.local.json` に書くか、設定を `all` に戻す。
- 設定を変えると、これまでの実測（`measured`）は文脈の値が違うため使われなくなる。
