---
status: accepted
date: 2026-11-27
amended-by: [DEC-20261129-memory-proposals, DEC-20261129-confirm-agent-rule-changes, DEC-20261129-assistant-screen-control, DEC-20261129-assistant-open-and-read]
---

# DEC-20261127-yoke-cli-control-socket：yoke-cli（制御ソケット）

## Context and Problem Statement

ユーザー依頼「docs/15 の CLI を実装」。

## Considered Options

- yoke-core に実行表を置き、画面のコマンドと同じ `Core` の関数を呼ぶ（採用）
- `lib.rs` の `command!` とソケットで同じ表を使う（計画の案）

## Decision Outcome

採用：「本体が `control.sock` を開き、`yoke-cli` が1行 JSON で要求を送る。実行表は yoke-core に置き、画面のコマンドと同じ `Core` の関数を呼ぶ」。

`docs/15-cli-control-plan.md` の実装。本体が `<mode>/control.sock`（0600、同じuidだけ）を開き、`crates/yoke-cli`（clap）が1行JSONで要求を送る。契約は `docs/14-ipc-contract.md` の「CLI」節。

**実行表**：計画の「`lib.rs` の `command!` とソケットで同じ表を使う」は見送り、yoke-core に表（30メソッド、read/write/act）を置き、画面のコマンドと同じ `Core` の関数を呼ぶ形にした（Tauriのコマンドは型付きの引数・`State` を持つマクロで、1つの表へ寄せると全コマンドの書き換えになるため）。

**判断**：`agent export` は read（DBを変えない）。ファイルの読み書きは `yoke-cli` 側で行い、本体には内容だけを渡す（本体に任意パスを読ませない）。エージェントのファイル形式に `args`（追加の引数）を足した（「yoke 操作」の `--allowedTools` を書くため）。書かれていない項目は更新時に変えない。接続できないときのJSONのcodeは `UNAVAILABLE`（AppErrorにない値。終了コード3と対応）、DENIED を ErrorCode に追加。ほかの失敗（IO・INTERNAL・UNSUPPORTED等）は終了コード1。

**送信**：自動化（DEC-20261127-automations）の送信条件と貼り付け処理を共通化して使う（応答終了のClaude Codeだけ）。`--wait` は送信前のhookの連番を基準にして、送信直後の応答終了の取りこぼしと、送信前の応答終了の誤検出を防ぐ。

**確認**：runからの act は画面の確認を待つ（300秒で拒否、閉じる・Escも拒否）。「このエージェントは以後確認しない」で設定 `controlActAllowedAgents` に入れ、設定画面で戻せる。

**上限**：稼働中8件・起動の段数2（`runs.parent_run_id`、スキーマv6）・runからの act 1分20回。

**同梱**：`externalBin` に `yoke-cli`（`prepare-bridge.mjs` でビルド・コピー）。設定画面の「PATH に入れる」は確認画面のあと `~/.local/bin/yoke-cli` へシンボリックリンクを作り、既存のファイル・別の場所を指すリンクは置き換えない。スキル画面に「yoke-cli のスキルを追加」（管理スキルとして追加し、配置は既存の手順）、エージェント画面に「ひな形から作成（yoke 操作）」（Claude Code、`--allowedTools Bash(yoke-cli:*)`。保存前に内容を確認できる下書きにする）

### Confirmation

yoke-core 191件PASS（実バイナリの e2e 3件：agent import の新規・更新・競合・検証・対象なしの終了コードと監査記録、plan→launch→wait→send --wait、wait の時間切れ、runのトークンからの act が確認待ち→拒否で5→許可・記憶で以後確認なし→runからの起動に親が記録される、承認待ちのrunへ送らない。ほかソケットの単体2件、ファイル形式6件、PATHリンク1件、同梱物1件）、yoke-cli 2件、clippy・fmt・tsc・vitest 115件 PASS。

## Pros and Cons of the Options

### `lib.rs` の `command!` とソケットで同じ表を使う

- 悪い点：Tauri のコマンドは型付きの引数・`State` を持つマクロで、1つの表へ寄せると全コマンドの書き換えになる。

## More Information

### Unverified Points and Constraints

Tauri実機での確認ダイアログ・設定画面・workspace open/arrange の画面反映、`npm run build` で作ったyoke.appに yoke-cli が同梱されること、実際のClaude Codeから `yoke-cli` を呼ぶこと（`--allowedTools` の指定はローカルの `claude --help` で存在だけ確認）、Codexで `yoke-cli` だけを許可する方法
