---
status: accepted
date: 2026-12-12
amends: [DEC-20261210-context-size-breakdown]
related: [DEC-20261205-context-estimate-and-measure, DEC-20261205-context-gauge-warning, DEC-20261205-context-review]
---

# DEC-20261212-context-trend-analysis：会話ログからコンテキストの推移を分析する（今の中身・応答ごとの内訳・依頼ごと・キャッシュ・繰り返し）

## Context and Problem Statement

ユーザーのメモ（memo.md、2026-12-12）：「タスクごとのコンテキスト推移の分析」。続けて「セッションごとが正しかった」。入力欄の右下の内訳（DEC-20261210-context-size-breakdown）を採点すると、次の点が足りなかった。

- 推移の折れ線に目盛りがなく、どの依頼・どの出力で増えたかが分からない。
- 目安（200k）が最大より上にあると、目安の線が出ない。
- 「読まれたファイル・重い出力」が押せるように見えない。
- 今の量の中身（何が大きいか）が、別の画面を開かないと分からない。
- 再開したセッションでも「起動時」と出る。スクリーンショットの「起動時＝最大＝今＝153.2k」は、3回目の再開で再開時に 153.2k だったため（値は正しく、見出しが誤り）。

**確かめた会話ログ**（Claude Code の版の内部形式。手元のログで項目名と件数だけを数えた）：

- 応答の行の `message.usage`：`input_tokens`・`cache_creation_input_tokens`（`cache_creation` に 1時間・5分の内訳）・`cache_read_input_tokens`・`output_tokens`。1つの応答は複数の行に分かれ、同じ `message.id` が付く。
- `attachment` の行：CLI が足す文（`edited_text_file` の `snippet`、`skill_listing` の `content`、`nested_memory`・`file`・`todo_reminder`・`hook_success` など）と、中身のない記録（`deferred_tools_record`・`prompt_snapshot` など）。
- 圧縮の境目 `compact_boundary` の `compactMetadata.preTokens`、圧縮の後の要約は `isCompactSummary`。サブエージェントの結果の `toolUseResult.totalTokens`。
- IDE 拡張の文（`<ide_opened_file>`・`<ide_selection>`・`<browser_instruction>`）は、依頼と同じ発言の中の別のテキストとして入る。
- Codex の rollout：`token_count` の `last_token_usage`（`input_tokens`・`cached_input_tokens`・`output_tokens`）。

## Considered Options

- 会話ログから応答ごとの量と入ったものを分析し、入力欄の右下の内訳と分析の画面に出す（採用）
- タスクごと（複数のセッションをまたぐ）の推移
- 応答ごとの点を DB に保存する
- 起動前に CLI の `/context` で正確な内訳を取る
- 内訳の「その他」を出さない（概算だけを足す）

## Decision Outcome

採用：「会話ログから応答ごとの量と入ったものを分析し、入力欄の右下の内訳と分析の画面に出す」。理由：推移の折れ線に目盛りがなく、どの依頼・どの出力で増えたか、今の量の中身が分からなかったため（ユーザーが「セッションごと」を選んだ）。

**分析は純粋関数**（`domain::context_analysis`）：会話ログの行から、応答ごとの量（実測）と、前の応答からその応答までに会話へ入ったもの（概算）を組にする。

- 入ったものの種類：ツールの結果（ツール・要約）、ツールへの入力（Write の中身・Edit の差分など）、発言、応答の文、CLI が足した文（attachment の `content`・`snippet`・`text`、isMeta の行、`<system-reminder>`、IDE の文、圧縮の要約）。量は DEC-20261205-context-estimate-and-measure と同じ文字数からの概算。考え（thinking）と画像は数えない。
- 応答：量・前からの増え方（圧縮の直後は出さない）・キャッシュ読込/作成/なし・出力（同じ応答の行の最大）・入ったもの上位3つ。
- 依頼：利用者の発言ごと。依頼の前の量（前の応答。なければ依頼の最初の応答）から最後の応答までの増え方（DEC-20261210-context-size-breakdown の「依頼ごとの増え方」と同じ数え方、圧縮があれば圧縮の後から）、応答・ツールの数、出力、時間、大きく入ったもの上位3つ。CLI の記録・中断・コマンドの出力・IDE の文は依頼にしない。スラッシュコマンドは `/名前 引数` を依頼とする。
- 今の中身：最後の圧縮の後の最初の応答の量を「最初から」、その後に入ったものを種類ごとに足し、実測の増え方との差を「その他」にする。概算が実測より多ければ、実測に合わせて縮める（合計は今の量と一致）。
- 繰り返し：同じファイルの Read・同じコマンドの Bash（Codex は shell のコマンド）を2回以上、結果の量があるもの。見出しは先頭の `cd <場所> &&` を省く。
- サブエージェント：使った量（CLI の報告）と、親に返した結果（概算）。
- 応答は新しい1000、依頼は新しい300まで返す（集計はすべてから）。

**IPC・CLI**：`context_analysis(runId)`（読むだけ。会話ログの全文を読む。64MB まで、.zst は展開。DB へ保存しない）。再開なら `runStartStep`（この起動の最初の応答）、再開でなければ `cliTokens`（最初の応答−起動前の見積もり＝CLI本体のシステムの指示・ツールの定義など）を足す。制御 API `session_context_analysis`、yoke-cli `session analyze <runId>`。`session context` の見出しも再開なら「再開時」にした。

**入力欄の右下の内訳**（`CtxMeter`）：

