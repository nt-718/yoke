---
status: accepted
date: 2026-12-06
amends: [DEC-20261128-stress-free-usability, DEC-20261203-read-only-main-clone]
---

# DEC-20261206-glossary-and-mainline：用語集を作り、本線のクローンの呼び名を「本線」に揃える

## Context and Problem Statement

[docs/18](../18-usability-plan.md) の原則 U6・§3.4 C-12・§4-4：画面に出す言葉と出さない言葉を用語集で決め、全画面の文言を揃える。用語集はまだなかった。

調べると、clone してきた元のリポジトリが画面で3つの名前で出ていた：「正本のクローン」「正本の置き場」（プロジェクトの作成・設定。DEC-20261203-read-only-main-clone）、「本線のクローン」「本線で試す」（Git の操作・開始ダイアログ。DEC-20261203-try-on-main-clone）、「元のリポジトリ」（開始ダイアログの作業場所・作業フォルダの作成。DEC-20261128-stress-free-usability）。ユーザーが 2026-12-06 に「本線」に揃えることを選んだ（DEC-20261203-try-on-main-clone でユーザー自身が使った言葉で、「本線で試す」とも揃う）。

## Decision Outcome

採用：「用語集（docs/20）を作り、本線のクローンの呼び名を「本線」に揃える」。理由：用語集がなく、clone してきた元のリポジトリが画面で3つの名前で出ていたため（ユーザーが「本線」に揃えることを選んだ）。

- [docs/20-glossary.md](../20-glossary.md) を用語集とする。画面に出す言葉（意味・英語・注意）、主な経路に出さない言葉と言い換え、注意書きの置き方、確かめ方を書く。新しい言葉が要るときは先にここへ足す。
- 「正本のクローン」「元のリポジトリ」→「本線のクローン」、「正本の置き場」→「本線の置き場」。英語は「Main clone」「Main clone locations」に揃える（「source clones」「Source locations」「Original repository」をやめる）。画面の文言（TypeScript）と、画面に出るエラー・注意（Rust の `tr!`・`trf!`）の両方。コメント・テスト名も合わせた。マイグレーションのファイルは変えない。
- 主な経路に残っていた「worktree」を言い換えた：プロジェクトの「本線のクローンを直接使っています」の注意、旧作業フォルダの削除の通知、作業フォルダを移すときの説明。ホバーの補足「（git worktree）」は残す（用語集の §2 の範囲）。
- エージェントの「使われ方」の表の見出しのホバー「計測できたrunだけ」→「セッションだけ」。

**変えなかったもの**：エージェントに渡す案内の文（`workspace_guide.rs` の本文）。すでに「本線のクローン」「作業フォルダ」を使っている。設定のキー `sourceRoots` などの内部の名前。

### Confirmation

- GUI（2026-12-06、検証用のリリースビルド `app.yoke.uxrel`・一時の HOME とデータ・fixture CLI、AX で操作）：プロジェクトの作成の「本線の置き場が未設定です…」、開始ダイアログの作業フォルダの選択肢「本線のクローン」、設定の「本線の置き場」を確かめた。
- vitest 全58ファイル・379件、`tsc --noEmit`・`check:i18n` PASS。Rust：`cargo test --workspace`（yoke-core 360件ほか、失敗0）・`cargo fmt --check`・`clippy -D warnings` PASS。

## More Information

- 変更する判断：[DEC-20261128-stress-free-usability](DEC-20261128-stress-free-usability.md) の「本線のクローン→元のリポジトリ」、[DEC-20261203-read-only-main-clone](DEC-20261203-read-only-main-clone.md) の「正本のクローン」「正本の置き場」

### Unverified Points and Constraints

- 用語集の §2 の言葉が、ホバー・詳細・設定の CLI／診断タブには残っている（意図どおり）。
- `docs/` の過去の記録（ADR・計画）は書き換えない。
