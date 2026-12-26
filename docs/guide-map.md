# 資料を、目的から探す。

使い方を知る、仕組みを調べる、画面のコードを見つける、変更の理由をたどる。読む目的に合う資料を選べる入口です。HTMLでは分類とキーワードで一覧を絞り込めます。

[English](guide-map.en.md)

## どこから読むか

![使い方・仕組み・画面設計・開発検証・判断記録の5つの入口](diagrams/documentation-map.svg)

| 知りたいこと | 最初に読む資料 | 次に進む先 |
| --- | --- | --- |
| 何ができるか、どう使うか | [使い方](22-usage.md)・[製品と範囲](00-product-and-scope.md) | [画面と操作](02-screens-and-flows.md)・[用語集](20-glossary.md) |
| プロセス・データ・CLIの関係 | [アーキテクチャ](03-architecture.md) | [データ](04-data-and-events.md)・[CLI連携](05-cli-adapters.md)・[IPC](14-ipc-contract.md) |
| 数値や知識の扱い | [使用量](06-usage-and-dashboard.md)・[メモリとルール](07-memory-and-rules.md) | [スキルとエージェント](08-skills-and-profiles.md)・[保存と権限](09-security-and-operations.md) |
| この画面の部品とコード | [画面設計の索引](components/INDEX.md) | [撮影した画面の一覧](screenshots/README.md)・各設計書の領域マップ |
| 変更して検証する方法 | [開発手順](../CONTRIBUTING.md)・[変更の進め方](10-implementation-plan.md) | [要件の対応表](15-requirements-traceability.md)・[受け入れ条件](11-acceptance-and-testing.md)・[Leanの検証](../verification/lean/README.md) |
| なぜその仕様になったか | [判断記録の索引](13-decisions-and-open-questions.md) | 各ADRの背景・決定・影響、変更前後の関係 |
| 今後の案と現在の境界 | [保留中のV2案](17-v2-extension-plan.md)・[AI-DLC計画](23-ai-dlc-adoption-plan.md) | [受け入れ条件の検証結果](11-acceptance-results.md) |

## 記録の種類を見分ける

現行の仕様、生成した一覧、将来計画、当時の判断・監査は役割が違います。状態の表示と日付を確認してください。ADRの「採用済み」は記録時点の判断であり、後続の変更がないという意味ではありません。

図と写真は押すと拡大でき、原寸でも確認できます。長い表はIDや名前で絞り込めます。技術資料の本文は主に日本語です。日英の利用ガイドは同じページから切り替えられます。

## すべての資料

HTMLの一覧には、仕様・設計・生成資料・判断記録・編集手順・過去の監査を含めています。AI向けの指示、スキル原本、非公開の作業ログは閲覧用のサイトとは分けて管理します。
