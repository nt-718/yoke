# Tauri IPCとアプリサービス契約

画面がホストへ依頼する操作、返ってくる結果、非同期通知の契約を調べる資料です。名前と引数は生成一覧、意味・権限・結果はこのページを参照します。

## 先に押さえること

- 画面から渡すキーはcamelCaseです。StateやAppHandleはホストが注入します。
- CommandResultの成功・失敗を確認し、失敗をトーストなどで利用者へ返します。
- domain:changedは変更対象の通知です。該当snapshotを再取得して値を表示します。

## 依頼・結果・更新通知の流れ

![依頼・結果・更新通知の流れ](diagrams/ipc-request.svg)

例：起動の依頼にはrequestIdを付けて重複実行を防ぎます。変更通知を受けただけで同じ起動コマンドを再送しません。

現在のアプリ内部API。Tauriから呼ぶコマンドと、yoke-cliが使う制御ソケットのメソッドを別の節に記載する。ネイティブCLIのJSON-RPCとは別の契約。Tauriの全公開口・型・正確な引数は [コードから生成する一覧](generated/tauri-commands.md) を正本とする。

## 共通形式

```ts
type CommandResult<T> =
  | { ok: true; data: T }
  | { ok: false; error: {
      code: 'VALIDATION' | 'NOT_FOUND' | 'CONFLICT' | 'UNSUPPORTED'
          | 'AUTH_REQUIRED' | 'PROCESS_FAILED' | 'IO' | 'INTERNAL' | 'DENIED';
      message: string; retryable: boolean; detailId?: string;
    }};
```

生のenv、token、フルnative設定、stack traceをmessageへ含めない。作成/起動/配置はrequestIdで冪等化。書込はexpectedRevision/expectedHashのどちらか適切なものを要求する。

## コマンド

