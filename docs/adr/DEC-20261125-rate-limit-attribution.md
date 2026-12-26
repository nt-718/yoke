---
status: accepted
date: 2026-11-25
---

# DEC-20261125-rate-limit-attribution：利用枠の帰属

## Context and Problem Statement

実機で未識別と識別済みの二重表示が起きたため修正。別アカウントへ根拠なく割り当てない

## Decision Outcome

採用：「status lineの `rate_limits` は、OTelでアカウントを識別できた後に記録する」。理由：実機で未識別と識別済みの二重表示が起きたためで、別アカウントへ根拠なく割り当てないため。

Claudeのstatus line `rate_limits` は、OTelの `user.account_uuid` でアカウントを識別できた後に記録する。OTel有効のrunでは起動後60秒まで記録を保留し、識別できなければ「アカウント未識別」として記録。窓長は `five_hour`=300分、`seven_day`=10080分（窓名に基づく）
