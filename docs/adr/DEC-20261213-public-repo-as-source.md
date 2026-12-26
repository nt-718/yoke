---
status: accepted
date: 2026-12-13
amends: [DEC-20261213-oss-release-docs]
---

# DEC-20261213-public-repo-as-source：公開後は書き出したソースのリポジトリを正本にする

## Context and Problem Statement

DEC-20261213-oss-release-docs で、過去ログを含まないソースを `npm run export:public` で書き出す手順を作った。ただし、公開後にどのリポジトリで開発を続けるかは決めていなかった。ユーザーは次の2案から A を選んだ。A は公開リポジトリへ移って開発する案、B は非公開で開発を続けて公開側へ定期的に反映する案。さらに「Issueは移して、名前はyokeのまま同じパスに置いて下さい」と指示した。

## Considered Options

- A：書き出したソースの公開リポジトリへ移って開発する（採用）
- B：非公開で開発を続けて公開側へ定期的に反映する
- Issue を GitHub の転送で移す

## Decision Outcome

採用：「A：書き出したソースの公開リポジトリへ移って開発する」。理由：ユーザーが2案から A を選んだ。書き出しは上書きしない作りで、毎回の同期には向かないため。

**正本**：最新の main から書き出したソースで新しい履歴を作り、`nt-718/yoke` を正本にする。以後の開発・PR・Issue・CI はここで行う。書き出しは上書きしない作りで、毎回の同期には向かない。B 案は正本が2つになり、外部 PR の取り込みも手作業になるので採らない。

**公開前の開発リポジトリ**：GitHub の `nt-718/yoke` を `nt-718/yoke-private` に改名し、非公開の記録として残す。履歴・PR・タグは書き換えない。新しいコミットを足さず、そこからマージ・cherry-pick・bundle で履歴を持ち込まない。

**名前とURL**：新しいリポジトリの名前は `yoke` のままにする。README・SECURITY.md・設計書の GitHub への URL は変えずに済む。

**Issue**：開いていた7件を新しいリポジトリへ作り直す。本文の旧番号（`#6`・`#9`）は DEC 番号で書き換える。元の Issue には移した先を書いて閉じる。GitHub の転送は使わない。転送すると、本文の `#N` が新しいリポジトリの別の Issue を指すおそれがある。

**旧番号の表記**：ADR・状態ファイル・docs/13 の「GitHub Issue #N」「Issue #N」は「公開前の Issue #N」と書く。新しいリポジトリの Issue 番号と混ざらないようにする。

**手元の置き場所**：新しいリポジトリを元と同じパスに置く。Claude Code のメモリなど、パスに結びつく手元の設定はそのまま使える。公開前のチェックアウトは、いったん隣の `yoke-private/` へ移したが、使わないので手元から消した（2026-12-13 追記。下の「追記」）。

**可視性**：新しいリポジトリは非公開で作る。公開に切り替えるのは、ユーザーに確かめてから行う。

### Consequences

- 良い点：リポジトリの名前は `yoke` のままなので、README・SECURITY.md・設計書の GitHub への URL は変えずに済む。
- 良い点：新しいリポジトリを元と同じパスに置くので、Claude Code のメモリなど、パスに結びつく手元の設定はそのまま使える。

### Confirmation

結果は IMPLEMENTATION_STATUS.md の今回の節に記録する。

## Pros and Cons of the Options

### B：非公開で開発を続けて公開側へ定期的に反映する

- 悪い点：正本が2つになり、外部 PR の取り込みも手作業になる。

### Issue を GitHub の転送で移す

- 悪い点：本文の `#N` が新しいリポジトリの別の Issue を指すおそれがある。

## More Information

- 変更する判断：DEC-20261213-oss-release-docs の一部（公開前の開発リポジトリの扱い）

### Unverified Points and Constraints

- 公開（可視性の切り替え）、Private vulnerability reporting の有効化、公開後の CI の `--history` 検査は、公開に切り替えたときに行う。
- 公開前の作業ツリー（`yoke-*`）とブランチは GitHub の `yoke-private` にだけ残る。どれも main にマージ済み。

### Addendum (2026-12-13)

公開前のリポジトリは今後使わないので、手元の移行を終えた。

- 手元の `yoke-private/` のチェックアウトと、そこから作った作業ツリー15件を消した。どれも未コミットはなく、ブランチは main にマージ済みで、GitHub の `yoke-private` に残っている。無視対象の `.private/`（公開準備のログ・書き出しの検証物）と `.public/`（書き出した tar）も一緒に消えた。
- yoke のテーマの作業フォルダは、今のリポジトリの作業ツリーとして作り直した。
- `yoke-private` の build から起動していたアプリは、今のリポジトリの本線のクローンで作り直した（`npm run build`）。
- GitHub の `nt-718/yoke-private` は、非公開の記録としてそのまま残す（アーカイブもしない）。
