---
name: doc-writing
description: 人が読む開発文書を、種類ごとの決まった型で書く・直す。対象は GitHub の PR のタイトルと description、PR のレビューコメントと返信、Issue、コミットメッセージ、判断記録（ADR）、README・手順書・設計書、障害報告・進捗報告。「PR を作って」「description を書いて」「レビューコメントを書いて」「レビューに返信して」「Issue にして」「ADR を書いて」「README を書いて」「ドキュメントにまとめて」「この文章を直して」と言われたとき、または作業の途中でこれらを書くときに使う。
---

# 開発文書を書く

## 手順

1. 下の表で種類を決め、その書き方のファイルだけを読む。
2. リポジトリの決まりを確かめる。テンプレート（`.github/`、`docs/adr/TEMPLATE.md` など）、`CLAUDE.md`、`CONTRIBUTING.md`、専用のスキルを見る。**この型と食い違うときは、リポジトリの決まりに従う。**
3. 書く材料を元の資料で確かめる。差分、コミット、Issue、検査の出力を読み、会話の記憶だけで書かない。
4. `templates/` のテンプレートを写し、`<…>` を埋める。原本は書き換えない。
   - 印のない行や節：必ず書く。分からなければ「不明」「未定」と書く。
   - `<!-- 任意 -->`：書くことがあるときだけ残す。`<!-- 任意：〇〇 -->` は、〇〇のときに使う。
   - `<!-- 省略可：〇〇 -->`：〇〇のときは省いてよい。それ以外では必ず書く。
   - 注記（`<!-- … -->`）は、渡す前にすべて消す。
5. 書き方のファイルの「確認」と、下の「渡す前の確認」で見直す。
6. 見せる・保存する・投稿するのうち、頼まれたところまで行う。「書いて」は下書きまで。PR の作成やコメントの投稿は、頼まれたときだけ行う。

| 書くもの | 書き方 | テンプレート |
| --- | --- | --- |
| PR のタイトルと description | [pull-request](references/pull-request.md) | [pull-request.md](templates/pull-request.md) |
| PR の行への指摘 | [review-comment](references/review-comment.md) | [review-comment.md](templates/review-comment.md) |
| PR の行への質問 | [review-comment](references/review-comment.md) | [review-question.md](templates/review-question.md) |
| PR レビューの総評 | [review-comment](references/review-comment.md) | [review-summary.md](templates/review-summary.md) |
| レビューの指摘への返信 | [review-comment](references/review-comment.md) | [review-reply.md](templates/review-reply.md) |
| Issue（不具合） | [issue](references/issue.md) | [issue-bug.md](templates/issue-bug.md) |
| Issue（改善・作業） | [issue](references/issue.md) | [issue-task.md](templates/issue-task.md) |
| コミットメッセージ | [commit-message](references/commit-message.md) | [commit-message.txt](templates/commit-message.txt) |
| 判断記録（ADR） | [decision-record](references/decision-record.md) | [decision-record.md](templates/decision-record.md) |
| README | [readme](references/readme.md) | [readme.md](templates/readme.md) |
| 手順書 | [runbook](references/runbook.md) | [runbook.md](templates/runbook.md) |
| 設計書 | [design-doc](references/design-doc.md) | [design-doc.md](templates/design-doc.md) |
| 障害の途中経過 | [incident](references/incident.md) | [incident-update.md](templates/incident-update.md) |
| 障害の振り返り | [incident](references/incident.md) | [postmortem.md](templates/postmortem.md) |
| 進捗報告 | [progress](references/progress.md) | [progress.md](templates/progress.md) |

表にない種類は、共通の決まりだけで書く。

## 共通の決まり

**読む人から決める**　誰が読み、読んだあと何をするのかを先に決める。その人が知らない経緯や、作業中に付けた呼び名は、説明するか省く。

**結論から書く**　最初の1〜2文だけを読んでも、何がどうなったか、何をしてほしいかが分かるようにする。作業した順番には書かない。

**具体的に書く**　「改善した」「適切に処理する」ではなく、何がどう変わったかを書く。画面の文言、コマンド、数値、ファイル名は元の表記のまま使う。

**事実と推測を分ける**　確かめたことは確かめた方法と一緒に書く。確かめていないことは「未確認」や `Not verified:` で示す。実行していない検査を成功と書かない。

**長さは内容に合わせる**　任意の節は、書くことがなければ消し、「なし」「特になし」で埋めない。小さな変更や短い連絡なら、必須の節も1文で足りる。リポジトリのテンプレートにある節は残す。

**形を選ぶ**　並列の項目は箇条書き、順番のある操作は番号付き、複数の項目を同じ観点で比べるときは表、理由や因果は文章にする。

**見出しは英語、内容は日本語で書く**　テンプレートの見出し、`Expected:` などのラベル、表の列名は英語のまま使う。タイトル、本文、箇条書き、表の中身は日本語で書く。コマンド、コード、画面の文言、エラーは原文のまま使う。

次の場合だけ、そちらに従う。

- ユーザーが言語を指定した
- リポジトリの決まりが言語や見出しを定めている（例：コミットメッセージは英語）
- 日本語以外で書かれたコメントに返信する

**公開範囲を確かめる**　認証値、個人のパス、実際の会話、非公開のリポジトリや顧客の名前を書かない。公開リポジトリでは特に確かめる。

## 渡す前の確認

- 埋め忘れや空の節がないか。ファイルに保存した下書きは、次のコマンドで調べる（`<このスキルのフォルダ>` は、この SKILL.md がある場所）。`python3` が使えなければ、同じことを目で確かめる

  ```bash
  python3 <このスキルのフォルダ>/scripts/check_draft.py --english-headings <下書き.md>
  ```

- 差分や会話を見ていない人が、最初の段落だけで要点をつかめるか
- 書いた事実は、すべて元の資料で確かめたか
- 同じことを2回書いていないか
- リンク先、ファイルのパス、Issue の番号は実在するか
