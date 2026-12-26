---
status: accepted
date: 2026-11-25
amended-by: [DEC-20261202-confirm-mode-switch]
---

# DEC-20261125-claude-integration：Claude連携

## Context and Problem Statement

（記録なし）

## Decision Outcome

採用：「起動ごとに `--settings` でhooksとstatusLineを追加し、OTelは環境変数で指定する」。

起動ごとに `--settings <runtime/<run>/claude-settings.json>`（0600）でhooksとstatusLineを追加し、OTelは環境変数（metricsのみ、`OTEL_EXPORTER_OTLP_METRICS_*`、`x-yoke-token`ヘッダ、`yoke.run_id` resource attribute）で指定。既存の設定ファイルは書き換えない

### Confirmation

**実機で確認**：既存のユーザーhooks（8件）と併存し、Stop hookが「0/2」で両方実行された＝`--settings`のhooksは置換でなく追加。登録するhookイベントは実行ファイル内の文字列で存在確認したものだけ（未知のイベントで設定エラーを起こさない）

## More Information

- ステータスの補足：採用（OTelのイベント（logs）を権限モードの変化のために [DEC-20261202-confirm-mode-switch](DEC-20261202-confirm-mode-switch.md) で追加）