| command | 実際の引数キー（?は省略可） | 本文の意味・出力/条件 |
| --- | --- | --- |
| project_pick_folder | title? | ネイティブのダイアログでフォルダを選ぶ。返すのは選択ID（pickId）・候補のリポジトリ名・同じ基準フォルダのプロジェクト（パスはrendererから受け取らない） |
| project_create | name, picks, basePickId? | Project（名前＋リポジトリのリスト＋基準フォルダ）。選んだフォルダで見つかった名前だけを受け付ける。同じ実体は1回だけ |
| project_sources | — | 正本の置き場（設定 `sourceRoots`）ごとの `{root, pickId, repos[], isRepo, baseCandidate, hasClaude}`。読めない置き場は `{root, problem}`（DEC-20261203-read-only-main-clone） |
| project_plan | name, picks, basePickId?, request | 新しいプロジェクトの作業フォルダの計画。プロジェクトは unit_create で作業フォルダと同じトランザクションで作り、既定の作業フォルダにする |
| project_set_home | id, unitId? | 既定の作業フォルダ（このプロジェクトの片付けていないものだけ。null で外す） |
| project_add_repos / project_add_detected / project_remove_repo / project_set_base | id, pickId, repos / id, repos / id, repo / id, pickId? | リポジトリの追加・外す（ファイルは変更しない）、基準フォルダの変更・外す。リポジトリが1つになれば単一リポジトリの機能（git_root）を使う |
| project_list | includeArchived? | Project[]（`archivedAt`。省略時はアーカイブしていないものだけ） |
| project_archive / project_restore | id / id | アーカイブ：一覧・起動・ファイル・作業フォルダの対象から外す（ファイル・Git・タスクの履歴は変えない）。稼働中のrunがあれば CONFLICT。`{id, archived: true, filesTouched: false}`。戻す：Project を返す（アーカイブしていなければそのまま）。同じ基準フォルダの再登録でも戻る（DEC-20261213-archive-projects。以前の project_unregister） |
| task_create / task_update | projectId, title, objective? / id, expectedRevision, patch | Task（`archivedAt`・`launch`・`playbook`）。ステータスは廃止し、patch の status・pendingReason は VALIDATION（DEC-20261127-archive-instead-of-status）。`launch` は起動の設定 `{profileId?, model?, permissionMode?, effort?}`（空・null の項目は既定、patch の `launch: null` で既定に戻す。permissionMode は default・acceptEdits・plan・auto。DEC-20261205-task-agent-model-mode。effort は low・medium・high・xhigh・max、ほかは VALIDATION。DEC-20261218-reasoning-effort）。patch の `playbookId` はプレイブックのその時点の中身を `playbook`（id・name・revision・steps・doneWhen）に写す（アーカイブしたものは VALIDATION、null で外す。DEC-20261216-playbooks） |
| task_set_favorite | id, on | Task。お気に入りの付け外し（DEC-20261205-favorite-tasks）。版（revision）は上げない。Task に `favoriteAt`、`session_list` の行に `taskFavoriteAt`、filter `favoriteOnly` でお気に入りのタスクのセッションだけ |
| task_list | filter? | filter：projectId・archived（省略=アーカイブしていないもの／true=アーカイブ済み／"all"）・awaiting（true=確認待ち）・adapter（その CLI で起動したことのあるタスクだけ。DEC-20261213-dashboard-filters）。Task[]（アーカイブしていないものが先、更新の新しい順）。確認待ち＝セッションがあり、稼働中で作業しているrunがない |
| agent_probe | id | capabilities/version、秘密値なし |
| session_plan_launch | request | 公開LaunchPreview、リスクと能力差。repoはプロジェクトのリポジトリ1つの本線のクローン。initialPrompt=trueなら依頼文を起動時の引数で送るかを判定し、`initialPrompt{requested, send, chars, reason}` を返す（本文は返さない。DEC-20261126-request-as-first-message）。役割の指示（DEC-20261127-agent-role-instructions）は `instructionsChars`（文字数）だけを返し、本文は返さない。`context`（DEC-20261205-context-estimate-and-measure）：CLI が自分で読む指示ファイルと yoke が足す文の見積もり（`cliContext`・`sources[{kind, label, path, chars, tokens, load: start/conditional/skipped, note, scope}]`・`startTokens`・`conditionalTokens`・`skippedTokens`・`missingImports[{from, target}]`・`measured{runId, tokens, at, taskTitle}`（同じプロジェクト・CLI・文脈の設定で前回測れた起動時の量）・`notes`）。中身は返さない。`autocompact{tokens, source: agent/setting, applied}`（DEC-20261205-auto-compact-threshold。0 は CLI の既定で渡さない）。`integration.recallAfterCompact`（DEC-20261205-reinject-first-request：圧縮の後に最初の依頼を戻すフックを足す）。`firstMessage?`（DEC-20261205-continue-in-new-session：依頼文の代わりに送る最初のメッセージ。20,000文字まで。計画には本文を残さない）。`profileIssues[]` の `origin`（`task`：タスクの起動の設定で選んだ権限モードから来た注意。画面の「開始」はこれだけでは起動内容の確認を挟まない。起動時の指定・エージェントの引数から来たものには付けない。DEC-20261218-auto-mode-without-confirm）。`knowledge[]` に `layer`（common / project / task / agent）・`delivery`・`skill`（必要なときだけのスキル名）。常に渡す知識をエージェントの知識より先に重ねる（DEC-20261205-layered-knowledge）。request の `effort?`（なければタスクの値）を Claude Code の `--effort` で渡し、使う値を `effort`（渡さないときは null と issues の理由。Codex・追加の引数に `--effort` がある・CLI が対応しない。再開には当てない。DEC-20261218-reasoning-effort）で返す |
| session_launch | requestId, planId | Session + Run。変更されたplanは再解決 |
| execution_start | requestId, planId | 管理実行を始める（DEC-20261226-task-orchestration）。`session_plan_launch` の request に `managed: {confirmPlan, finalApproval, autoDelegate}` を付けて作った計画だけを使える。結果は `{executionId, runId, …}`。終わっていない管理実行があれば CONFLICT |
| execution_list / execution_for_run | taskId / runId | タスクの管理実行（新しい順。`workerSessionIds` つき）／その run が親か担当のときの `{id, taskId, state, parentRunId, stepId, attemptState, number}`（違えば null）。担当なら `planVersion` と `step{id, title, index, agent}` が付く（DEC-20261226-hand-off） |
| executions_active | — | 終わっていない管理実行（人を待っているものを先に、古い順。アーカイブしたタスクは除く。DEC-20261226-hand-off）。各行は `id, taskId, taskTitle, projectId, projectName, adapter, state, parentRunId, parentSessionId, workerRunIds, finalApproval, stopReason, lastSeq, updatedAt`、計画の後は `stepsTotal, stepsDone, step{id, title, index, state, agent, runId, startedAt}, nextAsk`。`waitingFor` は plan・questions・gate・final・paused・worker（結果を出さずに応答を終えた担当）・lead（動く番なのに止まったまとめ役）・null。待っていれば `ask{title, …}`（gate では担当の書いた問いの全体）。自分で一時停止したものと、質問への返事をまとめ役が読んでいる間は null |
| execution_get | id | 今の状態：`state`・`revision`・`base`・`spec`・`steps[]`（判定・試行・成果物）・`criteria[]`・`waiting[]`（gate は `ask` と、見るものを読む `ask.runId`。lead は `runId`・`limit`（同時稼働の上限に達しているときの数））・`proposal`（`agents`＝工程ごとの担当の名前）・`decisions[]`（人が決めたこと。`stepId`・`title`・`said[]`。進め方への一言は `stepId` が null）・`report`・`nextActions` |
| execution_events | id, after | 履歴（`after` より後の連番）。本文は含まない |
| execution_artifact | id, artifactId, version | 成果物の版の中身と、前の版との `diff`。ファイルが提出の後に変わっていれば CONFLICT |
| execution_pause / execution_resume / execution_cancel | request / request / request | request は `{executionId, expectedRevision, requestId}`。再開は、確かめる点があれば CONFLICT（`confirmed: true` で進む）。親を起動し直したら `launched`・`runId` を返す。止めていない実行で、動いている親が先へ進まないときは、声をかけ直すだけ（状態は変えない。DEC-20261226-hand-off） |
| execution_decide | request | 人の承認。上に加えて `target`（plan・gate・final）・`decision`（approve・reject）・`reason`（最大4,000文字。plan・gate は承認でも書け、`decisions` でまとめ役と担当に渡る。final の承認では使わない）・`answers`（gate だけ。質問ごとに選んだ選択肢の番号か null。承認ではすべてに答えが要る）と、見ていた版（`specVersion`・`planVersion`／`stepId`・`gateId`・`artifactVersion`・`artifactHash`／`digest`）。最終差し戻し（final・reject）では、合格済みの戻り先 `stepId` も必須。版が変わっていれば受け付けない |
| run_activity | runId | 活動履歴（DEC-20261126-activity-history-per-request）：`conversation{available, located, reason}`、`timeline{before, turns[{index, startedAt, prompt, outcome, durationSec, toolCount, failedCount, editedFiles, additions, deletions, reply, steps}], turnsOmitted}`。依頼文・ツールの要約・応答の1行目は会話ログから読み、DBへ保存しない |
| session_list | filter? | 状態snapshotの配列。cursorは変更通知に含む。各行に `taskArchivedAt`・`sessionTitle`（エージェントの名前。なければnull）・`agentId`/`agentName`/`agentIcon`（起動時snapshotのエージェント。名前・アイコンは現在の定義。エージェントなしはnull）。profileIdはそのエージェントで起動したrunだけ（経歴。DEC-20261127-agent-icon-and-bio）。`branch` は稼働中か runId/runIds 指定のときは今のブランチ（テーマは各リポジトリの要約）、それ以外は作成時に記録した値。今と記録が違えば `branchRecorded` に記録を入れる（DEC-20261205-show-branch-and-folder）。文脈の実測（DEC-20261205-context-estimate-and-measure）：`context.usedTokens`（今の会話の量）、`ctxFirstTokens`・`ctxPeakTokens`・`ctxCompactions`・`ctxEstimate{startTokens, conditionalTokens, files, cliContext}`。画面が使える機能（DEC-20261212-feature-based-ui）：`features{resume, fileAttachments, subagentMentions, sendPrompt}`（起動時の能力と会話の ID から Rust が決める。画面は adapter ではなくこの値で分ける） |
| session_handoff_draft | runId | 新しいセッションで続けるための引き継ぎメモ（DEC-20261205-continue-in-new-session。書き込まない）：`{runId, taskId, adapter, profileId（今も使えるエージェント）, sessionName, workspace（前のセッションと同じ）, changedFiles, text, live}` |
| session_fork_draft | runId, itemId | 選んだ表示項目までの会話テキスト（DEC-20261212-branch-from-message。書き込まない）：`{runId,itemId,taskId,adapter,profileId,sessionName,workspace,cwd,text,omittedMessages,truncatedMessages,imagesOmitted,olderSkipped,located}`。対象はユーザーの発言・返答。後続の発言・思考・ツール・画像は本文に含めない |
| context_check | request | 指示ファイルの診断（DEC-20261205-instruction-file-diagnosis。読むだけ）：プロジェクトの既定の作業フォルダ（なければ起動の場所）で、CLI が自分で読むファイル `files[]`（DEC-20261205-context-estimate-and-measure の行＋`tracked`）、`startTokens`・`conditionalTokens`、`findings[{id, kind: large/bigSection/duplicate/duplicateAcross/missingImport, path, label, line, message, detail, tokens, fix: removeDuplicate/removeImport/moveSection?, other}]` |
| context_fix_plan / context_fix_apply | request / planId | 直し方の計画（差分 `diff`・`warnings`・移す知識 `knowledge{title, scopeKind}`。ファイルは変えない）／適用（原本の hash が計画のときと同じときだけ原子的に保存。元の中身を `<データ>/instruction-history/` に残す。moveSection は「常に渡す・必要なときだけ」の知識を作る。結果 `{path, backup, knowledgeId}`）。画面からはパスを受け取らない |
| run_context / context_recent | runId / request? | 振り返り（DEC-20261205-context-review。読むだけ。context_recent の request は `{days?(30), limit?(10), projectId?, adapter?}`、DEC-20261213-dashboard-filters）：`{firstTokens, peakTokens, compactions, estimate, current, resumed, loads[{path, memoryType, loadReason, chars}], heavyOutputs[{tool, summary, chars, tokens}]（Claude Code の会話ログ、上位10）, toolTotals[]}` ／ 最大の多い順の `runs[]`（測れたもの、アシスタントを除く） |
| context_analysis | runId | コンテキストの分析（DEC-20261212-context-trend-analysis。読むだけ。会話ログの全文を読む。64MB まで、.zst は展開）：`{available, reason?, adapter, resumed, runFirstTokens, estimateTokens, cliTokens（最初の応答−見積もり。再開でないとき）, runStartStep（再開でこの起動の最初の応答）, steps[{ts, tokens, delta, cacheRead, cacheWrite, uncached, output, model, request, afterCompact, adds[{kind: toolResult/toolInput/user/assistant/cli, tool?, label, tokens}]（上位3、概算）, added}]（新しい1000）, stepsOmitted, requests[{ts, text, startTokens, endTokens, delta, steps, tools, output, durationMs, compacted, top[]}]（新しい300）, requestsOmitted, compactions[{ts, preTokens, postTokens, request}], breakdown[{kind: start/…/other, tokens}]（最後の圧縮の後。合計は current）, current, firstTokens, cache{read, write, uncached, output, steps}, repeats[{tool, label, count, tokens}], subagents[{label, agentType, used, returned}], images}`。tokens・delta は実測、adds・breakdown の種類は文字数からの概算。DB へ保存しない |
| run_guidance | runId | セッションが従っているもの（DEC-20261212-show-effective-instructions。読むだけ）：`{adapter, focus{file, exists, text}|null（作業フォルダで起動したときだけ。TASK.md の Current focus を毎回読む）, plan{file, exists, now[], next[], done[]}|null（DEC-20261212-live-work-plan。作業フォルダで起動したときだけ。`config/plans/<タスクID>.md` の Now・Next・Done を毎回読む。項目はリストの印とチェックボックスを外した本文）, agent{id, name, icon}|null, knowledge[{id, title|null（消えた項目）, layer, delivery}]（起動時の記録）, skills[]|null（このセッションだけのプラグインで読み込んだスキル名。Claude Code だけ）, instructions[{path, memoryType}]|null（CLI が読んだと知らせた指示ファイル。Claude Code だけ）}`。null は「取れない」で、0件と分ける |
| agent_usage | id | エージェントのスキルと必要なときだけの知識が、直近20回の起動（Claude Code）で呼ばれた回数（DEC-20261205-unused-skill-notice）：`{runs, skills[{id, name, launches, invocations, lastAt, unused}], knowledge[{id, title, skill, launches, invocations, lastAt, unused}]}`。launches は起動時にそれを持っていた起動の数。3回以上で0回なら unused |
| session_rename | sessionId, name | エージェント（セッション）の表示名を設定（DEC-20261127-agent-profile-names）。前後の空白を除き、制御文字は空白、40文字超は VALIDATION、空なら名前を外す。CLIには送らない |
| session_mode_get | runId | チャットの権限モード（DEC-20261202-switch-model-and-mode。Claude Codeのみ）：`{supported, modelSwitch, mode, source(live/transcript/hook/launch/unknown), switchable, blocked(unknown/launchedLoose/outOfCycle/noSignal), modes, effort}`。`effort` は起動の引数の `--effort` の値（指定がなければ null。DEC-20261223-hide-unknown-input-values）。`live` はCLIが知らせたモード（OpenTelemetry のイベント `permission_mode_changed`・計画の承認の hook。会話ログにモードの行が増えるまで。DEC-20261202-confirm-mode-switch）。`modelSwitch` は `/model <別名>`（Claude Code の別名）でモデルを切り替えられるか（Claude Code だけ true。画面はこの値でモデルの選択を出す。DEC-20261212-model-picker-when-switchable）。`noSignal` はモードの変化を受け取れないセッション（着地を確かめられないので切り替えない）。現在値は会話ログの最後の `permission-mode` 行・依頼の行の `permissionMode`（計画の承認のあとは、次の行まで ExitPlanMode の PostToolUse hook の値。DEC-20261202-plan-approval-in-chat）、なければ hook の `permission_mode`、起動引数（表示だけ）。メモリのみ。画面は3秒ごとと、entity `sessionMode`（id=runId）の通知で再取得する |
| session_mode_set | runId, mode | Shift+Tab を1回ずつ送り、会話ログで着地を確かめながら目的のモードまで進める（最大5回）。承認待ち・入力待ち、bypass付きの起動、現在が bypassPermissions／dontAsk、現在のモードを確認できないとき、着かなかったときは CONFLICT。`{mode}`。モデルは `session_send_prompt` で `/model <別名>` を送る（専用コマンドなし） |
| prompt_suggestion_get | runId | チャットの入力欄の「次の指示の候補」（DEC-20261202-next-prompt-suggestion）：`{text, turnKey}`、なければ `{text: null}`。応答終了のhookで生成し（設定 `promptSuggestEnabled` がオンのときだけ）、変わると entity `suggestions`（id=runId）を通知する。メモリのみ。Tab で入力欄に入れる処理は画面側 |
| conversation_read | runId, knownRev? | 会話表示（DEC-20261126-chat-view）：`{available, rev, located, file, olderSkipped, omitted, items, ctxPoints, ctxWindow}`。`knownRev` が今の版なら `unchanged: true` で項目を省く。項目の `tool` に `outTokens`（結果の概算トークン。DEC-20261210-context-size-breakdown）・`description`（Bash の呼出に添えた目的の1行。札の見出し。DEC-20261215-group-tool-calls）・`action`（Bash 以外で入力から作った「何をしたか」の文。表示言語で、判定には使わない。DEC-20261218-tool-card-headings）・`agent`・`background`（DEC-20261210-show-subagents-and-background）、項目に `ctx`（その応答を作ったときのコンテキストの量）・`cmd`／`skill`（スラッシュの行）・`compact`（圧縮の境目）。`ctxPoints` は応答ごとの量 `[{ts, tokens, compact}]` を160点に間引いたもの、`ctxWindow` は Codex の窓の大きさ（DEC-20261210-context-size-breakdown） |
| session_now | — | いまの動き（DEC-20261202-live-activity-in-overview）：稼働中のrunごとに `{runId: {rev, step}}`。`step` は `{kind: "tool", name, title, since, others}`（結果のないツール呼出。承認待ちを含む）／`{kind: "thinking", since}`（hooksで作業中、かつ実行中のツールなし）／null。`rev` は会話ログの版で、チャットは進んだら読み直す。会話ログに対応しないCLIは含めない。`agents`・`background` は動いているサブエージェント・裏の作業（`conversation_agents` と同じ形。DEC-20261210-show-subagents-and-background）。表示のたびに会話ログから作り、DBへ保存しない |
| conversation_agents | runId | サブエージェントの呼出と裏の作業（DEC-20261210-show-subagents-and-background）：`{available, agents: [{toolUseId, itemId, parentAgentId, depth, agentId, description, agentType, model, background, state, startedAt, endedAt, lastAt, toolUses, ctxTokens, totalTokens, durationMs, summary, hasLog, step}], background: [{toolUseId, itemId, name, title, state, startedAt, endedAt, summary}]}`。`state` は running／done／failed／stopped／unknown（会話ログの結果と `<task-notification>` から。メインの終了後に知らせのない裏の作業は unknown）。入れ子は親の直後 |
| conversation_agent_read | runId, agentId, knownRev? | サブエージェント1つの会話（DEC-20261210-show-subagents-and-background）。`conversation_read` と同じ項目の形。会話ログがなければ `{available: false, reason}` |
| approval_pending・approval_answer | runId（・id・answer） | チャットからの承認（DEC-20261130-chat-approvals-questions）。answer は `{decision:"allow"}`・`{decision:"deny", reason?}`・`{decision:"answer", answers}`・`{decision:"plan", mode:"acceptEdits"|"default"}`（計画の承認。DEC-20261202-plan-approval-in-chat）。答えの種類は承認の種類（preview の `answerable`：tool・question・plan・terminal）と合うものだけ受ける。画面からだけで、制御ソケットにはない |
| session_slash_commands | runId | チャットの入力欄の / の候補（DEC-20261128-chat-slash-commands）：`commands[{name, description, argumentHint, aliases, kind: ui/output/prompt, argsSkipUi, source: builtin/project/user/plugin, sourceLabel}]`・`verifiedVersion`・`cliVersion`・`versionMatches`・`notes`。コマンド・スキルの本文は返さない |
| session_subagents | runId | チャットの入力欄の `@` の候補（DEC-20261205-mention-subagents）：`agents[{name, description, source: project/user/plugin/builtin, sourceLabel}]`・`notes`。Claude Code のみ（Codex は空）。プロジェクトは作業フォルダから Git のルートまでの `.claude/agents`（近いものが先）→ `<CLAUDE_CONFIG_DIR>/agents` → 有効なプラグインの `agents`（`plugin:サブフォルダ:name`）→ 組み込み（2.1.335 で確認）。`name`・`description` のない定義と、`@agent-` で送れない名前は出さない。本文は返さない |
| session_send_prompt | runId, text, attachments? | 入力欄から送る：添付の画像のパスを1枚ずつ貼り付け→本文の貼り付け（制御文字を除く）→Enter。`{sent, images, openTerminal, command}`：端末に画面を開く組み込みのコマンドなら openTerminal=true（DEC-20261128-chat-slash-commands）。添付はIDだけを受け取り、Rustが保存先へ解決する（DEC-20261128-chat-image-input） |
| session_attach_data | runId, data, name? | 貼り付け・ドロップしたものを保存（DEC-20261128-chat-image-input・DEC-20261205-chat-file-attachments）。画像（PNG・JPEG・GIF・WebP を先頭のバイトで判定）、Claude Code ならファイル（csv・tsv・txt・md・json・yaml・yml・xml・log・pdf。拡張子と中身で判定：テキストは UTF-8、PDF は `%PDF-`）。20MBまで、稼働中のrunだけ。`{id, name, mediaType, bytes, kind: image/file}`。パスは受け取らない |
| session_pick_attachments | runId | ネイティブのダイアログで選んで保存（DEC-20261128-chat-image-input・DEC-20261205-chat-file-attachments。Claude Code は画像とファイル、Codex は画像だけで絞り込む）。`{cancelled, attachments[{id, name, mediaType, bytes, kind, preview?}], errors[{name, message}]}`。previewは画像で4MB以下のdata URL |
| session_attachment_remove | runId, id | 送る前に外した添付を消す |
| conversation_image | runId, itemId, index | 会話の項目の画像の本体 `{mediaType, data}`（DEC-20261128-chat-image-input）。メモリに残っている表示できる形式のものだけ。項目の `images[{index, mediaType, stored}]` は参照だけ |
| bookmark_list | filter | filter は `{runId?, sessionId?, taskId?}`。チャットのブックマーク（DEC-20261218-chat-bookmarks）`[{id, sessionId, itemId, role, excerpt, itemTs, createdAt, taskId, sessionTitle, taskTitle, projectId, runId}]`（runId はそのセッションの最新の run）。セッションの順、その中は発言の時刻の順 |
| bookmark_add / bookmark_remove | runId, itemId / id | add は会話ログからその項目を引き直し、人の発言・AI の返答だけを受ける（ほかは VALIDATION、ないものは NOT_FOUND）。同じ発言は1つ（既にあればそれを返す）。抜粋は本体が作る（空でない最初の行、見出し・引用の記号を省いて120文字まで） |
| tab_window_open / tab_window_close | id, title, tabs, bounds?, focus? / id | タブの別ウィンドウ（DEC-20261218-tab-windows）。tabs は `{tabs, active}`。focus `{runId, itemId?}` は、開いているウィンドウへ `tab-window:focus` を送り、その中で run へ移って発言へ飛ぶ（メインから開いた run・ブックマークがそのウィンドウにあるとき。DEC-20261218-chat-bookmarks）。id は `w_` で始まる英数字（ラベル `tab-<id>`）。開いていれば前に出すだけ。bounds は論理座標 `{x, y, w, h}` |
| tab_window_state / tab_window_sync / tab_window_return | id / id, tabs, active? / id, tab | 別ウィンドウの中身（開いたとき・同期した最後のもの）。sync はメインへ `tab-window:sync`、return はタブを中身ごとメインへ `tab-window:return` で渡してメインを前に出す。閉じるとメインへ `tab-window:closed`、動かすと `tab-window:bounds`。ネイティブメニューの `menu:workspace` に宛先 `to`（`main` か別ウィンドウの id） |
| ui_apply_appearance | — | 保存した配色・デザイン・背景透過をウィンドウへ当てる（DEC-20261127-light-and-system-theme・DEC-20261128-color-themes-and-transparency）：外観（タイトルバー）、配色テーマの背景色、透過中はウィンドウの背景を透明にしてmacOSの半透明の素材（ぼかし）を付け外しする。値は画面から受け取らず設定から読む（旧 `ui_set_theme` を置き換え） |
| hotkey_status / app_hide | — / — | 呼ぶキー（DEC-20261201-global-hotkey）の登録の状態 `{registered, error}` / アプリごと隠す。キーの変更は `settings_update` の `globalHotkey`（登録できたときだけ保存）。押すとイベント `hotkey:pressed`（`{front}`） |
| session_input | runId, data?, binary? | 最大64KiB/chunk、対象所有権とrunningを検証 |
| session_resize | runId, rows, cols | 上限/下限検証 |
| session_stop | runId, mode | process state。forceは別mode |
| interrupted_list / interrupted_resume / interrupted_dismiss | — / runIds / — | 途切れたセッション（DEC-20261201-resume-interrupted-sessions）：`[{runId, sessionId, label, projectName, by: quit/lost, resumable, reason}]` / `{resumed[{oldRunId, runId, sessionId, label}], skipped[{runId, label, reason}]}` / `{dismissed}`。依頼は送らない。確認が要るものは skipped |
| git_changes / git_diff | workspaceId / workspaceId, path, kind, repo? | raw path任せにしない差分。テーマ・リポジトリ置き場では `multi: true` とリポジトリごとの一覧を返し、git_diffはrepoで対象を指定する。git_diffはハンク単位の操作に使う `hunks`（id・newStart）と、ハンクで扱えない理由 `hunkNote` も返す（DEC-20261127-git-in-app） |
| worktree_plan / worktree_create | projectId, name, branch, base? / planId | 作成先/branchを検証 |
| worktree_remove | worktreeId | dirtyと稼働参照を確認 |
| project_repos / project_repo_branches | projectId / projectId, repo | リポジトリ置き場の配下の本線のクローン（現在のブランチ）/ ブランチ候補・既定の分岐元・別の場所で開かれているブランチ。見つかったリポジトリ以外は受け付けない |
| unit_plan / unit_create | projectId, request / planId | テーマの作成計画（各リポジトリのexisting/remote/new/detachedと問題）。問題があればplanIdを返さない。allowShare=trueで、選んだリポジトリのすべてで同じブランチを開いているこのプロジェクトの作業フォルダがあれば、planIdなしで `sharedUnit`（id・slug・displayPath・branchSummary・liveRuns）を返す（DEC-20261127-second-task-same-branch）。autoSlug=trueなら作業フォルダ名の重複に連番を付け `slugChanged` を返す。createは計画後の変化（同名ブランチ・使用中）を再確認し、失敗時は作ったものを戻す |
| unit_list / unit_import | projectId / projectId, slug | テーマ（リポジトリ・ブランチ・今やる1件・稼働数）と、作成先にある未登録のテーマ。importはtheme.jsonのクローンがこのプロジェクトのリポジトリで、フォルダがそのworktreeの場合だけ登録 |
| unit_move_targets / unit_move | id / id, projectId | 作業フォルダの正本のクローンをすべて含むほかのプロジェクト / 登録先だけを移す（ファイルは変えない。稼働中は拒否。元の既定を外し、先に既定がなければ既定にする） |
| unit_check_remove / unit_remove | id / id | 稼働中のセッション・シェル、未コミット、未pushがあれば片付けない。worktreeを--forceなしで外し、残りを `.archive` へ移す。ブランチは残す |
| dashboard_query | request | kpis（liveRuns・attention・reviewTasks）・attention（承認と入力）・sessions（セッションごとの使用量を含む）。期間指定はセッションの絞り込みに使う |
| usage_query | request | 期間・合計・日別・CLI別・モデル別・プロジェクト別・セッション別の使用量、計測範囲、別系列のアカウント履歴 |
| knowledge_list / knowledge_get | filter? / id | metadata+本文+hash |
| knowledge_save | request | revision。CONFLICTで保存しない。request に `title`・`body`・`kind`・`scopeKind` 等と `autoApply`（常に渡す）・`delivery`（always / on_demand）・`useWhen`（必要なときだけの説明、200文字まで）。更新でキーがなければ今の値（DEC-20261205-layered-knowledge） |
| knowledge_archive | id, expectedRevision, archived | 原本削除ではない |
| playbook_list / playbook_get | filter? / id | プレイブック（DEC-20261216-playbooks）。filter は q・includeArchived。段にスキルの名前（`skill`）・アーカイブ（`skillArchived`）・見つからない（`skillMissing`）、`stepCount`、エージェントの名前（`profileName`）。get は写したタスクの数（`taskCount`） |
| playbook_create / playbook_save / playbook_archive | value / id, value, expectedRevision / id, expectedRevision, archived | value は `{name, useWhen?, request?, steps[{text, skillId?, doneWhen?}], doneWhen?, profileId?}`。段は1〜30、ないスキル・エージェントは NOT_FOUND、秘密らしい値は VALIDATION。save は全体を置き換え、版が違えば CONFLICT。写したタスクは変えない |
| tool_list / tool_get / tool_read | filter? / id / id | ツール（DEC-20261202-tools-and-library）。ファイルの有無・OpenAPIの要約（`api`・`apiError`）・持たせているエージェント / 中身（512KBまで、表示用） |
| tool_register_dialog / tool_relink_dialog | — / id, expectedRevision | ネイティブのファイル選択で登録・場所の変更。登録済みなら `created:false`。画面からパスは受け取らない |
| tool_save / tool_archive | id, patch, expectedRevision / id, expectedRevision, archived | 版が違えばCONFLICT。ファイルは変えない |
| deployment_plan | request | 既存差分、反映タイミング、compatibility |
| deployment_apply | planId | Deployment、対象の原子的更新 |
| skill_validate | id | 診断のみ。スクリプト実行なし |
| skill_list / skill_archive | filter? / id, archived | アーカイブは一覧とエージェントから外すだけ（ファイルは消さない。DEC-20261208-archive-skills）。CLIへ配置中ならCONFLICT。戻せるのは人がアーカイブしたものだけ（原本なし・フォルダの登録解除によるものは読み直しで決まる） |
| profile_save | id?, name, config, expectedRevision? | 解決snapshot、未対応項目 |
| profile_list / profile_get | includeArchived? / id | 画面の「エージェント」。configに instructions・icon・summary（DEC-20261127-agent-role-instructions/DEC-20261127-agent-icon-and-bio）。一覧の各行に `runCount`・`lastStartedAt`、`profile_get` に `stats{runs, sessions, tasks, live, firstStartedAt, lastStartedAt}`（経歴の集計。トークンは合算しない）。どちらも `archivedAt` を返す |
| profile_archive / profile_restore | id / id | アーカイブと戻す操作（DEC-20261130-restore-archived-agents）。戻す対象がなければNOT_FOUND。restore は `profile_get` に `sameName`（同じ名前のほかのエージェントの数）を添える |
| backup_create / backup_restore | label? / backupId | 整合世代。復元は稼働状態を確認 |
| integration_diagnose | runId | 受信状況と不足条件 |
| external_apps | — | 許可リストのアプリ（id・種類・導入状況）と既定アプリ |
| open_in_app | target, app?, kind?, path? | 許可リストのアプリを `/usr/bin/open` で起動。実パスはDBから解決し、作業フォルダ内に限定。テーマをエディタで開くときは `<名前>.code-workspace` を開く。app `default`（既定のアプリ）はHTMLファイルだけ（DEC-20261129-safe-html-view） |
| shell_open | target（`run:`/`project:`/`worktree:`/`unit:` のID。`main:<作業場所>[\|<リポジトリ>]` はその作業場所の本線のクローン。DEC-20261212-shell-beside-chat）, rows?, cols? | 作業フォルダでログインシェルをPTY起動（実行ファイル・引数・コマンドは受け取らない）。入出力は session_input / session_attach 等を同じIDで使う |
| editor_open | target, rows?, cols?, path?, line? | ユーザーのエディタ（設定 `paneEditor`。nvim/vim/絶対パス）をログインシェルの環境で作業フォルダにPTY起動（DEC-20261127-editor-pane）。シェルと同じIDの体系で、shell_list・shell_close・session_input 等を使う。shell_list の行に `tool: "editor"`・`editor`（nvim/vim）・`unsaved`（nvimの未保存ファイル数。不明ならnull）。未保存があるか不明なら `busy` |
| editor_open_file | target, path, line? | そのファイルを含む作業フォルダで開いているnvimへ送って開く（`opened: true, shellId`）。なければ `opened: false`（rendererが editor_open で新しいペインを開く）。作業フォルダ外・フォルダ・存在しないファイルは拒否 |
| file_ref_resolve | target, reference | 作業フォルダ内に実在するファイルの候補 `candidates: [{path, display}]`（最大20件）。path は open_in_app・editor_open_file と同じ基準の相対パス。そのままのパス→各リポジトリ直下→`git ls-files`（追跡中＋無視されていない未追跡）の末尾一致の順に探す。`..`・存在しないものは返さない（DEC-20261127-open-chat-file-refs）。作業フォルダの外は、絶対パス・`~/` で書かれ、ホームフォルダか一時フォルダの開いてよい場所（隠しフォルダ・ライブラリ・鍵の名前・yokeのデータを除く）のファイルだけを、実体の絶対パスで `outside: true` を付けて返す（DEC-20261203-open-outside-files） |
| file_ref_exists | target, references | 各参照が file_ref_resolve で候補を持つか（`[bool]`、同じ順）。`git ls-files` は1回の呼び出しの中で使い回す。チャットは見つかる参照だけをリンクにする（DEC-20261128-link-only-existing-files） |
| file_view | target, path, knownRev? | Markdown・CSV・PDF・画像・HTML（DEC-20261129-safe-html-view）と、そのほかの文字のファイル（`kind: text`。DEC-20261129-view-text-files。バイナリと `.git` の中は断る）の中身（`kind`・`mime`・`size`・`modifiedAt`・`rev`・`base64`）。knownRev が今と同じなら `unchanged: true` だけ。作業フォルダの外・対象外の種類・中身の不一致・上限を超えるものは拒否（DEC-20261129-file-viewers） |
| file_view_list | target | 表示できるファイル `files: [{target, place, path, kind}]`（新しい順、20,000件まで。超えたら `truncated`）。整えて表示する種類に加え、コード・設定・拡張子のないファイル（`kind: text`）も含め、拡張子で文字でないと分かるもの・開けない symlink は除く（DEC-20261221-quick-open-files）。Gitは追跡中＋無視されていない未追跡。Gitの外は隠しファイルを除く。作業フォルダの外にあるそのプロジェクトのリポジトリは、target が `repo:<プロジェクトID>/<名前>`、place がリポジトリ名（DEC-20261129-project-files-tab） |
| project_places | id | 設定されている場所 `roots: [{target, base, repo, exists, displayPath, start, files, missing}]`。files はその直下にある CLI の指示・設定（adapter・label・path・name・dir・inside）、missing は無い主な指示ファイル（DEC-20261129-project-files-tab） |
| file_tree | target, dir? | フォルダの直下 `entries: [{name, path, dir, link, inside, ignored}]`（2,000件まで）。名前だけで中身は返さない。`.git`・作業フォルダの外は拒否（DEC-20261129-project-files-tab） |
| editor_status | — | 設定のエディタの解決結果（available・path・flavor、または reason） |
| git_repo_state | workspaceId, repo? | ブランチ・upstream・ahead/behind・origin有無・進行中の操作（merge/rebase/cherry-pick/revert）・最後の取得・ステージ済み/競合の数・stash一覧・同じリポジトリで動いているエージェントのタスク名（DEC-20261127-git-in-app） |
| git_log / git_branches | workspaceId, repo?, limit? / workspaceId, repo? | 履歴（未pushの印つき）／ブランチ（手元・origin・現在・別の場所で開いているもの・既定の分岐元） |
| main_test_status | workspaceId, repo? | 本線で試す（DEC-20261203-try-on-main-clone）。`{isMain, main{display, branch, head, dirty, agents}, source{display, branch}?, active{sourceDisplay, sourceTarget, sourceRepo, sourceBranch, fromThis, returnBranch, returnCommit, snapshot, startedAt, updatedAt}?, canStart, startBlockers, canEnd, endBlockers, moved}`。作業コピーからも本線のクローンからも同じ記録を返す |
| main_test_start | workspaceId, repo? | 作業コピー（worktree）の今の状態（未コミット・未追跡を含む）をHEADを親にしたコミットにして（一時的なindex。作業コピーは変えない）、本線のクローンを `checkout --detach` する。本線に未コミット・未追跡・途中の操作があれば CONFLICT。持ち込み中なら置き換える（戻す先は最初の記録）。返り値は status に `uncommittedIncluded`・`refreshed` |
| main_test_end | workspaceId, repo?, forget? | 本線を記録したブランチ（detachedだったならコミット）へ checkout して記録を消す。持ち込んだ後に本線で変更されたものがあれば CONFLICT。本線が別の所へ移っていれば CONFLICT（forget で本線に触れず記録だけ消す）。`{restored, main, branch}` |
| main_test_repos | workspaceId | 作業場所のリポジトリごとの main_test_status に `repo`（1つなら null）・`shellTarget`（`main:<workspaceId>[\|<repo>]`）を足した配列。本線が見つからないリポジトリ・Git でない場所は含めない（DEC-20261212-shell-beside-chat。チャットのペインの帯・シェルのメニュー） |
| git_op | workspaceId, repo?, op, args? | op：stage・unstage・discard（paths）、stage_all・unstage_all、stage_hunk・unstage_hunk・discard_hunk（path, hunkId）、commit（message, amend）、fetch、pull（mode: ff/rebase）、push（force）、switch（branch）、create_branch（name, start?, switch）、stash_push（message?, untracked）、stash_pop・stash_apply・stash_drop（index）、merge・rebase（ref）、abort・continue。成功で `{ok, output, branch, trashed?}`。gitの失敗は PROCESS_FAILED（標準エラーの文言） |
| issue_sources | projectId | 課題の取得元：GitHub（gh の有無・プロジェクトのGitHubリポジトリ）、Backlog（スペース・APIキーの有無・設定したプロジェクトキー）。値・APIキーは返さない（DEC-20261127-issues-in-app） |
| issue_list | projectId, request | 課題・PRの一覧（最大50件）と、課題ごとの関連するタスク・作業フォルダ。プロジェクトにないリポジトリ・設定していないBacklogのプロジェクトは拒否 |
| issue_get | projectId, key | 課題の本文・コメントと関連。取得だけで更新しない |
| issue_set_backlog_projects | projectId, keys | そのプロジェクトで読むBacklogのプロジェクトキー（設定 `issueBacklogProjects`） |
| shell_find | target, ids | ids の順に、target と同じフォルダで動いているシェル（エディタは除く）を探してIDを返す。なければ null（DEC-20261212-shell-beside-chat。⌥⌘T で開いているシェルへ移る） |
| shell_list / shell_close / shell_terminate_leftovers | ids? / id, force? / id | 状態（稼働・前面プロセス・終了）。前面で別のプロセスが動いていればforceなしはCONFLICT。閉じるとSIGHUP→SIGTERM→SIGKILL |
| ai_work_sources | — | 課題の取得元：ghの有無・Backlogのスペースと出典・APIキーの有無と出典（値は返さない。DEC-20261127-start-from-issue/DEC-20261129-ai-entry-and-library） |
| ai_work_load_shell_env | — | 押したときだけログインシェル（対話）の設定から `BACKLOG_API_KEY`・`BACKLOG_SPACE` を読み、アプリの実行中だけメモリに置く。返すのは見つかったかどうかだけ |
| unit_attach_issues | projectId, unitId, issues | 課題を読み、写しを作業フォルダの `config/docs/issue-*.md` に書き（同じ写しは増やさない）、毎回渡るルールの「仕様」に載せる。読めない課題は warnings に入れて止めない（DEC-20261129-ai-entry-and-library） |
| proposal_apply_memory | id, expectedRevision, title, body, agentIds | メモリの変更案を、人が直した内容で保存し、選んだエージェントの知識に足す。紐づけの失敗は result.warnings（DEC-20261129-memory-proposals） |
| automation_list / automation_get | — / id | 自動化（DEC-20261127-automations）：`trigger`・`action`・`options`・`enabled`・`nextFireAt`・`last`（直近の実行）・`names`（タスク・プロジェクトの表示名） |
| automation_create / automation_update | request / id, expectedRevision, request | 検証して保存する（不正な組み合わせ・存在しないタスク/プロジェクトはVALIDATION、古いrevisionはCONFLICT）。スケジュールは次の予定を計算する |
| automation_set_enabled / automation_delete | id, enabled / id | 有効・無効（次の予定を再計算）／削除（非表示にし、実行の記録は残す） |
| automation_run_now | id | 条件に関係なく1回実行した記録。対象をイベントから決める自動化はVALIDATION |
| automation_firings | filter | 実行の記録（新しい順）：`outcome`（running/done/skipped/failed/missed）・`detail`（きっかけ）・`message`・`runId`。実行のたびに domain通知 `automation_fired`（id=記録のID） |

