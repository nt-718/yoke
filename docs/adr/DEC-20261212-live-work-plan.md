---
status: accepted
date: 2026-12-12
amends: [DEC-20261126-new-work, DEC-20261212-show-effective-instructions]
---

# DEC-20261212-live-work-plan：AI が作業ごとの計画（今・残り）を先に書いて進め、yoke はそれを見せる

## Context and Problem Statement

ユーザーの依頼（2026-12-12）：「その時々で取り組んでいることを、今何していて後何が残っているかを AI が先に設計し、それを進めていくみたいにしたい」。原因についての補足：「『新しい作業』が、プロジェクト作成時にできた既定の作業フォルダをそのまま使い、TASK.md を書き換えないためです」。

これまでの作業フォルダ（DEC-20261126-themes・DEC-20261126-new-work）では、`config/TASK.md` の Current focus を人が書き、AI はその1件だけをやって focus は書き換えない、という決まりだった。DEC-20261203-read-only-main-clone で、プロジェクトの既定の作業フォルダを複数の作業が使い回すようになった。ところが TASK.md は1枚しかないので、作業ごとに書き分けられない。「新しい作業」で既定の作業フォルダを使うと TASK.md は作成時のままで、ペインの見出しの「今やること」（DEC-20261212-show-effective-instructions）にも古い内容が出ていた。

ユーザーの選択（質問への回答）：
- 計画の置き場：作業ごとの計画ファイル（Claude Code の ToDo を出す案と、TASK.md を作業ごとに書き換える案は選ばなかった）。
- 進め方：AI は計画を書いたら、確認を待たずにそのまま進める。

## Considered Options

- 作業ごとの計画ファイル（`config/plans/<タスクID>.md`）を AI が書いて進め、yoke は読んで見せる（採用）
- Claude Code の ToDo（TodoWrite）を見出しに出す
- TASK.md の focus を作業ごとに書き換える
- 計画を書いたら止まって人の OK を待つ
- 計画を yoke のデータ（DB・アプリのフォルダ）に持つ

## Decision Outcome

採用：「作業ごとの計画ファイル（`config/plans/<タスクID>.md`）を AI が書いて進め、yoke は読んで見せる」。理由：TASK.md は1枚しかなく、既定の作業フォルダを複数の作業が使い回すと作業ごとに書き分けられないため。置き場と進め方はユーザーが選んだ。

**計画のファイル**：作業フォルダのルートの `config/plans/<タスクID>.md`。タスクごとに1つあるので、既定の作業フォルダを複数の作業で共有しても混ざらない。見出しは TASK.md と同じく英語で固定する（`# PLAN: <タスク名>`・`## Goal`・`## Now`・`## Next`・`## Done`）。言語の設定で読めなくならないようにするため。中身は自由に書いてよい。ID の記号は `_` に置き換える（`domain/work_plan.rs` › `file_rel`）。

**起動**（`session_launch`）：作業フォルダ（unit）で起動したときだけ、次の2つをする。
- 計画がなければ雛形を置く。Goal にタスクの依頼文を入れ、Now・Next・Done には記入例のコメントだけを書く（`skeleton`）。hash を条件にして、ないときだけ原子的に保存する（`Expected::Absent`）。すでにあれば触らない。再開や2回目の起動で、AI と人が書いたものを上書きしないため。置けなくても起動は止めず、警告をログに残すだけにする（AI が自分で作れるため）。
- 起動時の指示（作業場所の案内 DEC-20261203-try-on-main-clone の後ろ。Claude Code は `--append-system-prompt`、Codex は `-c developer_instructions`）に、計画のファイルと従い方を足す（`instructions`）。
  - 着手する前に開く。Now と Next が空なら、まず計画を書き、人の確認を待たずに進める。
  - 1件終えるたびに、Now を Done へ移して Next の先頭を Now にする。やることが変われば Next を直す。
  - 人が書き換えていたら、それに従う。
  - この作業では TASK.md の Current focus ではなく計画に従う。TASK.md の Goal は背景として読む。
  - 全部終えたら Now を空にして、人に伝える。

設定 `workspaceGuide`（作業場所の案内）とは別にして、いつも渡す。設定を増やさないため（docs/18）。

**作業フォルダの規約**：新しく作る作業フォルダの規約（`rule_text`。CLAUDE.md が指すファイル）の「今やること」の先頭に、「yoke から始めた作業は、起動時に示される計画（`config/plans/`）に従う」を足す。計画が示されないとき（yoke の外から開いたとき）は、これまでどおり TASK.md の Current focus に従う。既存の作業フォルダの規約は書き換えない（原本を黙って置き換えないため）。起動時の指示で、計画のほうが優先だと明示している。

