---
status: accepted
date: 2026-11-25
---

# DEC-20261125-dependency-versions：依存の版

## Context and Problem Statement

実際にビルド・テストが通る組合せ

## Considered Options

- Tauri 2.12（採用）
- Tauri 3.0

## Decision Outcome

採用：「Tauri 2.12 ほか、実際にビルド・テストが通る版の組合せにする」。理由：実際にビルド・テストが通る組合せのため。

`.node-version`=24.4.1、`rust-toolchain.toml`=1.100.0。Tauri 2.12（3.0はalphaのため不採用）、React 19.3、Vite 8.3、TypeScript 7.0.2、@xterm/xterm 6.0、rusqlite 0.37（bundled、FTS5 trigram）、portable-pty 0.9、opentelemetry-proto 0.31

## Pros and Cons of the Options

### Tauri 3.0

- 悪い点：alpha版である。
