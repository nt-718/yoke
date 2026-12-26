---
status: accepted
date: 2026-11-27
amended-by: [DEC-20261129-file-viewers, DEC-20261203-open-outside-files, DEC-20261212-cmd-click-new-tab]
---

# DEC-20261127-open-chat-file-refs：チャットのファイル参照から開く

## Context and Problem Statement

ユーザー要望：チャット内のファイル行からファイルに飛べるようにしてほしい。

## Decision Outcome

採用：「チャットのファイル参照の形のインラインコードとリンクをクリックでき、yoke の限定コマンドで作業フォルダ内に解決してエディタで開く」。

チャット（応答のMarkdown）の1行のインラインコードと http(s) 以外のリンクのうち、ファイル参照の形（`path:行`・`path:行-行`・`path:行:列`・`path#L行`、拡張子が既知のもの、またはディレクトリ付きの短い拡張子）をクリックできるようにする（点線の下線、Enterでも開く）。判定は形だけ（`fileRef.ts`、純粋関数）。実在の確認と場所の解決はyoke側の限定コマンド `file_ref_resolve`（作業フォルダ内に限り、そのまま→各リポジトリ直下→`git ls-files` の末尾一致）。クリックはyokeのエディタ（nvim/vim）で該当行へ（開いているnvimがあればそこへ送る）、⌘クリックは既定の外部エディタ（行は渡さない）。候補が複数なら選ぶ画面を出し、見つからなければ知らせる。本文は信頼しない表示データのまま（WebViewに汎用のファイルAPIは出さない）

### Confirmation

vitest（判定9パターン・対象外12パターン、Markdownの描画）111件PASS、結合テスト（テーマの2リポジトリから `spec.ts`・未追跡の `new file.txt` を解決、`../x`・`/etc/hosts`・存在しないものは空）PASS。

## More Information

- ステータスの補足：一部を [DEC-20261129-file-viewers](DEC-20261129-file-viewers.md)・[DEC-20261212-cmd-click-new-tab](DEC-20261212-cmd-click-new-tab.md) で変更

### Unverified Points and Constraints

**制約**：CLIが別ブランチを `git show` で読んで挙げたファイルは作業コピーにないため開けない（CC-21904のセッションで確認。「見つかりません」と出る）。Tauri実機でのクリック操作は未確認
