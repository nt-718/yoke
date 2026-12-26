---
name: yoke-cli
description: yoke（AIエージェント管理アプリ）を yoke-cli コマンドで操作する。課題の確認・新しい作業やタスク起動の変更案・エージェント定義の登録・セッションへの依頼の送信/応答終了の待機・会話の末尾の確認をするときに使う。
---

# yoke-cli の使い方

yoke 本体が起動しているときだけ使える（本体が開いた制御ソケットへ要求を送る）。AI からは必ず `--json` を付け、結果は JSON で読む。

## 出力と終了コード

- `--json` の結果：成功は `{"ok":true,"data":…}`、失敗は `{"ok":false,"error":{"code","message","retryable"}}`。
- 終了コード：0 成功 / 1 検証エラー・その他の失敗 / 2 競合（版の不一致・待機のタイムアウト・送れない状態） / 3 yoke に接続できない / 4 対象なし / 5 拒否（許可レベル・画面で拒否・上限）。
- 3 のときは「yoke を起動してください」と人に伝える。自分で yoke を起動しようとしない。

## コマンド

| コマンド | 内容 |
|---|---|
| `yoke-cli status --json` | 本体の版・モード・稼働中の数・呼び出し元 |
| `yoke-cli agent list [--archived]` / `agent get <名前かID>` | エージェント（経歴の集計つき） |
| `yoke-cli agent import <file.md> [--new]` / `agent export <名前かID> [-o file]` / `agent archive <名前かID>` / `agent restore <名前かID>` | エージェントのファイル（下記）の登録・書き出し、アーカイブと戻す操作 |
| `yoke-cli project list` / `project get <id>` | プロジェクト |
| `yoke-cli project places <id>` | 設定されている場所（基準フォルダ・リポジトリ・CLIの指示や設定のファイル） |
| `yoke-cli project inspect <フォルダ>` / `project add <フォルダ> [--name <名前>] [--repo <名前>…]` | フォルダの確認（追加しない。Gitか・中のリポジトリ・追加済みのプロジェクト）と、プロジェクトとしての追加（ファイルは変えない。Git でないフォルダも可）。追加済みのフォルダは 2。ホームフォルダそのもの・隠しフォルダ・ライブラリ・システムのフォルダは 1（人が画面で追加する） |
| `yoke-cli project update <id> [--name …] [--agent <名前かID>]` / `project add-repo <id> <フォルダ> [--repo <名前>…]` | プロジェクトの名前・既定のエージェント、リポジトリの追加 |
| `yoke-cli shell open <target> [--in auto\|tab\|row\|col]` / `shell list` | シェルのペインを開く（開くだけ。コマンドの入力・終了はできない）・開いているものの一覧 |
| `yoke-cli editor open <target> [path] [--line N]` | エディタ（nvim/vim）のペインで開く |
| `yoke-cli app list` / `app open <target> [path] [--app <ID> \| --kind editor\|terminal\|finder]` | 外部アプリ（Cursor・ターミナル・Finder など）で開く |
| `yoke-cli git status\|log\|branches <target> [--repo <名前>]` / `git changes <target>` / `git diff <target> <path> [--repo …]` | Git の状態・履歴・変更・差分（読むだけ）。リポジトリが複数なら `--repo` が要る（changes は不要） |
| `yoke-cli unit list --project <id>` / `unit get <id>` / `worktree list --project <id>` | 作業フォルダ・worktree（読むだけ。作成は propose work） |
| `yoke-cli main-test status\|start\|end <target> [--repo <名前>]`（end は `--forget`） | 本線で試す。作業フォルダの今の状態（未コミット・未追跡を含む）を本線のクローンへ持ち込み（docker など本線でしか動かないテスト用）、終わったら本線を元のブランチへ戻す。直すのは作業フォルダで、本線では直さない。start・end は人の確認が出る |
| `yoke-cli task list [--project <id>] [--archived]` / `task get <id>` | タスク |
| `yoke-cli task create --project <id> --title <題> [--objective <依頼>]` | タスクを作る |
| `yoke-cli task update <id> --expected-revision <版> [--title …] [--objective …] [--effort low\|medium\|high\|xhigh\|max]` / `task archive <id>` | タスクの更新（版が違えば 2） |
| `yoke-cli knowledge list` / `knowledge get <id>` / `knowledge import <file.md> [--title …] [--project <id>]` | メモリ・ルール |
| `yoke-cli tool list [--query …] [--kind script\|openapi\|other]` / `tool get <名前かID>` | ツール（AIが使うスクリプト・OpenAPI）の一覧・詳細（OpenAPI はエンドポイントの一覧つき） |
| `yoke-cli playbook list [--query …]` / `playbook get <名前かID>` | プレイブック（作業の進め方の型：段・終わりの条件）の一覧・詳細。読むだけ（作成・変更は画面） |
| `yoke-cli tool register <file> [--name …] [--purpose <いつ使うか>] [--usage <呼び方>]` / `tool update <t> [--name …] [--purpose …] [--usage …] [--file <file>]` / `tool archive <t>` / `tool restore <t>` | ツールの登録・変更。ファイルは参照するだけ（写さない・実行しない）。秘密の値は書かず、環境変数の名前にする |
| `yoke-cli skill list [--query …] [--kind managed\|native\|vendor] [--archived]` / `skill get <名前かID>` | スキルの一覧・詳細（配置先・CLIでの利用状態・構造チェック）。種類は managed＝yokeで作成、native＝既存のフォルダ（原本をそのまま参照）、vendor＝外部管理（編集不可） |
| `yoke-cli skill source candidates` / `skill source add <フォルダ>` / `skill source list` / `skill source remove <id>` | スキルのフォルダの登録（ファイルは変えない）・解除 |
| `yoke-cli skill create --name <名前> --description <説明> [--body …\|--body-file f]` / `skill duplicate <s>` / `skill check <s>` / `skill scan` / `skill install-bundled` | yoke管理のスキルの作成・複製・構造チェック・読み直し |
| `yoke-cli skill deploy-plan <s> --cli claude_code\|codex --to personal\|project [--project <id>]` → `skill deploy --plan <planId>` | CLIのスキルのフォルダへ配置（プレビューしてから。`--yes` で1回に）。外すのは `skill undeploy <配置ID>` |
| `yoke-cli skill archive <s>` / `skill restore <s>` | 一覧とエージェントから外す・戻す（ファイルは消さない。CLIへ配置中なら先に undeploy） |
| `yoke-cli skill toggle-plan <s> --cli … --enable\|--disable` → `skill toggle --plan <planId>` | CLIの設定で有効/無効（差分を見てから） |
| `yoke-cli skill file get <s> [path]` / `skill file put <s> <path> --from <file> --expected-hash <hash>` | スキルのファイルの表示・保存（hash が違えば 2） |
| `yoke-cli settings default-model [--cli claude_code\|codex] [<モデル>]` | モデルの既定（エージェントにモデルがないとき起動時に使う。"" でCLIの既定） |
| `yoke-cli session list [--live] [--agent <名前かID>] [--task <id>]` / `session get <sessionId>` | セッション |
| `yoke-cli session plan --task <id> [--agent <名前かID>] [--workspace project] [--prompt] [--effort …]` | 起動のプレビュー（起動しない）。`planId` を返す |
| `yoke-cli session launch --plan <planId>` | プレビューした計画で起動する |
| `yoke-cli session send <runId> <依頼> [--wait] [--timeout 秒]` | 応答終了の Claude Code へ依頼を送る。`--wait` で次の応答終了まで待つ |
| `yoke-cli session wait <runId> --until response_finished\|exited [--timeout 秒]` | 状態になるまで待つ（すでにその状態ならすぐ返る） |
| `yoke-cli session tail <runId> [--limit N]` | 会話ログの直近の発言 |
| `yoke-cli bookmark list --task <id>\|--run <runId>` / `bookmark add --run <runId> --item <発言のID>` / `bookmark remove <id>` | チャットのブックマーク（発言のIDは `session tail --json` の `id`） |
| `yoke-cli session stop <runId> [--mode interrupt\|graceful\|force]` / `session resume <sessionId>` / `session rename <sessionId> <名前>` | 停止・再開・名前 |
| `yoke-cli context check --project <id> [--agent <名前>]` / `context fix <ID> --project <id> [--yes]` | CLI が読む指示ファイル（CLAUDE.md・ルール）の大きさと見直しの候補。直すのは --yes のとき（重複・見つからない取り込みを消す、大きな節をライブラリの「必要なときだけ」へ移す） |
| `yoke-cli session context <runId>` / `context recent` | 文脈の振り返り（起動時・最大・圧縮の回数・読まれた指示ファイル・大きかったツールの出力）／最近の重い会話 |
| `yoke-cli agent usage <名前>` | エージェントのスキル・必要なときだけの知識が直近の起動で呼ばれた回数（未使用を見つける） |
| `yoke-cli session interrupted` → `session resume --interrupted` | yoke の終了・クラッシュで途切れたセッションの一覧・まとめて再開 |
| `yoke-cli session continue <runId> [--message <文>\|-] [--keep] [--yes]` | 会話が長くなったセッションを区切る。引き継ぎメモを最初のメッセージに、同じ作業フォルダ・エージェントで起動（--yes なしはメモと計画だけ。既定で元を止める） |
| `yoke-cli attention list` | 承認待ち・入力待ちと、任せた作業で決めてほしいこと（`kind` が `managed`。問い・おすすめは `ask`）の一覧 |
| `yoke-cli usage summary [--from YYYY-MM-DD] [--to YYYY-MM-DD]` | 使用量（実測トークン・推定費用・利用枠は別々の値） |
| `yoke-cli workspace open <runId>` / `workspace arrange tab\|auto\|row\|col` | 画面の表示を変える |
| `yoke-cli screen show` | 今の画面（表示中の画面・タブとペインのID・開いているダイアログ） |
| `yoke-cli screen open <画面> [対象] [--tab …] [--in auto\|tab\|row\|col]` | 画面を開く。画面は dashboard・workspace・projects・project・task・session・usage・rules・memory・skills・tools・agents・automations・settings。project・task・session は対象のIDが要る（session は runId） |
| `yoke-cli screen file <target> <path>` / `screen changes <target> [--in …]` | ファイル表示（読み取り専用）・変更レビュー。target は `run:<ID>`・`project:<ID>`・`unit:<ID>`・`worktree:<ID>` |
| `yoke-cli screen issue --project <id> <キー>` | プロジェクトの「課題」で課題を開く |
| `yoke-cli screen new-work --project <id> [--title …] [--objective …\|--objective-file f] [--branch …] [--base …] [--repo …] [--issue …]` | 「新しい作業」に値を入れて開く（作成は人が押す） |
| `yoke-cli screen launch --task <id> [--agent <名前かID>] [--workspace …]` | 起動ダイアログを開く（起動は人が押す） |
| `yoke-cli screen focus\|close <paneId>` / `screen zoom <paneId> [--off]` | ペインへ移る・閉じる・最大化。閉じてもセッションは止まらない。シェル・エディタ・未保存のペインは閉じられない |
| `yoke-cli issue sources --project <id>` | プロジェクトの課題の取得元（GitHubのリポジトリ・Backlogのプロジェクト） |
| `yoke-cli issue list --project <id> [--source github\|backlog] [--pr] [--state open\|closed\|all] [--mine] [--query …]` / `issue get --project <id> <キー>` | 課題・PRの一覧と詳細（取得だけ） |
| `yoke-cli propose work --project <id> --title <題> --branch <ブランチ> [--repo <名前>…] [--base <分岐元>] [--objective <依頼>] [--agent <名前かID>] [--issue <キー>…] [--no-launch] [--reason <理由>] [--wait]` | 新しい作業（作業フォルダ・タスク・起動）の変更案。反映は人が画面で押す |
| `yoke-cli propose work --at <target> --title <題> [--objective <依頼>] [--agent <名前かID>] [--no-changes] [--no-launch] [--reason <理由>] [--wait]` | 既にある場所で別のタスクを始める変更案（差分のレビュー・調査）。作業フォルダは作らない。target は `run:<ID>`（そのセッションの作業フォルダ）・`unit:<ID>`・`worktree:<ID>`・`project:<ID>`・`repo:<プロジェクトID>/<名前>`。起動すると会話と差分が並ぶ |
| `yoke-cli propose launch --task <id> [--agent <名前かID>] [--workspace …] [--prompt] [--reason <理由>] [--wait]` | 既存のタスクを起動する変更案 |
| `yoke-cli propose memory --project <id> --title <題> --body …\|--body-file f [--run <runId>] [--reason <理由>] [--wait]` | 作業から分かった「覚えておくこと」の変更案（4000文字まで）。人が直し、渡すエージェントを選んで保存する。セッションから `knowledge import` でメモリを直接は保存できない |
| `yoke-cli proposal list [--status pending\|…] [--mine]` / `proposal get <id>` / `proposal wait <id> [--timeout 秒]` | 変更案の状態（pending 確認待ち・applied 反映済み・rejected 却下・handed_off 画面で編集・failed 失敗・expired 期限切れ） |
| `yoke-cli execution …` | 任された作業のまとめ役・担当のセッションだけが使う。そのセッションには、起動時に使い方が渡される。人の承認・停止・再開は yoke の画面だけ |

