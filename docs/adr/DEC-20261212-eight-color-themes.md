---
status: accepted
date: 2026-12-12
amends: [DEC-20261128-color-themes-and-transparency]
---

# DEC-20261212-eight-color-themes：配色テーマを8つに（Tokyo Night・Rosé Pine・Everforest・GitHub を追加）

## Context and Problem Statement

ユーザーのメモ「カラーテーマの追加」、依頼「このアプリのテーマカラーを充実させたい」（2026-12-12）。方向を尋ね、「配色テーマを増やす」を選んだ（アクセント色の選択・自作の配色の読み込みは選ばなかった）。追加する配色は Tokyo Night・Rosé Pine・Everforest・GitHub の4つ。

## Considered Options

- 配色テーマを4つ足す（採用）
- アクセント色だけを選べるようにする
- 自作の配色（JSON）を読み込む
- Dracula・Nord などライトの公式版が無い配色を足す

## Decision Outcome

採用：「配色テーマに Tokyo Night・Rosé Pine・Everforest・GitHub を足す」。理由：テーマカラーを充実させる方向として、ユーザーが「配色テーマを増やす」を選んだため。

**追加した配色**：DEC-20261128-color-themes-and-transparency の仕組み（`src/shared/palettes.json` に基本の色だけを持ち、部品の色は `palette.ts` で計算）のまま、データだけを足す。どれも MIT ライセンスの公開配色で、ダーク／ライトの両方を持つ。並びは既存の4つの後ろ。

| ID | 名前 | ダーク | ライト | 元 |
| --- | --- | --- | --- | --- |
| `tokyonight` | Tokyo Night | Night | Day | folke/tokyonight.nvim |
| `rosepine` | Rosé Pine | Main | Dawn | rose-pine/rose-pine-theme |
| `everforest` | Everforest | Medium | Medium | sainnhe/everforest |
| `github` | GitHub | Dark Default | Light Default | primer/github-vscode-theme |

**色の割り当て**：背景・サイドメニュー・選択行・端末の16色は公式の値。状態の色は「承認待ち」を橙／黄、「完了」を緑に当てる。Rosé Pine には緑が無いので、完了は foam（淡い青緑）、強調（アクセント）は iris（紫）、識別色の紫の枠は rose にした。

**読みやすさ**：DEC-20261128-color-themes-and-transparency と同じ基準（文字に使う色は背景・サイドメニュー・選択行に対して4.5:1以上、本文は7:1以上）。届かない色は、ダークは白へ、ライトは黒へ、届くまで1%ずつ寄せた（色相は保つ）。GitHub と Rosé Pine（ダーク）はほぼ公式のまま。Tokyo Night Day・Everforest Light・Rosé Pine Dawn は元が淡いので、文字色を20〜45%濃くしている（DEC-20261128-color-themes-and-transparency で Catppuccin Latte を寄せたのと同じ扱い）。端末の16色は公式のまま（検査の対象外。既存の配色と同じ）。

**出典の文字**：見本にマウスを載せると出る出典（`source`）が日本語だけだったので、8つとも `リポジトリ · MIT · 種類` の言語に依らない書き方にした。

**互換性**：設定値 `palette` の検証（Rust）は palettes.json の ID を読むので、新しい ID をそのまま受け付ける。既存の設定・DB スキーマ・IPC の形は変わらない。

### Consequences

- 悪い点：Tokyo Night Day・Everforest Light・Rosé Pine Dawn は元が淡いので、文字色を公式より20〜45%濃くしている。

### Confirmation

- vitest：`palette.test.ts`（全8配色の形式・コントラスト・ペンギンの体・並び）、`src/shared` の全テスト。
- Rust：`domain::appearance` の `palettes_are_loaded_and_have_both_modes`（8つ・新しい ID・背景色）、結合テスト `appearance_settings_are_validated`。
- 画面：`npm run build:web` の CSS に各配色の CSS 変数をルート要素へ当てた見本ページを、ヘッドレス Chrome でダーク・ライトとも撮った（サイドメニュー・選択行・承認待ち／失敗／実行中／完了・送信ボタン・差分・端末の色）。Chrome で確かめたもので、実アプリ（WKWebView）ではない。

## Pros and Cons of the Options

### Dracula・Nord などライトの公式版が無い配色を足す

- 悪い点：ダーク／ライトの両方を持つという DEC-20261128-color-themes-and-transparency の前提に合わない。

## More Information

- 変更する判断：[DEC-20261128-color-themes-and-transparency](DEC-20261128-color-themes-and-transparency.md) の一部（デザインの数）

### Unverified Points and Constraints

- 実アプリでの切替（設定・コマンドパレット）、ウィンドウの背景色（Rust 側）、背景透過との組み合わせは確かめていない。
- 端末の16色はコントラストを検査していない（既存の配色と同じ）。Everforest Light などは端末の色が淡い。
