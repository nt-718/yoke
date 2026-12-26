---
status: accepted
date: 2026-11-27
amends: [DEC-20261125-knowledge-handoff]
amended-by: [DEC-20261219-agents-behavior-knowledge-project]
---

# DEC-20261127-agent-role-instructions：エージェント＝プロファイル＋役割の指示（AGENT.md）

## Context and Problem Statement

AGENT.mdをファイルとして作業フォルダへ置く案は、並行起動での衝突と既存のAGENTS.md/CLAUDE.mdを書き換える問題があるため採らない

## Considered Options

- 役割の指示を起動時に CLI の引数で渡す（採用）
- AGENT.md をファイルとして作業フォルダへ置く

## Decision Outcome

採用：「エージェントに役割の指示を持たせ、起動時に CLI の引数（Claude Code は `--append-system-prompt`、Codex は `-c developer_instructions`）で渡す。画面の「プロファイル」は「エージェント」に改める」。理由：同じ作業フォルダで複数のエージェントを動かすと衝突するため、リポジトリへ書き込まない。

ユーザーの想定「レビュー専用AI・コーディング専用AIなどに名前を付け、必要なスキル・ルールを与える。個々にAGENT.mdを定義するイメージ」に合わせる。

**表記**：画面の「プロファイル」を「エージェント」に改める（ナビ・起動ダイアログ・プロジェクトの既定・エラー文言）。内部名・IPC（`profile_*`）・DB（`profiles`）は変えない。

**役割の指示**：ProfileConfigに `instructions`（Markdown、20,000字まで、空白だけは無し、省略時はJSONに出さない）を追加し、版履歴・起動時snapshotに含める。

**渡し方**：起動時に「# あなたの役割（yokeのエージェント「名前」）＋指示」と選択した知識を1つにまとめ、Claude Codeは `--append-system-prompt`（従来の知識と同じ）、Codexは `-c developer_instructions=<TOMLの文字列>`（toml_editで引用）で渡す。Codexは0.162.1の実行ファイルに設定項目名があることだけを確認し、実CLIでの反映は未確認のため画面に「実機未確認」と出す。これに伴い、Codexの知識もAGENTS.mdへの配置に頼らず同じ方法で渡す（DEC-20261125-knowledge-handoffを改める）。追加の引数での developer_instructions 指定、Codexの `--profile`/`-p` は衝突として拒否。起動プレビュー・保存する引数には本文を出さず文字数だけ。

**リポジトリへ書き込まない**：同じ作業フォルダで複数のエージェントを動かすと衝突するため。プロジェクトのCLAUDE.md・AGENTS.mdはCLIが今までどおり読み、その上に重ねる。**起動したエージェントの名前**（DEC-20261127-agent-profile-names）：エージェントを選んで新規に起動し、名前の指定がない（キーなし/null）ときはエージェント名を初期名にする（""なら名前なし）。起動ダイアログではエージェントを選ぶと名前欄に入る（手で変えたら上書きしない）。

**スキル**：従来どおり起動時には渡さず配置で使う（選択外の禁止はしない）

### Consequences

- 良い点：プロジェクトの CLAUDE.md・AGENTS.md は CLI が今までどおり読み、その上に重ねる。
- 悪い点：Codex は実 CLI での反映を確かめていないため、画面に「実機未確認」と出す。

## Pros and Cons of the Options

### AGENT.md をファイルとして作業フォルダへ置く

- 悪い点：並行起動で衝突し、既存の AGENTS.md／CLAUDE.md を書き換える問題がある。

## More Information

- 変更する判断：[DEC-20261125-knowledge-handoff](DEC-20261125-knowledge-handoff.md) の一部