## エージェントのファイル形式

```markdown
---
name: レビュー担当
icon: 🔍
summary: 差分を規約に沿ってレビューする
cli: claude_code
model:
knowledge: []
skills: []
yoke-tools: []         # ツールの名前かID（Claude Code のサブエージェントの tools とは別）
args: []
context: project       # project＝リポジトリの CLAUDE.md・スキルも（新しく作るときの既定）/ selected＝選んだ知識・スキルだけ / all＝CLIのまま
autocompact: 200000    # 自動で圧縮する量（トークン。0＝CLIの既定、書かなければ設定の既定）
---
（ここから下が役割の指示）
```

同じ名前があれば更新する（版が1つ増える）。上書きしたくなければ `--new`（同名があれば 2）。

## 変更案（タスクを作って起動するとき）

- 新しい作業は `task create` → `session plan` → `session launch` ではなく、`propose work` で変更案を出す。yoke の画面（アシスタントのパネル）に案が出て、人が内容（ブランチ・作業フォルダ・依頼文・エージェント・警告）を見て「反映」を押すと、「新しい作業」（⌘N）と同じ処理で作業フォルダ・タスク・セッションができる。
- 既存のタスクを起動するときは `propose launch`。
- 人は画面のカードで、題名・依頼文・エージェント・起動するかを直してから反映できる。直した項目は `data.payload.editedByHuman`、直した後の内容は `data.payload`。
- 変更案は反映するまで何も作らない。案を出したら `--wait`（または `proposal wait <id>`）で結果を待ち、`data.status` と `data.result`（`taskId`・`unitId`・`runId`・`launched`・`launchBlockers`）を読んで、人に報告する。
- `rejected` なら `data.message`（理由）を読み、同じ案を繰り返し出さない。`handed_off` は人が画面で編集して作る（結果は案には残らない）。
- `launchBlockers` が空でなければ、作業フォルダとタスクは作られたが起動は人が起動ダイアログで確かめる。
- 確認待ちの案は1つのセッションにつき10件まで。24時間で期限切れになる。
- ブランチ名は英数字を含む名前にする（作業フォルダ名はブランチ名から作る。例 `fix/login-timeout`）。依頼文は、そのまま起動したエージェントへの最初のメッセージになる。

