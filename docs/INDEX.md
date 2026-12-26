# AIとの作業を、ひとつの場所に。

yokeは、Claude Code・Codex CLIをプロジェクトとタスクごとに起動・管理するMacアプリです。会話を並べ、対応が必要な作業を見つけ、変更を確認するまでを、ひとつのウィンドウで進められます。

[使い方を読む →](22-usage.md) · [仕組みを知る →](03-architecture.md)

macOS 14以降 · Apple Silicon · 導入・認証済みのClaude Code / Codex CLIを使用

![会話と変更を並べて確認できるワークスペース](screenshots/03-workspace-session.png)

画面は2026-11-30撮影の架空データです。撮影後の変更を含む現在の操作は、使い方で説明します。

## 目的から探す

[すべての資料を分類とキーワードから探す →](guide-map.md)

- [はじめて使う](22-usage.md) — 準備、最初の依頼、会話の並べ方、変更の確認まで。
- [仕組みを理解する](03-architecture.md) — 画面・Rust・CLIの役割と、データの流れ。
- [開発に参加する](../CONTRIBUTING.md) — 環境構築、検証、仕様とコードの更新方法。

## 作業の流れ

![フォルダを選ぶ、依頼を書く、会話を進める、変更を確認してアーカイブする流れ](diagrams/first-task.svg)

**プロジェクト**は作業をまとめる単位、**タスク**は依頼の単位、**セッション**はCLIとの会話です。同じタスクで別のCLIに引き継いだり、複数の会話を開いたりできます。応答終了・CLIの終了・タスクのアーカイブは別々に扱います。

## yokeでできること

| やりたいこと | 使う場所 | 詳しく読む |
| --- | --- | --- |
| 並行している作業と対応待ちを見渡す | ダッシュボード | [画面と操作](02-screens-and-flows.md) |
| 会話と変更を隣に並べる | ワークスペース | [使い方](22-usage.md#ワークスペースタブ分割ペイン) |
| 使用量と利用枠を、取得元ごとに確認する | 使用量 | [値の読み方](06-usage-and-dashboard.md) |
| ルール・スキル・メモリ・プレイブックを整える | ライブラリ | [メモリとルール](07-memory-and-rules.md) / [スキルと実行設定](08-skills-and-profiles.md) |
| 画面の部品とコードの対応を調べる | コンポーネント設計書 | [画面別の索引](components/INDEX.md) |

## データとCLIの関係

yokeの管理データはこのMac内に保存します。モデルの実行と認証には、利用者が導入したCLIを使います。CLIによるモデルサービスへの通信は、そのCLIの設定に従います。

取得できない値は「未取得」として扱い、0と区別します。アカウント全体の利用枠・履歴と、各セッションで観測した使用量は合算しません。[保存と権限の説明](09-security-and-operations.md)も確認してください。

## 仕様と設計の一覧

| 資料 | 読む目的 |
| --- | --- |
| [00-product-and-scope.md](00-product-and-scope.md) | 製品とV1の境界 |
| [01-functional-requirements.md](01-functional-requirements.md) | 要件IDと優先度 |
| [02-screens-and-flows.md](02-screens-and-flows.md) | UIと操作フロー |
| [03-architecture.md](03-architecture.md) | 技術アーキテクチャ図・起動と端末のシーケンス図・表示と保存のデータフロー図 |
| [04-data-and-events.md](04-data-and-events.md) | ER図・観測データのフロー・ドメインとイベント集約 |
| [05-cli-adapters.md](05-cli-adapters.md) | Claude Code / Codexの連携 |
| [06-usage-and-dashboard.md](06-usage-and-dashboard.md) | トークン、利用枠、費用の意味 |
| [07-memory-and-rules.md](07-memory-and-rules.md) | メモリ・指示の管理 |
| [08-skills-and-profiles.md](08-skills-and-profiles.md) | スキルと実行設定 |
| [09-security-and-operations.md](09-security-and-operations.md) | 保存・権限・障害と運用 |
| [10-implementation-plan.md](10-implementation-plan.md) | 現在の開発・検証の進め方 |
| [11-acceptance-and-testing.md](11-acceptance-and-testing.md) | 受け入れ条件 |
| [11-acceptance-results.md](11-acceptance-results.md) | 受け入れ条件ごとの検証結果と、確認した環境 |
| [12-references.md](12-references.md) | 公式資料と確認範囲 |
| [13-decisions-and-open-questions.md](13-decisions-and-open-questions.md) | 既定値、実装時の判断（DEC）の書き方と探し方、未検証事項 |
| [adr/](adr/TEMPLATE.md) | 実装時の判断記録（MADR形式、1件1ファイル `DEC-YYYYMMDD-短い名前.md`。DEC-20261215-madr-records） |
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
| [25-task-orchestration.md](25-task-orchestration.md) | （実装済み・実環境の確認が残り）管理実行（タスクの委任と完了判定）の実装手順と状態。役割分担、実装順、次に確かめること |
| [generated/tauri-commands.md](generated/tauri-commands.md) | 実装から生成するTauriの全引数 |
| [generated/component-findings.md](generated/component-findings.md) | 未チェック項目から生成する未解決一覧 |
| [components/](components/INDEX.md) | コンポーネント設計書：全ページの領域・要素の ID・呼び名・コード・状態と点検メモ（DEC-20261212-component-design-docs） |

参照データ： [イベント契約](../contracts/normalized-event.schema.json)、[DBマイグレーション](../crates/yoke-core/src/persistence/migrations/)、[イベント例](../examples/events.jsonl)、[プロファイル例](../examples/profile.json)。

外観： [撮影時点を明記した参考画面](screenshots/README.md)。現行の操作・状態は仕様とコンポーネント設計書を参照。開発は [CONTRIBUTING.md](../CONTRIBUTING.md)、利用条件は [LICENSE](../LICENSE)、脆弱性の窓口は [SECURITY.md](../SECURITY.md)。