**表示**：
- IPC `run_guidance` に `plan{file, exists, now[], next[], done[]}|null` を足した。作業フォルダで起動したときだけ返し、呼ぶたびにファイルを読む（`parse`。リストの印・チェックボックス・HTML コメントを外す）。
- ペインの見出しの2行目（`pane.guide.plan`）：「今 …・残り n」。Now が空で残りがあれば「次 …」、全部空なら「計画 まだ」、済みだけなら「計画 すべて済み」、ファイルがなければ「計画 ファイルなし」。押すと一覧（`pane.guide-list.plan`）が開き、今・残り・済みを並べる。計画があるときは TASK.md の「今やること」は出さない。
- タスク画面の左上に「計画」のカード（`task.plan`）。最新のセッションが作業フォルダで動いたときだけ出す。中身は一覧と同じ。
- yoke は計画を読むだけで、書き換えない。10秒ごとに読み直す（DEC-20261212-show-effective-instructions と同じ）。

**互換性**：DB スキーマは変えない。IPC は `run_guidance` にフィールドを1つ足しただけ（古い画面は無視する）。作業フォルダでない場所（本線のクローン・既存フォルダ・worktree）での起動は、これまでと同じ。

### Consequences

- 良い点：計画はタスクごとに1つあるので、既定の作業フォルダを複数の作業で共有しても混ざらない。

### Confirmation

- Rust（unit）：`domain::work_plan` の5件（ファイル名、雛形は書かれるまで空・日英、Now/Next/Done の読み取りと印の除去・知らない節は読まない、小文字の見出しと閉じないコメント、指示の文がファイル名と TASK.md より優先する旨を含む）。`rule_and_task_text_have_the_same_sections_as_secretary` に `config/plans/` を足した。
- Rust（fixture の結合テスト）：`workspace_unit_create_launch_diff_remove_and_import`：作業フォルダの起動で雛形ができる（Goal に依頼文）。`run_guidance.plan` は空で、fake-claude の `SYSTEM_PROMPT[...]` に計画のファイルのパスがある。ファイルを書き換えると now・next が変わる。2回目の起動でも上書きしない。`knowledge_layers_and_on_demand_delivery`：作業フォルダでなければ `plan` は null。
- Web（unit）：`guidance.test.ts` の `planLine`（作業フォルダでなければ null、今と残りの件数、Next だけ、まだ・すべて済み・ファイルなしの区別）。
- 型検査・check:i18n・check:components。

## Pros and Cons of the Options

### Claude Code の ToDo（TodoWrite）を見出しに出す

- 良い点：ファイルが増えない。
- 悪い点：セッションを閉じると消え、再開や Codex では引き継げない。

### TASK.md の focus を作業ごとに書き換える

- 良い点：変更は小さい。
- 悪い点：同じ作業フォルダの別の作業と上書きし合う。

### 計画を書いたら止まって人の OK を待つ

- 採らなかった理由：ユーザーが「そのまま進める」を選んだ。

### 計画を yoke のデータ（DB・アプリのフォルダ）に持つ

- 悪い点：AI が書くには作業フォルダの外に書く許可が要る。作業フォルダの中なら、AI も人もふつうに編集できる。

## More Information

- 変更する判断：DEC-20261126-new-work の一部（作業フォルダの「今やる1件」は人が書く）、DEC-20261212-show-effective-instructions の一部（ペインの見出しの「今やること」）

### Unverified Points and Constraints

- 実物の Claude Code・Codex が、指示どおりに計画を先に書き、1件ごとに更新し続けるかは確かめていない（指示に従うかは CLI 側のモデル次第）。更新されないと、見出しは古いままになる。
- GUI での実機の確認（見出しの見え方・狭いペインでの縮み方・一覧・タスク画面のカード）はしていない。
- 計画を書き換えても通知は来ないので、表示は最大10秒遅れる。
- タスク画面のカードは、最新のセッションの作業フォルダのものだけを出す。同じタスクを別の作業フォルダでも動かした場合、古い作業フォルダの計画は出ない。
- 既存の作業フォルダの規約には「focus は書き換えない」「focus が空なら人に聞く」が残る。起動時の指示で計画のほうを優先させているが、規約の文と食い違う。
- yoke-cli・アシスタントには計画を読む操作を足していない（ファイルを直接読めば足りる）。