`session_plan_launch` の `promptAutomationId`：自動化の依頼（DB）を最初のメッセージにする。本文はrendererから受け取らず、起動時に読み直してhashが違えばCONFLICT。

引き継ぎ先のCLIを変える場合（DEC-20261212-handoff-between-clis）は、`session_handoff_draft` のタスク・作業場所・名前・メモを保ち、`session_plan_launch` に選んだ `adapter` と `profileId: null` を渡す。同じCLIなら元の `profileId`（なければnull）を明示する。CodexにはタスクのClaude用モデル・権限モードを適用しない。`initialPrompt.send` がfalseなら起動せず、新しいセッションの起動成功後にだけ元の停止を要求する。

会話の途中から分岐する場合（DEC-20261212-branch-from-message）は `session_fork_draft` の本文を確認・編集し、`firstMessage` と `forkSource: {runId,itemId}` を `session_plan_launch` に渡す。同じタスク・作業フォルダを検証し、resumeとの併用・本文なしを拒否する。起動成功時は新しいsessionにschema v20の `session_forks` を関連付ける。`session_list` は `forkedFromRunId`・`forkedFromItemId` を返す（元が削除されればrunIdはnull）。プロセスの親子関係は変更しない。元の会話の停止やログへの書き込みはしない。

画面の「スマホ」のカード（DEC-20261224-phone-remote）：

