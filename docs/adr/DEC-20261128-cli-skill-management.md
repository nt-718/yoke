---
status: accepted
date: 2026-11-28
amended-by: [DEC-20261129-confirm-agent-rule-changes, DEC-20261129-assistant-screen-control, DEC-20261129-assistant-add-project, DEC-20261129-assistant-open-and-read]
---

# DEC-20261128-cli-skill-management：yoke-cli でスキルの登録・配置・有効/無効・ファイル保存

## Context and Problem Statement

確認：実バイナリの結合テスト（候補・登録・作成・チェック・plan で書かない・配置・計画の再利用不可・有効/無効・hash 競合で 2・同名で 1・配置の解除・登録解除でファイルが残る・監査記録）、act のメソッド一覧の単体テスト

## Considered Options

- スキルの登録・配置を CLI に足し、act の意味を広げる（採用）
- 配置は画面で行う（DEC-20261127-yoke-cli-control-socket のまま）
- 人が決める操作（変更案の反映・却下・引き継ぎ、run からの操作の確認への回答）も CLI に出す

## Decision Outcome

採用：「スキルの登録・配置を CLI からもでき、yoke の外へ書き込むものは act にする」。理由：ユーザー指示「画面上の操作でできることは基本的に CLI でもできるようにしたい」のため。

ユーザー指示「スキルの登録・配置を CLI からも。画面上の操作でできることは基本的に CLI でもできるようにしたい」。

**追加**：`skill get`・`file get/put`・`source list/candidates/add/remove`・`create`・`duplicate`・`check`・`scan`・`deploy-plan`→`deploy --plan`（`--yes` で1回）・`undeploy`・`toggle-plan`→`toggle --plan`。本体は画面と同じ Core の関数（plan/apply・hash 条件・symlink を配置しない・yoke が配置したものでなければ上書きしない）を呼ぶ。スキルはIDか名前で指し、同名が複数ならIDを求める（VALIDATION）。`source add` は候補（CLIの既定の場所）ならその種類、それ以外は native_reference（画面の「その他のフォルダを選択…」と同じ）。

**許可レベルの意味を広げる**：act を「CLIのプロセスを起動・入力・停止する」に加えて「yokeの外（CLIのスキルのフォルダ・CLIの設定・登録した原本）へ書き込む」ものにした。deploy/toggle の適用・undeploy・file put が act（run からは画面で確認。文面にスキル名・CLI・配置先）。plan は read、yoke の索引・管理領域だけを変えるもの（登録・解除・作成・複製・チェック・読み直し）は write。DEC-20261127-yoke-cli-control-socket で「配置は画面で」としていたのは差分を人が見るためで、plan → apply の2段と run からの確認で同じ目的を満たす。

**CLI に出さないもの（今後も）**：人が決める操作（変更案の反映・却下・引き継ぎ、run からの操作の確認への回答。AIが自分の確認を許可できてしまうため）、画面・端末の部品（端末の接続・入力・サイズ、ウィンドウ・メニュー・見た目、ファイル/フォルダ選択ダイアログ、エディタ・Finder で開く、終了）。

**未対応で今後足す候補**：メモリ・ルール（編集・アーカイブ・履歴/復元・既存ファイルの登録・管理コピー・CLIへの反映 plan/apply・コンテキストパック）、エージェント（チェック・CLI の検出/登録）、プロジェクト（作成・更新・解除・リポジトリの追加/削除・既定のブランチ）、作業フォルダ（unit/worktree の作成・削除。今は `propose work` 経由）、自動化（一覧・作成・更新・有効/無効・今すぐ実行・履歴）、設定（取得・更新）、バックアップ・保持期間、使用量の詳細（`usage_query`・利用枠）、Git（状態・差分・ログ・操作）、セッションの画像添付・スラッシュコマンド一覧・会話ログ、シェル

### Consequences

- 良い点：plan → apply の2段と run からの確認で、差分を人が見るという DEC-20261127-yoke-cli-control-socket の目的を満たす。

## Pros and Cons of the Options

### 人が決める操作も CLI に出す

- 悪い点：AI が自分の確認を許可できてしまう。
