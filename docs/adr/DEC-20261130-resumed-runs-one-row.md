---
status: accepted
date: 2026-11-30
---

# DEC-20261130-resumed-runs-one-row：ダッシュボードのセッション一覧で、再開したrunを1行にまとめる

## Context and Problem Statement

ユーザー報告：1つの会話を再開したら、ダッシュボードの「セッション」に同じタスクが2行出た。実データでは、同じ `session_id`（同じ native session ID）の下に、再開で作られた run が期間内に2つあった（44秒で終了した起動と、1時間10分の起動）。再開は既存セッションに新しい run を作る（データとしては正しい）。一方、`session_list` は run 単位の行を返し、ダッシュボードはそれをそのまま1行ずつ並べていた。サイドバーはタスクごとに最新 run へ絞っていたため1件に見え、表示が食い違っていた。

## Considered Options

- `dashboard_query` の `sessions` を `sessionId` ごとに1行へまとめる（採用）
- `session_list` 自体をセッション単位にする

## Decision Outcome

採用：「`dashboard_query` の `sessions` を `sessionId` ごとに1行へまとめる」。理由：1つの会話を再開するとダッシュボードの「セッション」に同じタスクが2行出て、タスクごとに最新 run へ絞るサイドバーと表示が食い違っていたため。

`dashboard_query` の `sessions` を、期間・CLI・モデルで絞った後に `sessionId` ごとに1行へまとめる（`usage.rs` の `group_runs_by_session`）。

- 状態・経過・更新・クリックで開く対象：最新の run（稼働中を優先し、次に開始が新しいもの）。
- トークン・推定費用：期間内に入った run の合計（`derive_sum`）。run ごとの usage は別プロセスの計測で、run 単位の差分を合計したものなので、足しても二重にならない。累積カウンタを加算するわけではない。
- 計測のない run が混じるときは `status: partial` にし、理由に「n回の起動の合計・計測できたのはm回分」を残す。どの run も計測がなければ、最新 run の usage（受信待ち・無効など）をそのまま出す。
- 承認待ち・対応待ちの件数は合算する。
- 行には `runCount`・`runIds` を付け、2回以上なら「経過」の下に「起動 n回」を出す。

`session_list` 自体は run 単位のままにする（ワークスペースのペイン、タスク詳細、エージェントの経歴は run を扱うため）。

### Confirmation

`cargo test -p yoke-core`（まとめ方の単体テスト3件を追加）、clippy、fmt、型検査（`npm run typecheck`）、`npm run test:web`。

## Pros and Cons of the Options

### `session_list` 自体をセッション単位にする

- 悪い点：ワークスペースのペイン、タスク詳細、エージェントの経歴は run を扱う。

## More Information

- 変更する判断：DSH-01 の表示単位を明確にする（run単位→セッション単位）

### Unverified Points and Constraints

アプリ本体での目視と、実データでの `dashboard_query` の結果は未確認。期間外の run（例：前日に起動した run）は合計に含めない。
