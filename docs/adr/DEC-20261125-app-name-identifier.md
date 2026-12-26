---
status: accepted
date: 2026-11-25
---

# DEC-20261125-app-name-identifier：アプリ名・識別子の確定

## Context and Problem Statement

ユーザー指示。crates.ioの `yoke`（ICU依存）と名前が衝突するため、パッケージ名だけ変えた

## Considered Options

- アプリ名を yoke とし、Cargoのパッケージ名だけ `yoke-app` にする（採用）
- Cargoのパッケージ名も `yoke` にする

## Decision Outcome

採用：「アプリ名を yoke とし、Cargoのパッケージ名だけ `yoke-app` にする」。理由：crates.ioの `yoke`（ICU依存）と名前が衝突するため。

アプリ名を **yoke** に確定。bundle ID `app.yoke.desktop`、補助バイナリ `yoke-bridge`、managed blockマーカー `<!-- yoke:begin ID -->` / `<!-- yoke:end ID -->`。Cargoのパッケージ名は `yoke-app`（バイナリ名は `yoke`）

## Pros and Cons of the Options

### Cargoのパッケージ名も `yoke` にする

- 悪い点：crates.ioの `yoke`（ICU依存）と名前が衝突する。

## More Information

- 関連：ADR-01（[初期仕様の判断](../13-decisions-and-open-questions.md#初期仕様の判断履歴)）
