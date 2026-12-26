# 公式資料と確認範囲

公式仕様の参照先と、実装時に何を確認するかの一覧です。リンク先の仕様、導入済みCLIの機能、実際に受信したデータを分けて扱います。

## 先に押さえること

- 初期参照日は2026-11-25です。現在の導入環境を確認した日ではありません。
- CLIのversion・help・schemaと実payloadを確認し、capabilityへ反映します。
- contracts/の正規化イベントSchemaはyoke独自の契約です。

## 仕様と環境の根拠を照合する

![仕様と環境の根拠を照合する](diagrams/evidence-sources.svg)

例：公式資料にあるフィールドでも、導入版や契約で受信できなければ未取得とします。資料の参照日を実機確認日に置き換えません。

初期参照日：2026-11-25（日本時間）。ここは公式仕様の参照先で、全項目の現在の動作保証ではない。実装と診断ではインストール済みCLIのversion/help/schema・受信したデータを確認する。ここにあるアプリ独自イベント名とnativeイベント名は別もの。

| 対象 | 公式URL | 主な確認内容 |
| --- | --- | --- |
| Claude CLI | https://code.claude.com/docs/en/cli-reference | 対話起動、resume、設定指定等の実フラグ |
| Claude hooks | https://code.claude.com/docs/en/hooks | イベント、stdin/出力、承認/応答終了の意味 |
| Claude status line | https://code.claude.com/docs/en/statusline | JSONデータ、context、推定費用、条件付きrate limits |
| Claude monitoring | https://code.claude.com/docs/en/monitoring-usage | OTel、token種別、cost、attributes |
| Claude costs | https://code.claude.com/docs/en/costs | 推定費用と課金の違い |
| Claude memory | https://code.claude.com/docs/en/memory | 指示とauto memoryの区別、読込範囲 |
| Claude skills | https://code.claude.com/docs/en/skills | SKILL.md、独自拡張、配置元と反映 |
| Codex app-server | https://developers.openai.com/codex/app-server/ | 正しいthreadのusage、accountのquota/usage、認証条件 |
| Codex instructions | https://developers.openai.com/codex/guides/agents-md/ | AGENTS.mdの探索と起動時の読込 |
| Codex skills | https://developers.openai.com/codex/skills/ | SKILL.mdの構造、読込場所、disable |
| xterm.js | https://xtermjs.org/ | 端末表示の再利用 |
| portable-pty | https://docs.rs/portable-pty/latest/portable_pty/ | RustのPTY入出力と子プロセス |
| Tauri architecture | https://v2.tauri.app/concept/architecture/ | RustホストとWebViewの分離 |
| Tauri security | https://v2.tauri.app/security/ | capability/IPC/CSP |
| OpenTelemetry OTLP | https://opentelemetry.io/docs/specs/otlp/ | OTLP transportとprotobufの契約 |
| Agent Skills | https://agentskills.io/specification | 実装時に共通仕様の範囲を再確認する参照先 |

OpenAI DevelopersのURLはChatGPT Learnへ転送される場合がある。正規の転送先を使用する。

## 確認した点

Claude Codeにはhooks/status line/OTelによる情報経路がある。ただし計測値の意味と契約/版による欠損を考慮する。Codexのapp-serverにはthread usageおよびaccountの利用枠/利用履歴の経路があるが、補助serverから別PTYの内部状態を取得できるという意味ではない。

Claude CodeとCodexの両方にSKILL.mdを使う仕組みがあるが、独自拡張の動作まで同一ではない。記憶の読込や指示の優先関係もnative側に従う。

## 未検証

CLI導入版、認証種別、契約、組織ポリシー、既存設定、実行時のpayloadは環境ごとに異なる。実施したモデル通信・macOSビルド等の確認は、[検証結果](11-acceptance-results.md) と日付付きのADRを参照する。初期仕様の参照日を現在の実機確認日として使わない。

contractsのSchemaとexamplesはアプリ独自の正規化イベントの契約。公式APIから生成したSchemaではない。databaseの参照SQLは初期fixture用で、現在のDBは実装マイグレーションとER図を参照する。
