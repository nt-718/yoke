# CLIアダプタと連携契約

CLI連携は、会話を動かす経路と状態・使用量を観測する経路に分けます。CLIごとの違いはアダプタとcapabilityに閉じ込め、取得できた根拠に応じて表示します。

## 先に押さえること

- 両CLIの対話はPTYで動かします。画面の切り替えはプロセスの停止ではありません。
- Claude Codeのhooks・status line・OTelと、Codexの補助app-serverは別の経路です。
- アカウントの利用枠を、別PTYで動く特定セッションの使用量へ割り当てません。

## 対話と観測を分ける

![対話と観測を分ける](diagrams/cli-observation.svg)

例：Codexの利用枠を取得できても、その値だけで「このタスクで何トークン使ったか」は確定しません。

## 共通の責務（概念上の境界）

以下は責務を示す概念モデルで、同名のTypeScript interfaceやRust traitが実装されているという意味ではない。実際の入口は `app/sessions.rs`・`adapters/claude.rs`・`adapters/codex.rs`。

```ts
interface AgentAdapter {
  probe(executable: string): Promise<AgentCapabilities>;
  prepareLaunch(input: LaunchInput): Promise<LaunchPlan>;
  normalize(input: NativeObservation): NormalizedEvent[];
  inspectNativeKnowledge(scope: Scope): Promise<KnowledgeLocation[]>;
  planDeployment(input: DeploymentInput): Promise<DeploymentPlan>;
}
```

LaunchPlanには実行ファイル、引数配列、cwd、追加env、管理する一時ファイル、適用capability、resume情報を含める。envの秘密値はUIへ返さない。コマンド文字列の実行ではなく構造化された起動計画を使う。

capabilityはtrue/false/unknownとreason、検証済みversion、checkedAtを持つ。対象例：pty、initialPrompt（起動時の位置引数で最初のメッセージを渡せるか。helpのUsage行で判定。DEC-20261126-request-as-first-message）、resume、activityEvents、sessionTokenUsage、contextUsage、estimatedCost、accountQuota、accountHistory、nativeMemoryRead、nativeSkillRead、nativeSkillDeploy。

バージョン番号の比較だけで能力を確定しない。help/schemaと実受信の確認を組み合わせ、未確認はunknownにする。

## 起動と認証

GUIからのPATHと普段のシェルのPATHは一致しない場合がある。代表的インストール位置、ユーザー指定、環境PATHを使って候補を提示し、解決した絶対パスを保存する。任意のシェル起動ファイルを無条件でsourceしない。

CLI認証はCLI本来のlogin/対話画面で行う。アプリが既存のOAuth tokenファイルをコピーしたり、ログイン状態を別形式へ変換したりしない。API keyを使う場合もCLI側の認証・設定を使う。yokeにはKeychainへの登録や秘密値のenv注入は実装していない。

native session IDが不明なrunは履歴表示できても正確なresumeボタンを出さない。「最後の会話」へのresumeを特定会話のresumeとして偽装しない。

## Claude Codeの構造化経路

| 取得元 | 用途 | 注意 |
| --- | --- | --- |
| hooks | 起動、プロンプト、ツール、承認要求、応答/セッション終了 | event名とpayloadは実versionで確認 |
| status lineのstdin JSON | context、セッション推定費用、利用枠 | 現在contextを累積usageとして加算しない |
| OpenTelemetry | token/cost/ツール等の時系列、権限モードの変化（logs の `permission_mode_changed`。DEC-20261202-confirm-mode-switch） | OTLPのcounter temporalityとattributesを解釈。logsはモードの変化だけを読む |
| 明示したnativeファイル | 指示、auto memory、skillsの参照/編集 | 組織管理・クラウド同期の原本は別扱い |

フック候補はSessionStart / UserPromptSubmit / PreToolUse / PermissionRequest / PostToolUse / PostToolUseFailure / Notification / Stop / SessionEnd。すべてのCLI版が全イベントを提供するとは仮定しない。

PermissionRequestは承認要求。Notificationのpermission_promptは補完で、発火が遅れる場合がある。idle_promptは無操作通知であり、即時の完了検知に使わない。Stopは応答の終了で、依頼の達成やプロセス終了ではない。

PostToolUseだけで全承認待ちを解除しない。対応するrequest/tool/turnへ紐付けられる解決シグナルを使う。観測が欠けた場合はstale/unknownへ落とす。

## 設定注入とbridge

ユーザーがアプリ連携を有効にした起動に限り、対応版のセッション設定等で追加する。既存設定ファイルの完全な置換はしない。

