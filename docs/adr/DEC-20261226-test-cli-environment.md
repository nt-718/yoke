---
status: accepted
date: 2026-12-26
related: [DEC-20261226-module-layout]
---

# DEC-20261226-test-cli-environment：結合テストを親のClaude Codeの計測・メモリ設定から隔離する

## Context and Problem Statement

Claude Codeの中でテストすると、親の CLAUDE_CODE_ENABLE_TELEMETRY が既存の計測設定として検出され、テスト用CLIの計測が blocked になる。CLAUDE_CODE_DISABLE_AUTO_MEMORY の継承も、メモリを制限しないケースの期待値を変える。

## Decision Outcome

yoke-coreの結合テスト用の初期化でこの2変数を除く。既存のOTEL変数の除去では、値がUTF-8に変換できない環境変数があっても列挙できるようにする。実アプリの起動時には引き続き既存の計測設定を尊重する。macOSのCIではRustテストのステップだけに両変数を設定して再発を検出する。

### Confirmation

両変数に1を指定した状態で修正前の fixture_claude_session_end_to_end と agent_context_is_limited_to_selected_by_default の失敗を再現した。同じ環境で npm run test:rust を実行し、通常の環境でも全体検査を行う。

## More Information

### Unverified Points and Constraints

検査では親セッションの環境変数を再現する。Claude Code本体の認証や外部通信は不要。
