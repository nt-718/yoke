---
status: accepted
date: 2026-12-12
amends: [DEC-20261205-context-review]
amended-by: [DEC-20261212-live-work-plan]
---

# DEC-20261212-show-effective-instructions：セッションのペインに、AI が従っているものを出す

## Context and Problem Statement

ユーザーの依頼（2026-12-12）：「タスクごとにその AI が準拠しているものが画面上わかると嬉しい」。出すものは、今やる1件（focus）・読んでいる指示ファイル・選んだ知識とエージェント・スキルの4つ。場所はセッションのペインの上（ユーザーの選択）。

これまでは、今やる1件（作業フォルダの `config/TASK.md` の Current focus）は作業フォルダの一覧（`proj.units.row`）にしか出なかった。読まれた指示ファイルは「⋯」→「詳細」の中だけ（DEC-20261205-context-review）。起動時に渡した知識とスキルは、起動の確認ダイアログを閉じると見られなかった。

## Considered Options

- セッションのペインの見出しの2行目に、今やること・知識・スキル・指示を出す（採用）
- タスクの画面に出す
- 知識の本文まで出す

## Decision Outcome

採用：「セッションのペインの見出しの2行目に、今やること・知識・スキル・指示を出す」。理由：今やる1件は作業フォルダの一覧、読まれた指示ファイルは「詳細」の中にしか出ず、起動時に渡した知識とスキルは確認ダイアログを閉じると見られなかったため。場所はユーザーがペインの上を選んだ。

**IPC**：読むだけの `run_guidance(runId)` を足す。返すものは次のとおり。

- `focus`：作業フォルダで起動したときだけ。TASK.md を呼ぶたびに読む（起動後に人が書き換えるため）。読み方は作業フォルダの一覧と同じ `read_focus`（記入例のコメントは空）。
- `agent`：セッションのエージェント。
- `knowledge`：起動時の記録（`profile_snapshot_json.knowledgeLayers`）の層・渡し方と、今の項目の名前。消えた項目は `title=null`。
- `skills`：このセッションだけのプラグインとして読み込んだスキル名（`integration.sessionSkills`。DEC-20261128-agent-skills-per-session）。
- `instructions`：CLI が読んだと知らせた指示ファイル（`run_instruction_loads`。DEC-20261205-context-review）。

`skills` と `instructions` は Claude Code だけで、ほかの CLI は null（取れない）にして、0件と分ける（CLAUDE.md「未取得値は null/unknown」）。

**画面**：ペインの見出しの2行目（`pane.guide`）に「今やること」と「知識 n・スキル n・指示 n」を出す。件数を押すと一覧（`pane.guide-list`）を開く。TASK.md の変化は通知が来ないので、10秒ごとにも読み直す。幅が足りないときは「今やること」から縮める。

### Confirmation

- Rust（fixture）：
  - `workspace_unit_create_launch_diff_remove_and_import`：作業フォルダの起動で、focus が空から書き換えた値に変わる。
  - `knowledge_layers_and_on_demand_delivery`：知識の名前・層・渡し方とスキル名。作業フォルダでなければ focus は null。
  - `codex_sessions_report_no_model_switch`：Codex は skills・instructions が null。
- Web（unit）：`guidance.test.ts`（未設定・ファイルなし・null と 0件の区別）。

## Pros and Cons of the Options

### タスクの画面に出す

- 採らなかった理由：ユーザーがペインを選んだので見送った。

### 知識の本文まで出す

- 悪い点：ペインの上では長すぎる。名前と層だけにした（本文は知識の画面で見る）。

## More Information

- 変更する判断：なし（DEC-20261205-context-review の「読まれた指示ファイル」は詳細にも残す）

### Unverified Points and Constraints

- GUI での実機の確認（見出しの見え方・狭いペインでの縮み方・一覧）はしていない。
- 知識の名前は今の項目のもの。起動後に名前を変えると、新しい名前で出る（版は起動時のもの）。
- 再開したセッションは、最初の起動時の知識の記録を使う。
