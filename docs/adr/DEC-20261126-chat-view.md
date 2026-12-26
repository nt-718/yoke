---
status: accepted
date: 2026-11-26
amended-by: [DEC-20261130-chat-approvals-questions, DEC-20261210-show-subagents-and-background, DEC-20261212-merge-status-into-input]
---

# DEC-20261126-chat-view：会話表示（チャット）

## Context and Problem Statement

ユーザー要望：Claude Codeの画面がCLIそのままでMarkdownが読みにくい。Cursorやデスクトップ版Codexのように出力したい。

## Considered Options

- CLIはPTYで動かし、会話ログを読んで描画する（採用）
- 構造化モードでCLIを起動する

## Decision Outcome

採用：「CLIは今までどおりPTYで動かし、CLIが保存する会話ログを読んでチャット形式で描画する」。理由：Claude Codeの画面がCLIそのままでMarkdownが読みにくいため。

Claude Code・Codexのペインを、Cursor・Codexデスクトップのようなチャット形式で表示する（既定）。⌃`・ペイン上部の［チャット｜端末］で端末表示に切り替えられる（runごとにこの端末へ保存）。

**方式**：CLIは今までどおりPTYで動かし、CLIが保存する会話ログを読んで描画する（ユーザーの選択。構造化モードでのCLI起動はしない）。Claude Codeは `<CLAUDE_CONFIG_DIR>/projects/<cwd>/<session_id>.jsonl`（hooksの `transcript_path` と同じ）をCLIのセッションIDで特定し、まだIDがなければ作業フォルダと開始時刻から推定（画面に「推定」と出す）。Codexは `<CODEX_HOME>/sessions/YYYY/MM/DD/rollout-*.jsonl` を作業フォルダと開始時刻で推定し、終了後に圧縮された `.jsonl.zst` も読む（純Rustの ruzstd）。読み取りはRustのアダプタ（adapters/transcript.rs＝純粋な正規化、app/conversation.rs＝場所探しと追記分の読込）で行い、画面はCLI固有のログを直接読まない。会話ログはDBへ保存しない。大きなログ（16MB超）の初回は末尾から読み、古い部分は「省略」と出す。項目は最新400件・本文4万字・ツール入出力6千字・差分400行まで。

**表示**：ユーザーの入力、応答（MarkdownはHTMLを解釈しない既存の安全な表示）、思考（畳む）、ツール（1行に畳み、✓/✗/…/!、開くと入力・出力。Edit/Write/apply_patch は色付き差分で小さければ開いておく、TodoWriteはチェックリスト）、/コマンド・中断・圧縮は区切り行。知らない行は捨てる（ログの形式はCLIの内部形式で版により変わりうる）。

**入力**：下の入力欄からEnterで送信（⇧Enterで改行、IME変換中は送らない）。送信は貼り付け（制御文字を除く）＋Enter を端末へ送る `session_send_prompt`。承認・入力待ちは入力欄の上と該当ツールに出し、「端末で操作」で端末表示へ切り替える（yokeから承認のキーは送らない）。会話ログがまだない間（最初の入力前・フォルダの信頼の確認など）は端末を出し、ログができたらチャットになる。

**デモ**：デモモードでは、実際のログと同じ形式で書いた架空の会話（demo_conversations/）をパーサーに通して表示する

### Consequences

- 悪い点：会話ログの形式はCLIの内部形式で、版により変わりうる（知らない行は捨てる）。

### Confirmation

単体テスト（Claudeのテキスト・思考・ツール・結果と structuredPatch・メタ行/サブエージェント行の除外・/コマンド・中断・Codexのメッセージ/推論/shell/apply_patch/自動付与の入力の除外・UTF-8境界・追記途中の行）、実機の会話ログ（Claude 71MB：末尾から160項目を0.2秒、Codex .zst）の読込、IPCをモックしたヘッドレスChromeでの表示（単一・3分割）。実機のTauriでの入力送信（貼り付け＋Enter）は未確認。Codexは推定での特定のみ（rolloutに対応するPTYを確実に結び付ける公式の手段がないため）

## More Information

- ステータスの補足：採用（承認の操作は DEC-20261130-chat-approvals-questions で変更）
