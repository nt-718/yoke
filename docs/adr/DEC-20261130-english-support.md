---
status: accepted
date: 2026-11-30
---

# DEC-20261130-english-support：英語対応の方式と土台

## Context and Problem Statement

ユーザーの依頼「このアプリを英語対応して欲しい。範囲が広いので計画的に進めたい」。画面・本体・yoke-cli に日本語の文言が4,263件ある（計測は `tools/checks/check-i18n.mjs`）。既定の言語・AI向けの文章・言語の数・文書の範囲はユーザーが決めた（[docs/19](../19-english-plan.md) の1）。

## Considered Options

- 使う場所に日英を並べて書く（TypeScript は `tr(ja, en)`、Rust は `tr!`・`trf!`）（採用）
- キーと辞書の方式
- 日本語をキーにする方式（gettext風）
- 言語を WebView の `navigator.language` で決める

## Decision Outcome

採用：「使う場所に日英を並べて書く（TypeScript は `tr(ja, en)`、Rust は `tr!`・`trf!`）」。理由：2言語だけで、`trf!` は両方の書式がコンパイル時に検査され、英語の書き忘れと引数の食い違いがコンパイルエラーになるため。

**文言の持ち方**：使う場所に日英を並べて書く。TypeScript は `tr(ja, en)`、Rust は `tr!`・`trf!`（新しい crate `yoke-i18n`、依存なし）。キーと辞書の方式は、言語を足しやすい代わりに、4千件をキーへ置き換えてコードから文言が消える。2言語だけなので採らない。日本語をキーにする方式（gettext風）は、Rust の `format!` の書式検査が効かない。`trf!` は両方の書式がコンパイル時に検査され、英語の書き忘れと引数の食い違いはコンパイルエラーになる。

**言語の決め方**：設定 `language`（`system`・`ja`・`en`。既定 `system`）。`system` は macOS の第1言語（`sys-locale`）が日本語なら日本語、それ以外は英語。Core が設定の読込・変更時にプロセスの言語を決め、`app_info.lang` で画面へ渡す。WebView の `navigator.language` は使わない（アプリの対応言語に左右されるため）。初回の描画前だけ、前回の言語（ブラウザ保存）で始める。

**切替**：再起動は要らない。画面は React の key を変えて全体を作り直し、本体から受け取った文言も取り直す。端末はペインの外で保持しているため切れない。ネイティブメニューは言語が変わったときだけ作り直す。

**操作**：設定の一般タブの先頭とコマンドパレット。選択肢の言語名はその言語で書き、読めない言語になっても戻せる。yoke-cli に設定全般の操作はないため（配色も同じ）、言語だけの操作は足さない。

**検査**：`npm run check:i18n`（`check` に含む）。TypeScript はASTで、Rust は字句で数え、ファイルごとの記録（`tools/checks/i18n-baseline.json`）より増えたら失敗する。英語側の日本語と、モジュールの最上位の `tr` も失敗にする。

**Info.plist**：`CFBundleLocalizations` に en・ja を宣言する。

### Consequences

- 良い点：言語の切替に再起動は要らず、端末も切れない。

### Confirmation

- unit：`yoke-i18n` 3件（判定・語順の入替・スレッドごとの切替）、`i18n.test.ts` 4件。
- 結合：`crates/yoke-core/tests/language.rs`（検証・適用・開き直し・システムに合わせる）。言語はプロセスで1つのため、ほかのテストと別のプロセスで動かす。
- 実機（デモモード、分離したデータと identifier、macOSの第1言語は日本語）：English を選ぶと、ナビ・設定・ネイティブメニューがすぐ英語になる。再起動しても英語のまま。「Match System」で日本語へ戻る。
- 検査の検査：英語側の日本語・最上位の `tr`・文言の追加を入れ、3つとも失敗になることを確かめた。

- 実機（第5段階）：起動引数 `-AppleLanguages (en-US)` で、設定が「システムに合わせる」のまま英語で起動する。

- 通し確認（第8段階）：fixtureのCLIで、英語のまま起動から片付けまで。端末を開いたまま切り替えても切れない。内容は IMPLEMENTATION_STATUS.md。

## Pros and Cons of the Options

### キーと辞書の方式

- 良い点：言語を足しやすい。
- 悪い点：4千件をキーへ置き換えることになり、コードから文言が消える。2言語だけなので採らない。

### 日本語をキーにする方式（gettext風）

- 悪い点：Rust の `format!` の書式検査が効かない。

### 言語を WebView の `navigator.language` で決める

- 悪い点：アプリの対応言語に左右される。

## More Information

### Unverified Points and Constraints

- バンドルした .app での Info.plist の効き方、実CLIの端末を開いた状態での切替（fixtureのCLIでは確認）は未確認。
- 訳していない文言は0件（検査の対象の範囲。文字列でない記号や、記録済みの文章は含まない）。
