---
status: accepted
date: 2026-11-28
amended-by: [DEC-20261208-archive-skills]
---

# DEC-20261128-no-unregister-folder-button：スキル画面から「登録したフォルダ」の解除ボタンを外す

## Context and Problem Statement

確認：tsc・vitest。実データで解除→再登録で同じスキルIDに戻り、エージェントの起動計画に `--plugin-dir` が付くこと

## Decision Outcome

採用：「スキル画面の登録したフォルダの一覧は表示だけにし、解除は `yoke-cli skill source remove` に残す」。理由：解除を押すとそのフォルダのスキルが一覧から全部消えて紛らわしいため。

ユーザー指摘：解除を押すとそのフォルダのスキルが一覧から全部消えて紛らわしいので、なくてよい。

**変更**：スキル画面の登録したフォルダの一覧は、名前・パス・件数の表示だけにする。解除は `yoke-cli skill source remove <id>` に残す（索引から外すだけでファイルは消さない。同じフォルダを登録し直すと同じIDで戻り、エージェントの紐づけも戻る）。画面にない操作がCLIにあるのはDEC-20261128-cli-skill-managementの方針（画面でできることはCLIでも）に反しない
