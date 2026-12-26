---
status: accepted
date: 2026-12-02
amends: [DEC-20261129-ai-entry-and-library, DEC-20261129-confirm-agent-rule-changes]
amended-by: [DEC-20261216-playbooks]
---

# DEC-20261202-tools-and-library：ツール（AIが使うスクリプト・OpenAPI）と、メニュー名「ライブラリ」（スキーマ v11）

## Context and Problem Statement

ユーザーのメモ「tools（AIが使うスクリプトやOpenAPI）も入れる（rulesなどの中身に入れる。それに伴ってメニューの名前を変えたい）」。登録済みのスキルでフォルダを参照している3件は中身が SKILL.md だけで、スクリプトや API の定義を持たせる場所がなかった。使う流れと名前・原本の置き場所・OpenAPI の扱いを案として示し、ユーザーが選んだ（名前は「コンテキスト」「ハーネス」とも比べて「ライブラリ」）。

**確認した環境**：Claude Code 2.1.332（モデルを呼ばないローカルの偽 API、`-p`、`--setting-sources ""`、既定の許可）。作業フォルダの外のファイルは、Read も Bash での実行も承認が必要。Bash の `cat` は作業フォルダの外を断る。`--add-dir` を付けると Read は通る（フォルダごと）。`--allowedTools "Read(//…)"` なら、そのファイルだけ Read が通る。

## Considered Options

- ツールを元の場所のファイルへの参照として登録し、起動時の指示に名前・種類・用途・呼び方・場所だけを並べる。メニュー名は「ライブラリ」（採用）
- メニュー名を「コンテキスト」「ハーネス」にする
- ツールの中身を起動時の指示に入れる
- `--add-dir`・`--allowedTools` で読めるように許可を足す
- OpenAPI を MCP のツールにする

## Decision Outcome

採用：「ツールを元の場所のファイルへの参照として登録し、起動時の指示に名前・種類・用途・呼び方・場所だけを並べる。メニュー名は「ライブラリ」」。理由：登録済みのスキルにはスクリプトや API の定義を持たせる場所がなく、使う流れと名前・原本の置き場所・OpenAPI の扱いを案として示して、ユーザーが選んだため。

**メニュー**：「ルール・スキル・メモリ」を「ライブラリ」（Library）にし、タブを「ルール・スキル・ツール・メモリ」の順にする。`g t`・コマンドパレット・`yoke-cli screen open tools` で開く。エージェントは別の画面のまま。

**ツール**：元の場所のファイルへの参照と、名前・用途・呼び方。写し・編集・実行はしない。登録はネイティブのファイル選択から（画面からパスを受け取らない）。最後が symlink ならその場所のまま持つ（指す先が更新で変わるため）。yoke のデータフォルダは登録できない。同じファイルは1つだけ。場所が変わったら「変更」で選び直す。版を持ち、違う版からの保存は CONFLICT。履歴は持たない。

**種類**：中身から決める。OpenAPI（3.x）・Swagger（2.0）として読めたものだけ OpenAPI、実行権限・`#!`・拡張子でスクリプト、ほかはファイル。OpenAPI は題名・版・接続先・エンドポイントを表示する（5MBまで、一覧は500件まで）。YAML は別名を展開せず、深い入れ子を読み飛ばす。

**渡し方**：エージェントに持たせたツールを、起動時の指示（役割の指示・知識と同じ。Claude Code は `--append-system-prompt`、Codex は `developer_instructions`）に、名前・種類・用途・呼び方・場所だけ並べる。中身は入れない（大きな OpenAPI で文脈を使わない）。合計20,000文字まで。ファイルがない・アーカイブしたツールは渡さず、起動の確認に出す。計画した後に変わっていれば起動しない。セッションの記録に版を残す。

**許可は足さない**：`--add-dir` はフォルダごと書き込みまで広がり、`--allowedTools` は CLI の確認を減らす。実行と読み取りの確認は CLI に任せる。OpenAPI は最初に読むときに1回、承認が出る。

**OpenAPI を MCP のツールにしない**：認証情報と通信を yoke が持つことになるため。AI がファイルを読み、自分で `curl` などを打つ。

**秘密**：用途・呼び方に鍵らしい値（`sk-…`・`ghp_…` など）があれば保存しない。環境変数の名前を書く。

**yoke-cli**：`tool list / get / register / update / archive / restore`。用途と呼び方は後のセッションの指示に入るので、セッションからの変更は毎回画面で確認する（内容・差分を見せる。「以後確認しない」にはできない）。エージェントのファイルは `yoke-tools:`。Claude Code のサブエージェントの `tools:`（使ってよい組み込みツール）と衝突しないよう、別の名前にした。

**ついでに直した**：エージェント画面の「ルール・メモリ」の説明にあった「Codexは起動時に渡せません」は、DEC-20261127-agent-role-instructions 以降の実装と合っていなかったので「起動時に渡します」にした。チェックの一覧の欄（ルール・メモリ、スキル、ツール）は、見出しを押すと先頭の項目が切り替わっていたので、`<label>` で包まないようにした。

### Consequences

- 悪い点：許可を足さないので、OpenAPI は最初に読むときに1回、承認が出る。

### Confirmation

- Rust：`domain::tool`（種類・OpenAPI・別名の多重参照と深い入れ子・秘密・渡す文の日英）、結合 `tools_are_listed_at_launch_without_contents_and_missing_files_only_warn`（Claude Code と Codex の fixture、元のファイルとリポジトリを変えない）・`cli_tools_confirm_from_run_and_agent_files_refer_to_them`（実バイナリの yoke-cli）。
- vitest・型検査・check:i18n・clippy・fmt。
- 実アプリ（別 identifier のデバッグビルド、隔離したデータ、macOS 15.4.1、AX の操作）：一覧・詳細・エンドポイント・中身、アーカイブと戻す、エージェントでのチェックの切替と保存、`screen open tools`。
- IPC をモックしたヘッドレス Chrome：編集→未保存→保存の引数、ダーク／ライトの表示、エージェントの欄。
- 実データの写しで v10 → v11 の移行（件数・integrity_check）。

## Pros and Cons of the Options

### ツールの中身を起動時の指示に入れる

- 悪い点：大きな OpenAPI で文脈を使う。

### `--add-dir`・`--allowedTools` で読めるように許可を足す

- 悪い点：`--add-dir` はフォルダごと書き込みまで広がり、`--allowedTools` は CLI の確認を減らす。

### OpenAPI を MCP のツールにする

- 悪い点：認証情報と通信を yoke が持つことになる。

## More Information

- 変更する判断：[DEC-20261129-ai-entry-and-library](DEC-20261129-ai-entry-and-library.md) の一部（メニュー名・タブ）、[DEC-20261129-confirm-agent-rule-changes](DEC-20261129-confirm-agent-rule-changes.md) の一部（毎回確認する操作）

### Unverified Points and Constraints

- 実際のモデルが、渡した一覧からツールを選んで使うこと。Codex での反映（DEC-20261127-agent-role-instructions と同じ）。
- ネイティブのファイル選択からの登録・変更（自動で操作できないため。登録は yoke-cli で確認）、実アプリでの文字の入力と `g t`。
- フォルダをまとめて登録すること、範囲（個人・プロジェクト）とタグはない。種類は登録・場所の変更のときに決め、後で中身が変わっても自動では変えない。
- スキーマ v11 へ上げた後は、v10 までのアプリ（以前のビルド）は同じデータを開けない。上げる前の DB は自動でバックアップされる。
