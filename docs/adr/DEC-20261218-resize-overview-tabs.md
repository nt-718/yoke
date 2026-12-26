---
status: accepted
date: 2026-12-18
related: [DEC-20261127-workspace-overview-layouts, DEC-20261202-consistent-workspace-background]
---

# DEC-20261218-resize-overview-tabs：ワークスペースの一覧表示で、タブ同士の大きさをドラッグで変える

## Context and Problem Statement

ユーザーのメモ「タブ同士のリサイズができない」。一覧表示（自動・水平・垂直。DEC-20261127-workspace-overview-layouts）はタブを均等な格子に並べ、タブの中の分割（Divider）と違って境目を動かせなかった。

## Considered Options

- 列・行の境目をドラッグで動かし、ワークスペースに比率を保存する（採用）
- タブごとに大きさを持たせる

## Decision Outcome

採用：「列・行の境目」。理由：格子（CSS grid）の列と行の比率だけを持てば、並べ方が変わってもペイン（xterm）を作り直さずに済む。

**操作**：列・行の境目にハンドルを出す（最終行が埋まらないときは、列のハンドルを最終行の手前で止める）。タブの中の分割と同じく、ドラッグ・ダブルクリックで均等・矢印キー（Home で均等）。ツールチップ「ドラッグでタブの大きさを変更（ダブルクリックで均等）」。

**保存**：ワークスペースの `overview: { cols: number[]; rows: number[] }`。読み込むときに数・値を確かめ、合わなければ均等に戻す。タブの数が変わって列・行の数が変わったら均等から始める。

### Consequences

- 良い点：一覧表示で、見たいタブだけを大きくできる。
- 悪い点：タブを足し引きして列・行の数が変わると、比率は均等に戻る。

### Confirmation

- vitest：layout の overview の比率（読み込みの確かめ・数が変わったとき・保存）。
- 別 identifier のデバッグビルドで、一覧表示に境目（AXSplitter）が出ることを確かめた。ドラッグそのものは画面で確かめていない（HID の入力を使わない）。

## More Information

### Unverified Points and Constraints

- 実機でのドラッグの手触り（最小の大きさ・速さ）は未確認。
