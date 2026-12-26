---
status: accepted
date: 2026-11-30
amends: [DEC-20261130-confirm-destructive-actions]
---

# DEC-20261130-restore-archived-agents：アーカイブしたエージェントを表示して戻す

## Context and Problem Statement

ユーザーがエージェントを誤ってアーカイブした（DEC-20261130-confirm-destructive-actions）。データは残っているが、画面にも yoke-cli にも戻す操作がなかった。「『アーカイブ済み』の表示と『戻す』を追加して下さい」と依頼された。

## Decision Outcome

採用：「エージェントに「アーカイブ済み」の表示と「戻す」を足す」。理由：ユーザーがエージェントを誤ってアーカイブし、データは残っているが、画面にも yoke-cli にも戻す操作がなかったため。

**画面**：エージェントの見出しに「アーカイブ済み」の切替（タスク・ルールと同じ）。入れると、アーカイブしたものを一覧の後ろに薄く出す。詳細では「アーカイブ」の代わりに「戻す」を出す。戻す操作は失うものがないので確認しない。アーカイブの確認は残す（起動や自動化に使えなくなるため。誤操作のきっかけでもある）。

**Core**：`profile_list_with(include_archived)`、`profile_restore`。戻しても設定・版は変えない。アーカイブ済みのものをもう一度アーカイブしても時刻は変えない。

**同じ名前**：エージェントの名前は重複できるため、同じ名前のものがあっても戻せる。名前で指定できなくなるので `sameName` を返し、画面と yoke-cli で知らせる。

**yoke-cli**：`agent list --archived`、`agent restore <名前かID>`。restore は act で、セッションからは毎回画面で確認する（戻すと起動できるようになるため、中身の差分と権限に関わる引数を見せる。DEC-20261129-confirm-agent-rule-changes と同じ扱い）。

### Consequences

- 悪い点：同じ名前のエージェントがあっても戻せるが、名前で指定できなくなる（`sameName` を返して知らせる）。

### Confirmation

- Rust：`archived_agents_are_listed_on_request_and_can_be_restored` と、セッションからの restore の確認（拒否・許可・警告・差分）を含む yoke-core・yoke-cli・yoke-bridge のテスト、clippy、fmt。
- 型検査、vitest。vite と IPC のモックで、アーカイブ→「アーカイブ済み」→「戻す」を操作。

## More Information

- 変更する判断：DEC-20261130-confirm-destructive-actions の一部（エージェントのアーカイブは画面から戻せない、とした点）

### Unverified Points and Constraints

- アプリ本体での操作。
- 以前に作った「yoke 操作」エージェントの指示には `agent restore` の説明がない（ひな形から作り直すと入る）。
