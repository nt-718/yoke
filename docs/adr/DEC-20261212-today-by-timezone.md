---
status: accepted
date: 2026-12-12
---

# DEC-20261212-today-by-timezone：ダッシュボード・使用量の「今日」は、設定のタイムゾーンの日付で決める

## Context and Problem Statement

公開前の Issue #7（設計書 02-dashboard 点検メモ 10・08-usage 点検メモ 4）。画面は Mac の日付（`localDate`）を期間の `range` に入れ、Rust は設定のタイムゾーン（`timezone`。既定 Asia/Tokyo）でその日の 0:00〜翌 0:00 を数えていた。Mac と設定のタイムゾーンが違うと、日付の変わり目の前後で「今日」が1日ずれていた（例：設定が Asia/Tokyo で Mac が UTC なら、日本時間 0:00〜9:00 の間は「今日」が前日の集計になる）。

## Considered Options

- 画面の「今日」も設定のタイムゾーンで決める（採用）
- Rust に「直近N日」を渡して日付を Rust で決める

## Decision Outcome

採用：「画面の「今日」も設定のタイムゾーンで決める」。理由：Rust の集計はもともと設定のタイムゾーンで境目を数えており、Mac と設定のタイムゾーンが違うと「今日」が1日ずれていたため。

画面の「今日」も設定のタイムゾーンで決める。

- `shared/format.ts` に `dateInZone(timeZone, date)` を足した。`Intl.DateTimeFormat` でそのタイムゾーンの年月日を出す。未指定・不正なら Mac の日付に戻す。
- `shared/today.ts` › `useToday()`：`settings_get` の `timezone` で今日を返す。設定を読めるまでは Mac の日付。
- ダッシュボードの期間（今日・7日・30日）と、使用量の既定の期間（今日までの7日）がこれを使う。使用量では、利用者が日付を選び直すまでは、設定の読み込みに合わせて既定を直す。
- Rust の集計（`parse_range`）は変えない。もともと設定のタイムゾーンで境目を数えている。

### Confirmation

- Web（unit）：`format.test.ts`：同じ時刻で Asia/Tokyo と America/Los_Angeles の日付が違うこと、UTC の年末、未指定・不正なタイムゾーンは Mac の日付になること。

## Pros and Cons of the Options

### Rust に「直近N日」を渡して日付を Rust で決める

- 悪い点：使用量の日付欄は日付そのものを持つ必要があり、画面と Rust の両方を変えることになる。

## More Information

### Unverified Points and Constraints

- GUI での実機の確認（Mac と設定のタイムゾーンを変えて、日付の変わり目の前後を見る）はしていない。
- 設定を読めるまでの一瞬は Mac の日付で問い合わせ、読めたら設定の日付で問い合わせ直す。2つの日付が違うときだけ、最初の結果が一瞬出ることがある。
- `Intl` と chrono-tz のタイムゾーン名がずれた場合は、Mac の日付に戻る（境目は Rust の設定のまま）。
