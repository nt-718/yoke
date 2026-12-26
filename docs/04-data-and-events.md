# データモデルとイベント

データを読むときは「誰が持つか」と「何回の起動か」を先に分けます。ProjectからRunまでの所有関係を押さえると、ER図と観測の保存先を追いやすくなります。

## 先に押さえること

- Taskは依頼、Sessionは論理的な会話、Runは1回のローカルプロセス起動です。
- 観測は出典と対象runを確認して保存し、再送や累積値をそのまま足しません。
- ER図は実装マイグレーションに対応します。制約の検査にも同じマイグレーションを使います。

## 依頼と実行の所有関係

![依頼と実行の所有関係](diagrams/entity-ownership.svg)

例：会話を再開すると、新しいRunが同じSessionに属します。プロセスIDの変更と、CLIの会話IDの継続を混同しません。

実行時の構成・端末・会話ログの経路は [アーキテクチャ図とデータフロー図](03-architecture.md) を参照。本ページの [ER図](#er図) は実装DB、[観測データのフロー](#観測データのフロー) はイベントの保存・集計を表す。図はSVGで表示できる。編集用のMermaidソースを併記する。

## 識別子と所有関係

| Entity | 意味 | 主な属性 |
| --- | --- | --- |
| Project | 登録した作業対象 | id, canonical_path, git_root, display_name, timezone, home_unit_id |
| ProjectRepo | プロジェクトに登録したリポジトリ | project_id, canonical_path, path, label |
| WorkspaceUnit | 複数のリポジトリをまとめる作業フォルダ | project_id, slug, canonical_path, origin |
| Worktree | 作業フォルダ内、または単独のGit worktree | project_id, unit_id, canonical_path, branch, clone_path |
| Task | 人が管理する依頼 | project_id, objective, archived_at, launch_json |
| Session | アプリ内の論理的な対話単位 | task_id, adapter, native_session_id, profile_snapshot |
| Run | 1回のローカルプロセス起動 | id, session_id, pid, cwd, process_state, activity_state, unit_id, parent_run_id |
| SessionFork | チャットを途中から分岐した元の位置 | session_id, source_run_id, source_item_id |
| Account | CLIの認証主体を識別する非秘密メタデータ | adapter, opaque_subject, display_name |
| Observation | 出典付きの不変イベント | event_id, dedup_key, source, scope, times, payload |
| UsageSeries | 集計単位のカウンタ系列 | scope, metric, model, source, epoch, dimensions |
| KnowledgeItem | メモリ/ルール等の索引 | kind, scope, source_kind, source_path, content_hash |
| Skill | スキルの索引とnative状態 | source_kind, directory, revision, compatibility |
| Tool | AIが使うスクリプト・OpenAPIへの参照（DEC-20261202-tools-and-library） | kind, purpose, usage, source_path, revision |
| Profile | 起動設定 | adapter, model, knowledge_ids, skill_ids, tool_ids, argv |
| Playbook | 作業の進め方の型（DEC-20261216-playbooks） | name, use_when, request, steps（text, skill_id, done_when）, done_when, profile_id |
| Deployment | 知識/スキルの反映履歴 | target, revision, state, expected_hash, result_hash |
| Automation | 自動化の定義 | trigger_json, action_json, next_fire_at |
| AutomationFiring / AutomationItem | 自動化の実行・確認対象の記録 | automation_id, dedup_key / item_key |

SessionとRunを分ける。resumeした会話は同じnative_session_idでも新しいRunを作る。PIDだけを永続IDにしない。ネイティブ会話IDが不明ならnullとする。

プロジェクトとタスクはローカル管理情報。アカウント全体の履歴をプロジェクトへ根拠なく割り振らない。

## ER図

2026-12-26時点の **schema v27**。定義の正本は [実装マイグレーション](../crates/yoke-core/src/persistence/migrations/) と、その適用順・FTS作成処理を持つ [db.rs](../crates/yoke-core/src/persistence/db.rs)。

見やすさのため領域ごとに分け、列は主要なものだけを載せる。テーブル名・列名は実DBと同じ。`PK` は主キー（複数列なら複合主キー）、`FK` はSQLの外部キー、`UK` は単独列の一意制約。線は実際のFKだけを表し、実線はFK列が子の主キーに含まれる関係、破線は含まれない関係。`||` は1、`o|` は0または1、`o{` は0以上。図をまたいで同じテーブルを再掲する。

### プロジェクト・作業フォルダ・セッション

![er-workspace](diagrams/er-workspace.svg)

[SVGを拡大](diagrams/er-workspace.svg) / [Mermaidソース](diagrams/er-workspace.mmd)

- 1つのsessionを再開すると、同じsessionに別のrunが増える。`native_session_id` はアプリのsessionの主キーではない。
- `workspace_units` が作業フォルダ全体、`worktrees` がその中の各リポジトリ。runは作業フォルダを使う場合と、単独のworktreeや既存フォルダを使う場合がある。
- `projects.home_unit_id` は既定の作業フォルダ。所属を表す `workspace_units.project_id` とは別の参照。所属先との一致はユースケース側で扱う。
- `session_forks` は会話の分岐元。`runs.parent_run_id` はyoke-cli経由の起動元で、意味が異なる。分岐先sessionの削除で分岐記録も削除し、元runの削除では `source_run_id` だけをNULLにする。
- `chat_bookmarks` はチャットの発言に付けた印（DEC-20261218-chat-bookmarks）。セッションと会話ログの項目 ID（`item_id`）で持ち、再開した別の run でも同じ発言を指す。`excerpt` は付けた時点の発言の最初の行（一覧の表示用）。同じ発言は1つ（`UNIQUE(session_id, item_id)`）、セッションを消すと一緒に消える。

### 観測・使用量・利用枠

![er-observations](diagrams/er-observations.svg)

[SVGを拡大](diagrams/er-observations.svg) / [Mermaidソース](diagrams/er-observations.mmd)

`observations` は `(source_key, dedup_key)` が一意。`usage_samples.observation_id` も一意で、観測に対する集計判断は最大1件。保持期間で観測を削除したら、sampleは残してこのFKをNULLにする。

`usage_series.scope_id` と、同テーブルの `project_id`・`task_id`・`run_id` はSQLのFKではないため線を引かない。account scopeの観測では `observations.project_id/task_id/run_id` をすべてNULLとするCHECKがあり、アカウント履歴をローカルrunの集計へ混ぜない。

### 知識・スキル・ツール・プレイブック・エージェント

![er-library](diagrams/er-library.svg)

[SVGを拡大](diagrams/er-library.svg) / [Mermaidソース](diagrams/er-library.mmd)

画面の「エージェント」は `profiles` に対応する。選んだ知識・スキル・ツールは `config_json` の `knowledgeIds`・`skillIds`・`toolIds` に保持し、中間テーブルやSQLのFKは持たない。起動時には解決した設定を `sessions.profile_snapshot_json` に保存する。

知識本文の原本は `source_path` のMarkdown、スキルの原本は `canonical_directory` のファイル群。版履歴は復旧・比較用。ツールは元の場所への参照と用途・呼び方を保存し、本文をDBへ取り込まない。`knowledge_items.scope_id` の参照先は `scope_kind` に応じて変わるため、これもSQLのFKではない。

`playbooks` は作業の進め方の型（DEC-20261216-playbooks）。段は `steps_json`（`[{text, skillId?, doneWhen}]`）に持ち、`skillId`・`profile_id` はSQLのFKではない（スキル・エージェントをアーカイブしても残す）。手順の本文は持たない。タスクで選ぶと、その時点の中身（id・名前・版・段とスキル名・終わりの条件）を `tasks.playbook_json` に写し、後の編集は始めた作業に影響しない。最初から入れておく6件は固定の ID（`pbk_default_*`）で、起動時と言語の変更時に入れる。版が1のものだけ今の言語・文に合わせ、版が2以上（編集・アーカイブ済み）は変えない（DEC-20261219-default-playbooks）。

最初から入れておくルール（開発文書の書き方の10件）も固定の ID（`kn_default_doc_…`）を持ち、起動時に入れる。題名と本文が最初の版と同じで、アーカイブしておらず、ファイルも入れたときのままのものだけを、版を増やさずに今の中身へ置き換える（DEC-20261226-default-doc-rules）。

### 自動化

![er-automation](diagrams/er-automation.svg)

[SVGを拡大](diagrams/er-automation.svg) / [Mermaidソース](diagrams/er-automation.mmd)

トリガー・実行対象はJSONに保存し、保存時と実行時に検証する。`automation_firings` のrun/task参照にはSQLのFKがない。`automation_items` はGitHubの確認で見つけた対象ごとの再登場・実行済みの回を記録する。

### 管理実行

![er-executions](diagrams/er-executions.svg)

[SVGを拡大](diagrams/er-executions.svg) / [Mermaidソース](diagrams/er-executions.mmd)

`task_executions` が1件の遂行（DEC-20261226-task-orchestration）。`sessions` は会話、`runs` はプロセスの1回の起動なので、親を再開して run が変わっても同じ行のまま。終わっていないものはタスクに1件まで。

- 仕様（`execution_specs`）と計画（`execution_plans`）は版を足し、前の版を残す。期限付きの起動プレビュー `plans` とは別。
- 初回の対象外の工程と理由は計画の `body_json.omitted` に保存する。合格した前工程の検証を再利用した場合は `execution_steps.reason_json.reused` に成果物のID・版・ハッシュを保存する。完了報告にはそれぞれ `omitted` と `skipped[].reused` を残す（DEC-20261226-adaptive-plan）。
- やり直しは新しい `step_attempts` の行。作業中（`reserved`・`running`）は実行ごとに1件まで。
- schema v27 では同じ run に複数の工程の試行を順に結び付ける。実行中の試行は run ごとにも1件まで。`input_json.then` に引き続き任せる工程IDを順に保存し、合格と同じトランザクションで次の試行に最新の入力と残りのIDを渡す（DEC-20261226-worker-groups）。
- 外部キーは `execution_id` を含む複合キーなので、別の実行の成果物・証拠は入らない。図の線は列ごとに1本で、複数のFKに入る `execution_id` は、そのうち1つだけを描いている。
- `execution_artifacts` は、文章なら本文、ファイルなら場所とハッシュを持つ。ファイルは判定のたびに読み直す。人が決める工程では、担当の書いた問い（`ask_json`。schema v26、DEC-20261226-hand-off）も同じ行に持つ。人の答えは `gate_evidence.detail_json`、進め方の承認に添えた一言は `execution_plans.note` に残す。
- `gate_evidence` は証拠、`gate_decisions` はその時の判定。`execution_events` は履歴で、本文・秘密は入れず、ID・版・理由コードだけを持つ。`request_id` と `request_hash` で、同じ要求の再送を見分ける。
- 状態更新・判定・履歴は同じトランザクションで書く。CLI の起動はその外で行い、予約 → 起動済み → 提出の順に進める。

### 図を補うテーブルと論理参照

以下はSQLのFKを持たない補助テーブル。図中のテーブルと合わせてschema v27の全58テーブルをカバーする（SQLite内部テーブル・FTSの派生索引を除く）。

| テーブル | 主キー | 役割・参照の持ち方 |
| --- | --- | --- |
| `ingest_receipts` | `(source_key, dedup_key)` | 観測削除後も残す重複排除の記録。`first_event_id` はFKではない |
| `replay_watermarks` | `source_key` | これより古い観測の再取り込みを拒否 |
| `quarantined_events` | `id` | 未知の版・不正イベントの隔離。`run_id` はFKではない |
| `projection_checkpoints` | `projection_id` | 保持期間を過ぎた集計の復旧用checkpoint |
| `quota_notifications` | `(account_id, window_id)` | 利用枠通知の状態。`account_id` はFKではない |
| `deployments` | `id` | `artifact_kind/artifact_id` で知識またはスキルを参照し、配置と読込確認を記録。`run_id` もFKではない |
| `write_journal` | `id` | `entity_kind/entity_id` と対象パス・hashによる本文書込の復旧記録 |
| `plans` | `id` | 期限・hashを持つplan→applyの計画 |
| `operation_requests` | `request_id` | 操作名・要求hash・結果を保存し、同じ要求の再実行を防ぐ |
| `registered_executables` | `id` | CLI実行ファイル・検出版・capability |
| `control_audit` | `id` | yoke-cliと、登録したスマホからの変更・実行の監査。`caller_run_id`・`caller_device_id` はFKではない |
| `remote_devices` | `id` | 登録したスマホ（DEC-20261224-phone-remote）。鍵はSHA-256だけを持つ。解除しても行は残し、監査に名前を出す。`push_json` は通知の送り先と署名の鍵で、オフ・解除で消す（DEC-20261226-phone-alerts） |
| `proposals` | `id` | アシスタント等からの変更案。対象はJSON、`caller_run_id` はFKではない |
| `main_tests` | `main_path` | 本線のクローンで試すときの持込元・戻し先・commitを記録 |
| `settings` | `key` | アプリ設定・内部の保存状態 |
| `price_entries` | `id` | 価格表の版と項目 |

`projects.default_profile_id`・`tasks.launch_json` 内のエージェントID、`tasks.playbook_json` 内のプレイブックIDも論理参照で、FKではない。`knowledge_fts` はFTS5が利用できる場合だけ作る検索用の仮想テーブル（`item_id, title, body, tags`）。知識索引から更新し、本文の原本にはしない。v9で作った `review_comments` はv10で削除済み。

## ステートマシン

ProcessState：starting→running→stopping→exited。起動不能はfailed。ホスト再起動で所有権が証明できないrunはlost。PIDが存在するだけで再接続したと判断しない。

ActivityState：unknown / working / awaiting_approval / awaiting_input / response_finished。公式シグナルのない起動直後はunknown。プロセス非稼働時の実効活動状態はunknownで、直前の活動履歴は保持する。

タスクは `archived_at` の有無で管理する（[DEC-20261127-archive-instead-of-status](adr/DEC-20261127-archive-instead-of-status.md)）。旧仕様のTaskStatus（open / ready / in_progress / resolved / pending / closed）は互換用の `status` 列・CHECK制約として残り、新規作成時はopenだが、画面の状態判定には使わない。応答終了・プロセス終了だけでタスクをアーカイブしない。

Attention：request ID、種別、発生時刻、scope、状態(open/resolved/dismissed/stale)。dismissedは受信箱の表示だけでnative承認の解決を意味しない。対応するrequest/turnの終了を確認してresolvedにする。

管理実行（DEC-20261226-task-orchestration）。遷移の正本は `crates/yoke-core/src/domain/execution.rs`。

```text
実行    drafting → ready → running → final_review → completed
質問    drafting → awaiting_input → drafting
中断    未完了 → paused → 止める前の状態
終了    未完了 → cancelled / failed
工程    pending → assigned → running → submitted → checking → passed
承認    checking → awaiting_approval → checking / rework
検査    checking → rework → 新しい試行
```

提出の前に担当が止まった工程と、検査できない工程は `held`、省いた任意の工程は `skipped`。ほかの工程が判定対象か差し戻し先にしている間は省けない。順序だけの依存は省略を妨げない。前工程が差し戻されたとき、依存先のうち検証を再利用した工程は skipped から pending に戻す。

最終確認では各 `passed` 工程の成果物を今の試行と照合し、内容のハッシュを再確認する。成果物がない場合は `NO_ARTIFACT`、内容が変わったか読めない場合は `ARTIFACT_CHANGED` で作成工程に戻し、依存する工程も再判定する。

## 共通イベント

JSON Schemaは [normalized-event.schema.json](../contracts/normalized-event.schema.json)。サンプルは [events.jsonl](../examples/events.jsonl)。これは本アプリ独自の正規化形式であり、ネイティブCLIへそのまま送るJSONではない。

必須：schemaVersion、eventId、dedupKey、source、scope、eventType、observedAt、receivedAt、quality、payload。

- eventId：アプリでのイベントID。source側の再送でも別IDになり得る。
- dedupKey：同じ事象の再送を同一視する安定キー。source/stream/epoch/sequence等から生成。
- source：adapter、channel、streamId、epoch、sequence。native IDがある場合はそれを優先する。
- scope：usageはrun/session/account。知識の配置等にはproject/task/personalも使える。accountではprojectId/taskId/runIdをnullにする。
- observedAt：事象の時刻。receivedAt：アプリ受信時刻。UTCのISO 8601で保存。
- quality：reported（CLI報告）、derived（計算）、estimated（推定）、unknown。

同じJSON本文だけをhashして重複除外してはいけない。同じ値の別API呼出は別事象である。IDなしイベントにはsource sequence/OTel系列と時刻を使う。再送識別の確度がないデータを確定deltaにしない。

## 観測データのフロー

端末出力・会話ログの経路とは別に、構造化された観測を正規化して保存する。下図は正規化イベントの保存・usageの投影が中心で、枠内は1回の取り込みのDBトランザクションを表す。

![observation-data-flow](diagrams/observation-data-flow.svg)

[SVGを拡大](diagrams/observation-data-flow.svg) / [Mermaidソース](diagrams/observation-data-flow.mmd)

HTTPの認証失敗・不正なJSON/protobufは受信口で拒否する。`quarantined_events` は、正規化イベントとしての検証に失敗したデータの保存先。すべてのHTTPエラーを隔離するわけではない。

hooksの活動状態は `activity::reduce` で判定し、`runs`・`attention_requests` と、対応する状態観測を同じトランザクションで更新する。usage・quota・contextの保存先は図の各経路に分かれる。status lineの推定費用snapshotやcontextのゲージをusageへ加算せず、アカウントとrunの系列も分ける。

実装： [受信口](../crates/yoke-core/src/adapters/ingest.rs)、[正規化と保存・投影](../crates/yoke-core/src/app/observe.rs)、[イベント検証](../crates/yoke-core/src/domain/event.rs)、[usageの判定](../crates/yoke-core/src/domain/usage.rs)、[Codexアカウント観測](../crates/yoke-core/src/app/agents.rs)。

## Usageのモード

counter_delta：差分値。dedup後に足す。
counter_cumulative：同じ系列・epoch内の累積値。前回値との差分のみを適用する。
bucket_snapshot：ある期間の合計。期間キーの最新値へ置き換え、受信ごとに足さない。

contextとquotaはusageカウンタへ入れず、独立したgaugeイベントにする。

標準metric：tokens.total / tokens.input_total / tokens.input_uncached / tokens.output_total / tokens.cache_read / tokens.cache_write / tokens.reasoning / cost.estimated_usd。

tokens.totalは入力と出力を合わせた総数。nativeアカウント履歴が総数しか返さない場合はtotalだけを報告し、input_totalへ偽装しない。input/outputが同じ範囲で揃う場合に限って総数を導出できる。tokens.input_totalはキャッシュ分を含む入力全体、output_totalは出力全体。cache_read/write/reasoningは内訳であり、無条件にtotalへ追加しない。アダプタが元の意味と一致させられないmetricは出さない。

## 集計アルゴリズム

1. schemaとcapability、sourceとrun/accountの対応を検証。
2. `(source_key, dedup_key)` の一意制約で再送を除外。
3. 系列キーを決定。scope, metric, model, source channel/stream, epoch,必要なnative dimensionsを含める。
4. cumulativeは新しいsequence/時間の観測だけを受け入れる。10→20は+10。同一epochで20→15はリセットと断定せず不連続として保留する。
5. 明示的に新epochが始まったら別系列とする。初回値を取り込むかbaseline扱いにするかはcoverage情報で決める。
6. 部分計測から開始した系列は「接続後」集計とし、前の期間まで補完しない。
7. event保存、series更新、projection更新を1つのDBトランザクションで確定し、その後UIへ通知。

source/channelをまたぐ同じusageは重ねない。例：OTelを累積の主系列にしたときstatus lineの費用は表示用snapshotとして照合し、OTelへ足さない。Codex account/usageとローカルrun usageも別。

## 順不同・保持・リカバリ

状態はrun epochとnative request/turn IDを使い、古いイベントで巻き戻さない。異なるチャネルのsequenceは直接比較しない。process終了が活動状態より優先する。

raw eventは既定30日、日別投影は180日、タスク/知識は手動アーカイブまで保持。再送防止の軽量ingest_receiptsはrawとは別に保持し、raw削除後も再送を拒否する。receiptsを整理する場合はsourceごとにreplay watermarkを確定し、それより古い観測を再取り込みしない。生データ削除前に投影済みcheckpointを保存する。再構築対象を消した後に全再計算を行って値をゼロへ戻さない。

本文を含まない軽量イベントを基本にする。raw OTLP本文の恒久保存は既定OFF。schemaVersionの未知イベントは隔離して診断表示し、既存データを書き換えない。

## DB制約の検査

検証器はマイグレーション適用後のDBで重複排除・外部キー・不正な値やスコープの拒否・履歴削除後の再送防止を検査する。実装の現在の定義は [migrations/](../crates/yoke-core/src/persistence/migrations/) を順に適用したもの。上のER図はその結果に対応する。JSON列だけに全ドメインを押し込み、整合性をUIへ任せる実装は避ける。

マイグレーションを追加したら、ER図の対象schema・列・PK/FK/一意制約・多重度と、補助テーブル一覧を更新する。列名がIDでもFKとは限らないため、適用後の `PRAGMA table_info`・`foreign_key_list`・`index_list` で照合する。イベントの取り込み先・投影先を変えた場合は、観測データのフローも更新する。
