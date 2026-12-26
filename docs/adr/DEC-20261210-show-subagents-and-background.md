---
status: accepted
date: 2026-12-10
amends: [DEC-20261126-chat-view, DEC-20261202-live-activity-in-overview]
amended-by: [DEC-20261212-background-work-wording]
related: [DEC-20261126-activity-history-per-request, DEC-20261128-chat-slash-commands, DEC-20261205-mention-subagents]
---

# DEC-20261210-show-subagents-and-background：チャットにサブエージェント・スキル・裏の作業を出す（カード・入れ子の会話・いま動いているもの）

## Context and Problem Statement

ユーザーのメモ（memo.md、2026-12-10）：「チャット画面にスキルの呼び出しや動いているエージェントがわかるようにしたい。サブエージェントなど」。提案（専用のカード・いま動いているものの帯・エージェントのツリー）に対して「全てお願いします」。

これまでの表示：
- Agent（Task）の呼出は、ほかのツールと同じ1行のカードで、説明と依頼文だけを出していた。
- サブエージェントの会話（`isSidechain` の行）は捨てていた。
- Skill の呼出は汎用のカード（入力の最初の文字列）だった。
- 裏で動かしたサブエージェント・コマンドは、「始めた」という結果が届いた時点で完了（✓）に見えていた。
- メインの応答が終わると「いまの動き」が消え、裏で動き続けているものが見えなかった。

確認した環境：Claude Code 2.1.341 の実際の会話ログ（読み取りだけ）。
- サブエージェントの会話は `projects/<cwd>/<session>/subagents/agent-<id>.jsonl`（行はすべて `isSidechain: true`）。属性は同じ場所の `agent-<id>.meta.json`（`agentType`・`toolUseId`・`description`・`model` など）。
- 前面の Agent の結果の行の `toolUseResult`：`status: "completed"`・`agentId`・`agentType`・`resolvedModel`・`totalDurationMs`・`totalTokens`・`totalToolUseCount`。結果は終わったときに書かれるので、動いている間は `agentId` がない。
- 裏の Agent（`run_in_background`）の結果：`isAsync: true`・`status: "async_launched"`・`agentId`。
- 裏のコマンド（Bash の `run_in_background`、または時間切れで裏へ回ったもの）の結果：`backgroundTaskId`。
- 裏の作業が終わると、`<task-notification>`（`task-id`・`tool-use-id`・`status`（completed／failed など）・`summary`）が `queue-operation` の行・`attachment`（queued_command）の行・依頼の行（`content` が文字列）に書かれる。同じ知らせは何度も出る。
- Skill の結果の `toolUseResult`：`{success, commandName}`。スラッシュでスキルを呼ぶと、`<command-name>` の行の直後に、`isMeta` の行で `Base directory for this skill:` から始まるスキルの本文が読み込まれる。

## Considered Options

- 会話ログの記録だけで状態を決め、チャットにカード・入れ子の会話・いま動いているものを出す（採用）
- `SubagentStart`／`SubagentStop` のフックで状態を決める
- 属性ファイル（`meta.json`）だけで対応する
- サブエージェントの会話をメインの会話に混ぜて出す

## Decision Outcome

採用：「会話ログの記録だけで状態を決め、チャットにサブエージェント・スキル・裏の作業のカード、入れ子の会話、いま動いているものを出す」。理由：Agent の呼出は1行のカードで、サブエージェントの会話は捨てられ、裏で動き続けているものが見えなかったため（ユーザーが提案を「全てお願いします」とした）。

**データ**（`adapters/transcript.rs`・`domain/subagent.rs`・`app/subagents.rs`）：状態は会話ログの記録だけで決める（端末の出力から推測しない）。会話はDBに保存しない（メインの会話ログと同じく、run 単位でメモリに持つ）。
- ツールの項目に `agent`（agentId・agentType・model・durationMs・totalTokens・toolUses）と `background`（taskId・status・summary・endedTs）を足す。
- `<task-notification>` は呼出の項目に付け、依頼の行に来たものは発言として出さない。同じ知らせでは版を進めない。
- 状態（`work_state`）：結果が失敗なら失敗（拒否なら停止）。結果がない間は、メインが動いていれば実行中、終わっていれば停止。裏の作業は終わりの知らせの状態で決める。知らせがない間は、メインが動いていれば実行中、終わっていれば**不明**（終わったかを記録から確かめられないため）。
- 呼出とサブエージェントの会話ログの対応（`link`）は、結果の `agentId` → 属性の `toolUseId`（前面で動いている間）→ 依頼文の先頭200文字の一致、の順。属性ファイルがない版でも、依頼文で対応できる。
- 入れ子（サブエージェントの中のサブエージェント）は、親の会話ログの中の呼出として扱い、親の直後に並べる（深さ8まで）。
- スラッシュの行（`<command-name>`）に `cmd`、その直後にスキルの本文が読み込まれたら `skill` を付ける。
- サブエージェントの会話ログは、メインの会話に Agent の呼出があるときだけ探す（1秒ごとにフォルダを見て、追記分だけ読む）。