| command | 実際の引数キー | 本文の意味・出力/条件 |
| --- | --- | --- |
| remote_status | — | `{enabled, running, error, localUrl, publicUrl, offer{code, expiresInSec, qr{size, path}}, request{id, name, check}, devices[{id, name, createdAt, lastUsedAt}]}`。オン・オフは `settings_update` の `remoteEnabled`、スマホで開く名前は `remotePublicHost`。`qr` は名前があるときだけで、1マス1の SVG のパス |
| remote_tailscale | — | `{state, host, error, command}`。state は missing・stopped・unset・taken・ready・public・unknown（DEC-20261224-phone-over-tailscale）。Tailscale の状態を読むだけで、`command` は人が実行する |
| remote_pair_begin / remote_pair_cancel | — / — | 合言葉を出す（5分・1回）／やめる |
| remote_pair_answer | id, allow | スマホからの登録の求めに答える。登録できる口はここだけ |
| remote_device_revoke | id | 端末の登録を外す。次の要求から断る |

planは期限・hash・revを持つ。plan→apply間に対象が変わっていたらCONFLICT。plan IDを渡せば無条件に任意ファイルへ書ける設計にしない。

## CLI（制御ソケット、DEC-20261127-yoke-cli-control-socket）

`yoke-cli`（`crates/yoke-cli`）は起動中のyokeに制御ソケットで要求を送るだけで、DBを直接開かない。方針は `docs/15-cli-control-plan.md`。

