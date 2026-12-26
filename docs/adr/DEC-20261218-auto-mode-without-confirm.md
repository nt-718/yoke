---
status: accepted
date: 2026-12-18
amends: [DEC-20261205-task-agent-model-mode]
related: [DEC-20261126-request-as-first-message, DEC-20261129-confirm-agent-rule-changes]
---

# DEC-20261218-auto-mode-without-confirm：タスクで人が選んだ auto モードでは、「開始」に起動内容の確認を挟まない

## Context and Problem Statement

ユーザーのメモ「タスク開始までに3回モーダルをクリックしないといけない」と、「autoモードの時もそうですね」。別 identifier のデバッグビルドで再現すると、きれいな状態では「開始」の1回で起動した。auto モードのときは、DEC-20261205-task-agent-model-mode の決まり（auto は権限を緩める注意で、「開始」でも起動内容の確認を挟む）で yoke の確認が1回増え、続けて Claude Code のフォルダの信頼の確認が出る。「開始」→ 起動内容の確認 → 信頼の確認、の3回になる。

Claude Code 2.1.348 の auto の注意（`hasSeenAutoModeEntryWarning`）は一度だけで、毎回は出ない。フォルダの信頼は `~/.claude.json` にフォルダごとに記録される。仮の API と一時の設定フォルダで実 CLI を起動して確かめると、信頼済みのフォルダの中のフォルダでは信頼の確認が出ず、関係ないフォルダでは出た。yoke は作業フォルダを毎回新しく作る（既定 `~/dev/worktrees` の下）ため、置き場を信頼していないと作業ごとに確認が出る。

## Considered Options

- タスク・新しい作業で人が選んだ auto は、「開始」で確認を挟まない。エージェントの引数に書かれた auto・起動時の指定（yoke-cli の `--mode` など）は今のまま（採用）
- 設定に「auto の起動確認を省く」スイッチを足す
- 今のまま
- 信頼：yoke が `~/.claude.json` に作業フォルダの置き場の信頼を書くボタンを作る
- 信頼：利用者が置き場で1回 `claude` を起動して信頼する（採用。コードは変えない）

## Decision Outcome

採用：「人が選んだ auto は省く」と「利用者が置き場を1回信頼する」。どちらもユーザーが選んだ。理由：auto は選ぶ欄の注意書きで人が分かって選んでいる。もう一度確認しても新しく分かることがない。信頼は CLI の設定ファイルを yoke が書き換えずに済む。

**出どころ**：起動の計画（`session_plan_launch`）の `profileIssues[]` に `origin` を足す。タスクの起動の設定から来た権限モード（起動時の指定がないとき）の注意だけに `task` を付ける。エージェントの追加の引数・起動時の指定から来た注意には付けない。文言では判定しない。

**「開始」**（DEC-20261126-request-as-first-message の `quickLaunchBlockers`）：`origin: task` の注意だけでは起動内容の確認を開かない。ほかの理由で確認を開いたときは、今までどおり赤い注意として出す。yoke-cli から AI が起動するときの確認（DEC-20261129-confirm-agent-rule-changes）は変えない。

**画面**：権限モードの欄で auto を選んだときの注意書きを「CLIが許可するかを判断します（人の確認を待たずに進みます）。ここで選んだら「開始」はそのまま起動します」にする。

**信頼の手順**：使い方（docs/22）に「作業フォルダの置き場（既定 `~/dev/worktrees`）で1回 `claude` を起動し、Yes, I trust this folder を選ぶ」を書く。

### Consequences

- 良い点：タスクで auto を選んでいても「開始」の1回で起動する。置き場を信頼すれば Claude Code の確認も出ない。
- 悪い点：auto の確認は選ぶときの注意書きだけになる。置き場の信頼は、その中のフォルダすべてに効く（yoke が作るもの以外を置けばそれにも効く）。

### Confirmation

- Rust：結合テスト `task_launch_settings_apply_to_launches`（タスクの auto の注意に `origin: task`、起動時の指定の auto には付かない）。
- vitest：`quickLaunch.test.ts`（出どころ task の注意は止めない、出どころのない権限の注意は止める）。
- 実 CLI 2.1.348（仮の API・一時の `CLAUDE_CONFIG_DIR`。キーは送らずモデルも呼ばない）：信頼済みの親の中では信頼の確認が出ず、関係ないフォルダでは出た。

## Pros and Cons of the Options

### 設定に「auto の起動確認を省く」スイッチ

- 採らなかった理由：ユーザーが「人が選んだ auto は省く」を選んだ。

### yoke が `~/.claude.json` に信頼を書く

- 悪い点：動いている Claude Code が同じファイルを書くため、競合の扱いが要る。CLI の設定の書き換えになる。
- 採らなかった理由：ユーザーが自分で1回信頼する方を選んだ。

## More Information

- 変更する判断：[DEC-20261205-task-agent-model-mode](DEC-20261205-task-agent-model-mode.md) の一部（auto は「開始」でも起動内容の確認を挟む）

### Unverified Points and Constraints

- アプリ本体（WKWebView）で、auto のタスクを「開始」して確認なしで起動することは画面で確かめていない（テストのみ）。
- 置き場を変えている（設定 `workspaceUnitsRoot`）なら、そのフォルダで信頼する。
