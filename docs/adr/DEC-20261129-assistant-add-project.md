---
status: accepted
date: 2026-11-29
amends: [DEC-20261125-webview-boundary, DEC-20261126-project-repository-list, DEC-20261128-cli-skill-management]
---

# DEC-20261129-assistant-add-project：yoke-cli（アシスタント）からプロジェクトを追加する

## Context and Problem Statement

ユーザーの依頼「プロジェクトを開いて、みたいな作業をアシスタントができるようにしたい」。登録済みのプロジェクトは `screen open` で開けるが、未登録のフォルダは登録する口がなく、アシスタントがそこで止まっていた（「coreletの作業準備をして」と頼んだ場面）。

## Considered Options

- `yoke-cli project inspect`・`project add` を足し、run からの追加は毎回確認する（採用）
- 作成ダイアログに値を入れて開く（`screen new-project`）
- 変更案（`propose project`）

## Decision Outcome

採用：「`yoke-cli project inspect`・`project add` を足し、run からの追加は毎回確認する」。理由：未登録のフォルダは登録する口がなく、アシスタントがそこで止まっていたため。

**操作**：
- `yoke-cli project inspect <フォルダ>`（read）：追加せずに確かめる。Git のリポジトリか、入っているリポジトリ、同じ基準フォルダの登録済みプロジェクト。
- `yoke-cli project add <フォルダ> [--name] [--repo …]`（act）：フォルダを基準フォルダにしてプロジェクトを作る。リポジトリは見つかったものすべて（作成ダイアログの初期値と同じ）か、`--repo` で選んだもの。Git でないフォルダも追加できる。フォルダの中のファイルは変えない。

**毎回確認する**：run からは画面の確認を必ず出し、「以後確認しない」にしたエージェントでも省かない。追加すると、そのフォルダの中のファイルの表示と、そこでのセッションの起動ができるようになるため。確認にはプロジェクト名・フォルダ・リポジトリの場所・許可するとできるようになることを出す。確認中に内容（実体のパス・リポジトリ）が変われば CONFLICT。人が端末から呼んだときは確認しない。

**追加できない場所**：ホームフォルダとその上、ホームの隠しフォルダとライブラリの中、yoke のデータのフォルダ（を含むフォルダ）、システムのフォルダ、名前に見えない文字を含むフォルダ。symlink を解決した実体で判断し、中で見つかったリポジトリの実体にも同じ判断をする。確認を出す前に VALIDATION で断る。画面のフォルダ選択（人が選ぶ）には、この制限をかけない。

**登録済み**：同じ基準フォルダのプロジェクトがあれば CONFLICT（IDを返す）。1つのフォルダから複数のプロジェクトを作るのは画面で行う。

**WebView には出さない**：パスを受け取る口は制御ソケットだけ。画面は従来どおりネイティブのダイアログと選択ID。

**`git init` はしない**：人のフォルダを書き換えるため。Git でないプロジェクトでは、`task create` と `propose launch --workspace project` で作業を始める（「yoke 操作」のひな形と yoke-cli スキルに書いた）。

### Confirmation

- Rust：`cli_project_add_confirms_from_run_and_refuses_sensitive_folders`（実際の yoke-cli。確認だけでは追加しないこと、symlink 経由の登録済み、リポジトリの選択、追加できない場所、記憶したエージェントからでも確認が出ること、拒否・確認中の変化・許可、監査記録）、`cli_project_add_plain_folder_can_propose_launch`（Git でないフォルダの追加から起動の案まで）、`folder_problem_refuses_home_hidden_system_and_data_folders`。
- 実機：検証用ビルド（別identifier、隔離したデータ、fixture CLI、macOS 15.4.1、ライト）。起動したセッションの中から Git でないフォルダの `project add` を呼び、確認の内容（「以後確認しない」が出ないこと）、拒否で DENIED、許可で追加、フォルダの中身が変わらないこと、`screen open project` で開けること（これは人の端末から呼んだ）を確認した。

## Pros and Cons of the Options

### 作成ダイアログに値を入れて開く（`screen new-project`）

- 悪い点：任意のパスを WebView の選択IDに変える口が要る。人が押す回数も同じ。

### 変更案（`propose project`）

- 悪い点：追加だけなら確認で足りる。

## More Information

- 変更する判断：DEC-20261128-cli-skill-management（プロジェクトの作成を「未対応で今後足す候補」とした点）・DEC-20261125-webview-boundary／DEC-20261126-project-repository-list（フォルダはネイティブのダイアログだけで受け取る、とした点）の一部

### Unverified Points and Constraints

- 実際の Claude Code のアシスタントが使うこと（モデルの呼び出しが要る）、リポジトリが多いフォルダでの確認の表示、ダーク配色。
- 既に作った「yoke 操作」エージェントの指示と、一覧に追加済みの yoke-cli スキルは書き換えない（使い方は `yoke-cli project --help` で分かる）。
- プロジェクトの名前の変更・解除・リポジトリの追加と削除・既定のブランチは、まだ CLI にない（DEC-20261128-cli-skill-management）。
- 書類・デスクトップ・ダウンロードのフォルダでは、macOS のアクセス許可の確認が出ることがある。
