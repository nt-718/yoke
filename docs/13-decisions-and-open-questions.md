# 判断記録と未確定事項

判断記録は、変更の理由と確認した範囲をたどる入口です。個別のADRは当時の記録として読み、後続の変更・置き換えと、現在の仕様を合わせて確認します。

## 先に押さえること

- 日付は判断の時点、statusは記録上の状態です。採用済みでも後続ADRが一部を変更する場合があります。
- amends / amended-byは変更の前後、relatedは関連資料です。関連だけでは置き換えを意味しません。
- 各ADRのHTMLには前後の関係と「背景→決定→影響」への案内を表示します。

## 判断の経緯と現行仕様

![判断の経緯と現行仕様](diagrams/decision-reading.svg)

例：初期のエージェント設定の判断を読むときは、後で変更したDEC-20261219-agents-behavior-knowledge-projectなども確認します。記録上の採用と現在の動作を同一視しません。

## 初期仕様の判断（履歴）

以下は実装開始前の判断。現在の製品名はyokeで、表示言語はmacOSに従う日英対応。現行の既定値と制約は [製品範囲](00-product-and-scope.md) と [現在の制約と検証範囲](#現在の制約と検証範囲) を参照する。初期案と異なる実装判断はDECに残す。

| ID | 決定 | 理由 |
| --- | --- | --- |
| ADR-01 | 仮称Agent Harbor、日本語UI | 会話中の完成イメージを継承 |
| ADR-02 | macOS 14+、Apple Siliconから | ユーザーのMac利用を初期対象にする |
| ADR-03 | Tauri 2/Rust/React/TS/xterm.js/SQLite | 既存の端末エンジンとWeb UIを使う |
| ADR-04 | 単一ユーザー、ローカル保存 | 最初の運用と認証を簡潔に保つ |
| ADR-05 | Claudeの詳細観測から先行 | 正式なhooks/status line/OTelで拡張しやすい |
| ADR-06 | CodexはPTYとaccount読取を分離 | 別serverのthreadを同じ会話と誤認しない |
| ADR-07 | Task/Session/Runを分離 | 人の完了判断・会話再開・プロセス寿命が異なる |
| ADR-08 | 知識は原本と配置先を分ける | 既存ファイルとアプリ編集の競合を扱う |
| ADR-09 | 推定費用はUSD、確定請求は対象外 | 不明な換算や契約条件を捏造しない |
| ADR-10 | R0〜R3をV1、R4は将来 | 作り切る範囲と拡張を明確にする |

## 環境が変わるときに確認する事項

- Node/Rust/フロントライブラリの実際の互換版。
- CLI version、OS、導入位置、認証形態と利用可能なcapability。
- Claudeのhook merge、status line wrapper、OTel resource attributeとtemporality。
- Codex app-serverのinitializeとaccount各methodの実schema。
- PTY/通知/ウィンドウ終了のmacOS挙動（認証はCLIに任せる）。
- xterm/WebViewクラッシュ時に保持できる端末表示範囲。

これらは、通常は調査して進める実装判断。ユーザーに同じ確認を繰り返すための保留リストではない。契約情報・外部公開等の新しい判断が本当に必要な場合のみ質問する。

## 判断記録の書き方（ADR形式）

実装時の判断は1件1ファイルで `docs/adr/DEC-YYYYMMDD-短い名前.md` に書く。ID は日付と短い名前（英小文字・数字・ハイフン）で、並行するブランチでも重ならない。形式は [MADR](https://adr.github.io/madr/) 4.0 に合わせた [docs/adr/TEMPLATE.md](adr/TEMPLATE.md)（[DEC-20261215-madr-records](adr/DEC-20261215-madr-records.md)、[DEC-20261226-append-free-docs](adr/DEC-20261226-append-free-docs.md)）。見出しは英語、本文は日本語で書く。

- **front matter**：`status`（proposed／accepted／rejected／deprecated／superseded by DEC の ID）と `date`（YYYY-MM-DD）は必須。任意で `amends`・`amended-by`・`related`（`[DEC の ID, …]` の形）。
- **見出し**：`Context and Problem Statement`（背景）と `Decision Outcome`（決定）は必須。任意で `Decision Drivers`・`Considered Options`・`Pros and Cons of the Options`・`More Information`。この順に並べる。検証は `Decision Outcome` の下の `### Confirmation`、確かめていないことは `More Information` の下の `### Unverified Points and Constraints`。
- **前の判断の一部を変えるとき**：新しい判断の `amends` に前の ID を書き、前の判断の `amended-by` に新しい ID を足す（status は accepted のまま）。全体を置き換えるなら、前の判断を `superseded by DEC の ID` にする。
- **検査**：`npm run check:docs` が、front matter・見出しの順・`amends` と `amended-by` の往復・ID の形と日付を確かめる。

## 判断記録の探し方

一覧はファイルから都度作る。手で足す表は持たない。

```bash
npm run decisions                              # 全件（ID・日付・題名・後で変更した判断）
npm run decisions -- スマホ 通知                # 本文まで含めて、すべての語を含むもの
npm run decisions -- --unverified スマホ        # 当たった判断の「未確認・制約」
```

HTMLでは [資料一覧](guide-map.md) の分類「判断記録」から絞り込める。

初期確認環境（2026-11-25）：macOS 15.4.1 / Apple Silicon（arm64）、Node 24.4.1、Rust 1.100.0、Claude Code 2.1.248（`~/.local/bin/claude`）、Codex CLI 0.148.0（`/opt/homebrew/bin/codex`、ChatGPT plus認証）、git 2.39.5。以後の確認は各DECに記録する。


## 現在の制約と検証範囲

「未確認」は各ADRと [検証結果](11-acceptance-results.md) にある。後の検証で解消した項目を、現在も未確認だと一括で案内しない。

| 対象 | 現在の境界 |
| --- | --- |
| CLIの機能差 | 検出版・capability・受信状況を表示する。外部CLIの全バージョン・契約で同じ機能を保証しない |
| 認証と秘密値 | CLIの認証を使う。Keychain登録・秘密値のenv注入は提供しない |
| Codex | PTYの会話と補助app-serverのアカウント情報を分ける。詳細状態の取得可否はrunのfeaturesに従う（DEC-20261212-feature-based-ui） |
| 実行の寿命 | ホスト内のSupervisor。アプリを完全終了した後やスリープ中の継続は保証しない。シェルのプロセスは再起動をまたいで復元しない |
| 文書の検査 | 参照・見出し、生成IPC引数、図の構文・SVG、Schema、現行DB/ERを検査する。操作結果や実CLIの応答は別のテストで確認する |
| バイナリ配布 | ローカルビルドは署名・公証なし。リリースごとのmacOS・認証済みCLIの確認を記録する |

課題の一覧は [未解決のコンポーネント点検メモ](generated/component-findings.md)。将来計画は [保留中のV2案](17-v2-extension-plan.md)。公開用ソースは [公開手順](21-open-source-release.md)。
