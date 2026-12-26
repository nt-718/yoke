---
status: accepted
date: 2026-12-02
amends: [DEC-20261130-chat-approvals-questions, DEC-20261202-switch-model-and-mode]
amended-by: [DEC-20261204-markdown-comments]
---

# DEC-20261202-plan-approval-in-chat：計画の承認にチャットから答える

## Context and Problem Statement

ユーザーの依頼：「計画の承認をチャットで答えられるようにしてください」。DEC-20261130-chat-approvals-questions では、計画の承認（ExitPlanMode）を「実機で確かめるまで端末で答える」として対象外にしていた（`claude_permission.rs` のコメント）。端末の選択肢では、承認と同時に次の権限モードも選ぶため、フックの答えで同じことができるかが分かっていなかった。

確認したこと（Claude Code 2.1.332。モデル呼び出しは使わず、ローカルの偽 Messages API で「計画ファイルを書く → ExitPlanMode を呼ぶ」を再現し、PermissionRequest hook に決めた答えを返すスクリプトを付けて、PTYで動かした）：
- 計画モードで ExitPlanMode を呼ぶと PermissionRequest hook が来る。`tool_input` は `{plan, planFilePath}`（モデルの入力は `{}` で、CLIが計画ファイルから入れる）。計画ファイルがないときは `{}` で、端末の画面も別の形（「Exit plan mode?」「Yes, and switch to default」「No」）になる。
- 端末の画面（計画ファイルあり）：「1. Yes, auto-accept edits」「2. Yes, manually approve edits」「3. Tell Claude what to change」（3 は shift+tab で「伝えて承認」もできる）。
- フックの答えごとの結果：
  - `allow` だけ：**使われない**。端末の画面が残り、端末で選ぶまで進まない（すぐ答えても、3秒後に答えても同じ）。
  - `allow` ＋ `updatedInput`（元の入力）：承認され、端末の画面も閉じる。モードは `default`。
  - さらに `updatedPermissions: [{type:"setMode", mode:"acceptEdits", destination:"session"}]` を付けると `acceptEdits`（`default` を渡せば `default`）。モデルへの結果は端末で承認したときと同じ（「User has approved your plan...」と承認した計画）。
  - `deny` ＋ `message`：伝言がモデルに届き（エラーの結果）、計画モードのまま続く。端末の「3」も、同じく拒否の結果に書いた文が付く形（「...To tell you how to proceed, the user said: ...」）。
  - `deny` ＋ `interrupt: true`：「Rejected Claude's plan」と出て止まり、入力を待つ（計画モードのまま）。端末のEscと同じ。
- EnterPlanMode は確認なしで計画モードに入る（PermissionRequest は来ない）。
- 承認でモードが変わっても、会話ログに `permission-mode` 行は書かれない（その後にツールを使っても書かれなかった）。新しいモードは、次の依頼の行（`type:"user"` の `permissionMode`）に初めて出る。ExitPlanMode の PostToolUse hook の `permission_mode` は新しいモードになっている。DEC-20261202-switch-model-and-mode のモード表示は `permission-mode` 行だけを見ていたため、承認したあとも「計画」のままだった（端末で承認しても同じ）。

## Considered Options

- 計画の承認を DEC-20261130-chat-approvals-questions のカードで答え、元の入力を `updatedInput` に入れて `setMode` を付けて返す（採用）
- 「承認」だけのボタン（`allow` だけ）
- 承認と同時に伝える（端末の shift+tab）
- 承認後のモードを、yoke が渡したモードで決める

## Decision Outcome

採用：「計画の承認を DEC-20261130-chat-approvals-questions のカードで答え、元の入力を `updatedInput` に入れて `setMode` を付けて返す」。理由：実機で、`allow` ＋ `updatedInput` なら承認されて端末の画面も閉じ、`setMode` で次のモードも端末と同じに選べると確かめたため。

**チャットで答える**：計画の承認を、DEC-20261130-chat-approvals-questions のカード（入力欄の上）で答える。
- 表示：計画の本文を整えて（Markdown。HTMLは解釈しない）出し、見出しに計画ファイルの名前（ツールチップに全体のパス）を出す。本文と計画ファイル以外の入力（権限の要求など）があれば、隠さずに並べる。「原文」で文字のまま見られる。整えると見えなくなる部分（HTMLのタグ・コメント、リンクの参照定義）があれば、最初から原文で出し、その旨を添える。
- 操作：［承認して編集を自動で許可］（acceptEdits）［承認して毎回確認］（default）［直してもらう…］［端末］。端末の1・2と同じ着地にする。bypass などほかのモードは端末で選ぶ（画面から送れるのは2つだけで、Core も2つ以外は受けない）。
- 直してもらう：書いたことを伝えて、計画を続けさせる（拒否＋伝言。止めない）。何も書かなければ止める（端末のEscと同じ）。
- 答えの形（`claude_permission::approve_plan`）：元の入力をそのまま `updatedInput` に入れ、`setMode` を付ける。
- 本文のないもの・長すぎるもの（10万文字超）・EnterPlanMode は、従来どおり端末で答える。
- DEC-20261130-chat-approvals-questions の決まりはそのまま：答えられるのは人の画面の操作だけ（制御ソケット・yoke-cli には口がない）、出てから0.6秒は押せない、キーでは承認しない、入力の全文はメモリだけ。

