---
status: accepted
date: 2026-12-05
amends: [DEC-20261126-editor-style-controls]
---

# DEC-20261205-remove-key-target-indicator：ステータスラインのキーの受け先（NORMAL／INSERT／TERMINAL）の表示を外す

## Context and Problem Statement

ユーザーのメモ「normalやinsertなどの見た目はいらないかも」（2026-12-05 に見直し、方針はお任せ）。ステータスラインの左端に、キー入力の受け先（一覧・入力欄・端末）を NORMAL／INSERT／TERMINAL として色付きで出していた。docs/18 では「vim 風のキーを使う人にだけ出す」予定だった。

## Considered Options

- キーの受け先（NORMAL／INSERT／TERMINAL）の表示を、vim キーの設定に関係なくやめる（採用）
- vim キーがオフのときだけ消す（docs/18 の予定）
- 端末にいるときだけ出す

## Decision Outcome

採用：「キーの受け先（NORMAL／INSERT／TERMINAL）の表示を、vim キーの設定に関係なくやめる」。理由：ユーザーのメモ「normalやinsertなどの見た目はいらないかも」。ほかの出し方では表示の意味を覚える必要が残るため。

**表示をやめる**：vim キーの設定に関係なく出さない。キーの説明（j/k・Esc・⌘0・⌘P など）は「?」のキー一覧にすでにあるので、ホバーの説明も一緒に外す。vim キーがオフのときは、キー一覧に「vim キー：オフ」が出る（既存）。

**変えないもの**：vim キーの設定と既定（オン）、キーの判定（`focusModeOf` は端末・入力欄のキーを横取りしないために使い続ける）。

**片付け**：表示のためだけにあったフォーカスの監視（`focusWatch.ts`）、`.sl-mode` などの CSS、配色の `--mode-normal` を消した。空いた場所には「いまの場所」を出す（[DEC-20261205-show-branch-and-folder](DEC-20261205-show-branch-and-folder.md)）。

### Consequences

- 良い点：空いた場所に「いまの場所」を出せる（[DEC-20261205-show-branch-and-folder](DEC-20261205-show-branch-and-folder.md)）。

### Confirmation

- 型検査、check:i18n、vitest 全件。
- GUI（別の識別子のデバッグ版）：ステータスラインに NORMAL 等が出ず、稼働・対応待ち・アシスタントが並ぶこと。

## Pros and Cons of the Options

### vim キーがオフのときだけ消す（docs/18 の予定）

- 悪い点：表示の意味を覚える必要が残る。

### 端末にいるときだけ出す

- 悪い点：表示の意味を覚える必要が残る。

## More Information

- 変更する判断：[DEC-20261126-editor-style-controls](DEC-20261126-editor-style-controls.md) のステータスラインの「キーの受け先」、docs/18 §3.4 C-12 の「NORMAL などのモード表示は、vim 風のキーを使う人にだけ出す」

### Unverified Points and Constraints

- 端末にフォーカスがあるとき、キーが CLI へ送られることは見た目（カーソルの点滅）で判断する。
