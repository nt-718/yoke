---
status: accepted
date: 2026-12-02
amended-by: [DEC-20261202-plan-approval-in-chat, DEC-20261202-confirm-mode-switch, DEC-20261212-model-picker-when-switchable, DEC-20261223-hide-unknown-input-values]
related: [DEC-20261128-chat-slash-commands, DEC-20261128-default-model, DEC-20261130-chat-approvals-questions]
---

# DEC-20261202-switch-model-and-mode：チャットの入力欄の下で、モデルと権限モードを切り替える

## Context and Problem Statement

依頼：「端末上ではできる設定のうち、チャット側でもできるべきものを追加したい。例えばモデルやモードの切り替え、コンテキストの付与など」。今回は、モデルと権限モードを、**専用の選択UI**で、**Claude Code のみ**（TASK.md の Current focus。コンテキスト付与と Codex は対象外）。

確認したこと（インストール済み claude 2.1.334、公式資料、実機の会話ログ）：
- モデル：実行中は `/model <別名>`。現在のモデルは statusline の `model.display_name`（`runs.model_label`）で分かる（既存）。
- 権限モード：実行中に切り替える手段は **Shift+Tab の循環だけ**（`default → acceptEdits → plan →（有効なら）bypassPermissions → auto → default`）。`auto` は対応モデル・プランのときだけ、`bypassPermissions` は起動時に有効化したときだけ循環に入る。モード変更を知らせる hook はない。
- 現在の権限モードの取得元：hook の共通フィールド `permission_mode` は**全イベントにはなく、最初のやり取りまで取れない**（初回の実機確認で「モード不明」になった）。statusline の JSON には含まれない。一方、**会話ログ（トランスクリプト）には `{"type":"permission-mode","permissionMode":"plan"}` の行が、起動・再開時とモードを変えるたびに書かれる**（実機の複数セッションで確認。公式資料には記載がなく、実測）。yoke は会話ログを既に読んでいる。実機の既定は `auto` のことがある（この環境）。

## Considered Options

- 入力欄の下の選択で、モデルは `/model <別名>` を送り、権限モードは Shift+Tab を1回ずつ送って会話ログで着地を確かめる（採用）
- Shift+Tab を1回ずつ送るボタン
- hook の値だけを使い、必要な回数を計算して一度に送る（初版）

## Decision Outcome

採用：「入力欄の下の選択で、モデルは `/model <別名>` を送り、権限モードは Shift+Tab を1回ずつ送って会話ログで着地を確かめる」。理由：実行中に権限モードを切り替える手段は Shift+Tab の循環だけで、hook の `permission_mode` は最初のやり取りまで取れないが、会話ログにはモードを変えるたびに `permission-mode` 行が書かれるため。

**モデル**：入力欄の下の選択（`fable`・`opus`・`sonnet`）で、`/model <別名>` を既存の `session_send_prompt` で送る。任意の文字列は送らない（別名だけ）。反映は既存の表示（`modelLabel`）で確かめる。

**権限モード**（`app/session_mode.rs`、`domain/permission_mode.rs`）：
- **現在値は会話ログの最後の `permission-mode` 行**（`adapters/transcript.rs` の `Conversation.permission_mode`）。なければ hook の `permission_mode`、それもなければ起動引数の `--permission-mode` を、表示にだけ使う。切り替えは会話ログで確認できたときだけ。
- 切り替え先は `default`・`acceptEdits`・`plan`・`auto`（`bypassPermissions` は目的にしない）。**Shift+Tab を1回ずつ送り、そのたびに会話ログで着地を確かめ、目的のモードに着くまで繰り返す**（最大5回、1回ごとに最大2.5秒待つ）。循環に `auto` が入っているかを外から知る必要がない。着かなければ、理由を添えてエラーにする（`auto` が使えないセッションなど）。
- **次の場合は切り替えない**（端末で行う）：`--dangerously-skip-permissions`・`--allow-dangerously-skip-permissions`・`--permission-mode bypassPermissions` で起動した（循環の途中で bypass に着くため）／現在が `bypassPermissions`・`dontAsk`／現在のモードを会話ログで確認できない／承認待ち・入力待ち（Shift+Tab が回答に混ざらないよう、`ensure_not_waiting_for_answer`）。
- 応答中（working）は、モデル・モードとも画面で選べなくする（`/model` が次のメッセージとして積まれるのを避ける）。
- 画面は `session_mode_get` を3秒ごとと、entity `sessionMode`（id = runId）の通知で再取得する（端末で変えた場合にも追従）。
- 代替案：「Shift+Tab を1回ずつ送るボタン」は採用しない（ユーザーが選択式を選んだ）。初版は hook の値だけを使い、必要な回数を計算して一度に送る方式だったが、実機で「モード不明」のままになり、`auto` が循環に入る環境で着地を保証できないため、上の方式に改めた。

