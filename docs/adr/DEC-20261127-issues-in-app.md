---
status: accepted
date: 2026-11-27
amended-by: [DEC-20261129-ai-entry-and-library]
---

# DEC-20261127-issues-in-app：課題をyoke内で見る

## Context and Problem Statement

memo：issuesをこのアプリ内で見れるように。ユーザーの回答「githubとbacklogは一旦大丈夫です」を「両方を読むだけで」と解釈。

## Decision Outcome

採用：「プロジェクト詳細の「課題」タブで、GitHub と Backlog の課題を読むだけで表示する」。理由：ユーザーの回答「githubとbacklogは一旦大丈夫です」を「両方を読むだけで」と解釈したため。

プロジェクト詳細に「課題」タブ。

**GitHub**：プロジェクトのリポジトリのうちoriginがGitHubのものを選び、issue／PRを `gh issue list`／`gh pr list`（50件、状態・自分の担当 `--assignee @me`・検索語 `--search`。検索語は1つの引数として渡す）で読む。

**Backlog**：プロジェクトごとにBacklogのプロジェクトキーを設定（設定 `issueBacklogProjects`：yokeのプロジェクトID→キーの配列）し、API v2（`/projects/{key}`→ID、`/users/myself`→自分のID、`/issues`）で読む。IDはアプリの実行中だけ覚える。未完了は「完了」（既定の状態ID 4 または名前が完了）以外。APIキー・スペースはDEC-20261127-start-from-issueと同じ（環境変数・シェルの設定から読む、保存しない）。

**詳細**：既存の取得（DEC-20261127-start-from-issueの `gh issue view`／Backlogの課題とコメント）で本文・コメントを表示（Markdownは `skipHtml`。HTMLを実行しない）。

**作業とのつながり**：タスク名・依頼文に課題のキーかURLを含むタスク、TASK.md（theme.json）の課題キーに含む作業フォルダを「作業あり」として表示し、タスクへ移れる。「この課題で作業を始める」で「新しい作業」の「課題から（AI）」にURLを入れて開く（AIで下書きしてもよい）。

**読むだけ**：コメント・クローズ等の書き込みはしない（外部への送信なので別の作業にする）。本文はDBに保存しない

### Consequences

- 悪い点：コメント・クローズ等の書き込みはできない（外部への送信なので別の作業にする）。

### Confirmation

単体（gh・Backlogの一覧の解析、URLの符号化、プロジェクトキーの検証）、結合テスト `issues_are_listed_from_project_repos_with_related_tasks`（偽のgh：プロジェクトのリポジトリだけ・検索語は1つの引数・`--assignee @me`・PRのブランチ・関連するタスク・詳細の本文とコメント・不正な指定の拒否、Backlogのプロジェクトキーの設定と検証）、vitest。実gh（2.45.0）で、使う項目名（issue：number・title・state・labels・assignees・author・updatedAt・url、PR：＋isDraft・headRefName）がプロジェクトのリポジトリで通ることを確認（件数と項目名だけ見た。1リポジトリはghのアカウントから見えずエラー）。

## More Information

### Unverified Points and Constraints

Backlog APIでの実際の一覧の取得、GUIでの操作