- **ソケット**：`<データフォルダ>/<mode>/control.sock`（0600。接続は同じuidだけ受け付ける）。`yoke-cli` は `YOKE_CONTROL_SOCKET` → `YOKE_DATA_DIR` → `~/Library/Application Support/app.yoke.desktop` の順に探し、`mode.json` のモードを使う。
- **形式**：1行1件のJSON。要求 `{"id","method","params","token"?}`、応答 `{"id","result"}` または `{"id","error":AppError}`。1行8MiBまで、同時接続16、無通信600秒で切断。
- **呼び出し元**：yokeが起動したrunには `YOKE_CONTROL_TOKEN`・`YOKE_CONTROL_SOCKET` を渡す（run終了・起動失敗で失効）。トークンなし＝人、有効なトークン＝そのrun、無効なトークン＝DENIED。識別は自己申告で、保護の根拠はソケットの権限。
- **許可レベル**：act は「CLIのプロセスを起動・入力・停止する」か「yokeの外（CLIのスキルのフォルダ・CLIの設定・登録した原本）へ書き込む」もの（DEC-20261128-cli-skill-management）と、後のセッションの権限・指示を変えるもの（エージェントの `import`・`archive`・`restore`、ルールの `import`。DEC-20261129-confirm-agent-rule-changes。ツールの登録・変更。DEC-20261202-tools-and-library）、yokeが扱うフォルダを増やすもの（プロジェクト・リポジトリの追加。DEC-20261129-assistant-add-project/DEC-20261129-assistant-open-and-read）、シェル・エディタ・外部アプリを開くもの（DEC-20261129-assistant-open-and-read）。read はそのまま実行。write・act は監査記録（表 `control_audit`：呼び出し元・メソッド・対象・結果 ok/error/denied。依頼文・本文は残さない）。**runからの act** は画面の確認（`control_confirm_list` / `control_confirm_answer`、domain通知 `control_confirm`、OS通知は `notifyApproval` に従う）を待ち、300秒で拒否。設定 `controlActAllowedAgents`（エージェントIDの配列）に入ったエージェントのrunは確認しない。開く操作（`shell_open`・`editor_open`・`app_open`）だけは別の設定 `controlOpenAllowedAgents` を使い、互いに影響しない（確認の `rememberScope` が open か act。DEC-20261129-assistant-open-and-read）。ただし `agent_import`・`agent_archive`・`agent_restore`・`knowledge_import`・`tool_register`・`tool_update`・`tool_archive`・`tool_restore`・`project_add`・`project_add_repos` と、権限を緩める引数のあるエージェントの `session_launch` は毎回確認する（`rememberable: false`。記憶もしない）。確認には `diff`（行差分）・`warnings`（権限に関わる引数）・`details`（内訳の見出しと値）を添え、確認中に対象が変わったらCONFLICT、差分が3000行を超えたらVALIDATION（DEC-20261129-confirm-agent-rule-changes）。runからの act は1分20回まで。
- **上限**（runからでも人からでも）：稼働中のCLIセッション8件（シェル除く）、runから起動できる段数2。起動したrunの `parent_run_id` を記録し、`session_list` に `parentRunId`・`parentLabel` を返す。

