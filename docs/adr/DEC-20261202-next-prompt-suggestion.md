---
status: accepted
date: 2026-12-02
amended-by: [DEC-20261212-suggestion-long-replies]
---

# DEC-20261202-next-prompt-suggestion：チャットの入力欄に「次の指示の候補」を出す

## Context and Problem Statement

依頼：「Claude Code を使うと、次の指示のサジェストが出る。あの機能をこのアプリに追加できますか？」（memo.md の「claudeのサジェストを真似たい」と同じ）。

確認した公式資料（Claude Code の prompt suggestions）：候補は応答後に、同じモデルへの短い別リクエストで作られる。外部アプリが機械的に受け取れるのは Agent SDK／`claude -p --prompt-suggestions --output-format stream-json` の `prompt_suggestion` だけで、hooks・statusline・トランスクリプトに候補が出る記載は見つからなかった（トランスクリプトは未確認）。yoke は対話CLIをPTYで動かすため、その経路は使えない。PTY出力の正規表現で拾うのは実装原則（CLAUDE.md）に反する。

## Considered Options

- 応答終了を契機に、yoke が `claude -p` で候補を別途作る（採用）
- 固定の定型候補
- Claude Code 自身の候補を拾う

## Decision Outcome

採用：「応答終了を契機に、yoke が `claude -p` で候補を別途作る」。理由：Claude Code 自身の候補を外部アプリが受け取れるのは Agent SDK／`claude -p` の経路だけで、対話CLIをPTYで動かす yoke では使えないため。

**候補は yoke が別途作る。** 応答終了（hooksの `Stop`。`ingest_hook_request`）を契機に、会話ログの末尾（ユーザー／アシスタントの発言、最大6件・1件1200文字まで）を `claude -p`（`--tools ""`・`--strict-mcp-config`・`--no-session-persistence`、yokeの空の作業フォルダ）の標準入力へ渡し、次にユーザーが入力しそうな1文を得る（`adapters/suggest.rs`、`app/suggest.rs`）。DEC-20261129-ai-entry-and-library で削除した `ai_print` と同じ起動の作法を使うが、構造化出力は使わず本文だけを読む。
- **表示**：Claude Code のチャット（`ChatView`）の入力欄が空で、添付も承認・入力待ちもないときだけ、placeholder に薄く出す。**Tab で入力欄へ入れるだけ**で、送信は人が行う（DEC-20261129-ai-entry-and-library と同じ）。入力欄に何か書いたら出さない。新しい指示を送ると候補は捨て、生成中のものも捨てる。
- **通知**：Tauri event `domain:changed` の entity `suggestions`（id = runId）。画面は `prompt_suggestion_get` で再取得する（既存の流儀）。
- **設定**：`promptSuggestEnabled`（**既定オフ**）、`promptSuggestModel`（既定 `haiku`、空はCLIの既定）。1回の候補ごとに短いモデル呼び出しが発生し、利用枠・料金を消費するため、黙って有効にしない。
- **捨てる出力**：空・複数行の先頭だけ採用・120文字超・制御文字を含む・`/` で始まる（スラッシュコマンドは実行を誘導するため）。最後の発言がユーザーのときは作らない。
- **メモリのみ**。DB・ファイルには残さない。デモモードでは作らない。Codex には出さない（hooks の `Stop` があるのは Claude Code だけ）。
- 代替案：「固定の定型候補」は文脈に沿わないので採用しない。「Claude Code 自身の候補を拾う」は取得手段が確認できず採用しない（実機で hooks・トランスクリプトに出ると分かれば置き換える）。

### Consequences

- 悪い点：1回の候補ごとに短いモデル呼び出しが発生し、利用枠・料金を消費する（そのため既定オフ）。Codex には出さない。

### Confirmation

- Rust：`adapters::suggest` の単体テスト4件（argv にツールなし・モデル名の検証、プロンプトの末尾切り出しと切り詰め、出力の整形、CLI の JSON の解析）。clippy 警告なし。
- フロント：`suggest.test.ts`（見せる条件・Tab で採用する条件）、型検査、`check:i18n`、vitest 全件。
- `yoke-core` の全テスト：変更前から失敗している4件（`fixture_claude_session_end_to_end`、`interrupted_sessions_are_listed_after_quit_or_crash_and_resumed_together`、`review_proposal_reuses_the_place_and_is_edited_by_human`、`proposals_from_run_are_applied_or_rejected_on_screen_only`）を除いて成功。この4件は変更前のHEADでも同じに失敗する（この環境に依存）。

## Pros and Cons of the Options

### 固定の定型候補

- 悪い点：文脈に沿わない。

### Claude Code 自身の候補を拾う

- 悪い点：取得手段が確認できない（実機で hooks・トランスクリプトに出ると分かれば置き換える）。PTY出力の正規表現で拾うのは実装原則（CLAUDE.md）に反する。

## More Information

### Unverified Points and Constraints

- 実際の Claude Code（認証済み）で候補が出て、Tab で入る一連の動作（モデルの呼び出しが必要）。アプリ本体（Tauri）での表示。
- hooks の `Stop` の時点で会話ログの書き込みが終わっていない場合に備えて、生成の前に 0.8 秒待つ。それでも最新の発言を読めないことがありうる（その場合は前の発言から作る）。
- 端末表示（xterm）では Claude Code 自身の候補がそのまま出る。この機能はチャット表示のためのもの。
- `claude -p` はユーザーの会話の一部をモデルへ送る。設定のヒントに明記した。
