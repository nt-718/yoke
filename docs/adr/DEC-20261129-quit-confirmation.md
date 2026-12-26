---
status: accepted
date: 2026-11-29
amends: [DEC-20261125-shell-pane, DEC-20261127-editor-pane]
---

# DEC-20261129-quit-confirmation：終了の確認は、失うものがあるときだけ出す

## Context and Problem Statement

ユーザーの指摘「何も動かしていない認識ですが、閉じようとするとこのようになります」。AIのセッションは0件で、未保存のない nvim のペインが1つ開いていただけだった。ペインを閉じるときは未保存・実行中かを見ているのに、アプリの終了では生きているかだけを見ていた。文言は「セッションを停止して終了」「Claude Codeは後でresumeできる」で、エディタの話だと分からなかった。左下の「稼働」はシェル・エディタも数えるのに、その開閉では更新されず、確認の件数と合わなかった。

## Considered Options

- 失うもの（稼働中のAIのセッション、未保存のあるエディタ、コマンド実行中のシェル、画面の下書き）があるときだけ確認する（採用）
- 待機中のシェル・エディタも一覧に参考として出す

## Decision Outcome

採用：「失うもの（稼働中のAIのセッション、未保存のあるエディタ、コマンド実行中のシェル、画面の下書き）があるときだけ確認する」。理由：アプリの終了では生きているかだけを見ていて、AIのセッションが0件で未保存のない nvim のペインが1つだけでも確認が出ていたため。

**確認するもの**：稼働中のAIのセッション、未保存のあるエディタ、コマンド実行中のシェル、画面の下書き（DEC-20261126-keep-drafts-and-selection）。nvim の応答がない・vim である・前面のプロセスを調べられないなど、確かめられないものは含める。待機中のシェルと未保存のないエディタだけなら、確認せずに止めて終了する。シェル・エディタの判定はペインを閉じるときと同じものを使う。

**エディタの判定**：未保存に、保存を自前で扱うバッファ（acwrite）を加える。`:terminal` は、待機中のシェルだけなら数えず、それ以外のコマンドが動いていれば「端末で実行中のコマンド」とする。ペインを閉じるときの確認にも効く。

**文言**：一覧に理由（稼働中・未保存のファイル 2件・npm を実行中）を出し、見出し・説明・ボタンを内容に合わせる。resume の説明はセッションがあるときだけ。

**稼働の数**：`app_info.liveRuns` と左下の「稼働」はAIのセッションだけにする。

**処理**：nvim への問い合わせ（最大400ms/件）と停止で画面が固まらないよう、終了の判定は別スレッドで行い、重ねて要求されても1つだけ動かす。イベント `app:quit-requested` と `app_quit` の戻りは `liveRuns` から `blockers` に変わる。

### Consequences

- 良い点：エディタの判定（acwrite・`:terminal`）は、ペインを閉じるときの確認にも効く。
- 悪い点：イベント `app:quit-requested` と `app_quit` の戻りが `liveRuns` から `blockers` に変わる。

### Confirmation

- Rust：結合 `shell_pane_opens_in_registered_folder_and_confirms_before_closing_busy_shell`（待機中・実行中・終了時に止める）、`editor_pane_runs_user_editor_and_opens_files_in_running_nvim`（vim・未保存・acwrite・`:terminal` の待機中と実行中。実際の nvim）、`cli_session_plan_launch_send_wait_and_run_confirmation`（稼働中のセッション）。
- vitest：`src/app/quit.test.ts`（理由と文言）。
- 実機（検証用の別identifierのデバッグビルド、fixture CLI、macOS 15.4.1、AX操作）：未保存のない nvim だけ→確認なしで約0.5秒で終了し、nvim・ソケット・スワップファイルが残らない（3回）。セッションあり、未保存＋セッション、未保存だけの3通りの文言。左下の「稼働」がエディタで増えず、セッションの起動・停止で変わる。

## Pros and Cons of the Options

### 待機中のシェル・エディタも一覧に参考として出す

- 悪い点：押す必要のない確認が残る。

## More Information

- 変更する判断：DEC-20261125-shell-pane・DEC-20261127-editor-pane（終了確認に稼働中のシェル・エディタを含める点）の一部

### Unverified Points and Constraints

- 未確認：実際の⌘Qのキー操作（メニュー項目を押して確認）、実機でのシェルのコマンド実行中の表示、ログアウト・再起動時の動き。
- シェルのバックグラウンドジョブ（`npm run dev &`）は実行中と数えない（前面のコマンドだけを見る。ペインを閉じるときと同じ）。
- 判定から停止までの間に始めた作業は確認されない。
- デモ／実データの切替は、待機中のシェル・エディタでも今までどおり断る。