| メソッド | レベル | params | 結果・備考 |
|---|---|---|---|
| status | read | — | version・mode・dataDir・socket・liveRuns・caller（kind=human/run、runId・taskTitle・agentId・agentName）・limits・methods（名前とレベル） |
| agent_list / agent_get | read | includeArchived? / id（名前かID） | `profile_list` / `profile_get` と同じ |
| agent_export | read | id | `{name, fileName, content}`（ファイル形式は下記） |
| agent_import | act | content, new? | 同名は更新（版+1）、`new` で同名ならCONFLICT。検証は `profile_save` と同じ。`{id, name, revision, created, ignored, notes, warnings}` |
| agent_archive | act | id | runからは毎回画面で確認 |
| agent_restore | act | id（アーカイブしたものの名前かID） | `profile_restore` と同じ。runからは毎回画面で確認（中身と権限に関わる引数を添える） |
| project_list / project_get | read | — / id | |
| project_inspect | read | path（絶対パス） | 追加せずに確かめる（DEC-20261129-assistant-add-project）。`{path, displayPath, name, isRepo, repos, sameBase}`。追加できない場所は VALIDATION |
| project_add | act | path（絶対パス）, name?, repos?（inspect の名前。省略時はすべて） | フォルダを基準フォルダにして追加し、プロジェクトを返す。ファイルは変えない。runからは毎回画面で確認。同じ基準フォルダがあれば CONFLICT |
| project_add_repos | act | id, path（絶対パス）, repos? | フォルダの中のリポジトリを足す。runからは毎回画面で確認。もう入っていれば CONFLICT |
| project_update | write | id, name?, agent?（名前かID。"" で外す）, expectedRevision? | 権限を緩める引数のあるエージェントを既定にするときだけ、runからは毎回画面で確認（DEC-20261129-assistant-open-and-read） |
| unit_list / unit_get / worktree_list | read | projectId / id / projectId | テーマ一覧・テーマ1件・worktree一覧 |
| git_state / git_changes / git_log / git_branches | read | target, repo?（git_log は limit?） | 画面の `git_repo_state` などと同じ |
| git_diff | read | target, path, repo?, kind? | 変更一覧にあるファイルだけ。kind を省くと今の状態から選ぶ |
| main_test_status / main_test_start / main_test_end | read / act / act | target, repo?（end は forget?） | 画面と同じ（DEC-20261203-try-on-main-clone）。start・end は run からは画面で確認（本線・作業コピー・ブランチ・戻す先を見せる） |
| shell_list / app_list | read | — | 開いているシェル・エディタ／開けるアプリ（default を除く） |
| shell_open / editor_open | act | target, where? / ＋ path?, line? | 画面がペインを開く。`{done, shellId, …screen_get}`。入力・終了の口はない |
| app_open | act | target, path?, app? か kind? | `open_in_app` と同じ（default を除く） |
| task_list / task_get | read | filter / id | |
| task_create / task_update / task_archive | write | projectId, title, objective? / id, expectedRevision, patch / id | archive は最新の版でアーカイブする |
| knowledge_list / knowledge_get | read | filter / id | |
| knowledge_import | act | title, body, kind, scopeKind, scopeId? | 常に新規として保存。runからは、メモリはDENIED（DEC-20261129-memory-proposals）、ルールは毎回画面で確認（DEC-20261129-confirm-agent-rule-changes） |
| playbook_list / playbook_get | read | q?, includeArchived? / playbook（IDか名前） | プレイブック（DEC-20261216-playbooks）。作成・変更は画面だけ（頼むことと段は後のセッションの計画に入るため） |
| tool_list / tool_get | read | q?, kind?, includeArchived? / tool（IDか名前） | ツール（DEC-20261202-tools-and-library）。get は OpenAPI のエンドポイントつき |
| tool_register / tool_update | act | path（絶対パス）, name?, purpose?, usage? / tool, name?, purpose?, usage?, path? | 参照の登録・変更。runからは毎回画面で確認（内容・差分）。秘密らしい値はVALIDATION |
| tool_archive / tool_restore | act | tool | ファイルは変えない。runからは毎回画面で確認 |
| skill_list | read | q?, sourceKind?, includeArchived? | スキルの一覧（Claude Code / Codex への配置数つき）。includeArchived でアーカイブ済みも（`archivedAt`・`userArchived`） |
| default_model_get / default_model_set | read / write | — / adapter, model（"" でCLIの既定） | モデルの既定（DEC-20261128-default-model）。`{claudeCode, codex}`（null はCLIの既定） |
| skill_install_bundled | write | — | 同梱の yoke-cli スキルを一覧へ追加（既にあれば `created:false`）。CLIのスキルのフォルダへの配置はしない（`skill_deploy_plan` → `skill_deploy_apply` で行う） |
| skill_get / skill_file_read | read | skill（IDか名前） / skill, path | 名前が同じスキルが複数あれば VALIDATION（IDを求める）。アーカイブ済みは対象外 |
| skill_source_list / skill_source_candidates | read | — / projectId? | 登録したフォルダ／CLIの既定のスキルのフォルダ（登録済みかどうか） |
| skill_source_add | write | path（絶対パス）, projectId? | 候補のフォルダならその種類で、それ以外は native_reference で登録（画面の「その他のフォルダを選択…」と同じ）。ファイルは変えない。登録したフォルダの行を返す |
| skill_source_remove / skill_scan | write | id / — | 登録解除は索引から外すだけ（ファイルは消さない） |
| skill_create / skill_duplicate / skill_validate | write | name, description, body? / skill / skill | yoke管理のスキルの作成・複製、構造チェック（スクリプトは実行しない） |
| skill_deploy_plan / skill_toggle_plan | read | skill, adapter, target（personal/project）, projectId? / skill, adapter, enabled, projectId? | 書き込まない。`planId`（15分・1回）と配置先・ファイル／差分を返す |
| skill_deploy_apply / skill_toggle_apply | act | planId | CLIのスキルのフォルダ・設定ファイルへ書く（DEC-20261128-cli-skill-management）。計画後の変更は CONFLICT |
| skill_undeploy | act | deploymentId | 配置コピーをyokeの管理領域へ移す（外部で変更されていれば CONFLICT） |
| skill_save_file | act | skill, path, content, expectedHash? | yoke管理は新しい版、ネイティブは原本へ（hash 条件付き）。提供元（vendor）は不可 |
| skill_archive / skill_restore | act | skill（IDか名前。restore はアーカイブ済みから探す） | 一覧とエージェントから外す・戻す（DEC-20261208-archive-skills）。ファイルは変えない。CLIへ配置中は CONFLICT（先に undeploy） |
| session_list / session_get | read | filter（`agent` は名前かID） / sessionId | 一覧または1件。文脈の実測（DEC-20261205-context-estimate-and-measure）：`context.usedTokens`（今の会話の量）、`ctxFirstTokens`・`ctxPeakTokens`・`ctxCompactions`・`ctxEstimate{startTokens, conditionalTokens, files, cliContext}` |
| session_fork_draft | read | runId, itemId | 分岐用の引用と同じタスク・作業場所。書き込み・起動はしない（DEC-20261212-branch-from-message。戻り値は上のTauri一覧と同じ） |
| session_handoff_draft | runId | 新しいセッションで続けるための引き継ぎメモ（DEC-20261205-continue-in-new-session。書き込まない）：`{runId, taskId, adapter, profileId（今も使えるエージェント）, sessionName, workspace（前のセッションと同じ）, changedFiles, text, live}` |
| context_check | request: {projectId, profileId?} | 指示ファイルの診断（DEC-20261205-instruction-file-diagnosis。読むだけ）：プロジェクトの既定の作業フォルダ（なければ起動の場所）で、CLI が自分で読むファイル `files[]`（DEC-20261205-context-estimate-and-measure の行＋`tracked`）、`startTokens`・`conditionalTokens`、`findings[{id, kind: large/bigSection/duplicate/duplicateAcross/missingImport, path, label, line, message, detail, tokens, fix: removeDuplicate/removeImport/moveSection?, other}]` |
| context_fix_plan / context_fix_apply | request: {projectId, profileId?, findingId} / planId | 直し方の計画（差分 `diff`・`warnings`・移す知識 `knowledge{title, scopeKind}`。ファイルは変えない）／適用（原本の hash が計画のときと同じときだけ原子的に保存。元の中身を `<データ>/instruction-history/` に残す。moveSection は「常に渡す・必要なときだけ」の知識を作る。結果 `{path, backup, knowledgeId}`）。画面からはパスを受け取らない |
| run_context / context_recent | runId / request?: {days?(30), limit?(10), projectId?, adapter?} | 振り返り（DEC-20261205-context-review。読むだけ）：`{firstTokens, peakTokens, compactions, estimate, current, resumed, loads[{path, memoryType, loadReason, chars}], heavyOutputs[{tool, summary, chars, tokens}]（Claude Code の会話ログ、上位10）, toolTotals[]}` ／ 最大の多い順の `runs[]`（測れたもの、アシスタントを除く） |
| context_analysis | runId | コンテキストの分析（DEC-20261212-context-trend-analysis。読むだけ。会話ログの全文を読む。64MB まで、.zst は展開）：`{available, reason?, adapter, resumed, runFirstTokens, estimateTokens, cliTokens（最初の応答−見積もり。再開でないとき）, runStartStep（再開でこの起動の最初の応答）, steps[{ts, tokens, delta, cacheRead, cacheWrite, uncached, output, model, request, afterCompact, adds[{kind: toolResult/toolInput/user/assistant/cli, tool?, label, tokens}]（上位3、概算）, added}]（新しい1000）, stepsOmitted, requests[{ts, text, startTokens, endTokens, delta, steps, tools, output, durationMs, compacted, top[]}]（新しい300）, requestsOmitted, compactions[{ts, preTokens, postTokens, request}], breakdown[{kind: start/…/other, tokens}]（最後の圧縮の後。合計は current）, current, firstTokens, cache{read, write, uncached, output, steps}, repeats[{tool, label, count, tokens}], subagents[{label, agentType, used, returned}], images}`。tokens・delta は実測、adds・breakdown の種類は文字数からの概算。DB へ保存しない |
| agent_usage | id | エージェントのスキルと必要なときだけの知識が、直近20回の起動（Claude Code）で呼ばれた回数（DEC-20261205-unused-skill-notice）：`{runs, skills[{id, name, launches, invocations, lastAt, unused}], knowledge[{id, title, skill, launches, invocations, lastAt, unused}]}`。launches は起動時にそれを持っていた起動の数。3回以上で0回なら unused |
| session_plan | read | `session_plan_launch` と同じ＋agent?（名前かID） | プレビュー＋`usesCliQuota`・`note` |
| session_launch / session_resume | act | planId / sessionId | 結果に利用枠の注記。再開はそのセッションの前回の作業フォルダ（DEC-20261201-resume-interrupted-sessions） |
| session_interrupted / session_resume_interrupted | read / act | — | `interrupted_list`・`interrupted_resume`（再開できるものすべて）と同じ |
| session_send | act | runId, text（10万字まで）, wait?（{until, timeoutSec}） | 自動化（DEC-20261127-automations）と同じ条件：応答終了のClaude Codeだけ。承認待ち・入力待ち・作業中はCONFLICT（承認を代行しない）。wait は送信前のhookの連番を基準に待つ |
| session_stop | act | runId, mode（interrupt/graceful/force） | |
| session_rename | write | sessionId, name | |
| session_handoff_draft | read | runId | 引き継ぎメモ（DEC-20261205-continue-in-new-session） |
| session_fork_draft | read | runId, itemId | 選択地点までの会話の引用（DEC-20261212-branch-from-message） |
| context_check / context_fix_plan | read | projectId, agent?（名前かID）／＋findingId | 指示ファイルの診断・直し方の計画（DEC-20261205-instruction-file-diagnosis） |
| context_fix_apply | act | planId | 指示ファイルを直す（run からは画面で確認） |
| session_context / context_recent | read | runId ／ days?, limit? | 文脈の振り返り（DEC-20261205-context-review） |
| session_context_analysis | read | runId | コンテキストの分析（DEC-20261212-context-trend-analysis。`context_analysis` と同じ）。yoke-cli `session analyze <runId>` |
| agent_usage | read | name（名前かID） | スキル・知識の使われ方（DEC-20261205-unused-skill-notice） |
| session_wait | read | runId, until（response_finished/exited）, timeoutSec（既定600・最大3600） | すでにその状態なら即座に返る。時間切れはCONFLICT（retryable）。Codexの response_finished はUNSUPPORTED |
| session_tail | read | runId, limit? | 会話ログの直近の発言（`available=false` もある）。項目に `id`（ブックマークの `item`。DEC-20261218-chat-bookmarks）。端末の生出力は返さない |
| bookmark_list / bookmark_add / bookmark_remove | read / write / write | taskId? か runId? / runId, itemId / id | チャットのブックマーク（DEC-20261218-chat-bookmarks）。yoke-cli `bookmark list --task|--run`・`bookmark add --run --item`・`bookmark remove <id>` |
| attention_list | read | — | 承認待ち・入力待ちと、任せた作業の問い（`kind: "managed"`・`waitingFor`・`summary`・`ask`・`taskId`。DEC-20261226-hand-off）（答える口はない。画面の `approval_pending`・`approval_answer` だけ。DEC-20261130-chat-approvals-questions） |
| usage_summary | read | from?, to?, projectId? | range・kpis・coverage・quotas・filtersNotApplied（実測・推定・利用枠を分けたまま） |
| workspace_open / workspace_arrange | write | runId / arrange（tab/auto/row/col） | `screen_open`（session）・画面の操作と同じ経路（DEC-20261129-assistant-screen-control） |
| screen_get | read | — | 今の画面（screen・id・dialog・visible・arrange・tabs[].panes[]）。本文・入力中の文字は含まない |
| screen_open | write | screen, id?, tab?（projectだけ）, where?（task・sessionだけ。auto/tab/row/col） | 対象の存在を確かめてから画面へ送る |
| screen_file / screen_changes / screen_issue | write | target, path / target, where? / projectId, key | ファイル表示（DEC-20261129-file-viewersと同じ検証）・変更レビュー・課題 |
| screen_new_work / screen_launch | write | projectId, title?, objective?, repos?, branch?, base?, issues? / taskId, agent?, workspace? | ダイアログに値を入れて開くだけ（作成・起動は人） |
| screen_pane | write | paneId, op（focus/zoom/unzoom/close） | シェル・エディタ・未保存のペインは閉じない |
| issue_sources / issue_list / issue_get | read | projectId / projectId＋画面と同じ request（source・repo・pr・project・state・mine・query） / projectId, key | 課題の取得だけ（DEC-20261127-issues-in-appの画面と同じ） |
| work_propose | write | projectId, title, branch, base?, repos?（1つだけのプロジェクトは省略可）, objective?, agent?（名前かID。省略時はプロジェクトの既定）, issues?, launch?（既定true）, reason? | 変更案（DEC-20261128-assistant-and-proposals）を作る。作業フォルダの計画まで作り、問題があればVALIDATION。何も作らない。起動する案は利用枠の注記つき |
| launch_propose | write | taskId, agent?, workspace?（省略時は前回の作業フォルダ）, prompt?, reason? | 既存のタスクを起動する変更案。起動計画まで作る |
| proposal_list / proposal_get | read | status?（pending/applied/rejected/handed_off/failed/expired/all）, mine?（runからだけ）, limit? / id | 確認待ちを先に、新しい順 |
| proposal_wait | read | id, timeoutSec（1〜300、既定300） | 決まるまで待つ。時間切れはCONFLICT（retryable。案は確認待ちのまま） |
| execution_get / execution_wait / execution_read | read | executionId? ／ ＋afterSeq, timeoutSec（既定90・最大600） ／ ＋assetId か artifactId・version | 管理実行（DEC-20261226-task-orchestration）。使えるのは、その親と担当の run だけ（人・トークンなしは DENIED）。担当には自分の工程だけを返す |
| execution_propose / execution_skip / execution_request_completion | write | executionId?, expectedRevision, requestId ＋ spec・plan・reason ／ planVersion・stepId・reason ／ planVersion・summary・limitations | 親だけ。計画の不備は `accepted: false` と `problems`。ほかの判定対象・戻り先の省略は `STEP_IN_USE`、完了できなければ `unmet`（条件の ID と理由コード） |
| execution_delegate | act | 同上 ＋ planVersion, stepId, then? | 親だけ。担当・場所・権限は計画から決める。「担当の起動を毎回確認」か、権限を緩めるエージェントのときは画面で確認 |
| execution_submit | write | 同上 ＋ planVersion, stepId, attemptId, artifact, summary, reviews, ask, handoff? | 担当だけ。`artifact` は `{content}` か `{path}`（作業場所の中の相対パス）。承認の判定がある工程は `ask{title, recommend, why, tradeoff, unverified[], questions[{text, note, options[], recommended}], open[{label, path}]}` が必須（`title` は120文字、文は600文字、質問・選択肢は5つ、`open` は8つまで。DEC-20261226-hand-off） |

