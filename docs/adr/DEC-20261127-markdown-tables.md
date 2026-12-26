---
status: accepted
date: 2026-11-27
---

# DEC-20261127-markdown-tables：Markdownの表（GFM）

## Context and Problem Statement

ユーザー要望（memo）：mdプレビューのテーブル形式が崩れている。原因は `react-markdown` がCommonMarkだけを解釈し、GFMの表を段落として描画していたこと。

## Decision Outcome

採用：「共通の `Markdown` に `remark-gfm` を入れる」。理由：`react-markdown` がCommonMarkだけを解釈し、GFMの表を段落として描画していたため。

共通の `Markdown`（会話・メモリ/ルールのプレビュー）に `remark-gfm`（4.0.1）を入れ、表・取り消し線・タスクリスト・URLの自動リンクを描画する。表は `.md-table` で囲み、ペインより広ければ表の中で横にスクロールする（セルは60chで折り返し、上揃え）。タスクリストのチェックボックスは表示だけ。HTMLは引き続き解釈しない（`skipHtml`）。リンクは外部ブラウザで開くだけ

### Confirmation

vitest（表・右寄せ・取り消し線・タスクリスト・HTMLを解釈しない）
