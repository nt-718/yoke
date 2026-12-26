---
status: accepted
date: 2026-11-28
amended-by: [DEC-20261205-no-shadow-when-transparent, DEC-20261212-eight-color-themes]
---

# DEC-20261128-color-themes-and-transparency：デザイン（配色テーマ）の選択と背景透過

## Context and Problem Statement

ユーザー要望（memo）。

## Considered Options

- デザインを配色テーマにする（採用）
- レイアウト・フォント・角の丸みなど形の違うデザインを作る
- 透過中、面ごとに半透明を重ねる

## Decision Outcome

採用：「デザイン＝配色テーマ（Iceberg・Solarized・Gruvbox・Catppuccin、どれもダーク／ライト）と、背景透過の設定」。

memo「このアプリのデザインを選べるように。背景透過もできるように」。**デザイン**＝配色テーマ。Iceberg（既定・従来の見た目）・Solarized・Gruvbox・Catppuccin（ダークはMocha、ライトはLatte）の4つで、どれもダーク／ライトの両方を持つ（配色の設定「システムに合わせる／ダーク／ライト」と組み合わせる）。いずれもMITライセンスの公開配色。レイアウト・フォント・角の丸みなど形の違うデザインは作らない（DEC-20261126-terminal-style-uiの端末風の見た目は共通）。

**色の作り方**：元データは `src/shared/palettes.json`（画面とRustが同じファイルを読む）。基本の色（背景・サイドメニュー・選択行・文字・補足文字2段・状態の6色・端末のANSI 16色）だけを持ち、薄い背景・差分・識別色・スクロールバー等は基本の色から計算する（`palette.ts`）。Icebergは styles.css の手調整の値をそのまま使い、CSS変数を上書きしない。ほかはルート要素のCSS変数を上書きする。

**読みやすさ**：DEC-20261127-light-and-system-themeと同じ基準で、文字に使う色（本文・補足文字・状態の色）は背景・サイドメニュー・選択行に対して4.5:1以上、本文は7:1以上。公式の色が届かないもの（Solarizedの状態の色、Catppuccin Latte等）は明るく／暗く寄せた。承認待ち・失敗等の薄い背景は、その上の文字が4.5:1を下回らない濃さに自動で抑える。vitestで全配色を確かめる。

**背景透過**：設定「背景を透過する」（既定オフ）・「背景の不透明度」（30〜100%、既定85%）・「後ろをぼかす」（既定オン）。ウィンドウは常に `transparent: true` で作り（Tauri 2.12.1以降は macOSPrivateApi が不要）、透過しないときはウィンドウの背景色を不透明にして従来と同じに見せる。透過中はウィンドウの背景を透明にし、WebViewのbodyだけを半透明の背景色で塗る。面ごとに半透明を重ねると奥ほど不透明になるため、背景と同じ色の面（--bg・--panel・--term-bg）は透明、色の違う面（サイドメニュー・選択行・ステータス行）は薄く色を重ねる。ダイアログ・コマンドパレット・メニュー・通知・スラッシュの候補は `--float-bg` で不透明のまま。端末（xterm）も背景を透明にする（xterm.css の黒い下地も透過中は消す）。ぼかしはmacOSの半透明の素材（NSVisualEffectView、UnderWindowBackground）で、ウィンドウが非アクティブでも同じ見た目にする。文字色を反転表示に使っていた `color: var(--bg)` は不透明の `--ib-bg` に変えた。

**ウィンドウ**：限定コマンド `ui_apply_appearance`（引数なし。設定から読む）で外観・背景色・透過・ぼかしを当てる（`ui_set_theme` を置き換え）。起動時はRust側で保存した設定から先に当て、WebViewは最後に使った見た目（ブラウザ保存。旧キーも読む）を描画前に当てる。コマンドパレットにも「表示: デザインを「〜」にする」「表示: 背景透過の切替」。

### Consequences

- 悪い点：公式の色ではコントラストの基準に届かないもの（Solarized の状態の色、Catppuccin Latte 等）は、明るく／暗く寄せている。

### Confirmation

vitest（全配色のコントラスト・形式、CSS変数の上書き、端末の配色、透過時の変数、不透明度の範囲、保存の読込と移行）、Rust（palettes.jsonの読込・背景色・ウィンドウの見た目3件、結合テストに設定の既定と検証）、GUI実機（検証用ビルド：4つのデザインの切替、ダーク／ライト、透過30%ぼかしなしで後ろのウィンドウが透けること（画素のアルファ約0.3）、75%ぼかしあり、端末・コマンドパレット、再起動後も同じ見た目、透過の解除で不透明に戻ること）

## Pros and Cons of the Options

### 面ごとに半透明を重ねる

- 悪い点：奥ほど不透明になる。

## More Information

- ステータスの補足：採用（ぼかしのない透過の影は [DEC-20261205-no-shadow-when-transparent](DEC-20261205-no-shadow-when-transparent.md) で変更。配色は [DEC-20261212-eight-color-themes](DEC-20261212-eight-color-themes.md) で8つに）