`execution_propose` の `plan.omitted` は対象外のプレイブック工程IDから理由（各1〜1000文字）への対応。初回に画面で合意し、以後は固定する。承認と残す工程の判定は外せない。確定後は `execution_get.omitted` で読める。担当の `inputs[].passed` は現在の合格済みの試行で、渡した版を読み取れる場合のみ true。親の `nextActions` は省略できる任意工程に `skip` を返す。検証の再利用時は `execution_skip` に `reuse`（前工程の成果物ID）と `version`（整数）を付ける。着手できないか、指定した版が今の合格済み成果物と違う場合は `STALE_TARGET`（DEC-20261226-adaptive-plan）。

親の `nextActions` の `delegate` は続けて任せられる工程IDの配列 `canContinueWith` を返すことがある。`execution_delegate.then` はその先頭から最大2件を順に指定する。省略時は1工程。担当の `execution_get` は `step.skillIds` と `remaining[{id,title}]` を含む。`execution_submit` の応答に `continueWith`（次の工程ID）があれば、同じ run で改めて取得した試行を使う。担当の `handoff: true`、負荷上昇や続行条件の不成立では `handoff` イベントを記録して親に戻す。引き継ぎ直後の委任候補には `handoffReason` が付く。`execution_for_run` と人向けの `runs` は run ごとの最新の試行を示す（DEC-20261226-worker-groups）。

