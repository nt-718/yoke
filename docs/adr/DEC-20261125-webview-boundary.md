---
status: accepted
date: 2026-11-25
amended-by: [DEC-20261129-assistant-add-project]
---

# DEC-20261125-webview-boundary：WebView境界

## Context and Problem Statement

実機で「Attempted to assign to readonly property」を確認して判断

## Considered Options

- アプリ定義コマンドだけを公開し、`freezePrototype` は無効化する（採用）
- `freezePrototype` を有効にする

## Decision Outcome

採用：「アプリ定義コマンドだけを公開し、ファイル選択はRust側のネイティブダイアログで行い、`freezePrototype` は無効化する」。

アプリ定義コマンドのみ（capabilityはevent listen等の最小限）。フォルダ/ファイル選択はRust側のネイティブダイアログで行い、rendererから任意パスを受け取らない。CSPを設定。`freezePrototype` は依存ライブラリ（`Foo.prototype.toString = …` 等）が例外を出すため無効化

## Pros and Cons of the Options

### `freezePrototype` を有効にする

- 悪い点：依存ライブラリ（`Foo.prototype.toString = …` 等）が例外を出す。実機で「Attempted to assign to readonly property」を確認した。
