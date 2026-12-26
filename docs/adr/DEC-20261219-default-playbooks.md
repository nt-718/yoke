---
status: accepted
date: 2026-12-19
amends: [DEC-20261216-playbooks]
related: [DEC-20261130-english-support, DEC-20261212-live-work-plan]
amended-by: [DEC-20261226-library-two-columns]
---

# DEC-20261219-default-playbooks：よくある作業のプレイブックを6つ、最初から入れておく

## Context and Problem Statement

ユーザーの依頼「yokeにデフォルトのプレイブックを入れておきたいです」。プレイブック（DEC-20261216-playbooks）のライブラリは空から始まり、1件もないと「新しい作業」に選択も出ない。自分で作るまで、使い方も利点も伝わらない。

## Considered Options

- 起動時にライブラリへ入れておく（採用）
- 「ひな形から作る」を足し、選んで保存するまで DB に入れない

## Decision Outcome

採用：「起動時にライブラリへ入れておく」。理由：依頼は「入れておきたい」で、何も作らずに「新しい作業」で選べるのはこの案だけ。

**入れるもの**：バグ修正・機能の追加・小さな変更・リファクタリング・セキュリティ修正・試作。段は3〜6で、すべての段と全体に終わりの条件がある。段の切り方は AI-DLC（awslabs/aidlc-workflows、MIT-0）の作業の型を手元の開発向けに軽くしたもの。デプロイの段は入れない。スキル・エージェント・頼むことのひな形は空（利用者の環境によるため）。文は `domain/playbook_presets.rs` に日英で持つ。

**入れ方**：固定の ID（`pbk_default_*`）で、起動時と表示言語を変えたときに合わせる。

- なければ入れる。今のデータを使っている人にも、次の起動で入る。
- 一度も直していないもの（版が1）は、今の言語と今の yoke の文に合わせる。
- 直したもの・アーカイブしたもの（版が2以上）は触らない。アーカイブしたものは、開き直しても一覧に戻らない。
- 始めたタスクに写した中身は変わらない（DEC-20261216-playbooks）。
- 失敗しても起動は続け、ログに残す。

**画面**：ふつうのプレイブックと同じ扱いで、編集・アーカイブできる。特別な印は付けず、一覧の左の説明に最初から入っていることを書く。「新しい作業」の既定は「使わない」のまま。

**互換性**：スキーマ（v22）と IPC の形は変えない。

### Consequences

- 良い点：入れた直後から、段と終わりの条件のそろった進め方を選べる。自分の型を作るときの見本になる。
- 悪い点：日英の文の保守が増える。すでに同じ名前の自作のプレイブックがあると、同じ名前が2つ並び、yoke-cli の `playbook get` は ID での指定になる。

### Confirmation

- Rust：`presets_pass_validation_in_both_languages`（日英とも、画面からの保存と同じ検証を通る）、結合 `default_playbooks_are_present_and_keep_user_changes`（タスクに選べる、直した・アーカイブしたものは開き直しても戻らない、直していないものは文と言語が追従する）。
- 型検査・vitest・check:i18n・check:components・check:docs。

## Pros and Cons of the Options

### 「ひな形から作る」を足す

- 良い点：使うものだけがライブラリに並ぶ。
- 悪い点：選んで保存するまで「新しい作業」に出ず、最初の一手間が残る。

## More Information

- 変更する判断：[DEC-20261216-playbooks](DEC-20261216-playbooks.md) の一部（ライブラリが空から始まること）
- 関連：DEC-20261130-english-support（表示言語）、DEC-20261212-live-work-plan（作業の計画）

### Unverified Points and Constraints

- 実際のモデルが、入れた段と終わりの条件に沿って進めること。
- 実アプリの画面では確かめていない。
- 人の確認を待って止まる段はない（DEC-20261212-live-work-plan の「確認を待たずに進める」のまま）。頼むことからの提案もない。
