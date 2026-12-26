---
status: accepted
date: 2026-12-02
amends: [DEC-20261128-prune-weak-features]
---

# DEC-20261202-automations-always-in-menu：自動化を、0件でもサイドメニューに出す

## Context and Problem Statement

DEC-20261128-prune-weak-features では、自動化が0件のときサイドメニューに出さなかった。ユーザーから「自動化機能はいつなくなったのか」と質問があった。機能も入口（タスク詳細・コマンドパレット・⌃⌘7・`g a`）も残っていたが、メニューにないと、なくなったように見える。経緯を説明したうえで、常に表示に戻すと決まった。

実データの自動化は、この時点でも0件（アーカイブ済みを含む）、実行の記録も0件だった。

## Decision Outcome

採用：「サイドメニューに「自動化」を常に出す」。理由：機能も入口も残っていたが、メニューにないと、なくなったように見えるため。

- サイドメニューに「自動化」を常に出す（開いているとき・アイコンだけの細い列のどちらも）。
- 並び順・キー（⌃⌘7、`g a`）・画面の中身は変えない。
- 表示の判定のためだけに取得していた自動化の一覧を、サイドメニューでは取得しない。

### Confirmation

- 型検査・check:i18n・vitest（262件）・`tools/checks/validate_package.py` PASS。
- IPC をモックしたヘッドレス Chrome（自動化0件）：開いたサイドメニューと細い列の両方に「自動化」（⌃⌘7 ／ g a）が出る。開いたサイドメニューからクリックすると画面が開く。サイドメニューの表示では `automation_list` を呼ばない。

## More Information

- 変更する判断：[DEC-20261128-prune-weak-features](DEC-20261128-prune-weak-features.md) の一部（自動化のナビ）

### Unverified Points and Constraints

- アプリ本体（WKWebView）での表示。
