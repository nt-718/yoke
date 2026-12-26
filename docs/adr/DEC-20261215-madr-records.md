---
status: accepted
date: 2026-12-15
amended-by: [DEC-20261226-append-free-docs]
---

# DEC-20261215-madr-records：判断記録を MADR 4.0 の形（英語の見出し・front matter）にそろえ、形と前後の判断のつながりを検査する

## Context and Problem Statement

ユーザーの依頼「yoke 側の ADR を刷新したい。MADR 式にしたい」「英語の見出しに合わせましょう」。それまでの DEC は独自の形（ステータス・日付の箇条書き、背景／決定／確認／未確認・制約）で、200件を調べると次のずれがあった。

- 新しい DEC の「変更する判断」に書かれた前の DEC のうち、前の DEC のステータスに後継が書かれていない組が86あった（読んだ人が、後で変わったことに気づけない）。
- ステータスは自由記述（「採用（…で追加）」「一部を DEC-x で変更（…）」など）で、検査も集計もできなかった。
- 採用しなかった案は「決定」の文の中（**代替案** などのラベル付きが65件）にあり、節として分かれていなかった。
- 日付に注記が付いたもの（DEC-20261129-single-instance-per-data）があった。一覧（docs/13）とファイルの一致は手で保っていた。

## Considered Options

- MADR 4.0 の形にそろえ、見出しは英語、本文は日本語のままにする（採用）
- MADR の形にし、見出しも日本語にする
- 今の形のまま、後継のリンクだけ直す
- 番号を `0001-slug.md` の形に振り直す

## Decision Outcome

採用：「MADR 4.0 の形にそろえ、見出しは英語にする」。理由：広く使われている形にそろえると、公開しているリポジトリ（DEC-20261213-public-repo-as-source）を読む人に通じ、front matter で状態と前後の判断のつながりを検査できるため。

**形**：front matter に `status`（proposed／accepted／rejected／deprecated／superseded by DEC-x）・`date`（YYYY-MM-DD）と、任意の `amends`・`amended-by`・`related`。見出しは MADR の順（Context and Problem Statement → Decision Drivers → Considered Options → Decision Outcome〔Consequences・Confirmation〕 → Pros and Cons of the Options → More Information）。`amends`・`amended-by` は MADR にない yoke の追加で、前の判断の一部だけを変える（全体は置き換えない）ことを表す。

**移し方**：200件を一度のスクリプトで変換し、本文の行は変えていない（変換前の本文の行がすべて残ることを全件で確かめた）。背景→Context and Problem Statement、決定→Decision Outcome、確認→Confirmation、未確認・制約→More Information の Unverified Points and Constraints。ステータスの補足・変更する判断・関連・日付の注記は、元の文のまま More Information に残した。前の DEC の `amended-by` は、後の DEC の「変更する判断」と前の DEC のステータスに書かれた番号から作った（126本）。「DEC-20261130-remove-plugins-and-findings で廃止」の2件（DEC-20261130-html-plugins・DEC-20261130-review-findings）は `superseded by DEC-20261130-remove-plugins-and-findings`、一部だけの廃止は accepted のまま。

**番号と一覧**：番号とファイル名（`DEC-xx.md`）は変えない（コード・文書から約2,700か所で参照している）。docs/13 の一覧は、37件でファイルの題名より詳しい要約を載せているため、ファイルから作り直さず手で書くまま、検査で一致を確かめる。

**検査**：`tools/lib/decisions.mjs` を `check:docs`（check-markdown）から呼ぶ。front matter のキーと値、題名、見出しの名前と順、必須の見出し、`amends` と `amended-by` の往復、参照先の存在、一覧に1件1行で日付が一致すること。

### Consequences

- 良い点：後で変わった判断が、前の判断の front matter に必ず出る。形のずれは CI で止まる。
- 悪い点：Considered Options・採用の理由・Consequences は、移しただけの古い DEC にはまだない（**代替案** などは Decision Outcome の文の中のまま）。

### Confirmation

- `node tools/checks/check-markdown.mjs`：200件（と本 DEC）が検査を通る。
- `tools/tests/tooling.test.mjs` に追加（不正な status、見出しの順、MADR にない見出し、片側だけの amends、存在しない superseded by の先、一覧の日付のずれ・行の抜け）。
- check:docs・test:tooling・check:public。

## Pros and Cons of the Options

### 見出しも日本語にする

- 良い点：本文と言語がそろう。
- 悪い点：MADR の形だと一目で分からず、ツールや他のリポジトリの ADR と見出しが合わない。

### 後継のリンクだけ直す

- 悪い点：ステータスの自由記述が残り、同じずれが再び起きる。

### 番号を振り直す

- 悪い点：コード・文書・コミットメッセージの `DEC-xx` の参照が切れる。

## More Information

- 関連：[MADR](https://adr.github.io/madr/)、[docs/adr/TEMPLATE.md](TEMPLATE.md)、[判断記録の書き方](../13-decisions-and-open-questions.md#判断記録の書き方adr形式)

### Unverified Points and Constraints

- 古い DEC の Considered Options・採用の理由・Consequences は、続く変更で各 DEC の文から補った（新しい事実・理由は足さない。案が書かれていない DEC は「採用：…」の1文だけ）。採らなかった理由がユーザーの選択のときは「採らなかった理由：」と書く。補った文は AI の要約で、元の文が正本。
- GitHub の表示では front matter が表として出る。yoke のアプリ内の Markdown 表示での見え方は確かめていない。
