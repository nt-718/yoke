---
status: accepted
date: 2026-11-30
amends: [DEC-20261130-html-plugins, DEC-20261130-review-findings]
---

# DEC-20261130-remove-plugins-and-findings：プラグインとレビューの指摘を外す

## Context and Problem Statement

DEC-20261130-html-plugins（プラグイン）は、ユーザーが独自の画面を足せるようにするもので、最初の例はレビューだった。書式や設定の負担が大きく、DEC-20261130-review-findings で本体に実装し直したが、ユーザーはレビューの機能そのものを不要と判断した。レビューがなくなるとプラグインの具体的な使い道がないため、両方とも実装前に戻す（ユーザーの判断、2026-11-30）。

## Considered Options

- プラグインとレビューの指摘を、DEC-20261130-chat-approvals-questions の時点に戻して外す（スキーマ 009 は残し、010 で表を外す）（採用）
- スキーマ 009 も消して戻す

## Decision Outcome

採用：「プラグインとレビューの指摘を、DEC-20261130-chat-approvals-questions の時点に戻して外す」。理由：ユーザーがレビューの機能そのものを不要と判断し、レビューがなくなるとプラグインの具体的な使い道がないため。

**戻す範囲**：コード・画面・yoke-cli・設定・CSP・依存関係・同梱の案内を、DEC-20261130-chat-approvals-questions の時点（a9f118a）に戻す。見本と計画（docs/20）も外す。必要になれば Git の履歴（31e060e・c1150b6）から取り出せる。

**残すもの**：
- スキーマ 009 と 010。ユーザーのデータはすでに v9（指摘は0件）で、009 を消すと「スキーマが新しい」として起動できなくなる。010 で表を外す（v10）。適用の前に自動でバックアップを取る。
- DEC-20261130-html-plugins・DEC-20261130-review-findings の記録（WKWebView での隔離・WebRTC・固まったときの復帰の検証結果を含む）。

**データに残るもの**：`<データ>/plugins/`（入れたプラグインと承認の記録）は消さない。使われない。ワークスペースに残ったプラグインのペインは、空のペインとして開く。

### Consequences

- 良い点：必要になれば Git の履歴（31e060e・c1150b6）から取り出せる。
- 悪い点：`<データ>/plugins/` は消さずに残る（使われない）。

### Confirmation

Rust（新規のDB、v9 からの移行で表がなくなりほかの行が残り、更新前のバックアップに残ること）・vitest・clippy・fmt・型検査・check:i18n。実データ（v9）の写しに 010 のSQLを当て、表だけがなくなり、整合性の検査が通り、タスクとrunの件数が変わらないこと。DB と記録のほかに a9f118a との差がないこと。

## Pros and Cons of the Options

### スキーマ 009 も消して戻す

- 悪い点：ユーザーのデータはすでに v9 で、「スキーマが新しい」として起動できなくなる。

## More Information

- 変更する判断：DEC-20261130-html-plugins・DEC-20261130-review-findings を廃止

### Unverified Points and Constraints

- アプリ本体を実データで起動しての移行。
- v10 にした後は、前の版の yoke でそのデータを開けない。
