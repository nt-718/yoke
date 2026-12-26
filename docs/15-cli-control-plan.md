# yoke CLI（スクリプト・AIからの操作）実装方針

yoke-cliは、起動中のアプリへドメイン操作を依頼する窓口です。読み取り・管理データの更新・起動などを、ホスト側の検証と権限に通します。

## 先に押さえること

- DBを直接操作する主経路ではなく、制御ソケットを使います。
- read・write・actで操作を分け、runからの実行には確認や上限を適用します。
- planは確認用の計画で、launchやapplyとは別です。承認待ちへの送信で承認を代行しません。

## CLIから操作を依頼する

![CLIから操作を依頼する](diagrams/control-permissions.svg)

例：session planで起動内容を読み、確認済みの計画をlaunchへ渡します。計画の表示だけではCLIは起動しません。

状態：実装済み（2026-11-27、DEC-20261127-yoke-cli-control-socket）。契約は `docs/14-ipc-contract.md` の「CLI」節。実行表の共通化は部分的（DEC-20261127-yoke-cli-control-socket）。7の未決事項は未決のまま。
目的：yoke を `yoke-cli` コマンドでスクリプトから操作できるようにし、AI（yoke で起動したエージェントを含む）にも使わせる。
memo の「yoke を操作する専用エージェント」もこの上に作る（アシスタントと変更案：`docs/16-assistant-plan.md`、DEC-20261128-assistant-and-proposals）。

## 1. 方式

| 案 | 内容 | 判断 |
|---|---|---|
| A. DB を直接開く | `yoke-cli` が yoke-core をリンクし、同じ SQLite を開く | 不採用（主経路にしない）。起動・入力・停止など、実行中の run の操作は PTY を持つ本体プロセスにしかできない。画面への通知（`Core::emit`）も届かない |
| **B. 本体への制御ソケット** | 本体が Unix ドメインソケットを開き、`yoke-cli` は要求を送るだけ | **採用**。本体と同じ検証・版管理・イベントを通り、画面にもすぐ反映される |

- **ソケットの場所**：`<データフォルダ>/<mode>/control.sock`。データフォルダは `app.yoke.desktop`（`YOKE_DATA_DIR` があればそちら）。権限は 0600 で、親フォルダは 0700。
- **プロトコル**：1行1件の JSON（`{"id","method","params"}` → `{"id","result"|"error"}`）。エラーは既存の `AppError` のコード（VALIDATION / CONFLICT / NOT_FOUND / UNSUPPORTED …）をそのまま返す。
- **本体が起動していないとき**：「yoke を起動してください」と表示し、終了コード 3 で終わる。オフラインでの操作は v1 では作らない（必要になったら案 A で `agent import/export` だけ足す）。
- **WebView の境界（DEC-20261125-webview-boundary）**：変えない。ソケットはドメイン操作だけを受け付け、任意のファイル・シェル実行の口は作らない。

## 2. 本体側の構成

- **実行表を1つにまとめる**：`src-tauri/src/commands/` の `command!` の一覧と、ソケットの受け口が同じ表（メソッド名 → `Core` の関数）を使うようにする。画面とCLIで同じ機能が別々の実装にならないようにするため。
  - 表の各メソッドには、許可レベル（`read` / `write` / `act`）を持たせる。
- **受け口のスレッド**：ingest サーバー（hooks の受信口）と同じく、本体の起動時に立ち上げ、終了時に片付ける。
- **監査記録**：ソケット経由の `write` / `act` は、誰が呼んだか（人 or run）、メソッド、対象、結果を記録する。既存の observations か、新しい表 `control_audit` に入れる。
- **呼び出し元の識別**：
  - yoke が起動した run には、環境変数 `YOKE_CONTROL_TOKEN` を渡す。run ごとの値で、既存の `YOKE_RUN_TOKEN` と同じ発行・失効の仕組みを使う。
  - トークンがあれば「run X から」、なければ「人（端末）から」とみなす。
  - 識別できるのは自己申告の範囲まで。権限制御の根拠はソケットの 0600 権限にある。

## 3. コマンド体系

- 形：`yoke-cli <対象> <操作> [引数] [--json]`。
  - 標準出力は人向けの表。`--json`（AI 向け）では `docs/14-ipc-contract.md` と同じ形の JSON を返す。
- 終了コード：0 成功 / 1 検証エラー / 2 競合 / 3 本体に接続できない / 4 対象なし / 5 拒否（許可レベル）。

