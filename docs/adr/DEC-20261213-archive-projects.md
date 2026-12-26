---
status: accepted
date: 2026-12-13
amends: [DEC-20261213-consistent-terms]
---

# DEC-20261213-archive-projects：プロジェクトの「登録解除」を「アーカイブ」にし、画面から戻せるようにする

## Context and Problem Statement

ユーザーの依頼「プロジェクトのアーカイブはできるか。できなければできるようにしたい」。PRJ-02・AC-03。

調べたところ、プロジェクトに「アーカイブ」はなく、設定タブの「登録解除」（`project_unregister`、列 `unregistered_at`）が近い動きだった：一覧・起動・ファイル・作業フォルダの対象から外し、フォルダ・Git・タスクの履歴は残す。ただし画面から戻す操作がなく、戻せるのは同じ基準フォルダをもう一度追加したとき（`project_register`）だけだった。基準フォルダのないプロジェクト（DEC-20261126-project-repository-list）は戻す方法がなかった。タスク・エージェント・ライブラリは「アーカイブ」「戻す」で、言葉もそろっていなかった。

## Considered Options

- 登録解除をアーカイブと呼び、画面から戻す操作を足す（採用）
- アーカイブを登録解除とは別の操作として新しく作る

## Decision Outcome

採用：「登録解除をアーカイブと呼び、画面から戻す操作を足す」。理由：登録解除は画面から戻す操作がなく、基準フォルダのないプロジェクトは戻す方法がなかったため。タスク・エージェント・ライブラリの「アーカイブ」「戻す」と言葉もそろっていなかった。

**改名**：登録解除をアーカイブと呼ぶ。別の操作を新しく作らない（中身が同じで、2つあると違いを説明できないため）。
- IPC：`project_unregister` → `project_archive`。`project_list` の引数 `includeUnregistered` → `includeArchived`。Project の項目 `unregisteredAt` → `archivedAt`。
- DB の列 `unregistered_at` はそのまま使う（読むときに `archived_at` と名付ける）。移行はしない。
- 画面：設定タブのボタン「アーカイブ」、確認「アーカイブしますか？」、一覧の切替とバッジ「アーカイブ済み」。起動を拒むときの文言も「アーカイブしたプロジェクトです。戻してから起動してください」。

**戻す**：`project_restore(id)` を足した。`unregistered_at` を消して Project を返す。アーカイブしていなければ何もせずに返す。内部プロジェクト（`kind='assistant'`）は対象外。
- 画面：アーカイブしたプロジェクトの詳細の上に案内と「戻す」、設定タブでは「アーカイブ」の代わりに「戻す」。アーカイブ中は「新しい作業」を押せない。
- 同じ基準フォルダの再登録で戻る動き（AC-03）は残す。

**変えないこと**：アーカイブは稼働中の run があれば拒否する。ファイル・Git・タスクの履歴・作業フォルダには触れない（作業フォルダの片付けは別の操作）。エディタのタブに未保存があれば画面がアーカイブしない。

**yoke-cli**：今回は足さない（もともと登録解除も yoke-cli にはなかった）。必要になれば `project_archive`（write）・`project_restore` を control に足す。

### Confirmation

- 結合テスト `archive_keeps_files_restores_and_profile_snapshot_is_immutable`：稼働中は拒否、アーカイブでファイルが残る、`project_list(true)` に `archivedAt` 付きで出る、アーカイブ中は起動の計画を拒む、`project_restore` で戻り、タスクが残っている、2回目の戻すは版を変えない、再登録でも戻る。
- `cargo test --workspace`・clippy・型検査・check:i18n・check:components。

## Pros and Cons of the Options

### アーカイブを登録解除とは別の操作として新しく作る

- 悪い点：中身が同じで、2つあると違いを説明できない。

## More Information

- 変更する判断：DEC-20261213-consistent-terms の一部（プロジェクトの状態の言葉「登録解除済み」）

### Unverified Points and Constraints

- GUI での表示・操作は未確認。
- 以前の名前（`project_unregister`・`includeUnregistered`・`unregisteredAt`）は残していない。画面と Rust は同じビルドで出るので互換は要らないと判断した。
