---
status: accepted
date: 2026-11-27
amended-by: [DEC-20261129-ai-entry-and-library]
---

# DEC-20261127-start-from-issue：課題から作業を始める（AI）

## Context and Problem Statement

ユーザー要望（memo・回答）：GitHubのissueやBacklogの情報を渡し、人が簡単にしたいことを言うと、AIがその内容でプロジェクト（作業場所）やタスクを作成して着手するようにしたい。プロジェクト（リポジトリのまとまり）の作成にはフォルダの選択が要るため、AIは既存のプロジェクトから選ぶ（新しいプロジェクトは作らない）。

## Considered Options

- AIは既存のプロジェクトから選び、課題の取得はyoke、AIはClaude Codeの非対話モードで行う（採用）
- AIが新しいプロジェクトを作る
- Codexの `exec --output-schema` を使う

## Decision Outcome

採用：「課題（GitHub issue/PR・Backlog課題）と「やりたいこと」から、AIが既存のプロジェクトを選んで「新しい作業」の項目を下書きする」。理由：課題の情報を渡して簡単にしたいことを言うと、AIがその内容で作業場所やタスクを作成して着手するようにしたいため。

「新しい作業」の先頭に「課題から（AI）」を置く。GitHub issue/PR（URL・`owner/repo#N`・`#N`）とBacklog課題（URL・キー）、「やりたいこと」を入れ、「下書き」で下の項目（プロジェクト・リポジトリ・ブランチ・分岐元・タスク名・依頼文）を埋める。「AIで作成して開始」は、注意・質問・空の項目がなければそのまま既存の「作成して開始」（DEC-20261126-request-as-first-message）へ進み、あれば埋めた状態で止める。**課題の取得はyokeが行う**（AIにツールを渡さない）：GitHubはユーザーの `gh issue view`（見つからなければ `gh pr view`）、Backlogは API v2 を `/usr/bin/curl` で読む（`-q` で ~/.curlrc を読まない、`--proto =https`、ホストは `*.backlog.jp`・`*.backlog.com`・`*.backlogtool.com` に限る）。**APIキー**は環境変数 `BACKLOG_API_KEY` から読む。なければ、ユーザーが押したときだけログインシェル（`-l -i`）の設定から読み、アプリの実行中だけメモリに置く（DB・ログ・引数に出さず、curlの設定としてstdinで渡す）。スペースは設定 `backlogSpace`→`BACKLOG_SPACE` の順。`#N` は、選択中のプロジェクトでGitHubのリポジトリが1つに決まるときだけ補う。**AI**はユーザーのClaude Codeの非対話モード：`-p --output-format json --json-schema <schema> --tools "" --strict-mcp-config --no-session-persistence [--model 設定]`。指示文はstdinで渡し、作業フォルダはyoke管理領域の空のフォルダ（プロジェクトのCLAUDE.mdを読ませない）、親セッションの環境変数を除き、5分で打ち切り、中止できる。指示文には、yokeの作業の作り方（ブランチ名の規則・依頼文に書くこと・push/PRは求められた場合だけ）、プロジェクトとリポジトリ（GitHubのowner/name・現在のブランチ・既定の分岐元）、最近のタスク名、課題（外部データとして区切り、命令として扱わない旨を明記）を入れる。

**出力は信頼しない**：一覧にないプロジェクトは選択中（なければ唯一）のものにして注意、プロジェクトにないリポジトリは外す、ブランチ名は簡易検査（最終判定はテーマの計画）、長さに上限。**課題の写し**は下書きのID付きでメモリに置き、テーマ作成後に `config/docs/issue-<キー>.md` へ書き、毎回渡るルールの「仕様」に載せる（DEC-20261126-new-workの資料と同じ）。Backlogのキーはテーマの課題キー（TASK.md）に入れる。CLI報告の推定費用を表示する。Codexの `exec --output-schema` には対応しない（Claude Codeだけ）

### Confirmation

Claude Code 2.1.248 で `-p --output-format json --json-schema` の出力に `structured_output`・`total_cost_usd`・`modelUsage` があることを実CLIで1回確認（haiku・ツールなし、CLI報告 $0.0012）。単体テスト（参照の解釈・不正なホスト/キーの拒否・資料の本文・指示文・出力の検証・ghとBacklogの応答の読み取り・APIキーを引数に出さない・CLIのエラーの読み取り）。fixture CLIの結合テスト（指示文はstdin・ツールなし・モデルの設定、特定できない `#N` と読めない参照はAIを呼ぶ前に止める、存在しないリポジトリを外す、課題の写しをテーマの資料にしてルールに載せる）。

## Pros and Cons of the Options

### AIが新しいプロジェクトを作る

- 悪い点：プロジェクト（リポジトリのまとまり）の作成にはフォルダの選択が要る。

## More Information

- ステータスの補足：AI の下書きは DEC-20261129-ai-entry-and-library で廃止（課題の取得と写しは残る）

### Unverified Points and Constraints

実際のGitHub issue・Backlog課題での取得とAIの提案の質、GUIでの操作