**IPC**：`conversation_agents(runId)` → `{available, agents, background}`。`conversation_agent_read(runId, agentId, knownRev)` → サブエージェントの会話（`conversation_read` と同じ形）。`session_now` の各 run に、動いている `agents`・`background` を足す。

**チャット**：
- **サブエージェントのカード**：状態・種類・裏かどうか・モデル・ツールの回数・サブエージェントのコンテキストの量・所要時間（動いている間は経過秒）。動いている間は、そのサブエージェントがいましていることを1行で出す。開くと依頼・結果、「サブエージェントの会話を見る」で中の会話を一段下げて出す（チャットと同じ描き方。入れ子のカードも同じ）。
- **スキルのカード**：「スキル」の印・名前・プラグイン名・引数。名前を押すと、スキル画面の検索に入れて開く。スラッシュで呼んだ行も、スキルなら同じ印（スキルでなければ「コマンド」）。
- **裏のコマンド**：カードに「裏で実行中／完了／失敗／停止」の印。
- **いま動いているもの**（入力欄の上）：これまでの「作業中」の行を広げ、メインの今していることの下に、動いているサブエージェント（入れ子は字下げ）と裏の作業を1行ずつ出す。押すと会話のその呼出へ移って開く。応答が終わっても裏で動いているものがあれば「応答は終わりました。裏で N 件動いています」と出し、応答の終わりと作業の終わりを分ける（CLAUDE.md の原則）。
- **サイドメニュー**：動いているサブエージェント・裏の作業があれば「サブN」「裏N」の印。
- **活動履歴**（ペインの「⋯」）：先頭に、サブエージェントの呼出のツリーと裏の作業の一覧（状態・種類・モデル・ツールの回数・量・所要時間）。

### Consequences

- 悪い点：裏の作業は、終わりの知らせがない間にメインが終わっていれば「不明」になる（終わったかを記録から確かめられないため）。

### Confirmation

- unit（Rust）：`transcript::tests::claude_agent_and_background_calls`（前面・裏の Agent、結果の記録、終わりの知らせの重複）、`sidechain_log_is_read_for_subagents`、`claude_context_points_per_response`（スラッシュの行とスキルの判定）、`domain::subagent::tests`（状態・対応の順）、`app::subagents::tests::views_link_nested_agents_and_background_work`（入れ子の並び・裏のコマンドの失敗・メインの終了後の状態）、デモの会話の読み込み（`demo_conversations_parse`）。
- unit（TypeScript）：`agentsView.test.ts`（状態の表示・スキル名・動いているものの数）。
- 実際の会話ログ：Claude Code 2.1.341 の会話ログで、`toolUseResult`・`<task-notification>`・属性ファイル・スキルの本文の行の形を確かめた（読み取りだけ）。
- デモ（run-demo-3）に、スキルの呼出とサブエージェント（会話つき）を足した。

## Pros and Cons of the Options

### `SubagentStart`／`SubagentStop` のフックで状態を決める

- 悪い点：セッションごとの設定（hooks）を増やすことになり、裏の作業（Bash）の終わりは分からない。会話ログには CLI 自身が読む記録（結果と終わりの知らせ）があり、チャットの表示（DEC-20261126-chat-view）・いまの動き（DEC-20261202-live-activity-in-overview）も会話ログから作っている。

### 属性ファイル（`meta.json`）だけで対応する

- 悪い点：公式の形式ではなく、ない版もありうる。

### サブエージェントの会話をメインの会話に混ぜて出す

- 悪い点：並行して動くと順序が入り交じって読めない。

## More Information

- 変更する判断：[DEC-20261126-chat-view](DEC-20261126-chat-view.md) の一部（会話ログのサブエージェントの行を、別の会話として読む）、[DEC-20261202-live-activity-in-overview](DEC-20261202-live-activity-in-overview.md) の一部（いまの動きにサブエージェント・裏の作業を足す）
- 関連：DEC-20261126-activity-history-per-request（活動履歴）、DEC-20261128-chat-slash-commands（スラッシュコマンド）、DEC-20261205-mention-subagents（`@` のサブエージェントの候補）

### Unverified Points and Constraints

- GUI での実際の操作（カードの開閉・入れ子の会話・帯から呼出へ移る・スキル画面を開く）は、この作業では確かめていない（型検査・単体テストまで）。
- 終わったサブエージェントに SendMessage で続きを頼んだとき、もう一度動いていることは出せない（終わりの知らせの後は完了のまま）。
- 会話ログの大きな初回の読み込みで古い部分を省いたとき（DEC-20261126-chat-view）、省いた部分にある呼出のサブエージェントは一覧に出ない。
- Codex はサブエージェントの記録を読まない（出さない）。
- 会話ログ・属性ファイルは CLI の内部形式で、版によって変わりうる。読めない値は null にして表示を続ける。
