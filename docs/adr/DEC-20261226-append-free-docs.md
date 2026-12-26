---
status: accepted
date: 2026-12-26
amends: [DEC-20261215-madr-records, DEC-20261220-tracked-html-docs]
related: [DEC-20261220-html-docs]
---

# DEC-20261226-append-free-docs：並行する変更がぶつからない文書の持ち方にする

## Context and Problem Statement

ユーザーの依頼：AI が実装する前提で、複数人の開発を見すえ、DEC の連番・末尾への追記・生成した HTML のコミットの問題を直す。

並行するブランチは、同じ連番を選び、`IMPLEMENTATION_STATUS.md` と docs/13 の一覧の末尾に書き足して衝突する。生成した HTML は、検索索引などが手では解消できない形で衝突する。AI にとっては、長い一覧と履歴を読み込むことが文脈の無駄にもなる。

## Considered Options

- ID を日付と短い名前にし、既存の記録も付け直して、一覧は都度作り、追記と HTML のコミットをやめる（採用）
- 新しい記録だけを日付の ID にし、連番は残す
- 付け直す ID の名前に、元の番号を使う
- 一覧を生成してコミットする

## Decision Outcome

採用：「ID を日付と短い名前にし、既存の記録も付け直して、一覧は都度作り、追記と HTML のコミットをやめる」。理由：共有して書き換える場所と、古い形の両方がなくなるため。

**ID**：`DEC-YYYYMMDD-短い名前`。連番の233件は、front matter の日付と、内容を表す英語の名前に付け直した。ファイル名・題名・コードと文書の参照を一括で置き換えた。元の番号との対応表は残さない（Git の改名の履歴で追える）。

**一覧**：docs/13 の表を消し、`npm run decisions` がファイルから作る。`--unverified` で未確認の事項を出す。

**実装状況**：`IMPLEMENTATION_STATUS.md` を消した。受け入れ条件の検証結果は [docs/11-acceptance-results.md](../11-acceptance-results.md) に移した。日付ごとの節は移していない。

**HTML**：`docs/html/` と `docs/index.html` を Git から外す。`check:docs:site` は、生成できることと参照を確かめる。

### Consequences

- 良い点：判断を足す変更は、新しいファイルを1つ作るだけになる。
- 良い点：AI は、ファイル名で内容の見当がつき、当たる判断だけを読める。
- 良い点：差分に生成物が混ざらない。
- 悪い点：過去のコミット・PR・Issue の `DEC-番号` は、そのままではファイルを引けない。
- 悪い点：同じ日の判断は、ID からは前後が分からない。
- 悪い点：clone しただけでは HTML を読めない。`npm ci` と生成が要る。

### Confirmation

- unit：`tools/tests/tooling.test.mjs`（ID の形、日付の一致、前後の判断の往復、検索と未確認の抽出）、`tools/tests/docs-output.test.mjs`、`tools/tests/docs-reading.test.mjs`。
- `npm run check`・`npm run lint:rust`。

## More Information

- 変更する判断：DEC-20261215-madr-records の「続き番号と一覧の1行」、DEC-20261220-tracked-html-docs の「HTML を Git で管理する」。

### Unverified Points and Constraints

- DB のスキーマ版の連番は、この変更の対象外で、並行するブランチで重なりうる。
- `IMPLEMENTATION_STATUS.md` の日付ごとの節にだけあった確認の記録は、Git の履歴にしか残らない。
- HTML を CI の成果物や公開先に置くことはしていない。
