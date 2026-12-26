---
status: accepted
date: 2026-12-06
amends: [DEC-20261126-activity-history-per-request, DEC-20261205-right-panel-and-changes-pane]
---

# DEC-20261206-activity-history-in-menu：活動履歴を右パネルからペインの「⋯」へ移す

## Context and Problem Statement

[docs/18](../18-usability-plan.md) §3.5 の4（効果の薄い機能）：セッションの右パネルの「変更／履歴」の「履歴」（活動履歴。依頼ごとのツールの呼び出し・承認を待った時間・所要時間）は、チャットの表示と内容が重なる。右パネルを開くたびにタブを選ぶ手間もある。ユーザーが 2026-12-06 に「ペインの⋯へ移す」を選んだ。

## Considered Options

- 活動履歴をペインの「⋯」→「活動履歴」のダイアログへ移す（採用）
- 活動履歴を外す
- 右パネルのタブとして残す

## Decision Outcome

採用：「右パネルはタブをやめ、活動履歴はペインの「⋯」→「活動履歴」のダイアログで開く」。理由：右パネルの「履歴」はチャットの表示と内容が重なり、右パネルを開くたびにタブを選ぶ手間もあったため（ユーザーが「ペインの⋯へ移す」を選んだ）。

右パネルはタブをやめ、変更の一覧と Git の操作だけにする。活動履歴はペインの「⋯」→「活動履歴」で、ダイアログ（広い幅）として開く。中身・データの取り方（会話ログ＋yoke の観測、稼働中は3秒ごとに読み直す）は DEC-20261126-activity-history-per-request のまま変えない。起動の詳細（DEC-20261205-right-panel-and-changes-pane で「⋯」→「詳細」へ移した）と並べる。

### Confirmation

- `tsc --noEmit`・`check:i18n` PASS。表示の整形の単体テスト（`activityView.test.ts`）は変更なし。
- GUI（2026-12-06、検証用のリリースビルド `app.yoke.uxrel`・一時の HOME とデータ・fixture CLI、AX で操作）：右パネルはタブがなく、変更と Git の操作だけ。ペインの「⋯」に「活動履歴」（「詳細」の上）があり、押すとダイアログで依頼・ツールの呼び出し・承認を待った時間・CLI の起動が出た。

## Pros and Cons of the Options

### 活動履歴を外す

- 悪い点：承認を待った時間・所要時間はチャットには出ない。

### 右パネルのタブとして残す

- 悪い点：右パネルを開くたびにタブを選ぶ手間が残る。

## More Information

- 変更する判断：[DEC-20261126-activity-history-per-request](DEC-20261126-activity-history-per-request.md) の表示場所（右パネルの「履歴」タブ）、[DEC-20261205-right-panel-and-changes-pane](DEC-20261205-right-panel-and-changes-pane.md) の右パネルのタブ

### Unverified Points and Constraints

- `docs/screenshots` の「右パネル：履歴」は 2026-11-30 時点の画像のまま（撮り直していない）。
