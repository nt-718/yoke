---
status: accepted
date: 2026-12-05
---

# DEC-20261205-auto-compact-threshold：自動で圧縮する量を設定とエージェントで決める

## Context and Problem Statement

コンテキスト最適化の改善案 3c。手元の会話ログ 25 件で、20万トークンを超えた会話が 7 件あり、最大 39.6万。100万の窓では自動の圧縮が起きず（0 回）、会話が長いほど毎回すべてを読み直すため 1 回の応答が重くなる。

**確認した CLI**：Claude Code 2.1.335 のヘルプに `--autocompact <auto|tokens>`（「Auto-compact window size (auto, or at least 100k tokens)」）。Codex 0.172.0 は実行ファイルに設定名 `model_auto_compact_token_limit` があることだけ確かめた（`-c key=value` で起動時だけ上書きできる）。

## Considered Options

- 自動で圧縮する量をエージェントと設定の既定で決め、CLI の引数で渡す（採用）
- yoke が量を見て `/compact` を送る

## Decision Outcome

採用：「自動で圧縮する量をエージェントと設定の既定で決め、CLI の引数で渡す」。理由：100万の窓では自動の圧縮が起きず、会話が長いほど毎回すべてを読み直すため 1 回の応答が重くなるため。

**決め方**：エージェントの値 > 設定の既定（`autocompactTokens`、既定 0）。0 は「CLI の既定」で何も渡さない。値は 0 か 10万〜200万トークン。

**渡し方**：Claude Code は `--autocompact <n>`（ヘルプにあるときだけ。ない版では渡さず、起動確認に理由を出す）。Codex は `-c model_auto_compact_token_limit=<n>`。追加の引数に同じ指定があれば、そちらを使う（重ねない）。引数は起動計画で決め、起動時はそのまま使う。再開（resume）でも渡す。

**画面**：エージェントの「自動で圧縮する量」（設定の既定／CLI の既定／10万・15万・20万・30万・50万）、設定画面の「文脈」に既定、起動確認に「自動で圧縮」と出どころ（エージェント・設定）。`argvPublic` に引数が出る。

**エージェントのファイル**：`autocompact: <n>`（0 は CLI の既定。書かなければ設定の既定）。同梱の yoke-cli スキルの説明にも足した。

### Confirmation

- Rust：`profile::autocompact_*`（エージェント優先・0・古い CLI・追加の引数を優先・Codex の形・範囲の検査）、`agent_file`（読み書き・0・範囲外と文字を断る）。
- 結合テスト `autocompact_size_is_passed_from_setting_or_agent`：既定では渡さない、設定の範囲、設定 20万で fixture に `--autocompact 200000` が届く、エージェントの 0 で渡さない、範囲外のエージェントは保存できない、Codex に `-c model_auto_compact_token_limit=300000`。
- vitest `autocompact.test.ts`、型検査・check:i18n。
- GUI：エージェントの「自動で圧縮する量」（200.0kトークン）、設定の既定（300.0k）、起動確認の「自動で圧縮 200.0kトークン（エージェント）」、fixture に `AUTOCOMPACT[200000]`。

## Pros and Cons of the Options

### yoke が量を見て `/compact` を送る

- 悪い点：作業中の割り込みになり、CLI の要約のタイミングと重なる。

## More Information

### Unverified Points and Constraints

- 実際に指定の量で圧縮されること（モデルを呼ぶため確かめていない）。Codex の設定名の効き目。
- Claude Code の `--autocompact auto` は選べない（0＝CLI の既定と同じ扱い）。
