---
status: accepted
date: 2026-12-10
amends: [DEC-20261129-confirm-agent-rule-changes]
---

# DEC-20261210-keep-links-on-agent-import：エージェントのファイルの書き出し→取り込みで、アーカイブしたスキル・ルール・ツールの紐づけを残す

## Context and Problem Statement

実際の環境で、エージェントにスキル・ツールを紐づけるため `yoke-cli agent export` → 編集 → `agent import` をしたところ、「かんりくん開発」だけが「スキル「skl_…」が見つかりません」（VALIDATION）で拒否された。このエージェントには、人がアーカイブしたスキル（DEC-20261208-archive-skills）が2件紐づいていた。

- 書き出し（`ref_labels`）は、有効な同名が1件でなければIDで書く。アーカイブ済みのスキルは有効な同名が0件なのでIDで書いていた。
- 取り込み（`resolve_refs`）は `archived_at IS NULL` で絞っていたので、そのIDを解決できなかった。
- DEC-20261208-archive-skills は「アーカイブしたスキルはエージェントに渡らないが、紐づけ自体は残す（戻せばまた渡る）」としており、書き出し→取り込みの往復で紐づけが消える・拒否されるのは食い違う。
- 書き出しには別の穴もあった。アーカイブ済みの項目と同じ名前の有効な項目があると名前で書き出すため、取り込むと別の項目へ付け替わる（例：アーカイブした yoke のコピーと、リポジトリの原本の `example-code-review`）。

ルール（`knowledge_items`）・ツール（`tools`）も同じ関数を通るので、同じ問題があった。

## Considered Options

- 取り込みは ID の一致ならアーカイブ済みも解決し、書き出しはアーカイブ済みを常に ID で書く（採用）
- 書き出しでアーカイブ済みを落とす
- 取り込みで見つからない参照を黙って捨てる

## Decision Outcome

採用：「取り込みは ID で完全に一致すればアーカイブ済みも解決し、書き出しはアーカイブ済みを常に ID で書く」。理由：書き出し→取り込みの往復で紐づけが消える・拒否されるのは、DEC-20261208-archive-skills の「紐づけ自体は残す（戻せばまた渡る）」と食い違うため。

**取り込み**：IDで完全に一致するものは、アーカイブ済みでも解決する。タイトル・名前で指したものは、これまでどおり有効なものだけを解決する（アーカイブ済みを名前で指すとVALIDATION）。存在しないIDはこれまでどおりVALIDATION。保存の検証（`profile_save`）はアーカイブ済みの紐づけを「見つからない」の注意（missing）として扱い、エラーにはしない（既存の動き）。

**書き出し**：有効で、有効な同名が1件だけのときに名前で書く。アーカイブ済みは常にIDで書く。

利用者に見える文言は変えていない。

### Confirmation

- Rust 結合テスト `agent_file_round_trip_keeps_archived_links`：スキル・ルール・ツールをアーカイブし、同名の有効なスキルを作ったうえで、書き出しがIDで書かれること、取り込み後の `skillIds`・`knowledgeIds`・`toolIds` が変わらないこと、未知のIDとアーカイブ済みの名前の指定が拒否され、設定を変えないこと。修正前のコードではこのテストが失敗することも確認した。
- `cargo test --workspace`・`npm run lint:rust`・`npm run check:i18n`。

## Pros and Cons of the Options

### 書き出しでアーカイブ済みを落とす

- 悪い点：DEC-20261208-archive-skills の「戻せばまた渡る」を壊す。

### 取り込みで見つからない参照を黙って捨てる

- 悪い点：打ち間違いを見逃す。

## More Information

- 変更する判断：DEC-20261129-confirm-agent-rule-changes の一部（エージェントのファイルの参照の解決）

### Unverified Points and Constraints

- 実アプリでの再現の確認（修正前の不具合は実データで観測済み。修正後のビルドでの取り込みは未実施）。
- 画面のエージェントの編集でアーカイブ済みの紐づけがどう見えるかは変えていない。
