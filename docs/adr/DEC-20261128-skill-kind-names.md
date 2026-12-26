---
status: accepted
date: 2026-11-28
amended-by: [DEC-20261226-library-two-columns]
---

# DEC-20261128-skill-kind-names：スキルの種類の表示名を「原本がどこにあるか」で呼ぶ

## Context and Problem Statement

確認：tsc・vitest・Rust全テスト

## Considered Options

- 作成／既存フォルダ／外部管理で呼ぶ（採用）
- 保存先で呼ぶ
- 使い方で呼ぶ

## Decision Outcome

採用：「作成／既存フォルダ／外部管理」（managed＝「yokeで作成」、native_reference＝「既存のフォルダ」、vendor＝「外部管理（編集不可）」）。

ユーザー指摘「名前が分かりにくい」。提示した3案（作成／既存フォルダ／外部管理、保存先で呼ぶ、使い方で呼ぶ）から1つ目を選択。

**表示名**：managed＝「yokeで作成」、native_reference＝「既存のフォルダ」、vendor＝「外部管理（編集不可）」。種類の絞り込みのボタンに説明（原本の場所・編集の可否）を付ける。メモリ・ルールの「既存ファイル（参照）」とそろえ、原本の欄は「yokeで作成（Markdown）」。yoke-cli の一覧・詳細の「種類」も同じ表示名（`--kind` の値 managed/native/vendor と内部の値・IPC・DBは変えない）。「複製（yokeにコピーして編集）」、作成ダイアログの題は「スキルを作成」
