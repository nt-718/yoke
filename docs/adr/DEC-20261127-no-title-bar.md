---
status: accepted
date: 2026-11-27
amends: [DEC-20261126-editor-style-controls]
amended-by: [DEC-20261128-hide-window-buttons, DEC-20261129-side-menu-collapsed-icons, DEC-20261202-penguin-status-icon]
---

# DEC-20261127-no-title-bar：タイトルバーをなくす

## Context and Problem Statement

ユーザー要望：ヘッダーの戻るボタン・`yoke:~/ワークスペース`・検索窓はなくてよい。その分上に詰めて画面を広く使いたい。続けて「サイドバーを閉じると開き直せない」。

## Considered Options

- 本体上部のタイトルバーを外し、サイドメニューのトグルを左上の同じ位置に出す（採用）
- サイドメニューの開閉のトグルをステータスラインの左端に出す

## Decision Outcome

採用：「本体上部のタイトルバーを外して本体を上端まで使い、サイドメニューの開閉のトグルは開閉どちらでも左上の同じ位置に出す」。理由：上に詰めて画面を広く使いたい、サイドバーを閉じると開き直せない、というユーザーの要望のため。

本体上部のタイトルバー（戻る／進む・パンくず `yoke:~/画面名`・中央のクイックオープン欄）を外し、本体を上端まで使う（DEC-20261126-editor-style-controlsのタイトルバーを置き換え）。戻る／進む（⌘[ ⌘]）・クイックオープン（⌘P、ステータスラインの「⌘P 移動」）・コマンドパレットはキーとステータスラインで残す。**サイドメニューの開閉**（DEC-20261127-side-menu-icons）：トグルは開いていても隠していても左上の同じ位置に出す。表示中は `> yoke` の行の左端、隠しているときは幅30pxの細い列（`nav-rail`）だけを残してその上端に置く（⌘Bは従来どおり）。最初はステータスラインの左端に出したが、閉じた後に開き直す場所が分からなかったため改めた。ネイティブのタイトルバー（macOSの信号ボタンの行）は残す。タイトルバーの高さ（34px）を前提にしていた受信箱（`.drawer`）は上端0からにし、外側のクリックで閉じるようにした（ステータスラインの開閉ボタンは除く）

### Confirmation

`tsc --noEmit`・vitest・`build:web` PASS。IPCをモックしたヘッドレスChromeで、閉じる→細い列のトグルで開き直す、トグルの位置が開閉で同じ（左上0,0・30×34px）ことを撮影して確認。Tauri実機は未確認

## Pros and Cons of the Options

### トグルをステータスラインの左端に出す

- 悪い点：閉じた後に開き直す場所が分からなかった（最初はこの形で出した）。

## More Information

- ステータスの補足：採用（一部を [DEC-20261128-hide-window-buttons](DEC-20261128-hide-window-buttons.md)・[DEC-20261129-side-menu-collapsed-icons](DEC-20261129-side-menu-collapsed-icons.md)・[DEC-20261202-penguin-status-icon](DEC-20261202-penguin-status-icon.md) で変更）
- 変更する判断：[DEC-20261126-editor-style-controls](DEC-20261126-editor-style-controls.md) の一部
