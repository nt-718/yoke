---
status: accepted
date: 2026-12-05
amends: [DEC-20261128-agent-only-knowledge]
amended-by: [DEC-20261210-context-size-breakdown]
---

# DEC-20261205-context-estimate-and-measure：起動前に文脈を見積もり、起動後に実際の量を測る（スキーマ v16）

## Context and Problem Statement

ユーザーの依頼「このアプリをコンテキスト最適化できるようにしたい」。改善案（測る・入れるものを整える・重くしない・指示ファイルを見直す）のうち、MCP の選択を除いてすべて実装することになった（2026-12-05）。最初に「測る」：いまは起動時に何がどれだけ入るかが見えず、絞った効果も分からない。

手元の会話ログ 25 件（docs/reports/session-logs/2026-12-05）では、最初の応答の時点で 4.3万〜5.8万トークン入っていた（依頼文を含む）。CLAUDE.md は最大 1.7万字。

**確認した CLI（Claude Code 2.1.335）**：偽の Messages API と InstructionsLoaded フックで、送られた system・messages に入ったファイルを印の文字列で確かめた（モデルは呼ばない。`target/ctxprobe` の隔離した木）。

- 既定（all）：個人の `CLAUDE.md`・`rules/`、作業フォルダから上の**すべての**フォルダの `CLAUDE.md`・`.claude/CLAUDE.md`・`CLAUDE.local.md`・`.claude/rules/**/*.md`、`@path` の取り込み、auto memory の `MEMORY.md`。
- `paths:` のあるルール、サブフォルダの `CLAUDE.md`、`AGENTS.md`（CLAUDE.md があってもなくても）は起動時には入らない。見つからない取り込みは黙って飛ばされる。
- `--setting-sources project,local`（yoke の「リポジトリの設定も」）：個人の設定は読まないが、**ホームは作業フォルダの親なので `~/.claude/CLAUDE.md` と `~/.claude/rules` は「Project」として読まれる**。個人のスキル（`~/.claude/skills`）は読まれない。リポジトリのスキルは読まれる。DEC-20261128-agent-only-knowledge の説明（「個人の設定（~/.claude）は読み込みません」）は誤りだった。
- `--setting-sources ""`（「選んだものだけ」）：何も読まれない。
- auto memory は Git のリポジトリごと（サブフォルダ・worktree からも本体の `~/.claude/projects/<slug>/memory/` を使う）。
- status line の `context_window.current_usage`（input・cache_creation・cache_read）が「今の会話の量」。`total_input_tokens` も同じ値を返すが、版による意味の違いを避けて current_usage から足す。
- InstructionsLoaded の入力は `file_path`・`memory_type`（User・Project・Local・Managed）・`load_reason`（session_start・nested_traversal・path_glob_match・include・compact）。

## Considered Options

- 起動前は指示ファイルと yoke が足す文を概算で見積もり、起動後は status line とフックで実際の量を測る（採用）
- 起動前に CLI の `/context` を動かして正確な内訳を取る

## Decision Outcome

採用：「起動前は指示ファイルと yoke が足す文を概算で見積もり、起動後は status line とフックで実際の量を測る」。理由：起動時に何がどれだけ入るかが見えず、絞った効果も分からないため。

**見積もり（起動前）**：起動確認の「文脈」に、CLI が自分で読む指示ファイルと yoke が足す文（役割の指示・知識・ツールの一覧・作業場所の案内・最初のメッセージ）を、概算トークンで並べる。上の確認どおりに探す（`adapters::instructions`）。区分は「起動時に入る」「条件つき（paths のあるルール）」「読み込まない（文脈の設定で外れる）」。範囲の印は「全プロジェクト」（ホームの `.claude`）・「親フォルダ」（リポジトリより上）・「yoke」。見つからない取り込みは注意に出す。中身は画面へ返さない（パス・大きさ・件数だけ）。

**数えないもの**：CLI 本体の指示・ツールの定義（版と設定で変わり、外から数えられない）、プラグインと MCP のツール、サブフォルダの CLAUDE.md。合計は「約1.2万＋CLI本体」と書き、同じプロジェクト・CLI・文脈の設定で前回測れた量（再開を除く）を並べる。数え方は英数字4文字で1、それ以外1文字で1（概算）。

