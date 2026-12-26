---
status: accepted
date: 2026-11-25
---

# DEC-20261125-external-change-detection：外部変更の検知

## Context and Problem Statement

実装の単純さと確実性を優先

## Considered Options

- 5秒ごとにmtime→hashで確認する（採用）
- FSEventsで検知する

## Decision Outcome

採用：「登録した知識ファイルを5秒ごとにmtime→hashで確認する」。理由：実装の単純さと確実性を優先したため。

登録した知識ファイルを5秒ごとにmtime→hashで確認（FSEventsは不使用）。保存直前にもhashを再確認
