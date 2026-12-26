---
status: accepted
date: 2026-12-18
related: [DEC-20261129-file-viewers, DEC-20261201-copy-path-branch-session]
---

# DEC-20261218-reveal-in-finder：開いているファイルを、どの種類でも Finder で表示できるようにする

## Context and Problem Statement

ユーザーのメモ「ファイルを開いているときに、そのファイルをファインダーで開けるようにしたい」。ファイルの表示（DEC-20261129-file-viewers）の「Finder で表示」は、画像・PDF など文字で出せないファイルのときだけにあり、テキストやコードを開いているときには無かった（ペインの右クリックの「Finderで表示」はフォルダ向け。DEC-20261201-copy-path-branch-session）。

## Considered Options

- ファイルの見出しの操作に、いつも「Finder で表示」のボタンを出す（採用）
- 右クリックのメニューだけに足す

## Decision Outcome

採用：「見出しにいつも出す」。理由：見つけやすく、文字で出せないファイルのときと同じボタンで揃う。

ボタンは編集のボタンの隣。押すと Finder でそのファイルを選んだ状態で開く（今の `reveal` と同じ、限定的なドメイン操作）。

### Consequences

- 良い点：どの種類のファイルでも1回で Finder に出せる。
- 悪い点：見出しのボタンが1つ増える。

### Confirmation

- 型検査・vitest。画面での確認は他の変更と一緒に別 identifier のデバッグビルドで行う。
