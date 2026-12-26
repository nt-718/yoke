---
status: accepted
date: 2026-12-01
---

# DEC-20261201-copy-path-branch-session：パス・ブランチ名・セッションIDをコピーする

## Context and Problem Statement

Ghostty・herdr との比較（memo）から。ペインの作業フォルダのパスなどを写す操作がなく、詳細タブの文字を選んでコピーするしかなかった。

## Considered Options

- ペインの「⋯」と右クリックに、パス・ブランチ名・セッションIDのコピーを足す（採用）
- 「⋯」にも Finder で開く項目を足す

## Decision Outcome

採用：「ペインの「⋯」と右クリックに、パス・ブランチ名・セッションIDのコピーを足す」。理由：ペインの作業フォルダのパスなどを写す操作がなく、詳細タブの文字を選んでコピーするしかなかったため。

**ペインの「⋯」**：パス・ブランチ名・セッションID（CLIの会話のID。`claude --resume` に渡せる値）のコピーを足す。シェル・エディタのペインはパスだけ。取れていない値は出さない。複数リポジトリの作業フォルダでは branch が「リポジトリ: ブランチ」の要約になるので、1つに決まるときだけブランチ名を出す。

**右クリック**：ペインの上なら、同じコピーの項目と「Finderで表示」を足す。今までの項目は減らさない。端末の選択はDOMの選択ではないため、端末に聞いて「コピー」を出す。

Finder で開く操作は「⋯」の外部アプリに既にあるため、「⋯」には足さない。

### Confirmation

- vitest（`interrupted.test.ts` のペインのコピー）。型検査、check:i18n。
- 実機（検証用の別identifierのデバッグビルド、fixture CLI）：「⋯」と右クリックの項目の並び。

## Pros and Cons of the Options

### 「⋯」にも Finder で開く項目を足す

- 悪い点：Finder で開く操作は「⋯」の外部アプリに既にある。

## More Information

### Unverified Points and Constraints

- コピーした値がクリップボードに入ること（利用者のクリップボードを書き換えないため実機では押していない。既存の `copyText` を使う）。
- 「Finderで表示」を押した動作（既存の `open_in_app` を使う）。
- 端末で選んだ文字の右クリックからのコピー。
