---
status: accepted
date: 2026-11-28
---

# DEC-20261128-agent-skills-per-session：エージェントに紐づけたスキルを、起動時にそのセッションだけへ読み込む（Claude Code）

## Context and Problem Statement

確認：`claude --plugin-dir <dir> plugin details yoke-session` で、テスト用のフォルダからスキルが読み込まれること（モデルは呼ばない）。fixture CLI の結合テスト（Claude Code で2件を読み込む・symlink をコピーしない・リポジトリと `~/.claude/skills` に書かない・Codex は未対応で引数に付けない）。未確認：実際の Claude Code の対話画面で `yoke-agent:<名前>` のスキルが呼ばれること

## Considered Options

- `--plugin-dir` でそのセッションだけに読み込む（採用）
- 個人のフォルダ（`~/.claude/skills`）へ配置する

## Decision Outcome

採用：「Claude Code の `--plugin-dir` で、エージェントに紐づけたスキルをそのセッションだけに読み込む」。理由：個人のフォルダへ配置すると、yoke の外も含む全セッションで有効になり、「このエージェントのスキル」にならないため。

経緯：アシスタントが「エージェントにスキルを紐づければ使える」と案内したが、DEC-20261126-skill-usage-state までの動きでは紐づけは記録だけで、使えるのはCLIのスキルのフォルダへ配置したスキルだけだった。個人のフォルダ（`~/.claude/skills`）へ配置すると yoke の外も含む全セッションで有効になり、「このエージェントのスキル」にならない。ユーザーが対処（起動時に読み込む形への変更）を依頼。

**方式**：Claude Code 2.1.332 の `--plugin-dir <path>`（そのセッションだけにプラグインを読み込む）を使う。起動時に `<データ>/runtime/<runId>/skills-plugin/` へ `.claude-plugin/plugin.json`（name `yoke-agent`）と `skills/<名前>/`（紐づけたスキルの現在の版のコピー。symlink・ルート外は含めない、名前の重複は先のもの）を作り、`--plugin-dir` を付けて起動する。スキルは `yoke-agent:<名前>` で呼ばれる。リポジトリ・CLIのスキルのフォルダ・CLIの設定には書かない。一時フォルダは hooks の設定と同じく、受信トークンの失効時にまとめて消す。

**能力**：診断に `sessionSkills` を追加（Claude Code はヘルプに `--plugin-dir` があれば true、Codex は false：セッション単位でスキルを読み込ませる引数がない）。起動計画の解決表のスキルの行は「起動時に読み込む」／「配置で利用」（Codex）。公開用の引数は `--plugin-dir <エージェントのスキル N件>`、run の連携情報に `sessionSkills`（読み込んだ名前）。配置したスキル・選択外のスキルは引き続き使われる（禁止するものではない）。

**アシスタントの指示**：「できない」と判断する前にその都度 `--help` で確かめる、スキルの作り方・登録・エージェントへの紐づけ・配置の使い分けを「yoke 操作」のひな形と yoke-cli スキルに追記

### Consequences

- 良い点：リポジトリ・CLI のスキルのフォルダ・CLI の設定には書かない。
- 悪い点：Codex はセッション単位でスキルを読み込ませる引数がなく、配置で使う。
- 悪い点：配置したスキル・選択外のスキルは引き続き使われる（禁止するものではない）。

## Pros and Cons of the Options

### 個人のフォルダへ配置する

- 悪い点：yoke の外も含む全セッションで有効になり、「このエージェントのスキル」にならない。
