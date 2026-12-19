# ドキュメント索引

| 資料 | 読む目的 |
| --- | --- |
| [00-product-and-scope.md](00-product-and-scope.md) | 製品とV1の境界 |
| [01-functional-requirements.md](01-functional-requirements.md) | 要件IDと優先度 |
| [02-screens-and-flows.md](02-screens-and-flows.md) | UIと操作フロー |
| [03-architecture.md](03-architecture.md) | 技術アーキテクチャ図・起動と端末のシーケンス図・表示と保存のデータフロー図 |
| [04-data-and-events.md](04-data-and-events.md) | ER図（実装schema v21）・観測データのフロー・ドメインとイベント集約 |
| [05-cli-adapters.md](05-cli-adapters.md) | Claude Code / Codexの連携 |
| [06-usage-and-dashboard.md](06-usage-and-dashboard.md) | トークン、利用枠、費用の意味 |
| [07-memory-and-rules.md](07-memory-and-rules.md) | メモリ・指示の管理 |
| [08-skills-and-profiles.md](08-skills-and-profiles.md) | スキルと実行設定 |
| [09-security-and-operations.md](09-security-and-operations.md) | 保存・権限・障害と運用 |
| [10-implementation-plan.md](10-implementation-plan.md) | 現在の開発・検証の進め方 |
| [11-acceptance-and-testing.md](11-acceptance-and-testing.md) | 受け入れ条件 |
| [12-references.md](12-references.md) | 公式資料と確認範囲 |
| [13-decisions-and-open-questions.md](13-decisions-and-open-questions.md) | 既定値、実装時の判断（DEC）の一覧、未検証事項 |
| [adr/](adr/TEMPLATE.md) | 実装時の判断記録（MADR形式、1件1ファイル `DEC-xx.md`。DEC-201） |
| [14-ipc-contract.md](14-ipc-contract.md) | Tauriのコマンド契約 |
| [15-requirements-traceability.md](15-requirements-traceability.md) | 要件と検証の対応 |
| [15-cli-control-plan.md](15-cli-control-plan.md) | yoke-cli（スクリプト・AIからの操作）の方針 |
| [16-assistant-plan.md](16-assistant-plan.md) | アシスタント（yoke を操作するAI）と変更案の計画 |
| [17-v2-extension-plan.md](17-v2-extension-plan.md) | （保留）V2計画：CLIの追加（CLI定義・ACP）、API、MCPの差分の吸収、vim/nvim、エージェントのキャラクター化 |
| [18-usability-plan.md](18-usability-plan.md) | 使いやすさの計画：原則・主な体験と目標・現状の仮説・進め方 |
| [19-english-plan.md](19-english-plan.md) | 英語対応の計画：範囲・書き方・段階・気をつける所 |
| [20-glossary.md](20-glossary.md) | 用語集：画面に出す言葉・出さない言葉・言い換え |
| [21-open-source-release.md](21-open-source-release.md) | 公開用ソース・履歴の分離・リリース・公開後の開発 |
| [22-usage.md](22-usage.md) / [English](22-usage.en.md) | 使い方・キー操作・yoke-cli |
| [23-ai-dlc-adoption-plan.md](23-ai-dlc-adoption-plan.md) | （計画・未着手）AI-DLC の考え方を取り入れる：プレイブックのひな形・提案・止まる段・計画の印と決めたこと |
| [24-lean-verification-plan.md](24-lean-verification-plan.md) | Lean による部分検証の計画（活動状態・承認処理を実装済み）。[検証のREADME](../verification/lean/README.md)にFV-A01〜14の証明・Rustとの比較・CI・対象の境界 |
| [generated/tauri-commands.md](generated/tauri-commands.md) | 実装から生成するTauriの全引数 |
| [generated/component-findings.md](generated/component-findings.md) | 未チェック項目から生成する未解決一覧 |
| [components/](components/INDEX.md) | コンポーネント設計書：全ページの領域・要素の ID・呼び名・コード・状態と点検メモ（DEC-170） |

参照データ： [イベント契約](../contracts/normalized-event.schema.json)、[SQL](../database/001_reference.sql)、[イベント例](../examples/events.jsonl)、[プロファイル例](../examples/profile.json)、[メモリ例](../examples/memory.json)。

外観： [撮影時点を明記した参考画面](screenshots/README.md)。現行の操作・状態は仕様とコンポーネント設計書を参照。開発は [CONTRIBUTING.md](../CONTRIBUTING.md)、利用条件は [LICENSE](../LICENSE)、脆弱性の窓口は [SECURITY.md](../SECURITY.md)。
