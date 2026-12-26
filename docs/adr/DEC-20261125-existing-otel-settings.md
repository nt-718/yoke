---
status: accepted
date: 2026-11-25
---

# DEC-20261125-existing-otel-settings：OTel既存設定

## Context and Problem Statement

既存の転送先を黙って置き換えない

## Decision Outcome

採用：「既存のOTel exporter設定があれば、既定ではトークン計測を行わず警告を出す」。理由：既存の転送先を黙って置き換えないため。

ユーザー設定のenvまたはプロセス環境にOTEL exporter設定がある場合、既定ではトークン計測を行わず警告を出す。起動前に明示的に許可した場合のみ、そのセッションだけyokeへ送る
