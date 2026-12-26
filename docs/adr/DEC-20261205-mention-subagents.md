---
status: accepted
date: 2026-12-05
related: [DEC-20261128-chat-slash-commands]
---

# DEC-20261205-mention-subagents：チャットの入力欄の `@` でサブエージェントを指名する

## Context and Problem Statement

ユーザーのメモ「セッション内のチャットでエージェントを呼び出せるように」。2026-12-05 の回答：「@コマンドで呼べるだけでいい」（ファイルの補完・yoke のエージェントを別セッションで起動する案・アシスタントを呼ぶ案はやらない）、「文の途中・2行目以降でも有効に」、「Codex は対象にしない」。

確認したこと：
- 公式資料（code.claude.com/docs/en/sub-agents）：`@` の候補から選ぶか、`@agent-<name>` を手で書けば送信時に指名になる。プラグインは `@agent-<plugin>:<name>`。定義は `name` と `description` が必須。探す場所の優先は、管理設定 → `--agents` → プロジェクトの `.claude/agents/`（作業フォルダから Git のルートまで上へ。近いものが先）→ `~/.claude/agents/` → プラグインの `agents/`。
- 導入済みの Claude Code 2.1.335 の本体に `@agent-${agentType}`（`agent_mention`）がある。
- 実物の claude 2.1.335 を偽の Messages API（モデルを呼ばない）につないで PTY で起動し、チャットと同じ貼り付け（bracketed paste）＋ Enter で `@agent-probe-reviewer レビューして` を送った：依頼に「The user has expressed a desire to invoke the agent "probe-reviewer"」が足された。`この変更を\n@agent-probe-reviewer で見て`（2行目の途中）でも同じで、本文もそのまま届いた。同じ依頼のエージェント一覧で、組み込みが claude・claude-code-guide・Explore・general-purpose・Plan・statusline-setup の6つと分かった。

## Considered Options

- 入力欄の `@` の候補から選ぶと `@agent-<名前>` を入れ、サブエージェントを指名する（採用）
- ファイルの補完
- yoke のエージェントを別セッションで起動する
- アシスタントを呼ぶ
- CLI の候補と同じ `@"name (agent)"` の形を入れる

## Decision Outcome

採用：「入力欄の `@` の候補から選ぶと `@agent-<名前>` を入れ、サブエージェントを指名する」。理由：ユーザーの回答が「@コマンドで呼べるだけでいい」で、貼り付けた `@agent-<name>` が指名になることを実物で確かめたため。

**入力欄**（Claude Code のセッションだけ）：カーソルの直前が、行頭か空白の直後の `@…` のとき候補を出す（`a@b` では出さない）。`/` の候補と同じ見た目・操作（↑↓・Tab・クリックで入れる、Esc で閉じる）。選ぶと語を `@agent-<名前> ` に置き換える。**Enter は名前を入れるだけで送らない**（続けて頼むことを書けるように）。入力中の `agent-` は外して絞り込む。

**候補**（Rust、`session_subagents`）：プロジェクト（作業フォルダから Git のルートまでの `.claude/agents`。リポジトリの外なら作業フォルダだけ）→ 個人（`<CLAUDE_CONFIG_DIR>/agents`）→ 有効なプラグイン（`/` の候補と同じ `installed_plugins.json`・`enabledPlugins`。名前は `plugin:サブフォルダ:name`）→ 組み込み（2.1.335 の6つ。説明は言い換え）。下のフォルダも読む（深さ3まで）。同じ名前は先のものを残す。`name`・`description` のない定義、名前が `@agent-` で送れない文字（英数字・`-`・`_`・`.` 以外、先頭の `-`、`:`）のものは出さない。返すのは名前・説明・出どころだけ（本文は返さない）。使用中の版が 2.1.335 と違えば「組み込みはこの版で確認した一覧」と注記する。

**範囲外**：管理設定・`--agents` のサブエージェント、claude.ai から同期したプラグイン、Codex（空の一覧を返し、入力欄では候補を出さない）。yoke-cli には足さない（`/` の候補と同じく入力欄の補完。yoke-cli から送る文に `@agent-<名前>` を書けば同じく指名になる）。

### Confirmation

- Rust：`domain::slash_command`（必須項目・名前の文字・プラグインの名前空間・説明の1行化、重複は先を残す）、`app::slash::collects_subagents_by_priority_and_walks_up_to_the_repo_root`（近いフォルダが優先・下のフォルダ・個人が組み込みより優先・壊れた定義は出さない・プラグインの名前空間・リポジトリの外）。
- フロント：`mention.test.ts`（行頭・文の途中・2行目、メールアドレスを除く、`agent-` を外す、並び順、置き換え）。型検査、check:i18n、vitest 全件。
- 実物の claude（偽の API）：上の背景のとおり、貼り付けた `@agent-<name>` が指名になること。
- GUI（別の識別子のデバッグ版・デモのデータ）：入力欄に「この変更を @」でプロジェクト → 個人 → 組み込みの順に候補と版の注記が出ること、`@ex` で Explore に絞られること、候補を押すと「この変更を @agent-api-tester 」になり候補が閉じること。

## Pros and Cons of the Options

### CLI の候補と同じ `@"name (agent)"` の形を入れる

- 悪い点：手で書いた形ではないため、送信時の扱いを確かめられない。

## More Information

- 関連：DEC-20261128-chat-slash-commands（`/` のコマンドの候補）

### Unverified Points and Constraints

- yoke から実際の Claude Code へ送ってサブエージェントが動くところ（モデルを呼ぶため。貼り付けでの指名は偽の API で確認）。
- キーボード（↑↓・Tab・Enter・Esc）での操作は GUI で見ていない（`/` の候補と同じ処理を使う）。
- 組み込みのサブエージェントは版で変わりうる（確認した版と違うときは注記を出す）。
