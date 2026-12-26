---
status: proposed
date: YYYY-MM-DD
amends: [DEC-zz]
related: [DEC-ww]
---

<!--
MADR 4.0 の形。ファイル名と題名の ID は DEC-YYYYMMDD-短い名前（date と同じ日付）。見出しは英語、本文は日本語で書く。書き方は docs/13-decisions-and-open-questions.md の「判断記録の書き方」。
front matter：
- status：proposed／accepted／rejected／deprecated／superseded by DEC の ID のどれか
- amends：この判断が一部を変える前の判断（なければ行ごと消す）。変えた前の判断には amended-by に自分の番号を足す
- amended-by：後でこの判断の一部を変えた判断（後の判断を書くときに足す）
- related：関係する判断（なければ行ごと消す）
（任意）と書いた節は、書くことがなければ節ごと消す。この注記も消す。
-->

# DEC-YYYYMMDD-name：判断の題名

## Context and Problem Statement

ユーザーの依頼・指摘、対象の要件（FR・AC・画面ID）、解決したい問題。確認した環境・公式資料・インストール済みCLIの版。

## Decision Drivers

（任意）選ぶときに重く見たこと。

- 〇〇

## Considered Options

- 案A
- 案B

## Decision Outcome

採用：「案A」。理由：〇〇。

選んだ方法と、その範囲。**ラベル**：の形で観点ごとに段落を分けてよい。互換性と受け入れ条件への影響もここに書く。

### Consequences

- 良い点：〇〇
- 悪い点：〇〇

### Confirmation

実施した検証（unit／fixture／実機の別、テスト名、GUIで確かめた操作）。

## Pros and Cons of the Options

（任意）採用しなかった案ごとに、良い点・悪い点。案の短所ではない理由（ユーザーが別の案を選んだ、など）は「採らなかった理由：」。ファイルに理由が書かれていない案は、Considered Options に載せるだけにする。

### 案B

- 良い点：〇〇
- 悪い点：〇〇

## More Information

### Unverified Points and Constraints

確かめていないこと、既知の制約、将来の課題。
