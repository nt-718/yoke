---
status: accepted
date: 2026-11-28
amends: [DEC-20261127-no-title-bar]
---

# DEC-20261128-hide-window-buttons：タイトルバーと閉じる・最小化・全画面のボタンを隠す

## Context and Problem Statement

ユーザー指示（B）。

## Considered Options

- B：`titleBarStyle: Overlay`＋題名とボタンも隠す（採用）
- A：Overlay でボタンは残す
- C：`decorations: false`

## Decision Outcome

採用：「B：Overlay＋ボタンも隠す」。理由：ユーザー指示「上の yoke というヘッダーと左の閉じるボタンなどを表示しない」に合い、C と違い角丸・影・端のリサイズは macOS のまま残るため。

ユーザー指示「上の yoke というヘッダーと左の閉じるボタンなどを表示しない」で、提示した3案（A：Overlayでボタンは残す、B：Overlay＋ボタンも隠す、C：`decorations: false`）からBを選択。

**方式**：ウィンドウを `titleBarStyle: Overlay`（内容を上端まで広げ、タイトルバーを透明に）＋題名を隠し、NSWindowの標準ボタン（閉じる・最小化・拡大）を `setHidden`。Cと違い角丸・影・端のリサイズはmacOSのまま残る。Tauri 2.12 には題名・ボタンを実行時に隠すAPIがないため、Tauri/taoと同じ版の `objc2-app-kit`（NSWindow・NSButton等の機能だけ）でメインスレッド上で操作する（`set_title_bar_style` の後に同じイベントループの順で当たる）。

**設定**：`windowTitleBarHidden`（既定 true。ユーザーの依頼を既定にした）。設定「表示」のトグルとコマンドパレット「表示: タイトルバーの表示の切替」で戻せ、再起動なしで切り替わる（`ui_apply_appearance` で当てる。起動時のちらつきを避けるため `tauri.conf.json` も Overlay・hiddenTitle にし、起動時にRustが設定から当て直す）。

**移動**：タイトルバーがないため、隠しているときだけ サイドメニューの上端（ロゴの行）・サイドメニューを閉じたときの細い列・ワークスペースのタブの並び・各画面の見出し行（`PageHead`）を Tauri のドラッグ領域（`data-tauri-drag-region="deep"`：ボタン・入力欄・タブ等の上では動かさない）にした。ダブルクリックで拡大。capabilityに `core:window:allow-start-dragging`・`allow-internal-toggle-maximize` を追加（ウィンドウの移動・拡大だけ）。

**操作の代わり**：閉じる＝⇧⌘W（既存）・最小化＝⌘M（既存）、「ウインドウ」メニューに「拡大／縮小」「フルスクリーンにする（⌃⌘F）」を追加。画面最上部のmacOSのメニューバーはアプリから消せない（対象外）

### Consequences

- 悪い点：Tauri 2.12 には題名・ボタンを実行時に隠す API がないため、`objc2-app-kit` で NSWindow を直接操作する。
- 悪い点：タイトルバーがないため、ウィンドウを動かすドラッグ領域を別に設ける。閉じる・最小化はキー（⇧⌘W・⌘M）で行う。
- 悪い点：画面最上部の macOS のメニューバーはアプリから消せない。

### Confirmation

Rust（`window_look` の既定と切替1件、結合テストに設定の既定と型の検証）、clippy・fmt・tsc・vitest 136件 PASS。GUI実機（検証用ビルド＋一時データ）：初回起動からタイトルバー・ボタンなしで内容が上端まで広がる、ロゴの行・ダッシュボードの見出し行の空いた所のドラッグでウィンドウが動く、ナビのボタンの上からは動かない、設定のトグルで再起動なしにタイトルバーとボタンが戻る／隠れる、表示中はロゴの行で動かない、オフのまま再起動するとタイトルバー付きで起動する、「ウインドウ」メニューに「拡大／縮小」「フルスクリーンにする」がある。ユーザーの `tauri dev` の画面でもタイトルバーが消えたことを確認。

## Pros and Cons of the Options

### A：Overlay でボタンは残す

- 悪い点：閉じるボタンなどが残り、ユーザー指示に合わない。

### C：`decorations: false`

- 悪い点：B と違い、角丸・影・端のリサイズが macOS のまま残らない。

## More Information

- 変更する判断：[DEC-20261127-no-title-bar](DEC-20261127-no-title-bar.md) の一部

### Unverified Points and Constraints

ドラッグ領域のダブルクリックでの拡大、フルスクリーンの出入り後もボタンが隠れたままか、ワークスペースのタブの並びからのドラッグ、配布用ビルド（yoke.app）。アシスタントのパネルの見出し（右上）はドラッグ領域にしていない（並行して作業中の変更のため触れていない）
