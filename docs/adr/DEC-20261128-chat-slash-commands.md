---
status: accepted
date: 2026-11-28
---

# DEC-20261128-chat-slash-commands：チャットのスラッシュコマンド

## Context and Problem Statement

memo。

## Considered Options

- 既存の送信のまま送り、組み込みの候補は確認した版の一覧をアダプタのデータとして持つ（採用）
- 実行時に CLI 本体を解析して組み込みのコマンドを得る

## Decision Outcome

採用：「スラッシュコマンドは既存の `session_send_prompt` のまま送り、yoke の入力欄で候補を出して完全な名前に補完してから送る」。理由：実 CLI で、貼り付けた `/help`・`/status` をコマンドとして実行することを確かめ、途中までの名前は補完候補の先頭が実行されるため。

memo「チャット画面でスラッシュコマンドなどを使えるように」。

**送り方**：既存の `session_send_prompt`（bracketed paste＋Enter）のまま送る。実CLIをPTYで起動して確認：Claude Code 2.1.332・Codex 0.148.0とも、貼り付けた `/help`・`/status` をコマンドとして実行する。存在しない名前は「Unknown command」。ただし途中までの名前（`/hel`）は補完候補の先頭が実行されるので、yokeの入力欄で完全な名前に補完してから送る。

**候補**：新しいコマンド `session_slash_commands(runId)` が名前・説明・引数の書式・別名・種類・出どころだけを返す（本文は返さない）。組み込みは確認した版の一覧をアダプタのデータとして持つ（Claude Codeは本体のコマンド定義の type：local-jsx→端末に画面を開く ui、local→結果が会話ログに残る output、prompt→モデルへの依頼。Codexは入力欄の補完候補を頭文字ごとに表示させて名前を確認し、結果の多くが端末にだけ出るので ui）。実行時にCLI本体を解析しない（内部形式で版により変わるため）。使用中の版が確認した版と違えば注記を出す。使う場面の少ないもの・yokeのPTY管理と衝突するもの（/background 等）は載せない（入力すれば送れる）。

**カスタム（Claude Code）**：作業フォルダの `.claude/skills`・`.claude/commands`（下のフォルダは名前に含めず出どころに表示）、`<CLAUDE_CONFIG_DIR>/skills`・`skills/synced/<バケット>`（claude.ai同期。CLIでは名前空間なしの `/docx` 等で出ることを確認）・`commands`、`plugins/installed_plugins.json` のうち `enabledPlugins`（ユーザー→プロジェクト→ローカルで上書き）が true のプラグインの `skills`・`commands`（`plugin:name`）。スキルは `user-invocable: false` を除く。frontmatterの `argument-hint`・`description` は書かれた行のまま読む（`[a] [b]` はYAMLとして不正、`[a]` は配列になるため。複数行の説明はYAMLの文字列）。1ファイル256KiB・カスタム400件まで。優先は 組み込み→プロジェクト（スキル→コマンド）→個人→プラグイン。`plugins/synced`（claude.aiから同期したプラグイン。文書化されていない内部形式）は読まず、注記で「入力すれば送れる」と出す。Codex 0.148.0 はカスタムプロンプト（`~/.codex/prompts`）の仕組みが本体に見当たらず、スキルは `$` で呼ぶため、組み込みだけ。

**入力欄**：先頭に `/` を打ち、カーソルが最初の語にある間は候補を出す（名前の前方一致→別名→名前空間の後ろ→部分一致→説明の順）。↑↓で選択、Tabで補完、Enterは「入力済みの名前なら送信／引数のないものは補完して送信／引数を取るものは補完だけ」、Escで閉じる（入力欄からは抜けない）。候補はセッションごとに60秒覚える。一致がなければEnterでそのまま送る。

**送信後**：`session_send_prompt` が `openTerminal`・`command` を返す。組み込みの ui のコマンド（引数があれば直接処理するもの、例 `/model opus` は除く）なら端末表示へ切り替え、トーストで知らせる（チャットからは画面が見えないため）。カスタム・知らない名前は切り替えない。

### Consequences

- 悪い点：`plugins/synced`（claude.ai から同期したプラグイン）と Codex のカスタムは候補に出ない（入力すれば送れる）。
- 悪い点：使用中の版が確認した版と違えば、注記を出す。

### Confirmation

実CLI（Claude Code 2.1.332・Codex 0.148.0、モデルを呼ばないコマンドだけ）、単体（Rust 8：一覧の妥当性・版の取り出し・名前の制限・frontmatter・スキル・端末切替の判定・重複、TS 4：補完の範囲・並び順・置換・Enter）、結合テスト `slash_commands_are_listed_and_ui_commands_switch_to_terminal`（入力を何度でも読む偽CLI：個人・作業フォルダの候補、本文を返さない、版の注記、`/help` が1行として端末へ届き openTerminal、`/model opus`・`/compact 要点だけ` は切り替えない）、GUI実機（検証用ビルド＋偽CLI＋架空の会話ログ：/ で候補と注記、/gu・/he の絞り込み、/he＋Enterで /help に補完して送信→端末表示へ切替とトースト、Tabで引数付きコマンドの補完、↓↓で選択、Escで閉じる）。

**確認中の事故**：Codexの起動時の「更新しますか」画面に確認用のEnterが当たり `brew upgrade --cask codex` が始まった（更新前に止まり、Codexは0.148.0のまま。Homebrewの一覧の更新だけ行われた）。以後は起動画面に確認が出ていたら何も送らずに止めるようにした

## Pros and Cons of the Options

### 実行時に CLI 本体を解析する

- 悪い点：内部形式で、版により変わる。

## More Information

### Unverified Points and Constraints

実CLIの会話中にyokeの入力欄から送ること（GUIからは偽CLIだけ）、ダーク配色での表示。