- 「今の中身（概算）」の帯と凡例（多い4つ）。
- 推移：縦の目盛り（きりのよい値）。目安が最大の 1.6 倍以内なら縦を目安まで広げて線を出す。ホバーした応答（なければ最後の応答）の時刻・量・増え方・依頼・入ったもの上位3つを下に出す。再開ではこの起動の始まりに縦線。
- 表：再開なら「再開時」と「会話の始まり」、再開でなければ「起動時に読む指示」。圧縮はフックの回数と会話ログの境目の多いほう（再開ではフックの値）。目安に「あと〜」。
- ボタン：「分析」（`pane.ctx-analysis` を開く）と「新しいセッションで続ける」。どちらも枠のあるボタンにした。
- 分析は開いたときと、応答が増えたときに読み直す（会話ログ全体を読むので、変更の通知では読み直さない）。

**分析の画面**（`pane.ctx-analysis`。ペインのモーダル）：「文脈」（DEC-20261205-context-review。status line・フックの値がなければ分析で補う）、今の中身、推移（大きいグラフ）、会話の始まり（指示ファイルなど＋CLI本体など）、キャッシュ、応答・出力、依頼ごとの表（新しい50件）、圧縮（前→後・空いた量）、繰り返し、サブエージェント、読まれた指示ファイル・大きかったツールの出力（DEC-20261205-context-review）。

### Confirmation

- unit（Rust）：`domain::context_analysis::tests`（応答・依頼・入ったもの、同じ応答の行、サブエージェントの行を数えない、スラッシュコマンド、キャッシュ、内訳の「その他」と縮め方、圧縮で数え直す、依頼の途中の圧縮、圧縮の要約は依頼でない、繰り返しとサブエージェント、CLI の文は依頼でない、IDE の文は依頼でない、`cd` を省く見出し、Codex の rollout、古い応答を省く）。
- 結合テスト：`handoff_continues_in_a_new_session_in_the_same_folder`（fixture の Claude Code の会話ログで `context_analysis`：応答の増え方 1,100 と Bash の結果 1,000、依頼の増え方、内訳の合計＝今の量、制御 API `session_context_analysis`）。
- 実物の会話ログ（手元の Claude Code の会話ログ 53MB。`#[ignore]` の `real_claude_log`）：141 応答・14 依頼・圧縮 1 回を 48ms（debug）で分析。IDE の文が依頼に数えられる・画像の Read が量 0 の繰り返しに出る・見出しが `cd …` で埋まる、の3点をここで見つけて直した。
- unit（TypeScript）：`analysis.test.ts`（縦の上限と目安の線、目盛り、圧縮で線を切る、ホバーの位置、帯、キャッシュの割合、増え方の色）。型検査・check:i18n・check:components。
- GUI（別 identifier のデバッグ版 `app.yoke.ctxacheck`・隔離したデータ・fixture の CLI・作り物の会話ログ 38 応答・4 依頼・圧縮 1 回。AX で押して画面を撮影）：入力欄の右下の円 → 内訳に今の中身の帯・目盛りつきの推移・最後の応答の内訳・「圧縮 1回」・「目安 200.0k・あと 160.6k」・「分析」。「分析」→ 文脈（起動時 24.3k・最大 119.5k・今 39.4k・圧縮 1回。status line なしでも分析で補う）・今の中身・推移・会話の始まり・キャッシュ 95%・依頼ごとの表（+18.1k・+24.0k は警告の色、圧縮のあった依頼に ↺）・圧縮 119.5k → 31.8k（87.7k 空いた）・繰り返し・サブエージェント。yoke-cli `session analyze` で同じ値。

## Pros and Cons of the Options

### タスクごと（複数のセッションをまたぐ）の推移

- 採らなかった理由：ユーザーが「セッションごと」を選んだ。

### 応答ごとの点を DB に保存する

- 悪い点：会話ログが読めれば毎回作れる。保存すると CLI の内部形式の変化に合わせた移行が要る。

### 起動前に CLI の `/context` で正確な内訳を取る

- 悪い点：DEC-20261205-context-estimate-and-measure と同じ理由（起動のたびに通信が要る）。

### 内訳の「その他」を出さない（概算だけを足す）

- 悪い点：実測の量と合わなくなる。

## More Information

- 変更する判断：[DEC-20261210-context-size-breakdown](DEC-20261210-context-size-breakdown.md) の一部（内訳の「読まれたファイル・重い出力」を「分析」に替え、推移のグラフに目盛りとホバーを足す）
- 関連：DEC-20261205-context-estimate-and-measure（見積もりと実測）、DEC-20261205-context-gauge-warning（目安）、DEC-20261205-context-review（振り返り）

### Unverified Points and Constraints

- グラフのホバー（マウスを動かす操作）は実アプリで確かめていない（利用者の操作を奪わないため、HID の入力を送っていない）。ホバーしていないときの表示（最後の応答）は確かめた。
- ライトの外観・日本語だけで撮った。ダーク・英語の表示は確かめていない。
- Codex の分析は unit だけ（実物の rollout では確かめていない）。
- 実物の Claude Code での再開したセッション（`runStartStep` の縦線・「会話の始まり」）は確かめていない（fixture と unit まで）。
- 入ったものの量は文字数からの概算。考え（thinking）・画像・CLI の内部の文は「その他」に入る。attachment のどれが実際に API へ送られるかは CLI の版で変わりうる。
- サブエージェントの会話ログ（別ファイル）の中の推移は分析しない（DEC-20261210-show-subagents-and-background の量だけ）。
- 会話ログを読むたびに全文を解析する（64MB まで）。とても長いセッションで内訳を開くと、少し待つことがある。
