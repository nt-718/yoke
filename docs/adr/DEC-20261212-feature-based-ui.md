---
status: accepted
date: 2026-12-12
---

# DEC-20261212-feature-based-ui：画面と自動化は、CLI の名前ではなく run の機能（features）で出し分ける

## Context and Problem Statement

公開前の Issue #11（設計書の点検メモ：06-session 6・04-task 2・11-automations 1・00-shared 1）。画面が `adapter === "claude_code"` で、再開・添付の種類・サブエージェントの候補・停止の確認を決めていた。自動化の「送信」も、Rust が `adapter != ClaudeCode` で止めていた。CLAUDE.md の「AgentAdapterごとの差分を閉じ込める」「capability を false/unknown に落とす」に合わない。そのため、ヘルプに `--resume` がない古い Claude Code でも「再開」が出ていた。

## Considered Options

- Rust の `run_features` で run ごとの機能を決め、画面と自動化はそれで出し分ける（採用）
- 画面に能力の記録をそのまま渡し、画面で判定する

## Decision Outcome

採用：「Rust の `run_features` で run ごとの機能を決め、画面と自動化はそれで出し分ける」。理由：CLI の名前で決めるのは CLAUDE.md の「AgentAdapterごとの差分を閉じ込める」「capability を false/unknown に落とす」に合わず、ヘルプに `--resume` がない古い Claude Code でも「再開」が出ていたため。

**機能を決める所を1つにする**：`domain/run_features.rs` › `run_features(adapter, 起動時の能力, 会話のIDがあるか)` が、run ごとに次を決める。
- `resume`：能力 `resume` が false でなく、会話の ID（native session ID）があるとき。
- `sendPrompt`：能力 `activityEvents` が false でないとき（応答の終わりを観測できる。DEC-20261127-automations）。
- `fileAttachments`・`subagentMentions`：ヘルプから分からない CLI の性質なので、CLI ごとの既定（今は Claude Code だけ true）。CLI ごとの差分は、この関数の中に閉じ込める。
- 能力の記録に該当のキーがない古い run は、CLI ごとの既定に戻る（Claude Code は true、Codex は false）。

**使う所**：
- `session_list` が各行に `features` を入れる（IPC 契約に追加）。生の能力の記録は一覧に出さない。
- 画面：セッションの終了の帯とタスクの「再開」、停止の確認（`stopNeedsConfirm`）、入力欄の添付の種類・@ の候補・入力欄のヒント。型は `sessions/runFeatures.ts`。
- Rust：自動化と yoke-cli の送信（`auto_send`・`prompt_block_reason`）、添付の拡張子と保存（`attachable_exts`・ファイルの添付）。`run_features_of(run_id)` で同じ関数を使う。
- 自動化の「頼むこと」の説明は「応答の終わりが分かるセッション（今は Claude Code）」にした。

**変えないもの**：CLI の名前の表示や、起動の引数の組み立て（エージェントの設定画面の Codex 向けの説明など）、`runView.ts` の既定の表示は、点検メモの範囲外なのでそのままにした。会話の再開の起動（`session_launch` の resume）が Codex を拒む判定も Rust に残る。

### Confirmation

- Rust（unit）：`run_features` の能力どおりの判定と、記録がないときの既定。
- Rust（fixture）：`run_features_follow_recorded_capabilities`：能力あり・会話の ID なし・古い Claude Code・Codex の run の `features`、生の記録が一覧に出ないこと、送信の可否（`prompt_block_reason`）が同じ値で決まること。
- Web（unit）：`confirm.test.ts`（`features.resume` で停止の確認を決める）。

## Pros and Cons of the Options

### 画面に能力の記録をそのまま渡し、画面で判定する

- 悪い点：判定が画面と Rust に分かれ、古い run の既定も両方に書くことになる。

## More Information

### Unverified Points and Constraints

- GUI での実機の確認（古い Claude Code での「再開」の非表示、Codex の入力欄）はしていない。
- `activityEvents` が false の Claude Code（`--settings` がない版）では、これまで送れていた自動化の「送信」が止まる（応答の終わりを観測できないので正しい動き）。