| 対象 | 操作 | レベル | 備考 |
|---|---|---|---|
| `status` | — | read | 本体の版・モード（実データ/デモ）・データフォルダ・稼働中の run 数 |
| `agent` | `list` `get` | read | 経歴の集計（DEC-20261127-agent-icon-and-bio）を含む |
| `agent` | `export <名前>` | read | 下記「エージェントのファイル形式」 |
| `agent` | `import <file.md>` `archive` | act | run からは毎回画面で確認（DEC-20261129-confirm-agent-rule-changes） |
| `project` | `list` `get` `inspect <フォルダ>` | read | `inspect` は追加せずに確かめる（DEC-20261129-assistant-add-project） |
| `project` | `add <フォルダ>` `add-repo <id> <フォルダ>` | act | プロジェクト・リポジトリの追加。ファイルは変えない。run からは毎回画面で確認（DEC-20261129-assistant-add-project/DEC-20261129-assistant-open-and-read） |
| `project` | `update <id>` | write | 名前・既定のエージェント。権限を緩めるエージェントにするときだけ確認（DEC-20261129-assistant-open-and-read） |
| `git` | `status` `changes` `diff` `log` `branches` | read | 読むだけ（DEC-20261129-assistant-open-and-read） |
| `unit` `worktree` `shell` `app` | `list`（`unit get`） | read | 作業フォルダ・worktree・開いているシェル・外部アプリ（DEC-20261129-assistant-open-and-read） |
| `shell` `editor` `app` | `open` | act | 開くだけ。入力・終了はできない。「以後確認しない」は起動などと別に記憶する（DEC-20261129-assistant-open-and-read） |
| `task` | `list` `get` | read | |
| `task` | `create` `update` `archive` `favorite` | write | `update` は版の条件付き（`--expected-revision`）。`--agent`・`--model`・`--mode` で起動の設定を変える（指定した項目だけ。`""` で既定。DEC-20261205-task-agent-model-mode） |
| `knowledge` | `list` `get` `import` | read / act | run からの `import` は、ルールは毎回画面で確認（DEC-20261129-confirm-agent-rule-changes）、メモリは拒否（DEC-20261129-memory-proposals） |
| `tool` | `list` `get` / `register` `update` `archive` `restore` | read / act | ツール（DEC-20261202-tools-and-library）。run からの変更は毎回画面で確認 |
| `skill` | `list` `get` `file get` `source list` `source candidates` `deploy-plan` `toggle-plan` | read | スキルはIDか名前で指す（同名が複数ならID）。plan は書き込まない |
| `skill` | `create` `duplicate` `check` `scan` `install-bundled` `source add` `source remove` | write | yokeの索引・管理領域だけを変える（登録・解除はファイルを変えない） |
| `skill` | `deploy --plan <id>` `toggle --plan <id>` `undeploy` `file put` | act | CLIのスキルのフォルダ・設定・原本へ書く（DEC-20261128-cli-skill-management）。plan → apply の2段、`--yes` で1回に |
| `settings` | `default-model [--cli …] [<モデル>]` | read / write | モデルの既定（DEC-20261128-default-model）。モデルを指定すると変更 |
| `session` | `list` `get` | read | `--agent` `--live` などは既存の `session_list` の絞り込み |
| `session` | `plan` | read | `session_plan_launch` のプレビューを表示する（起動しない）。`--model`・`--mode` で起動時に指定できる（DEC-20261205-task-agent-model-mode） |
| `session` | `launch --plan <id>` | act | plan → launch の2段にして、確認してから起動する。`--yes` で1回にまとめる |
| `session` | `continue <run> [--cli codex\|claude_code] [--message <文>\|-] [--keep] [--yes]` | read / act | 同じタスク・作業フォルダで引き継ぎメモから続ける。`--cli` でCLIを変更、`--yes` なしはメモと計画だけ。起動できた後に元を止める（`--keep` で残す）。DEC-20261205-continue-in-new-session・DEC-20261212-handoff-between-clis |
| `session` | `rename` | write | DEC-20261127-agent-profile-names |
| `session` | `send <run> <text>` | act | 依頼の送信（貼り付け＋Enter。自動化 DEC-20261127-automations と同じ処理）。**承認待ち・入力待ちの run へは送らない**（承認の代行はしない） |
| `session` | `stop` `resume` | act | |
| `session` | `wait <run> --until response_finished\|exited --timeout` | read | AI が「応答終了まで待つ」ために使う |
| `session` | `tail <run>` | read | 会話ログ（DEC-20261126-chat-view/DEC-20261126-activity-history-per-request）の直近の発言。端末の生出力は返さない |
| `execution` | `get` `wait` `read` / `propose` `skip` `complete` `submit` / `delegate` | read / write / act | 管理実行（DEC-20261226-task-orchestration）。親と担当のセッションだけが使う。結果は JSON |
| `attention` | `list` | read | 承認待ちの一覧。承認そのものは CLI 本来の画面で人が行う |
| `usage` | `summary` | read | 実測・推定・利用枠を混ぜない（既存の区別のまま） |
| `workspace` | `open <run>` `arrange <tab\|auto\|row\|col>` | write | 画面の表示だけを変える（DEC-20261125-workspace-layout/DEC-20261127-workspace-overview-layouts） |
| `screen` | `show` | read | 今の画面（DEC-20261129-assistant-screen-control） |
| `screen` | `open` `file` `changes` `issue` `new-work` `launch` `focus` `zoom` `close` | write | 画面の移動・ペイン・ダイアログへの入力まで。作成・起動・保存は人が押す（DEC-20261129-assistant-screen-control） |