管理実行の開始・停止・再開・取り消し・承認の口は、ソケットにない。管理実行の中の run が使えるメソッドは役割ごとに限り、それ以外は DENIED。

**画面の操作（DEC-20261129-assistant-screen-control）**：本体がイベント `control:screen`（id・by・expiresInMs・focusWindow・action）を送り、画面が Tauriコマンド `screen_reply`（id, ok, data, message。ソケットには出さない）で結果を返す。画面が断ったとき（人が操作中・ダイアログ表示中）と20秒以内に返事がないときは CONFLICT（retryable）。run からは1分20回まで（超えると DENIED）。

**終了コード**（`yoke-cli`）：0 成功 / 1 検証・その他 / 2 競合（CONFLICT） / 3 接続できない（JSONのcodeは `UNAVAILABLE`） / 4 対象なし（NOT_FOUND） / 5 拒否（DENIED）。`--json` の出力は `{"ok":true,"data":…}` / `{"ok":false,"error":AppError}`。

**エージェントのファイル形式**：先頭のfrontmatterに `name`（必須）・`icon`・`summary`（Claude Codeの `description` も読む。先頭1行・100字）・`cli`（claude_code/codex）・`model`（空・`inherit` はCLIの既定）・`knowledge`・`skills`・`yoke-tools`（タイトル/名前かID。名前は有効なものだけ、IDはアーカイブ済みも解決して紐づけを残す。書き出しはアーカイブ済みと同名があるものをIDで書く。DEC-20261210-keep-links-on-agent-import）・`args`（追加の引数）・`context`（selected/project/all。DEC-20261128-agent-only-knowledge）、本文が役割の指示。yokeにない項目（`tools` 等）は無視して `ignored` に返す。書かれていない項目は更新時に変えない。

**変更案（DEC-20261128-assistant-and-proposals）**：表 `proposals`（スキーマv7）。確認待ちは1つのrunにつき10件まで（超えたらDENIED）、24時間で `expired`。ソケットには反映・却下の口がない（`proposal_apply` 等は未知のメソッドとしてVALIDATION）。反映は画面の `proposal_apply(id, expectedRevision)`：版が違えば・確認済みならCONFLICT。作成時のプレビューを作り直し、作成時になかった警告があれば反映せずプレビューを更新してCONFLICT（案は確認待ちのまま）。反映の失敗は `failed`（message に理由）。`work` は「新しい作業」と同じ（作業フォルダの作成か共有→タスク→起動）。起動前に確かめる点（`launchBlockers`）があれば起動せず、作業フォルダとタスクだけを作る。起動したrunの `parent_run_id` は提案元のrun（上限は runからの起動と同じ）。domain通知 `proposals`、OS通知は `notifyApproval` に従う。

**アシスタント（DEC-20261128-assistant-and-proposals）**：画面用の `assistant_state()`（available・reason・model・agent・run（`session_list` の行）・live・resumeSessionId・cwd・controlAvailable・pendingProposals。何も作らない）、`assistant_start(request: {model?, resume?, prompt?})`（prompt は最初の依頼。起動時の引数で渡し、`promptSent`・`promptReason` を返す。DEC-20261129-prepare-diff-review）（稼働中ならそれを返す。内部プロジェクト（`projects.kind='assistant'`、作業フォルダ `<データ>/<mode>/assistant/`）とタスク、エージェント（設定 `assistantAgentId`、なければ「yoke 操作」）を用意して起動）、`proposal_list(filter?)`、`proposal_apply`、`proposal_edit(id, expectedRevision, patch)`（確認待ちの案を人が直す。work は title・objective・agent・launch・showChanges、launch は agent・prompt。プレビューを作り直す。画面だけ。DEC-20261129-prepare-diff-review）、`proposal_reject(id, reason?)`、`proposal_handoff(id)`。設定 `assistantModel`（空はCLIの既定）。`session_plan_launch` の request に `model`（キーなし・nullはエージェントの設定のまま、""はCLIの既定）。内部プロジェクトとそのタスク・セッションは `project_list`・`task_list`（projectIdなし）・`session_list`（対象の指定なし。`includeAssistant` で含める）・ダッシュボードの確認待ちタスク数に出さない。yokeが起動するrunの PATH の先頭に `<データ>/<mode>/runtime/bin/`（起動中のアプリに同梱の yoke-cli へのリンクだけを置く）を入れる。

**画面用のコマンド**：`control_confirm_list`、`control_confirm_answer(id, allow, remember)`、`control_audit_list(limit?)`、`cli_link_status` / `cli_link_install`（同梱の `yoke-cli` を `~/.local/bin/yoke-cli` へシンボリックリンク。既存のファイル・別の場所を指すリンクはCONFLICTで置き換えない）、`profile_template`（「yoke 操作」のひな形。保存しない）、`skill_install_bundled`（yoke-cliのスキルを管理スキルとして追加。既にあればそれを返す）。

## スマホの画面の口（DEC-20261224-phone-remote）

`127.0.0.1` の固定ポートで待つ HTTP。画面のファイルは GET、操作は POST（JSON）。専用ヘッダー `x-yoke-remote` に、画面の側の鍵（登録の前は `1`）を入れる。応答の形は `CommandResult` と同じ。登録していない端末は `AUTH_REQUIRED`。

| 口 | 本文 | 結果・備考 |
| --- | --- | --- |
| `/api/pair` | code, name | 合言葉が合えば `{claim, check}`。check は両方の画面に出す4桁の番号 |
| `/api/pair/claim` | claim | Mac で許可されるまで `{registered: false}`。許可されたら `{registered: true, key}` と Cookie で、鍵を片方ずつ1回だけ渡す |
| `/api/call` | method, params | 下の表の操作だけ |
| `/api/changes` | epoch, since | 変更の番号より後の `domain:changed` 相当。なければ最長25秒待つ |

| 操作 | params | 結果・備考 |
| --- | --- | --- |
| app_info・session_list・attention_list・conversation_read・approval_pending | 画面の同名のコマンドの一部 | 読むだけ。スマホで使う項目だけを返す（パス・引数・設定は返さない）。attention_list は `asks`（question・plan・なし）を足し、質問・計画では `summary` を聞かれていることにする |
| session_now | — | 読むだけ。稼働中のセッションごとに `{step, plan}`（DEC-20261226-phone-fewer-taps）。`step` は画面の `session_now` と同じ、`plan` は `{now[], next[], done: 件数}`。取れないものは null。計画のファイルの場所・会話ログの版・サブエージェントは返さない。アシスタントは含めない |
| project_list・project_repo_branches・profile_list | — ／ projectId, repo ／ — | 新しい作業の選択肢。名前だけ |
| work_preview | projectId, title, objective, agent?, home か（branch, repos） | 始める内容 `{id, title, projectName, place, newFolder, branch, agent, warnings, blocked}`。何も作らない。`blocked` があれば始められない |
| work_start | previewId | 見せた内容で、作業フォルダ・タスク・起動。15分・1回。注意が増えていれば CONFLICT。`{taskId, runId, launched, launchBlockers, warnings}` |
| session_send_prompt | runId, text | `!` で始まる文と、端末に画面を開く `/` コマンドは断る |
| session_stop | runId, mode | interrupt・graceful だけ |
| approval_answer | runId, id, answer | 画面と同じ |
| push_state | — | 呼んだ端末の通知の状態 `{publicKey, endpoint}`（DEC-20261226-phone-alerts）。オフなら `endpoint` は null |
| push_on | endpoint, p256dh, auth | 呼んだ端末に通知を送るようにする。初めてなら確かめの通知を1つ送り、送れなければエラー（オンにしない）。通知のサーバーでない送り先は VALIDATION |
| push_off | — | 呼んだ端末への通知をやめ、送り先と鍵を消す |

## ストリーム

- terminal出力：Tauri Channelのbinary frameまたはUint8Array。runId、stream sequence、bytes。
- domain通知：`domain:changed` の `{cursor, entity, id}`。レコード差分・revisionは通知に含めず、UIが対応するsnapshotを再取得する。
- 統計更新：バッチ通知にし、1 tokenごとに全画面を再描画しない。

購読解除でCLIを終了させない。画面切替でxterm instanceを維持する。rendererがクラッシュした後の完全な端末画面復元は、V1では保証しない。復帰時に表示をリセットした場合は説明し、プロセス状態とDBのsnapshotは復元する。途中のANSI byte tailを完全な画面checkpointと呼ばない。

## エラーメッセージ例

- CONFLICT：他の操作でファイルが更新されています。現在の内容と編集案を比較してください。
- UNSUPPORTED：このCodexセッションは詳細usageを取得していません。アカウント利用枠は別欄で確認できます。
- AUTH_REQUIRED：CLI側で認証が必要です。該当ターミナルを開いてください。
- IO：保存できませんでした。元のファイルは変更されていません。

最後のIO例は、実際に原子的保存で原本を維持できた場合のみ使う。失敗段階に応じて正直に表示する。
