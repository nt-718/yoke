---
status: accepted
date: 2026-11-29
amends: [DEC-20261127-yoke-cli-control-socket, DEC-20261128-cli-skill-management, DEC-20261129-assistant-screen-control]
---

# DEC-20261129-assistant-open-and-read：アシスタントがシェル・エディタ・外部アプリを開き、Gitと作業フォルダを読み、プロジェクトを変える

## Context and Problem Statement

ユーザーの依頼「ターミナルを開いたりなど、他の操作もできるようにしたい」。提案の一覧から、開く操作（シェル・エディタ・外部アプリ）、Git と作業フォルダの読み取り、プロジェクトの変更を選んだ。シェルは開くだけ、確認は「以後確認しない」を選べる形、と決めた。

## Decision Outcome

採用：「アシスタントがシェル・エディタ・外部アプリを開き（確認あり）、Git と作業フォルダを読み、プロジェクトを変えられるようにする」。理由：ユーザーの依頼「ターミナルを開いたりなど、他の操作もできるようにしたい」に対し、提案の一覧からこの範囲を選んだため。

**開くだけ**（`shell open`・`editor open`・`app open`。act）：
- シェル・エディタのペインは、確認の後に画面へ頼み、画面が起動する（`control:screen` の shell・editor）。人が操作中・ダイアログ表示中なら起動しない。キー入力の受け先は移さない（DEC-20261129-assistant-screen-control と同じ）。
- 対象は登録済みの作業フォルダの指定（`project:` など）だけ。コマンド・実行ファイル・任意のパスは受け取らない。シェルへの入力・終了の口は持たない。`session stop` はシェル・エディタのIDを受け付けない（NOT_FOUND）。`session send` は従来から受け付けない。
- 外部アプリは許可リストのもの。HTML を既定のアプリで開く操作（DEC-20261129-safe-html-view）は、スクリプトが動くため yoke-cli からはできない。
- Finder で `.app` などのパッケージのフォルダを開くと実行されるため、開かずに選択表示にする（画面の操作も同じ）。
- 許可した直後は、確認の画面が閉じるのを最大3秒待ってから動かす（`afterConfirm`）。

**「以後確認しない」を分ける**：開く操作の許可は `controlOpenAllowedAgents` に記憶し、起動・送信などの `controlActAllowedAgents` と互いに影響しない。シェルを開く許可でセッションの起動まで許可しないため。設定画面に両方を出し、戻せる。

**読むだけ**（read。確認なし）：`git status`・`changes`・`diff`・`log`・`branches`、`unit list`・`get`、`worktree list`、`shell list`。差分は変更一覧にあるファイルだけ。登録したプロジェクトの変更中のファイルの内容がエージェントに渡る（`.gitignore` に入れていない未追跡のファイルを含む）。

**プロジェクトの変更**：
- `project update`（write）：名前・既定のエージェント。既定のエージェントを、権限を緩める引数のあるものに変えるときだけ、run からは毎回確認する（DEC-20261129-confirm-agent-rule-changes と同じ理由）。
- `project add-repo`（act、毎回確認）：フォルダの中のリポジトリを足す。追加できない場所は DEC-20261129-assistant-add-project と同じ。扱うフォルダが増えるため、記憶の対象にしない。

**やらないこと**：シェルへの入力、ペインのシェル・エディタを閉じること、Git の書き込み（コミット・push など）、リポジトリを外すこと、基準フォルダの変更。

### Consequences

- 良い点：開く操作の「以後確認しない」は起動・送信などと分けて記憶するので、シェルを開く許可でセッションの起動まで許可しない。
- 悪い点：登録したプロジェクトの変更中のファイルの内容がエージェントに渡る（`.gitignore` に入れていない未追跡のファイルを含む）。

### Confirmation

- Rust：`cli_open_shell_editor_app_is_confirmed_and_remembered_separately`（実際の yoke-cli。対象の検証、確認と記憶の分離、拒否なら画面へ送らないこと、シェルへの入力・停止ができないこと、パッケージの選択表示）、`cli_git_read_and_project_update_and_add_repo`。
- vitest：`src/features/control/screen.test.ts`（開くだけで入力しないこと、失敗を頼んだ側へ返すこと）。
- 実機：検証用ビルド（別identifier、隔離したデータ、fixture CLI、macOS 15.4.1、ライト）。起動したセッションの中からシェルを頼み、確認の内容、「開く操作は以後確認しない」で許可した直後にシェルが開くこと、次のエディタ（nvim）が確認なしで開くこと、キー入力の受け先が移らないこと（NORMAL のまま）、設定画面の表示と戻す操作を確認した。

## More Information

- 変更する判断：DEC-20261129-assistant-screen-control（シェル・エディタは開かない、とした点）・DEC-20261128-cli-skill-management（シェル・Git・プロジェクトの更新を「未対応で今後足す候補」とした点）・DEC-20261127-yoke-cli-control-socket（「以後確認しない」の範囲）の一部

### Unverified Points and Constraints

- 実際の Claude Code のアシスタントが使うこと、外部アプリの実際の起動（テストでは起動しない）、ダーク配色。
- 既に作った「yoke 操作」エージェントの指示と、一覧に追加済みの yoke-cli スキルは書き換えない（使い方は `yoke-cli --help` で分かる）。
- 画面が断ったとき（人が操作中など）は、もう一度呼ぶと確認も改めて出る。
