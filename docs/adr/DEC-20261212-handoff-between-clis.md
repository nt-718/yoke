---
status: accepted
date: 2026-12-12
amends: [DEC-20261205-task-agent-model-mode, DEC-20261205-continue-in-new-session]
---

# DEC-20261212-handoff-between-clis：引き継ぎメモでClaude CodeとCodexを切り替える

## Context and Problem Statement

memo.md の「途中でcodexに切り替えられるように」の実装依頼。既存の「新しいセッションで続ける」は同じタスク・作業フォルダにメモを渡して起動できるが、CLIを元と同じものに固定していた。

## Decision Outcome

採用：「既存の引き継ぎダイアログに CLI の選択を加え、引き継ぎメモで Claude Code と Codex を切り替える」。理由：既存の「新しいセッションで続ける」は、CLI を元と同じものに固定していたため。

**入口**：ペインの「⋯」に「Codexで続ける」（Codexからは「Claude Codeで続ける」）。既存の引き継ぎダイアログにCLIの選択を加え、別CLIを選ぶと主ボタンを「切り替えて続ける」にする。「新しいセッションで続ける」やctxから開いた場合は元のCLIを初期値にする。

**引き継ぐもの**：同じタスク・セッション名・作業フォルダと、その中のファイル・未コミットの変更。会話はDEC-20261205-continue-in-new-sessionの編集可能な引き継ぎメモとして最初のメッセージにする。CLI自身の会話IDや内部の状態を変換する機能は作らない。必要な決定事項はメモへ書き足せる。

**起動設定**：同じCLIなら元のエージェントを保ち、別CLIならエージェントなしにする。`profileId: null` を明示して、タスクに保存された元のCLIのエージェントへ戻ることも防ぐ。タスクのモデル欄はClaude Code用のため、Codexの起動計画には適用せず、Codexのエージェント・設定・CLIの既定に従う。Claude用の権限モードもCodexへ渡さない。タスクに保存された設定自体は変えない。

**開始と停止**：メモを送れるという計画を確かめてから新しいCLIを起動し、起動できた後で元へ終了を送る（既定オン・切替可）。CLIの未検出・起動失敗・メモ非対応では元を止めない。起動中はダイアログの編集・閉じる操作を止める。

**CLI**：`yoke-cli session continue <runId> --cli codex`（逆方向は `--cli claude_code`）。省略時は元のCLI、`--yes` なしはメモと計画だけ。既存の `--message`・`--keep`・制御ソケットの権限を保つ。IPCは既存の `session_handoff_draft`・`session_plan_launch`・`session_launch`・`session_stop` を使う。

**テストの準備**：`test:rust` は `prepare:bridge` でビルドした補助バイナリをsidecarへ同期してからワークスペースをテストする。Tauriのビルド処理はsidecarを `target/debug` へ写すため、同期しないとビルド済みの新しいyoke-cliが古い同梱版に置き換わる。

### Confirmation

- `continuation.test.ts`：同じCLIなら元のエージェントを保つこと、別CLIなら明示的なnullで外すこと、タスク・worktree・名前と編集したメモを保つこと。
- Rust `handoff_switches_to_codex_without_carrying_claude_launch_settings`：実際のyoke-cli・偽CLI・PTY・worktreeを使用。CLI未検出時に元を止めない、計画だけでは起動しない、Codexのモデルを使いClaude用エージェント・モデル・権限モードを渡さない、引き継ぎ本文が届く、同じタスク・worktree・セッション名・未コミットの変更を保つ、起動後に元を止める、タスクの設定を変えないこと。
- 既存 `handoff_continues_in_a_new_session_in_the_same_folder` も継続して確認。
- Rustワークスペース全体407件成功・2件ignored、vitest全66ファイル451件成功。rustfmt・clippy（`-D warnings`）・日英の文言とコンポーネント設計書の検査も成功。Rustの実行では、不正なUnicodeを含む環境変数をプロセスの環境から除き、結合テスト用のローカル受信口・Unixソケットを利用した。
- GUI：実際のContinueDialogとfixture IPCをブラウザで使用。CLIの選択、メモの編集、成功時の起動→元の停止→ペイン差し替え通知、起動失敗時・メモ非対応時に元を止めず画面を保つこと、英語表示、同じCLIへの選び直し、元を残す選択を確認。
- `npm run build` でmacOSのリリースアプリ `target/release/bundle/macos/yoke.app` を作成。起動中のアプリは再起動していない。

## More Information

- 変更する判断：DEC-20261205-continue-in-new-session の同じCLIで続ける制約、DEC-20261205-task-agent-model-mode のタスクモデルの適用先

### Unverified Points and Constraints

- 認証済みの実CLI同士での引き継ぎ、配布版のTauriアプリ上での操作は未確認。
- メモの材料・上限、会話中のすべての決定事項を自動では引き継がないこと、元の停止は終了要求までであることはDEC-20261205-continue-in-new-sessionと同じ。
