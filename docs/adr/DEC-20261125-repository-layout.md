---
status: accepted
date: 2026-11-25
---

# DEC-20261125-repository-layout：リポジトリ構成

## Context and Problem Statement

READMEの「このフォルダをリポジトリルートにする」に従う。コアをTauri非依存にして `cargo test` で検証できるようにした

## Decision Outcome

採用：「仕様パッケージを `yoke/` 直下へ移してリポジトリルートにし、Rustはワークスペースに分ける」。理由：READMEの「このフォルダをリポジトリルートにする」に従い、コアをTauri非依存にして `cargo test` で検証できるようにするため。

仕様パッケージを `yoke/` 直下へ移し、そこをリポジトリルートにした。Rustはワークスペース（`src-tauri`=Tauriホスト、`crates/yoke-core`=ドメイン・永続化・アダプタ・ユースケース、`crates/yoke-bridge`=hooks/status line中継）
