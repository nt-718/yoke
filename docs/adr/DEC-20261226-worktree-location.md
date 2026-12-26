---
status: accepted
date: 2026-12-26
amends: [DEC-20261212-reuse-build-cache]
related: [DEC-20261126-themes, DEC-20261218-auto-mode-without-confirm]
---

# DEC-20261226-worktree-location：開発用の worktree も `~/dev/worktrees` に作る

## Context and Problem Statement

ユーザーの依頼：「作業フォルダの作成場所を固定したい」。

作業フォルダができる場所は2つに分かれていた。

- yoke の画面から作るもの：設定「作成先」（`workspaceUnitsRoot`、既定 `~/dev/worktrees`）の下の `<名前>/<リポジトリ>`。
- `npm run worktree:new` で作るもの：リポジトリの隣の `../yoke-<名前>`。

このため、開発用の worktree だけがほかのプロジェクトの並ぶフォルダに混ざっていた。

## Considered Options

- 開発用の worktree も `~/dev/worktrees` に作る（採用）
- プロジェクトごとに作成先を設定できるようにする
- 作業のたびにフォルダを作らず、プロジェクトごとに決まった1つを使い回す

## Decision Outcome

採用：「開発用の worktree も `~/dev/worktrees` に作る」。理由：ユーザーが選んだ。画面から作るものはすでに1か所に決まっていて、外れているのは開発用のスクリプトだけだった。

**場所と形**：`npm run worktree:new -- <名前>` は `~/dev/worktrees/yoke-<名前>/yoke` に作る。画面から作る作業フォルダと同じ `<名前>/<リポジトリ>` の形にする。枝の名前（`<名前>`）、node_modules の共有、`target/debug` の複製は変えない。

**名前**：英数字と `-` `_` `.` だけにする（先頭は英数字）。`../x` や `a/b` で、決めた場所の外や別の深さに作らせない。別の場所に作るときだけ、これまでどおり絶対パスを渡す。

**同じ名前があるとき**：`yoke-<名前>` のフォルダに中身があれば作らずに止める。画面から作った作業フォルダに混ぜないため。worktree を消した後に残る空のフォルダは使う。

**AI への指示**：CLAUDE.md に、worktree はこのスクリプトで作り、`git worktree add` でリポジトリの隣や中に作らないことを書く。

アプリの動作・画面・IPC・DB スキーマは変えない。

### Consequences

- 良い点：作業フォルダを探す場所が1つになる。
- 良い点：リポジトリの隣に worktree が増えない。
- 悪い点：`git worktree remove` の後に、空の `yoke-<名前>` が残る。
- 悪い点：スクリプトの場所は固定で、アプリの設定「作成先」を変えても追従しない。

### Confirmation

- 一時リポジトリと一時の HOME で確認した：新規作成、worktree の中からの実行、同じ名前・ほかのリポジトリの作業フォルダがあるときの停止、`../x`・`a/b`・`.x` の拒否、空のフォルダの再利用、絶対パス。
- このリポジトリで1回作り、`~/dev/worktrees/yoke-wtcheck/yoke` にできること、node_modules のリンク、`target/debug`（12GB）の複製が4.5秒で終わることを確認した。確認用の worktree と枝は削除した。

## Pros and Cons of the Options

### プロジェクトごとに作成先を設定できるようにする

- 良い点：プロジェクトごとにフォルダが分かれる。
- 悪い点：DB と画面の変更が要る。

### 作業のたびにフォルダを作らず、プロジェクトごとに決まった1つを使い回す

- 良い点：フォルダが増えない。
- 悪い点：同じプロジェクトの作業を並行できない。

## More Information

### Unverified Points and Constraints

- スクリプトは、すでにリポジトリの隣にある worktree を移さない。このリポジトリに残っていた1つは、変更を枝にコミットしてからフォルダを消した。
- 作った worktree での初回ビルドは試していない（複製の方法は DEC-20261212-reuse-build-cache から変えていない）。
- CLAUDE.md の指示は強制ではない。AI が `git worktree add` を直接使うことは止めない。
