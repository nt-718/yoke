---
status: accepted
date: 2026-12-08
amends: [DEC-20261128-no-unregister-folder-button]
amended-by: [DEC-20261226-library-two-columns]
---

# DEC-20261208-archive-skills：スキルをアーカイブできるようにする（一覧とエージェントから外す。ファイルは消さない）

## Context and Problem Statement

ユーザーの指摘（2026-12-08）：「ライブラリに登録したものは消す導線がないのでは」。

調べると、ルール・メモリ（`knowledge_archive`）とツール（`tool_archive`）には詳細に「アーカイブ」があったが、スキルだけは1件ずつ外す手段が画面にも yoke-cli にもなかった。外せるのは次の場合だけだった。

- 登録したフォルダの原本を消して読み直す（`skill_scan` が「原本なし」として索引上でアーカイブする）
- `yoke-cli skill source remove` でフォルダごと外す（DEC-20261128-no-unregister-folder-button）

yokeで作成・複製したスキル（managed）は、どちらの方法でも外せなかった。

## Considered Options

- スキルをアーカイブする（一覧とエージェントから外す・戻す。ファイルは消さない）（採用）
- 完全削除
- 配置中のコピーをまとめて外してからアーカイブする

## Decision Outcome

採用：「スキルをアーカイブできるようにする（一覧とエージェントから外す・戻す。ファイルは消さない）」。理由：スキルだけは1件ずつ外す手段が画面にも yoke-cli にもなく、V1の削除の既定はアプリ内のアーカイブであるため。

**削除ではなくアーカイブ**：V1の削除の既定はアプリ内のアーカイブ（docs/07）。ルール・ツールに揃え、スキルも「一覧とエージェントから外す・戻す」にする。ファイル（yoke管理の版・登録したフォルダの原本）は消さない。元に戻せる操作なので確認のダイアログは出さない（DEC-20261130-confirm-destructive-actions）。

**人が外したことを記録する**：`skills.user_archived`（スキーマ v18）を足す。これまで `archived_at` は「原本なし」「フォルダの登録解除」で読み直しのたびに付け外しされていたため、そのままでは人が外したものが次の読み直しで戻ってしまう。`user_archived=1` のものは、原本が見つかっても内容が変わっても読み直しで戻さない。

**戻せる条件**：人がアーカイブしたもの（`user_archived=1`）だけ。原本なし・登録解除によるものは、原本を戻す・フォルダを登録し直すと読み直しで戻る（従来どおり）。フォルダのスキルは、原本の SKILL.md があり、登録したフォルダが残っているときだけ戻す。

**配置中は外さない**：CLIのスキルのフォルダへ配置したコピー（`deployments.state='deployed'`）があるとCONFLICTにし、先に「外す」を求める。yokeの一覧から消えたのに、見えない所でCLIが読み続けるのを避けるため。アーカイブしたスキルは配置もしない（`skill_deploy_plan` がVALIDATION）。登録したフォルダがCLIのスキルのフォルダそのもの（例：`~/.claude/skills`）の場合は、原本をCLIが読み続けるので、画面の通知で「止めるには先に無効化」と伝える（ファイルには触れない）。

**エージェント**：アーカイブしたスキルはエージェントに紐づいていても渡らず、起動の確認に「スキル … が見つかりません」と出る（ルールのアーカイブと同じ既存の動き）。紐づけ自体は残すので、戻せばまた渡る。

**画面**：スキルの一覧の「種類」の下に「アーカイブ済み」のチェック（ツールと同じ）。一覧の行に「アーカイブ」／「原本なし」の印。詳細の概要の下に「アーカイブ」／「戻す」ボタン（原本なし等で外れたものはボタンを出さず、理由を表示）。

**yoke-cli**：`skill archive <s>` / `skill restore <s>`（act。runからは画面で確認する。外すと後のセッションに渡るスキルが変わるため）、`skill list --archived`。画面用の `skill_archive(id, archived)`、`skill_list` の `includeArchived`。

### Consequences

- 良い点：エージェントとの紐づけは残すので、戻せばまた渡る。
- 悪い点：CLI のスキルのフォルダへ配置したコピーがあると外せず、先に「外す」が要る。
- 悪い点：登録したフォルダが CLI のスキルのフォルダそのもの（例：`~/.claude/skills`）の場合は、原本を CLI が読み続ける（画面の通知で「止めるには先に無効化」と伝える）。

### Confirmation

- 結合：`skill_archive_keeps_files_survives_rescan_and_restores`（原本が残る・読み直しや原本の変更で戻らない・二重に外さない・アーカイブ済みは配置しない・戻す・原本なしによるアーカイブは戻さず原本を戻せば読み直しで戻る・配置中はCONFLICT・yoke-cli の archive / restore / list --archived）
- migration：`migrates_and_has_expected_tables` ほか（v18）
- vitest 全件・型検査・check:i18n、Rust の全テスト・fmt・clippy（-D warnings）

## Pros and Cons of the Options

### 完全削除

- 悪い点：V1の方針に反し、yoke管理のスキルは版の履歴ごと失われる。

### 配置中のコピーをまとめて外してからアーカイブする

- 悪い点：外部で変更されたコピーの扱いが `skill_undeploy` と重なる（利用者に1件ずつ外してもらう）。

## More Information

- 変更する判断：[DEC-20261128-no-unregister-folder-button](DEC-20261128-no-unregister-folder-button.md)（フォルダの登録解除は画面に置かない）はそのまま。スキル1件ずつの外し方を足す

### Unverified Points and Constraints

- GUI 実機での操作（ボタン・チェック・通知の文）は未確認。
- 原本なしで外れたスキルは詳細を開くとフォルダを読めないエラーになる（一覧の「原本なし」の印で見分ける）。
- 補足：`cargo test --workspace` は Tauri のビルドで `src-tauri/binaries/` の同梱用 yoke-cli を `target/debug/yoke-cli` へ書き戻すため、同梱用が古いと yoke-cli の結合テストが古いCLIで走る。先に `npm run prepare:bridge` で同梱用を作り直す。
