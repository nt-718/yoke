---
status: accepted
date: 2026-11-28
amended-by: [DEC-20261129-memory-proposals, DEC-20261129-prepare-diff-review]
---

# DEC-20261128-assistant-and-proposals：アシスタント（yoke を操作するAI）と変更案

## Context and Problem Statement

memo＋ユーザー指示「タスク作成して起動するまでを効率化・自動化・メモリ等の管理」「その方針で計画を書いて、1から実装して」。

## Considered Options

- 「yoke 操作」エージェントの Claude Code の run をパネルで開く（採用）
- 自前でモデルを呼ぶ
- run の PATH の末尾に同梱の yoke-cli のフォルダを足す（初版）

## Decision Outcome

採用：「アシスタントは自前でモデルを呼ばず、「yoke 操作」エージェントで起動する普通の Claude Code の run とし、アプリ全体の右端のパネルで開く」。理由：ユーザーの目的のうち、まずタスクを作って起動するまでを効率化するため（計画の段階1）。

memo「yoke上のスキルやルール、エージェントなどをメタ管理するエージェント。yoke上で右側にAI呼び出しパネルを作る？」。ユーザーの目的は ①タスクを作って起動するまでの効率化 ②自動化を組む ③メモリ・ルール・スキル・エージェントの管理。計画は `docs/16-assistant-plan.md`（段階1〜4）で、今回は段階1（①）。

**自前でモデルを呼ばない**：アシスタントは「yoke 操作」エージェントで起動する普通の Claude Code の run。

**パネル**：アプリ全体の右端（どの画面でも。ワークスペースの右パネルとは別）。ステータスラインの「アシスタント（確認待ちの件数）」・⇧⌘I・コマンドパレットで開閉し、幅は左端のドラッグ（ブラウザ保存）。開いただけでは起動しない（利用枠）。「起動」「前回の会話を再開」（Claude Code の resume）・停止・チャット／端末の切替。中身は既存の `ChatView`（会話ログがなければ端末）。同じrunがワークスペースで開かれていれば端末は出さない（xtermは1か所）。

**モデル**：既定／fable／opus／sonnet（2.1.332 の `--help` の例）／手入力。設定 `assistantModel` で、次の起動から使う。起動計画の request に `model`（エージェントの設定を上書き。""はCLIの既定）を足した。

**置き場所**：runはタスクに属するため、内部プロジェクト（`projects.kind='assistant'`、スキーマv7、作業フォルダ `<データ>/<mode>/assistant/` 0700、リポジトリではない）とタスクを持つ。プロジェクト一覧・タスク一覧・セッション一覧（対象の指定なし）・ダッシュボードの確認待ちタスク数には出さず、使用量・稼働数・対応待ちには出す（利用枠を使い、人の対応が要るため）。エージェントは設定 `assistantAgentId`、なければ同名の「yoke 操作」、なければひな形から作る。

**画面の文脈**：送信時に `[yokeの画面: タスク／タスク「…」(tsk_…)・プロジェクト「…」(prj_…)]` を本文の先頭へ1行添える（スラッシュコマンド・空には添えない）。入力欄の上に表示し、チェックで外せる。会話ログにもそのまま残る。

**変更案**：表 `proposals`。AIは `work_propose`・`launch_propose`（write、監査記録）で案を作るだけで、反映・却下・画面で編集はTauriのコマンドだけ（ソケットに口がない）。種類 work＝「新しい作業」（作業フォルダの計画→作成／同じブランチなら共有→タスク→起動）、launch＝既存タスクの起動。作成時にプレビュー（作業フォルダの計画・起動計画）を作り、反映時に作り直して、作成時になかった警告があれば反映せずプレビューを更新して確認し直してもらう。版（revision）で二重の反映を防ぐ。起動前に確かめる点があれば起動せず起動ダイアログへ（「作成して開始」と同じ）。起動したrunの親は提案元のrun。runごとに確認待ち10件、24時間で期限切れ。`proposal_wait` で結果（反映の taskId・unitId・runId、却下の理由）がAIへ返る。

**yoke-cli**：`issue sources/list/get`、`propose work/launch [--wait]`、`proposal list/get/wait`。

**PATH**：run の PATH の先頭に `<データ>/<mode>/runtime/bin/`（同梱の yoke-cli へのリンクだけ）。初版は同梱のフォルダを末尾に足したが、GUI確認で `~/.local/bin` の古い版（リリース版の「PATH に入れる」）が先に呼ばれ、`propose` がなかったため改めた。

**ひな形・スキル**：「yoke 操作」の役割の指示と yoke-cli スキルを、変更案・課題・画面の文脈を使う内容に改めた（既に作った「yoke 操作」は書き換えない）。

**制御ソケットを開けないとき**：パネルに注意を出す（GUI確認で、長いデータフォルダのパスがソケットのパスの上限を超えて開けなかった）

### Confirmation

Rust（yoke-core 217件PASS。追加：変更案の判定4件・作業フォルダ名1件、結合2件。`assistant_starts_in_hidden_project_with_model_and_cli_on_path`：内部プロジェクト・エージェントの自動作成と作り直し・`--model`・PATHの先頭のリンク・一覧に出ない・稼働中は作り直さない。`proposals_from_run_are_applied_or_rejected_on_screen_only`：実 yoke-cli で、不正な案・対象なし、runからの work の案→画面からの反映で作業フォルダ・タスク・run（親＝提案元、最初のメッセージ）、ソケットから反映できない、監査記録、`--mine`、版の競合と二重反映、launch の却下が wait に理由つきで返る、待機の時間切れ、画面で編集、10件の上限、期限切れ）、vitest 136件（追加6：文脈の1行・本文への添え方・モデル名・反映の文言・案の分け方）、clippy・fmt・tsc PASS。GUI実機（検証用ビルド＋一時HOME＋yoke-cliを呼ぶ偽CLI）：パネルの開閉（ボタン・⇧⌘I）、起動→端末→最初の入力でチャット表示、タスク画面での文脈の表示と送信（会話ログに1行が届く）、モデルの選択→前回の会話を再開（`--model opus --resume … --allowedTools Bash(yoke-cli:*)`）、runの中の yoke-cli から work の案→カード（リポジトリ・ブランチ・作業フォルダ・依頼文・利用枠）→「作成して開始」で作業フォルダ・タスク・run（親つき）→「セッションを開く」、launch の案を理由つきで却下、「画面で編集」で「新しい作業」に値が入る。

## Pros and Cons of the Options

### run の PATH の末尾に同梱のフォルダを足す

- 悪い点：GUI 確認で、`~/.local/bin` の古い版（リリース版の「PATH に入れる」）が先に呼ばれ、`propose` がなかった。

## More Information

### Unverified Points and Constraints

実際の Claude Code がアシスタントとして yoke-cli を使いこなすこと（モデルを呼ぶため未実施）、実CLIでのフォルダの信頼の確認の後の動き、ダーク配色・背景透過での見た目、Codex でのアシスタント（未対応）
