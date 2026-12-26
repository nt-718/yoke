---
status: superseded by DEC-20261226-default-doc-rules
date: 2026-12-26
related: [DEC-20261219-default-playbooks, DEC-20261128-agent-skills-per-session, DEC-20261208-archive-skills, DEC-20261130-english-support]
---

# DEC-20261226-default-doc-skill：文書の書き方のスキルを、最初から入れておく

## Context and Problem Statement

ユーザーの依頼：PR の説明、レビューコメント、Issue などの書き方をまとめたスキル `doc-writing` を「標準にしましょう」。スキルのライブラリは空から始まり、使いたい人が自分で作るか、フォルダを登録する必要があった。

## Considered Options

- 起動時にライブラリへ入れておく（採用）
- 「yoke-cli」のように、ボタンを押したら追加する
- 起動時に、CLI のスキルのフォルダへも配置する

## Decision Outcome

採用：「起動時にライブラリへ入れておく」。理由：依頼は「標準にする」で、何も押さずに選べ、最初から入っているプレイブック（DEC-20261219-default-playbooks）と扱いがそろうため。

**入れるもの**：`doc-writing`。PR、レビュー（指摘・質問・総評・返信）、Issue（不具合・作業）、コミット、判断記録、README、手順書、設計書、障害（途中経過・振り返り）、進捗の15のテンプレートと、種類ごとの書き方、埋め忘れを調べる `scripts/check_draft.py`。リポジトリの決まりと食い違うときは、リポジトリに従う。中身は `crates/yoke-core/assets/doc-writing-skill`（日本語）と `doc-writing-skill.en`（英語）。見出しはどちらも英語で、日本語版は内容を日本語で書く（ユーザーの指定）。

**入れ方**：固定の ID（`skl_default_doc_writing`）で、起動時と表示言語を変えたときに合わせる。種類は「yoke」（managed）。

- なければ入れる。今のデータを使っている人にも、次の起動で入る。
- 一度も直していないもの（版が1で、ファイルも入れたときのまま）は、今の言語と今の yoke の中身に合わせる。版は1のまま。
- 画面や yoke-cli で直したもの（版が2以上）、yoke の外でファイルを直したもの、アーカイブしたものは触らない。
- 中身が変わったとき、CLI へ配置したコピーは、編集したときと同じく古い版として扱う。配置し直すまで書き換えない。
- 失敗しても起動は続け、ログに残す。

**使われ方**：ライブラリに入るだけで、どのセッションにも自動では読み込まない。使うのは、エージェントに紐づけたとき、プレイブックの段で選んだとき、CLI へ配置したとき。

**互換性**：スキーマと IPC の形は変えない。

### Consequences

- 良い点：文書の書き方を、作らずにエージェントやプレイブックで選べる。自分の書き方に直して使える。
- 悪い点：日英の文の保守が増える。
- 悪い点：同じ名前の自作のスキルがあると「同名」と出て、yoke-cli では ID での指定になる。

### Confirmation

- unit：`bundles_include_every_asset_and_pass_the_check`（ファイルの入れ忘れ、日英の構成、構造チェックに警告がないこと）、`templates_have_the_same_headings_in_both_languages`、`tools/checks/test_check_draft.py`。
- 結合：`default_skill_is_present_and_keeps_user_changes`（エージェントに渡る中身、言語の追従、途中で止まったときの復旧、直した・アーカイブしたものが戻らないこと）。

## Pros and Cons of the Options

### ボタンを押したら追加する

- 良い点：使うものだけがライブラリに並ぶ。
- 悪い点：ボタンに気づくまで使えず、標準とは言いにくい。

### CLI のスキルのフォルダへも配置する

- 良い点：エージェントを選ばなくても読み込まれる。
- 悪い点：利用者の CLI の設定の場所に、確認なしで書き込むことになる。

## More Information

### Unverified Points and Constraints

- 実際のモデルが、頼まれたときにこのスキルを選び、型に沿って書くこと。
- 実アプリの画面では確かめていない。
- `check_draft.py` には `python3` が要る。ないときは目で確かめるよう、スキルに書いてある。
