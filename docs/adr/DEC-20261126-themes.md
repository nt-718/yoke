---
status: accepted
date: 2026-11-26
---

# DEC-20261126-themes：テーマ（複数リポジトリの作業単位）

## Context and Problem Statement

ユーザー要望：普段使うリポジトリをまとめた `~/dev/main` を選び、やりたいことに応じてリポジトリ（複数可）とブランチを指定して作業したい。worktreeで分け、置き場・構成は既存の `secretary theme` と同じにする、という指示（2026-11-26）。プロジェクト=1リポジトリの前提ではGitではないルートで「Gitリポジトリではありません」になり、どのリポジトリで作業しているかをyokeが把握できなかった

## Decision Outcome

採用：「複数のリポジトリをまとめたフォルダをプロジェクトとして登録し、作業ごとに各リポジトリのworktreeをまとめた「テーマ」を作る」。理由：Gitではないルートで「Gitリポジトリではありません」になり、どのリポジトリで作業しているかをyokeが把握できなかったため。

複数のリポジトリをまとめたフォルダ（例: `~/dev/main`。それ自体はGitではなく、直下と1つ下に本線のクローンがある）をプロジェクトとして登録すると、作業ごとに「テーマ」を作って起動先に選べる。テーマは `<作成先>/<名前>/` に、選んだ各リポジトリのgit worktreeと `config/`（TASK.md・theme.json・docs/・`.cursor/rules/workspace/<名前>.mdc`）、`CLAUDE.md`（.mdcへのsymlink）、`<名前>.code-workspace`、ルートの `.claude/settings.json`・`.claude/hooks/dispatch_repo_hooks.py` のコピーを置く。構成と theme.json は ai-secretary の `secretary theme` と同じにし（yokeは `created_by: "yoke"` を追加）、互いのテーマを扱える（作成先にある未登録のテーマはyokeで読み込める。ファイルは変更しない）。作成先は設定 `workspaceUnitsRoot`（空なら `~/dev/worktrees`。絶対パスか `~/`）で、DEC-20261125-worktreeのアプリ管理ディレクトリ限定の例外としてユーザーの指示で決めた。ブランチは「手元にあれば開く（existing）／originにだけあれば追跡ブランチを作って開く（remote）／どちらにも無ければ分岐元から `--no-track` で作る（new。分岐元をupstreamにしない）」をplanで示し、同じブランチが本線などで開かれていれば作らず「コミットを開く（detached）」を選べるようにする。本線のクローンのブランチは切り替えない。作成は plan（任意で `git fetch --prune origin`、180秒上限）→create の2段階で、checkoutは1リポジトリ30分を上限にする。途中で失敗したら作ったworktreeを `--force` なしで外し、作ったブランチだけ消す。エージェントはテーマのルートで起動し（runに `unit_id`）、差分はリポジトリごとに作成時の基準コミットと比べる。Gitではないフォルダ（リポジトリ置き場のルート）で起動したrunやプロジェクトの変更レビューは、配下の各リポジトリのHEADとの差分をリポジトリごとに出す（並列に取得）。片付けは稼働中のセッション・シェル、未コミット・未追跡、未pushがあれば止め、`git worktree remove`（--forceなし）で外したあと残りを `<作成先>/.archive/<名前>-<日時>` へ移す。ブランチは消さない。リポジトリの検出はディレクトリへのsymlinkを辿る（secretaryと同じ。例: 別の場所のクローンをグループの下へリンク）。rendererからはルートからの相対パス（見つかったリポジトリに限る）・テーマ名・ブランチ名・分岐元・TASK.mdの文面だけを受け取り、ブランチ名は `git check-ref-format`、分岐元はコミットに解決できるものだけ使う

### Consequences

- 良い点：構成と theme.json を ai-secretary の `secretary theme` と同じにし、互いのテーマを扱える。

### Confirmation

- 2026-12-24 の追記（下の「More Information」）：`workspace_unit.rs` のテスト `generated_texts_follow_the_language_and_stay_readable` で、日英どちらの文にも `.claude/skills/` の案内があることを確かめる。

## More Information

**2026-12-24 の追記**：テーマのルールに「着手する前に、各リポジトリの `.claude/skills/`（あれば）のスキルを見て、当たるものを読む」を足した。テーマのルートはリポジトリの1つ上なので、そこから始めたセッションでは、リポジトリのスキルが一覧に出ないことがある。過去のセッションを数えると、テーマのルートから始めた7件では、リポジトリのスキル（`yoke-dec`・`yoke-gui-check`）が一度も使われていなかった。フォルダの構成と theme.json は変えていない。

### Unverified Points and Constraints

- 既にあるテーマのルールは書き換えない。この文が入るのは、以後に作るテーマだけ。
- 文を足したことで、実際にスキルが読まれるようになるかは確かめていない。