### Consequences

- 良い点：循環に `auto` が入っているかを外から知る必要がない。
- 悪い点：応答中はモデル・モードとも選べない。bypass で起動したセッションなどは切り替えない（端末で行う）。

### Confirmation

- Rust：`domain::permission_mode`（正規化・起動引数の判定・切り替えを拒否する条件。`auto` からは切り替えられる）4件、`adapters::transcript`（`permission-mode` 行の追跡。項目は増やさない）1件。clippy 警告なし。
- フロント：`switchModes.test.ts`（別名だけをコマンドにする、拒否理由）。型検査、`check:i18n`、vitest 全件。
- 実機の会話ログで、`permission-mode` 行の形式と、モード変更ごとに増えることを確認した（5セッション）。

## Pros and Cons of the Options

### Shift+Tab を1回ずつ送るボタン

- 採らなかった理由：ユーザーが選択式を選んだ。

### hook の値だけを使い、必要な回数を計算して一度に送る（初版）

- 悪い点：実機で「モード不明」のままになり、`auto` が循環に入る環境で着地を保証できない。

## More Information

- ステータスの補足：採用（承認後のモードの取得元を [DEC-20261202-plan-approval-in-chat](DEC-20261202-plan-approval-in-chat.md) で追加。着地の確かめ方を [DEC-20261202-confirm-mode-switch](DEC-20261202-confirm-mode-switch.md) で変更）
- 関連：DEC-20261128-chat-slash-commands（スラッシュコマンドの送り方）、DEC-20261128-default-model（モデルの既定）、DEC-20261130-chat-approvals-questions（承認の送信ガード）

### Unverified Points and Constraints

- 実際の Claude Code での Shift+Tab の送信と着地（1回押してから会話ログに書かれるまでの時間が 2.5秒以内か）。アプリ本体（Tauri）での表示。
  - 2026-12-02（DEC-20261202-plan-approval-in-chat の確認中）：Claude Code 2.1.332 では、Shift+Tab でモードは変わるが、会話ログに `permission-mode` 行は書かれなかった（PTYで6秒待っても。GUIでも同じ）。チャットからの切り替えは、1回押したあと「確認できませんでした」で止まる（モードは変わっている）。依頼の行の `permissionMode` も読むようにした（DEC-20261202-plan-approval-in-chat）ため、表示は次の依頼で正しくなる。着地は DEC-20261202-confirm-mode-switch で、CLIが知らせるモードの変化（OpenTelemetry のイベント）で確かめるようにした。
- 会話ログの `permission-mode` 行は公式資料に記載がなく、実測に基づく。形式が変わると「不明」になり、切り替えられなくなる（誤って切り替えることはない）。
- 会話ログの末尾だけ読む大きなログで、最後のモード変更が読み飛ばした範囲にあると「不明」になりうる。
- `auto` を目的に選んだとき、このセッションで使えない（循環に入っていない）場合は、1周してエラーになる（その間にモードは一巡して元に戻る）。
- モデルの選択肢は別名3つだけ（`MODEL_ALIASES`）。任意のモデルIDへの切り替えは端末で行う。