## 守ること

- **承認を代行しない。** 承認待ち・入力待ちのセッションへは送れない（`session send` は 2 で失敗する）。承認は人が CLI 本来の画面で行う。`attention list` で状況を見るだけにする。
- `session launch` / `session send` / `session resume` は CLI（Claude Code / Codex）の利用枠を使う。必要なときだけ実行する。
- yoke が起動したセッションの中から `launch` / `send` / `stop` / `resume`、スキルの `deploy` / `toggle` / `undeploy` / `file put` / `archive` / `restore`、エージェントの `import` / `archive`、`knowledge import --kind rule`、`tool register` / `update` / `archive` / `restore`、`project add` / `add-repo`、`shell` / `editor` / `app` の `open` を実行すると、yoke の画面に確認が出て人が許可するまで待つ（5分で拒否扱い）。拒否されたら（5）同じ操作を繰り返さない。`project add` / `add-repo` は毎回確認が出る。エージェント・ルール・ツールの変更も毎回確認が出る（差分と、権限を緩める引数が表示される）。頼まれていない限り、権限を緩める引数（`--dangerously-skip-permissions`・`--permission-mode`・`--allowedTools` など）を書かない。
- エージェントの `skills:` に書いたスキルは、Claude Code のエージェントなら起動時にそのセッションだけに読み込まれる（`yoke-agent:<名前>`。配置は不要）。Codex は配置したスキルだけを使う。
- エージェントの `yoke-tools:` に書いたツールは、起動時に名前・用途・呼び方・ファイルの場所が渡される（中身は渡らない）。実行や読み取りの許可は CLI の確認のまま。
- スキルを配置・有効/無効にするときは、先に `deploy-plan` / `toggle-plan` で配置先と差分を人に見せてから `--plan` で適用する。同名のスキルが配置先にある（yoke が配置したものでない）ときは上書きしない（2）。
- 依頼を送って結果を見る流れ：`session send <runId> "…" --wait --json` → `session tail <runId> --json`。
- 画面を動かすのは、ユーザーに頼まれたときだけ。人が操作中かダイアログを開いているときは 2（競合）になる。繰り返さず、ユーザーに伝える（1分に20回まで）。
- 端末の生の出力は取得できない。会話の内容は `session tail` で読む。