**Codex**：`CODEX_HOME`（なければ `~/.codex`）の `AGENTS.override.md`／`AGENTS.md` と、リポジトリの一番上から作業フォルダまでの同じ名前のファイル。合計 32KiB（`project_doc_max_bytes` の既定）を超えた分は切られると表示する。

**実測（起動後）**：status line の current_usage を run の文脈の値（`usedTokens`）に足し、最初に測れた量（`ctx_first_tokens`）と最大（`ctx_peak_tokens`）を runs に残す。圧縮の後の SessionStart（source=compact）で `ctx_compactions` を数える。InstructionsLoaded で読まれたファイル（パス・種類・理由・そのときの文字数）を `run_instruction_loads` に残す。起動時の見積もりの要約（合計・件数・文脈の設定）を `ctx_estimate_json` に残し、実測と比べられるようにする。

**スキーマ v16**（`016_context_measure.sql`）：上の runs の列と `run_instruction_loads`。イベントの `context` に任意の `usedTokens`（契約 `normalized-event.schema.json`）。

**yoke-cli**：`session plan` の表示に「文脈」（約〜トークン＋CLI本体、指示ファイルの件数、前回の実測）。

**「リポジトリの設定も」の説明を直した**：エージェント画面・起動の解決表・docs/08 を、上の確認どおり（親フォルダの CLAUDE.md・ルール、ホームの `~/.claude/CLAUDE.md` とルールも読まれる）にした。動き（引数）は変えていない。

### Consequences

- 悪い点：CLI 本体の指示・ツールの定義、プラグインと MCP のツール、サブフォルダの CLAUDE.md は見積もりに数えない（合計は「約1.2万＋CLI本体」と書き、前回測れた量を並べる）。

### Confirmation

- Rust：`domain::context_estimate`（概算・取り込みの取り出し（コード・メールアドレス・メンションを除く）・paths・一覧の文・auto memory の行数・slug）、`adapters::instructions`（project でホームの .claude と親フォルダを読む・selected は何も読まない・all だけ個人の設定・worktree の auto memory・Codex の順と上限）、`adapters::claude`（current_usage の合計、null は不明）。
- 結合テスト `context_is_estimated_before_launch_and_measured_after`（fixture の Claude Code）：見積もり（CLAUDE.md・取り込み・条件つき・AGENTS.md は数えない・見つからない取り込み・依頼文・中身を返さない）→ 起動 → 最初の量 25,000・読み込まれたファイル → 圧縮1回・最大 60,000 → 次の計画に前回の実測 → 「選んだものだけ」は yoke の分だけ。
- 実物の Claude Code 2.1.335＋偽の API：背景のとおり。
- GUI（別の識別子のデバッグ版・隔離したデータ・AX と画面の撮影）：起動確認の「文脈 約2.1k＋CLI本体」を開くと、親フォルダの CLAUDE.md（親フォルダの印）・作業場所の案内・知識の目次・取り込み・条件つきのルール・見つからない取り込みが並ぶ。セッションの詳細に起動時 25.0k と見積もり。

## Pros and Cons of the Options

### 起動前に CLI の `/context` を動かして正確な内訳を取る

- 悪い点：起動のたびに CLI の起動とトークン数の問い合わせ（通信）が要り、確認の画面が遅くなる。

## More Information

- 変更する判断：[DEC-20261128-agent-only-knowledge](DEC-20261128-agent-only-knowledge.md) の一部（「リポジトリの設定も」の説明）

### Unverified Points and Constraints

- 概算の精度（実際のトークン化とは違う）。CLI 本体の分は前回の実測から読み取るしかない。
- 管理者の CLAUDE.md（`/Library/Application Support/ClaudeCode/CLAUDE.md`）は場所だけ見ている（この Mac にはない）。
- Codex の AGENTS.md の読み込み方は公式の説明に従った（実 CLI では確かめていない）。Codex は実際の量を測れない（status line がない）。
- 1つ 1MB を超えるファイルは中身を読まず、大きさから概算する。rules・skills は 300 件まで。