- hooksはbridgeコマンドを追加し、既存hookを維持する。
- 設定のmerge順とoverride動作を実CLIで確認する。単なるJSONの深いmergeをネイティブmergeと同一視しない。
- 既存status lineがある場合、wrapperに同じstdinを渡して元のstdout表示を保つ。アプリは既存コマンド文字列を独自に補間し直さない。競合時は連携方法を選べるようにする。
- bridgeは実行可能ファイルの絶対パスを使用し、stdinの上限・timeoutを設ける。観測送信の失敗で本来の作業を止めない。観測hookは許可/拒否を返さず、対応する承認・質問hookだけが利用者の回答を返す（DEC-20261130-chat-approvals-questions）。
- hooksのstdoutへ独自ログを混ぜない。構造化レスポンスが必要なhookと観測専用hookを混同しない。答えを返すのは PermissionRequest だけ（`yoke-bridge permission`。DEC-20261130-chat-approvals-questions）。stdout に書くのは、ほかに SessionStart（matcher compact）の `yoke-bridge recall` だけ（yoke が起動時に書いた最初の依頼を会話へ戻す。DEC-20261205-reinject-first-request）。
- OTelの既存宛先は起動前に検出・説明し、ユーザーが明示選択した起動設定でのみ変更する。
- アプリ起動のrun IDをOTel resource attribute等の対応した方法で渡す。利用可能な属性を公式仕様と実送信で検証する。

OTLP receiverはHTTP/protobufを正しくdecodeし、scope/attributes/aggregation_temporalityを解釈する。独自のevents.jsonlはOTLPの代替ではない。

## Codex V1

1. 既存Codex CLIをPTYで起動し、そのままのTUIを表示する。
2. 端末プロセスの開始/終了は追跡。公式構造化イベントに結び付いていない内部状態はunknown。
3. 対応版では独立した読み取り専用app-serverプロセスをstdioで起動し、initialize/initialized後に `account/rateLimits/read`、必要なら `account/usage/read` を呼ぶ。
4. これはアカウント情報用の補助プロセスであり、PTYの会話を所有するサーバーではない。別スレッドのusageをPTYセッションへ割り当てない。
5. 補助serverは同じCLI設定/認証プロファイルで起動し、取得したaccount主体を識別する。PTYのaccount主体が確認できなければ、紐付け未確認と表示する。許可するRPCは初期化とaccount情報の読取だけとし、turn/start、認証変更、課金/リセット操作等は呼ばない。
6. API-key-only等でアカウント履歴が提供されなければunsupportedと説明。アプリ内から別の認証へ勝手に切り替えない。
7. schemaを実versionから生成/確認し、未知レスポンスは安全に無視・診断する。リクエストID/timeout/切断を処理。
8. nativeの非公開JSONL/SQLiteを、バージョン非依存の正式APIとして扱わない。

### 管理実行での扱い（DEC-20261226-task-orchestration）

まとめ役は依頼の規模に合わせて工程を選び、担当は検証済みの範囲と残る差分を区別する。重複検証による省略は `yoke-cli execution skip` に `--reuse <成果物ID> --version <読んだ版>` を付ける。検証対象や環境が同じかは担当が確認する（DEC-20261226-adaptive-plan）。

まとめ役は `execution get` の `canContinueWith` の先頭から、同じ資料を使う軽い作業なら2工程、すべて軽いときだけ3工程まで選べる。例は `yoke-cli execution delegate --revision 4 --plan 1 --step A --then B --then C`。広い調査や画像が多い作業は1工程ずつ頼む。担当は提出ごとに `continueWith` があれば `get` で新しい試行を取得する。負荷が高ければ提出時に `handoff: true` を指定できる。圧縮済み、使用率70%以上、または設定したトークン警告値以上でも残りをまとめ役に戻す（DEC-20261226-worker-groups）。

- **Claude Code**：起動時の引数で最初のメッセージと追加の指示を渡し、`--allowedTools "Bash(yoke-cli execution:*)"` で管理実行の操作だけを許す。必要なスキルはセッション用のプラグインで渡す。
- **Codex**：既定では断る。既定のサンドボックス（read-only・workspace-write）の中から、yoke の制御ソケットへつながらない（codex-cli 0.172.0 の `codex sandbox` で確認）。利用者が起動引数で `sandbox_workspace_write.network_access=true` などを選んだときだけ使え、スキルは目次に入れる。
- 使えない理由は起動の計画で返し、通常の起動はそのまま使える。

## Codexの詳細連携を追加する場合

`thread/tokenUsage/updated`などは、そのapp-serverが扱う正しいthreadへ紐付けて初めてセッションusageになる。PTYとは無関係に新server/new threadを起動しても、既存PTY会話の監視にはならない。

正式な同一サーバーへのTUI接続・購読を検証するか、既存CLIのapp-serverをエンジンとして使う構造化セッションビューを別modeで実装する。後者もエージェント本体は既存Codexであり、独自LLMループではない。V1のraw PTYをこの機能の完成として報告しない。

## 未対応時の扱い

基本PTYは継続。詳細状態やusageだけを未取得にする。足りない設定・契約・versionを診断に表示し、他の機能の利用を妨げない。自動的なCLI更新や認証の変更は行わない。
