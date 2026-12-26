---
status: accepted
date: 2026-12-18
amended-by: [DEC-20261223-message-action-bar]
related: [DEC-20261126-chat-view, DEC-20261215-copy-reply]
---

# DEC-20261218-chat-bookmarks：チャットの発言にブックマークを置き、チャットとタスクの画面から飛べるようにする（スキーマ v22）

## Context and Problem Statement

ユーザーのメモ「チャットにブックマークをおける」。長い会話で、後で見返したい発言（決めたこと・大事な説明）へ戻る手段がなく、スクロールで探すしかなかった。ユーザーは置き場として「会話の中＋タスクでも」を選んだ。

## Considered Options

- 発言の右上の操作に「ブックマーク」。チャットの上の印から一覧、タスクの画面にそのタスクの全会話のブックマーク（採用）
- 会話の中だけ（タスクの画面には出さない）

## Decision Outcome

採用：「会話の中＋タスクでも」（ユーザーの選択）。

**置く**：人の発言と AI の返答の右上の操作（DEC-20261215-copy-reply の「返答をコピー」と同じ列）に「ブックマーク」。もう一度押すと外す。印を付けた発言は左端に印を出す。ツールの札・思考には置かない。

**一覧**：チャットの右上の印から、その会話のブックマークを時刻の順に開く。押すとその発言へ飛ぶ（読み込んだ範囲の外なら、そう知らせる）。タスクの画面に「ブックマーク」の欄を足し、そのタスクの全セッション（終わったものも）のブックマークを並べる。押すとそのセッションを開いて発言へ飛ぶ。

**データ**（スキーマ v22 の `chat_bookmarks`）：セッション・発言の ID（transcript の項目の ID）・人か AI か・抜粋（空でない最初の行。見出し・引用の記号を省いて 120 文字まで）・発言の時刻・作った時刻。同じ発言は1つ（重複は無視）。セッションを消すと一緒に消える。本文の全文は持たない（抜粋は一覧の表示用）。発言の ID と役割は本体が transcript から引き直して確かめる（画面から渡された抜粋は使わない）。

**IPC と yoke-cli**：`bookmark_list`（run・セッション・タスクで絞る）・`bookmark_add(runId, itemId)`・`bookmark_remove(id)`。`session_tail` の項目に `id` を足す。yoke-cli は `bookmark list --task|--run`・`bookmark add --run --item`・`bookmark remove <id>`（DEC-20261128-cli-skill-management）。

### Consequences

- 良い点：大事な発言へ一覧から1回で戻れる。タスクの画面から終わったセッションの発言も開ける。
- 悪い点：transcript の項目の ID に頼るため、CLI が transcript を書き換えると飛べなくなることがある（一覧には抜粋が残る）。

### Confirmation

- Rust：`app::bookmarks` の単体テスト（抜粋）、結合テスト `chat_bookmarks_follow_the_session_and_task`（追加・重複・タスクで絞る・ツールの項目は拒む・外す）。スキーマの検査を v22 に更新。
- vitest：bookmarks（見出し・発言ごとの引き当て）。
- GUI（別 identifier のデバッグビルド・fixture の会話ログ）：返答の栞を押すと「ブックマークを外す」に変わり、左端に印、チャットの右上に「2」の一覧ボタンが出た。一覧に「自分／AI・抜粋・時刻」が並んだ。一覧のボタンが先頭の発言の操作を隠していたので、一覧があるときはチャットの上に帯を空けた。yoke-cli `bookmark add`（人の発言は追加、ツールの項目は VALIDATION）・`bookmark list`、`session tail --json` の `id`。タスク画面の「ブックマーク」カードに2件が並んだ。

## Pros and Cons of the Options

### 会話の中だけ

- 採らなかった理由：ユーザーがタスクの画面にも出す案を選んだ。

## More Information

### Unverified Points and Constraints

- 別ウィンドウ（DEC-20261218-tab-windows）にある会話へタスク画面から飛ぶときは、メインが `tab_window_open` の `focus` で run と発言をそのウィンドウへ渡す。この流れは画面で確かめていない（ウィンドウを前に出すと利用者のフォーカスを奪うため）。
- 読み込んだ範囲の外の発言へは飛べない（知らせるだけ）。
