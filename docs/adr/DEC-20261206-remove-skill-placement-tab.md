---
status: accepted
date: 2026-12-06
amends: [DEC-20261126-skill-usage-state]
---

# DEC-20261206-remove-skill-placement-tab：スキルの「配置」タブを外し、概要の利用状態の行から操作する

## Context and Problem Statement

[docs/18](../18-usability-plan.md) §3.5 の7（効果の薄い機能）：スキルを CLI のフォルダ（`~/.claude/skills` など）へコピーする「配置」は、2026-11-28 の棚卸しで使われておらず（0回）、エージェントの「必要なときだけ」（[DEC-20261205-layered-knowledge](DEC-20261205-layered-knowledge.md)。セッションごとにスキルとして渡す）と役目が重なる。一方、スキルの詳細には「配置」タブがあり、概要の「利用状態」にも同じ「配置」ボタンがあって、入口が2つあった。ユーザーが 2026-12-06 に「残して目立たなくする」を選んだ。

## Considered Options

- 「配置」タブを外し、概要の利用状態の行から操作する（採用）
- 配置を画面から外し yoke-cli だけにする

## Decision Outcome

採用：「スキルの詳細の「配置」タブを外し、概要の「利用状態」の行から操作する」。理由：配置は使われておらず、「配置」タブと概要の「配置」ボタンの入口が2つあったため（ユーザーが「残して目立たなくする」を選んだ）。

スキルの詳細から「配置」タブを外す。今配置しているもの（パス・版・状態）と「外す」は、概要の「利用状態」の CLI の行の下に出す。外したもの・新しい版に置き換わった前の版（状態 `outdated`）は履歴なので出さない（以前のタブでは「古い版」として並んでいた）。「配置」（未配置のとき）と配置し直し（`redeploy`）は、同じ行のボタンから配置のダイアログを開く。前に「配置」タブを選んでいた場合は概要を開く。

配置の機能（計画→確認→適用、外部で変更されたコピーを上書きしない、外すとコピーを yoke の管理領域へ移す）と `yoke-cli skill deploy`・`undeploy` は変えない（AC-34・35 はそのまま）。

### Consequences

- 悪い点：外したもの・新しい版に置き換わった前の版（状態 `outdated`）は出なくなる（以前のタブでは「古い版」として並んでいた）。

### Confirmation

- `tsc --noEmit`・`check:i18n` PASS。
- GUI（2026-12-06、検証用のリリースビルド `app.yoke.uxrel`・一時の HOME とデータ・fixture CLI、AX で操作）：スキルの詳細のタブは概要・編集・プレビュー・ファイル・履歴・互換性・呼出。yoke-cli のスキルを Claude Code（検証用の HOME の `~/.claude/skills`）へ配置すると、Claude Code の行の下に「~/.claude/skills/yoke-cli r1 外す」が出た。「外す」でコピーが消え、行は「未配置」「配置」に戻った。最初の版では外した後も「古い版」の行が残ったので、今配置しているものだけを出すように直した。

## Pros and Cons of the Options

### 配置を画面から外し yoke-cli だけにする

- 悪い点：yoke-cli のスキルを足した後に配置先を選ぶ流れが画面で完結しなくなる。

## More Information

- 変更する判断：[DEC-20261126-skill-usage-state](DEC-20261126-skill-usage-state.md) の画面（スキルの詳細の「配置」タブ）

### Unverified Points and Constraints

- 配置の履歴（外したもの・前の版）は画面に出なくなった（DB には残る）。
