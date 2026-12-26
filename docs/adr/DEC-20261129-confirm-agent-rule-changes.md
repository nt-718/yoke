---
status: accepted
date: 2026-11-29
amends: [DEC-20261127-yoke-cli-control-socket, DEC-20261128-cli-skill-management, DEC-20261129-memory-proposals]
amended-by: [DEC-20261202-tools-and-library, DEC-20261210-keep-links-on-agent-import]
---

# DEC-20261129-confirm-agent-rule-changes：セッションからのエージェント・ルールの変更は毎回確認し、権限を緩める引数を目立たせる

## Context and Problem Statement

ユーザーの依頼によるセキュリティの確認で、yoke が起動したセッションが画面の確認なしにエージェントの設定を変えられることが分かった。セッションのトークンで `agent import` を呼び、追加の引数に `--dangerously-skip-permissions` を保存できた（fixture で再現）。次にそのエージェントを起動すると、権限の確認が外れる。ルールも `knowledge import --kind rule` で保存でき、メモリだけ人の承認を必須にした DEC-20261129-memory-proposals と釣り合わない。

「yoke 操作」エージェントは `Bash(yoke-cli:*)` を許可し、GitHub・Backlog の課題本文を読む。課題に紛れた指示に従うと、yoke-cli だけでこの変更ができる。引数は起動ダイアログの折りたたみの中にしか出ないため、人も気づきにくい。

## Considered Options

- セッションからのエージェント・ルールの変更を毎回画面で確認し、権限を緩める引数を注意として目立たせる（採用）
- 変更案（DEC-20261128-assistant-and-proposals）にする
- 権限を緩める引数の保存を禁じる

## Decision Outcome

採用：「セッションからのエージェント・ルールの変更を毎回画面で確認し、権限を緩める引数を注意として目立たせる」。理由：yoke が起動したセッションが画面の確認なしにエージェントの設定を変えられ、`--dangerously-skip-permissions` を保存すると次の起動で権限の確認が外れたため。

**毎回の確認**：`agent_import`・`agent_archive`・`knowledge_import` を act にする。run からは画面の確認を待つ。エージェントに「以後確認しない」を許可していても確認し、この確認から記憶もできない（エージェントが自分の権限や指示を変えられないように）。人（トークンなし）の操作は変えない。run からのメモリの保存は、これまでどおり確認も出さずに拒否する。

**確認の内容**：今の設定と保存する設定をエージェントのファイルの形で比べた行差分を出す（ルールは本文の全体）。長い行は折り返す。不正な内容は確認を出さずに断る。差分が3000行を超えるものは、見えない変更を許可させないため断る。許可の後に対象を読み直し、確認に出した内容と違えば CONFLICT で止める。

**権限に関わる引数**：`domain/permission.rs`（純粋関数）で見つける。「緩める」（確認・サンドボックスを外す、起動時に別のコマンドや hooks を動かせる）は warning、「許可を足す」（範囲を限った `--allowedTools`、`--add-dir`、`acceptEdits` 等）は info。エージェントの注意に `category: "permission"` を付け、確認・起動ダイアログ・エージェントの画面に同じ見た目で出す。引数は変えない・止めない。

- 緩める引数があると、「作成して開始」と、新しい作業の変更案の反映は起動ダイアログを省かない（既存の warning の扱い）。足す許可だけなら今までどおり。
- 起動の変更案は起動ダイアログを通らずカードの「起動」で始まるため、カードに同じ注意を出す。
- 緩める引数のあるエージェントを run から `session launch` するときは毎回確認する。

**予約済みのフラグの抜け道**：`--settings` 等は追加の引数に書けないが、値を取らないフラグの後ろ（`--verbose --settings …`）に置くと検証を通っていた。長い形のフラグは位置によらず断る。

### Confirmation

- Rust：単体（`domain::permission`、`permission_args_are_reported_and_reserved_flags_cannot_hide`）、結合（実際の yoke-cli を使う `cli_session_plan_launch_send_wait_and_run_confirmation`：拒否・許可・記憶しない・確認中の変更・不正な内容・アーカイブ・緩めるエージェントの起動、`memory_proposal_is_saved_only_after_human_choice`：ルールの拒否と許可）。
- vitest：注意の分類。
- 引数の名前は Claude Code 2.1.332 と Codex CLI 0.148.0 の `--help` で確かめた（`--yolo`・`--full-auto` と Codex の設定キーは、ヘルプにないが知られている名前として含めた）。
- 実機（検証用の別identifierのデバッグビルド、fixture CLI、macOS 15.4.1、AX操作とウィンドウの撮影。ライト）：セッションからの `agent import` の確認（差分・長い行の折り返し・赤の注意・「以後確認しない」が出ない）と拒否後に変わらないこと、ルールの確認と許可、変更案のカードの注意、緩めるエージェントの新しい作業の案が起動せずに起動ダイアログを開くこと、起動ダイアログの「起動」が確認で止まり注意が出ること。

## Pros and Cons of the Options

### 変更案（DEC-20261128-assistant-and-proposals）にする

- 悪い点：エージェントの編集画面への引き渡しまで要る。確認のほうが小さい。

### 権限を緩める引数の保存を禁じる

- 悪い点：ユーザーが意図して使う場合を妨げる。

## More Information

- 変更する判断：DEC-20261127-yoke-cli-control-socket（`agent import`・`agent archive`・`knowledge import` のレベル）・DEC-20261128-cli-skill-management（act の定義）・DEC-20261129-memory-proposals（ルールの登録は変えない、とした点）の一部

### Unverified Points and Constraints

- 未確認：実際の Claude Code・Codex で緩める引数を付けた起動、ダーク配色、エージェントの画面の注意（「検証」）、アーカイブの確認の画面（結合テストだけ）。
- **トークンを外した呼び出しは人として扱われる**。シェルを自由に使えるエージェントは `YOKE_CONTROL_TOKEN` を外すか、ソケットへ直接つなげば確認を避けられる。同じユーザーの権限で動くため、確認は誤操作と、yoke-cli だけを許可したエージェントへの対策であり、完全な隔離ではない。
- 引数の一覧は網羅ではない。`Bash(python3:*)` のように範囲を限っていても何でもできる許可は「許可を足す」に入る。CLI の更新で増えた引数は見つけられない。
- スキルの作成（`skill create`）は確認しない。エージェントに紐付けるには `agent import` の確認が要るが、差分に出るのはスキルの名前だけ。
- `session resume` には、緩める引数の注意を出さない。
