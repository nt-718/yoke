---
status: accepted
date: 2026-11-25
---

# DEC-20261125-verification-harness：検証用

## Context and Problem Statement

GUIの端末表示をアクセシビリティツリーで確認するため。アクセシビリティ向上も兼ねる

## Decision Outcome

採用：「`YOKE_DATA_DIR` で保存先を切り替えられるようにし、端末の内容をスクリーンリーダーへ公開する設定を足す」。理由：GUIの端末表示をアクセシビリティツリーで確認するため。

環境変数 `YOKE_DATA_DIR` で保存先を切り替えられる（実データと分けたGUI検証用）。設定「端末の内容をスクリーンリーダーへ公開」を追加（xtermのscreenReaderMode）

### Consequences

- 良い点：アクセシビリティ向上も兼ねる。