### エージェントのファイル形式（`agent import` / `export`）

Claude Code の `.claude/agents/*.md` と同じ書き方にする。

```markdown
---
name: かんりくんAIレビュー
icon: 🔍
summary: kanrikun-ai の差分を規約の12観点でレビューする
cli: claude_code        # 省略時は claude_code
model:                  # 空なら CLI の既定
knowledge: []           # 知識のタイトルかID
skills: []
---
（ここから下が役割の指示＝ instructions）
```

- Claude Code 形式の `description` は `summary` として読む。`tools` など yoke にない項目は無視し、無視した項目名を表示する。
- 同じ名前のエージェントがあれば更新して版を1つ増やす。上書きを避けたいときは `--new` を付ける。
- 検証は画面からの保存（`profile_save`）と同じ：長さ、秘密値らしい引数、予約フラグとの衝突。

## 4. AI に使わせる

- **スキル**：`yoke-cli` の使い方を書いたスキル（SKILL.md）を同梱し、スキル画面（DEC-20261126-skill-usage-state）から Claude Code / Codex に配置する。内容はコマンド表、`--json` の形、「承認は代行しない」などの禁止事項。
- **専用エージェント「yoke 操作」**：エージェント定義（DEC-20261127-agent-role-instructions）で作る。役割の指示で `yoke-cli` を使うことを指示する。Claude Code では、CLI の正式な権限設定で `Bash(yoke-cli:*)` だけを許可する（追加の引数か設定で指定）。
- **暴走を防ぐ上限**（本体側で強制する）：
  - run からの `act` は、既定で「確認が必要」。画面に確認を出し、人が許可したら実行する。設定で「このエージェントには許可」にできる。
  - 同時に稼働できる run の上限（例：8）、run から起動できる深さ（親子の段数、例：2）、1分あたりの `act` の回数。
  - 起動した親の run を記録し、経歴（DEC-20261127-agent-icon-and-bio）に「誰が起動したか」を出す。
- **費用の扱い**：`session launch` / `send` は CLI の利用枠を使う。確認画面と `--json` の結果に、その旨を必ず含める。

## 5. 段取り

1. **基盤**：制御ソケット、実行表の共通化、`crates/yoke-cli`（clap と JSON 行）、`status`、`agent list/get/import/export`。
   - 配布：`scripts/prepare-bridge.mjs` と同じやり方で、`yoke-cli` をアプリに同梱する。
   - 設定画面に「`yoke-cli` を PATH に入れる」を置く。`~/.local/bin` へのシンボリックリンクで、作る前に確認する。
2. **読み取りと作成**：`project` / `task` / `knowledge` / `session list,get,plan` / `attention` / `usage`。
3. **実行の操作**：`session launch/send/stop/resume/rename/wait/tail`、許可レベル、確認画面、監査記録、上限。
4. **AI 向け**：スキルの同梱、「yoke 操作」エージェントのひな形、run からの呼び出しの識別と確認の設定。

## 6. 検証

- **e2e（yoke-core）**：テスト用のソケットを立て、`yoke-cli` のバイナリを実際に呼ぶ。対象は次のとおり。
  - `agent import`：新規・更新・競合・検証エラーの終了コード
  - `session plan` → `launch`：fixture の CLI を使う
  - `send` が承認待ちの run を拒否すること
  - `wait` のタイムアウト
  - run のトークンからの `act` が確認待ちになること
- **契約**：`docs/14-ipc-contract.md` に「CLI」節を足し、メソッド・許可レベル・終了コードを書く。

## 7. 未決事項

- **コマンド名**：`yoke-cli` は仮。アプリ名を見直す場合（保留中）に合わせて変える。
- **オフラインでの import/export**：本体が起動していないときにも、エージェントの登録だけはしたいか。
- **run の自己申告トークン**：識別だけに使うか、run 単位で権限を絞るか（トークンが漏れたときの影響）。
- **Codex から呼ぶときの権限設定**：Codex 側で `yoke-cli` だけを許可する正式な方法を、実際の CLI で確認する。
