---
status: accepted
date: 2026-12-05
---

# DEC-20261205-reinject-first-request：圧縮の後に、最初の依頼をもう一度会話に入れる（Claude Code）

## Context and Problem Statement

コンテキスト最適化の改善案 3d。自動で圧縮する量（DEC-20261205-auto-compact-threshold）を小さくすると圧縮が増え、最初の依頼（何を頼まれたか）が要約に埋もれやすくなる。役割の指示・知識は `--append-system-prompt` でシステムの指示にあるため圧縮で消えないが、依頼は会話の最初のメッセージなので要約される。

**確認した CLI（Claude Code 2.1.335）**：フックの説明に「SessionStart … Exit code 0 - stdout shown to Claude」、matcher は startup・resume・clear・compact・fork。偽の API で `-p "hi"` → `-p "/compact" --resume` → `-p "next question" --resume` と動かし、SessionStart（compact）のフックの出力（印の文字列）が、圧縮の後の最初の依頼にだけ入ることを確かめた（圧縮前と圧縮の要約の依頼には入らない）。

## Considered Options

- 圧縮の後の SessionStart（compact）のフックで、最初の依頼をもう一度会話に入れる（採用）
- 最初から依頼を `--append-system-prompt` に入れる
- PostCompact で要約を見て、足りなければ足す

## Decision Outcome

採用：「圧縮の後の SessionStart（compact）のフックで、最初の依頼をもう一度会話に入れる」。理由：依頼は会話の最初のメッセージなので、圧縮が増えると要約に埋もれやすいため。

**渡す文**：起動時に `runtime/<runId>/after-compact.md`（0600）を作る。中身は見出し（「yoke：このセッションの最初の依頼（タスク「…」）」）と、最初のメッセージ（送らないときはタスクの依頼文）。4,000 文字まで。空ならファイルもフックも作らない。

**フック**：yoke の `--settings` の SessionStart に、matcher `compact` の項目を足す（`yoke-bridge recall '<ファイル>'`）。yoke-bridge の `recall` は、名前が `after-compact.md` で 64KB 以下のファイルだけを stdout へ出す（通信しない）。観測用の SessionStart（`yoke-bridge hook`）はそのまま。

**条件**：Claude Code で hooks の連携（承認待ち・応答終了）を使うときだけ。起動確認の詳細の「連携」に「圧縮の後に依頼を戻す」、連携の説明にも出す。設定は足さない（圧縮のときだけ数百トークン増える）。

### Consequences

- 悪い点：圧縮のときだけ数百トークン増える。

### Confirmation

- Rust：`initial_prompt::recall_text`（空は作らない・見出し・長さ）、`claude::plan_integration`（compact の matcher だけ・hooks を使わない設定では足さない）。
- 結合テスト `context_is_estimated_before_launch_and_measured_after`：起動計画の `recallAfterCompact`、fixture が SessionStart（compact）のフックを実行して `RECALL[# yoke…直して]` を出す。
- yoke-bridge：`after-compact.md` だけを出す・ほかの名前は何も出さない（手で実行）。
- 実物の Claude Code 2.1.335＋偽の API：背景のとおり。
- GUI：起動確認の詳細の連携に「圧縮の後に依頼を戻す」（hooks を使うエージェント）。

## Pros and Cons of the Options

### 最初から依頼を `--append-system-prompt` に入れる

- 悪い点：起動時から依頼が二重に入り、会話の途中で依頼が変わっても古いものが残り続ける。

### PostCompact で要約を見て、足りなければ足す

- 悪い点：判定が文の中身に依存する。

## More Information

### Unverified Points and Constraints

- 実際のモデルが戻した依頼をどう扱うか。
- Codex は対象外（フックがない）。
- 会話の途中で頼み直した内容は戻さない（最初の依頼だけ）。
