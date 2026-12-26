---
status: accepted
date: 2026-12-02
amends: [DEC-20261202-frontmatter-table]
---

# DEC-20261202-skill-preview：スキルにプレビューを足し、frontmatter を表で見せる

## Context and Problem Statement

DEC-20261202-frontmatter-table ではスキルを対象外にした（「本文」の編集欄に文字のまま見えるため）。ユーザーから、スキルのページでは見られないのではと指摘があった。スキルは frontmatter が最も大事な種類なのに、整った表示がなかった。

## Decision Outcome

採用：「スキルの詳細に「プレビュー」タブを足し、SKILL.md 全体（frontmatter の表と本文）を出す」。理由：スキルは frontmatter が最も大事な種類なのに、整った表示がなかったため。

- 詳細のタブ「本文」を「編集」にし、隣に「プレビュー」を足す（ルール・メモリと同じ名前）。プレビューは SKILL.md 全体（frontmatter の表と本文）。未保存の編集も反映する。読取専用のスキルでも見られる。
- 「ファイル」で Markdown を開いたときも同じ表示にし、「原文」で文字のままに切り替える。ほかのファイルは今までどおり。
- HTML は解釈しない（表示しない）ので、`<example>` のようなタグで書かれた部分はプレビューに出ない。「編集」「原文」で見る。この Mac のスキルで、そのようなタグを行頭に書いていたのは1件だけだった。

### Consequences

- 悪い点：HTML は解釈しないので、`<example>` のようなタグで書かれた部分はプレビューに出ない（「編集」「原文」で見る）。

### Confirmation

- 型検査・check:i18n・vitest。IPC をモックしたヘッドレス Chrome での表示と切り替え。

## More Information

- 変更する判断：[DEC-20261202-frontmatter-table](DEC-20261202-frontmatter-table.md) の一部（スキルを対象外にした）

### Unverified Points and Constraints

- アプリ本体（WKWebView）での表示。
- プレビューの中の、スキルのほかのファイルへのリンクは開けない。
