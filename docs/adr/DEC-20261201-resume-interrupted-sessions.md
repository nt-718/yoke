---
status: accepted
date: 2026-12-01
---

# DEC-20261201-resume-interrupted-sessions：途切れたセッションをまとめて再開する

## Context and Problem Statement

⌘Q・クラッシュ・再ビルド・更新のあと、エージェントを1つずつ再開する必要がある。memo の常駐プロセス（終了しても止めない）は、hooks の受信口・復旧・PTY の境界まで作り直しになる。先に小さい代案を入れ、足りるかを見る。

## Considered Options

- 途切れた run に印を付け、帯からまとめて会話の続きを開く（採用）
- 常駐プロセス（memo の G。終了しても止めない）

## Decision Outcome

採用：「途切れた run に印を付け、帯からまとめて会話の続きを開く」。理由：⌘Q・クラッシュ・再ビルド・更新のあと、エージェントを1つずつ再開する必要があり、常駐プロセスより先に小さい代案を入れて足りるかを見るため。

**印**：終了のときに稼働していた run と、起動したときに稼働中のまま残っていた run に、`run_gauges` の `interrupted`（by: quit / lost）を付ける。スキーマは変えない。ユーザーが停止したもの、この版より前に途切れたものには付けない。

**一覧に出すもの**：印があり、そのセッションの最後の run であるもの。アーカイブしたタスク、登録解除したプロジェクト、アシスタントは含めない。Codex、会話のIDが不明、前のプロセスがまだ動いているものは、再開できない理由を付ける（同じ会話を2つのプロセスで開かない）。

**画面**：再開できるものがあるときだけ、どの画面でも上に1行の帯を出す（件数・名前・再開・消す）。再開すると、前の run を表示していたペインを新しい run に差し替える。選んでいるタブ・ペインは変えない。表示していなかったものはペインを開かない。

**再開**：会話の続き（`--resume`）を開くだけで、依頼は送らない。設定は前回と同じ。1つずつの再開と同じく、確認が要る点（連携の警告・権限の注意）があるものは起動せず、理由を知らせる。

**作業フォルダ**：そのセッションの前回の作業フォルダ（unit・worktree・基準フォルダ・リポジトリ）。Claude Code の会話は作業フォルダごとに保存されるため。なくなっていれば再開しない。yoke-cli の `session resume` も同じにした。ペインの「再開」の起動ダイアログも、前回の unit を選んだ状態で開く（以前は基準フォルダが選ばれていた）。

**yoke-cli**：`session interrupted`（read）、`session resume --interrupted`（act。セッションからは画面で確認）。「消す」は口を作らない（表示の片付け）。

**常駐プロセスとの関係**：実行中だった処理は戻らない。これで足りなければ、memo の G を改めて設計する。

### Consequences

- 悪い点：実行中だった処理は戻らない。

### Confirmation

- Rust：`interrupted_sessions_are_listed_after_quit_or_crash_and_resumed_together`（終了・クラッシュ、停止済み・IDなし・権限の注意・前のプロセスが残っている場合、worktree の引き継ぎ、二重に起動しない、消す、yoke-cli）。yoke-core・yoke-cli・yoke-bridge のテスト、clippy、fmt。
- vitest：帯とトーストの文言、ペインの差し替え。
- 実機（検証用の別identifierのデバッグビルド、fixture CLI）：プロセスを終了 → 再起動 → 帯 → 再開。同じセッション・同じ作業フォルダで動き、ペインが差し替わり、帯が消えた。

## Pros and Cons of the Options

### 常駐プロセス（memo の G。終了しても止めない）

- 悪い点：hooks の受信口・復旧・PTY の境界まで作り直しになる。

## More Information

- 変更する判断：`session_resume`（yoke-cli）の作業フォルダの決め方（タスクの最後の作業フォルダ → そのセッションの前回の作業フォルダ）

### Unverified Points and Constraints

- 実物の Claude Code での再開、実機での⌘Qからの再開（結合テストでは確認）、複数件の再開の見た目、「消す」ボタン。
- 起動ダイアログで以前の方式の worktree を選んだ状態にはしない（unit だけ）。
- Codex は再開できない（native session ID を取得できないため）。