**承認後のモード表示**（DEC-20261202-switch-model-and-mode の変更）：
- 会話ログの依頼の行の `permissionMode` も現在値に使う（`permission-mode` 行と合わせて、ファイルの順で最後の値）。
- ExitPlanMode の PostToolUse hook の `permission_mode` を、そのときまでに会話ログでモードを読んだ行の数と一緒に覚える。会話ログにモードの行が増えるまでは、それを現在値にする（切り替えの起点にも使う）。チャット・端末のどちらで承認しても効く。メモリのみ。

### Consequences

- 良い点：承認後のモード表示は、チャット・端末のどちらで承認しても効く。
- 悪い点：bypass などほかのモード、本文のないもの・長すぎるもの・EnterPlanMode は、端末で答える。

### Confirmation

- Rust：`claude_permission` の単体テスト（計画の表示、権限の要求なども隠さない、見せかけの文字、答えの形、2つ以外のモードを受けない、見直しの伝言は止めない、本文なし・長すぎ・EnterPlanMode は端末）、`transcript` の依頼の行のモード。結合テスト（fixture CLI）`plan_is_approved_from_chat`（承認・見直し・止める、種類の違う答えを受けない）、`plan_approval_mode_is_shown_until_the_log_records_a_mode`。既存の承認のテスト。clippy。
- フロント：`approval.test.ts`（整えると見えなくなる部分の判定）。型検査、check:i18n、vitest。
- 実機のCLIの動き：上の「確認したこと」（偽API、Claude Code 2.1.332、PTY）。
- 実機（GUI。macOS 15.4、検証用の別identifierのデバッグビルド、一時のデータ。CLIは実物の Claude Code 2.1.332 を偽APIにつなぎ、計画モードで起動）：
  - カードに計画が整えて出て、「原文」で切り替わること。見出しに計画ファイルの名前が出ること。
  - ［承認して編集を自動で許可］で CLI が承認して続け（端末にも「Approved Claude's plan … Allowed by PermissionRequest hook」）、端末の画面が閉じ、カード・対応待ちが消え、入力欄の下のモードが「計画（plan）」から「編集を許可（acceptEdits）」に変わること。
  - ［直してもらう…］に書いて［伝えて計画を続ける］で、伝言がモデルに届き、計画モードのまま応答終了になること。何も書かずに［止める］で、入力待ち（チャットで拒否して停止）になり、モデルは呼ばれないこと。
  - 次の依頼を送ると、モードの表示が会話ログの依頼の行から正しくなること。

## Pros and Cons of the Options

### 「承認」だけのボタン（`allow` だけ）

- 悪い点：実機で使われない（端末の画面が残り、端末で選ぶまで進まない）。

### 承認と同時に伝える（端末の shift+tab）

- 悪い点：フックの答えで同じことができるかを確かめていない（端末で行う）。

### 承認後のモードを、yoke が渡したモードで決める

- 悪い点：端末で承認したときに効かない。

## More Information

- 変更する判断：[DEC-20261130-chat-approvals-questions](DEC-20261130-chat-approvals-questions.md) の一部（対象外にしていた計画の承認）、[DEC-20261202-switch-model-and-mode](DEC-20261202-switch-model-and-mode.md) の一部（現在の権限モードの取得元）

### Unverified Points and Constraints

- 実モデルでの計画（長い計画、表やコードを含む計画）の見え方。
- bypass を許可して起動したセッション、auto モードが使える環境での端末の選択肢（チャットは2つだけ）。
- 承認と同時に伝える操作、端末で計画を編集（ctrl+g）してから承認する操作は、チャットにない（端末で行う）。チャットで承認すると、カードに出した本文で承認する。
- 承認後のモード表示はメモリだけ。yoke を再起動すると、次の依頼までは会話ログの値（計画）に戻る。
- 確認の途中で見つけた DEC-20261202-switch-model-and-mode の問題：2.1.332 では、Shift+Tab でモードを変えても会話ログに `permission-mode` 行が書かれない（PTYで6秒待っても書かれず、GUIでも同じ）。そのため、チャットのモード切り替えは1回押したあと「切り替えを確認できませんでした」で止まる（CLIのモードは変わっている）。表示は次の依頼の行で正しくなる（この判断で追加した読み方）。切り替えの確かめ方は DEC-20261202-confirm-mode-switch で見直した（CLIが知らせるモードの変化で確かめる）。
