---
status: accepted
date: 2026-11-29
amends: [DEC-20261129-file-viewers]
amended-by: [DEC-20261129-view-text-files, DEC-20261129-project-page-editor]
---

# DEC-20261129-project-files-tab：プロジェクトの「ファイル」タブ（設定されている場所とツリー）

## Context and Problem Statement

ユーザーの質問「プロジェクトの中で、そのプロジェクトに設定されているファイルやディレクトリは確認できますか」。基準フォルダとリポジトリの場所は見られたが、中のファイルの一覧はなく、CLI の指示ファイルの有無は別の画面にあった。また DEC-20261129-file-viewers の「ファイルを見る」は基準フォルダの中しか探さず、基準フォルダのないプロジェクトでは開けなかった。ユーザーの承認を得て、プロジェクト詳細にタブを1つ足す。

## Decision Outcome

採用：「プロジェクト詳細に「ファイル」タブを足し、設定されている場所とツリーを出す」。理由：中のファイルの一覧がなく、CLI の指示ファイルの有無は別の画面にあり、DEC-20261129-file-viewers の「ファイルを見る」は基準フォルダの中しか探さず、基準フォルダのないプロジェクトでは開けなかったため。

**設定されている場所**：基準フォルダと各リポジトリ（同じフォルダなら1つにまとめる）の場所と有無。直下にある CLI の指示・設定を並べる：Claude Code は CLAUDE.md・.claude/CLAUDE.md・CLAUDE.local.md・.claude の rules・skills・commands・agents・settings.json・settings.local.json・.mcp.json、Codex は AGENTS.md・AGENTS.override.md・.agents/skills・.codex/config.toml。実在するものだけを出し、CLAUDE.md と AGENTS.md は無いことも示す。どのファイルを読むかは CLI の仕様なので、一覧は各アダプタに置く。「読み込まれた」ことは示さない。

**ツリー**：場所ごとに、開いたフォルダの直下だけを読む（1つのフォルダで2,000件まで）。フォルダが先、名前順。`.git` と `.DS_Store` は出さない。`.gitignore` の対象は薄く出す。Markdown・CSV・PDF・画像は同じタブの右に表示し（DEC-20261129-file-viewers の表示。「ワークスペースで開く」もある）、ほかは nvim/vim で開く。行から nvim・Finder でも開ける。↑↓・j/k で移動、→←で開閉。開いていた場所と表示中のファイルは、画面を移動して戻っても保つ（アプリの実行中だけ）。

**リポジトリの指定**：作業フォルダの指定に `repo:<プロジェクトID>/<リポジトリ名>` を足した。登録済みのリポジトリだけを DB から解決する（画面からパスは受け取らない）。基準フォルダの外のリポジトリでも、ファイル表示・エディタ・Finder・シェルが同じように使える。

**「ファイルを見る」**：project・run を対象にしたとき、作業に含まれるリポジトリのうち作業フォルダの外にあるものも一覧に含め、リポジトリ名を付ける。基準フォルダのないプロジェクトでも開ける。worktree で動くセッションに元のクローンは混ぜない。

**安全**：`file_tree` は名前だけを返す。作業フォルダの外・`..`・`.git`・外を指す symlink は開かない（行は出すが押せない）。中身の読取は DEC-20261129-file-viewers の種類だけ。作成・改名・削除は用意しない（読み取りだけ）。

**yoke-cli**：`project places <id>`（読取）。ツリーは `ls` と同じなので用意しない。

### Consequences

- 良い点：基準フォルダの外のリポジトリでも、ファイル表示・エディタ・Finder・シェルが同じように使える。基準フォルダのないプロジェクトでも「ファイルを見る」で開ける。

### Confirmation

- Rust：結合 `project_files_show_places_and_list_folders_including_repos_outside_base`（場所・指示の有無・無視の印・外への symlink・不正な指定・外のリポジトリの表示と参照・基準フォルダなし・登録解除後）。
- vitest：ツリーの開く範囲・場所の名前・配置の復元（`repo:`）。
- 実機（検証用の別identifierのデバッグビルド、macOS 15.4.1、AX操作とウィンドウの撮影。ライト）：場所の表示、チップからフォルダを開く、ツリーの開閉、Markdown の表示、基準フォルダの外のリポジトリ、外を指すリンク・無視の表示、ワークスペースで開く、「ファイルを見る」（外のリポジトリ）、別の画面から戻ったときの保持、.ts を nvim で開く、`yoke-cli project places`。

## More Information

- ステータスの補足：採用（ほかのファイルの開き方を [DEC-20261129-view-text-files](DEC-20261129-view-text-files.md) で変更）
- 変更する判断：DEC-20261129-file-viewers（「ファイルを見る」の範囲）の補足

### Unverified Points and Constraints

- 実機でのキー操作（↑↓・j/k・→←）、Finder で表示、ダーク配色、基準フォルダのないプロジェクトの画面、基準フォルダがリポジトリの途中にある場合の画面、数千件のフォルダ。
- フォルダの変更は自動では反映しない（「更新」か開き直し）。ツリーの中の検索はない（「ファイルを見る」は Markdown・CSV・PDF・画像だけ）。
- リポジトリの下の階層にある CLAUDE.md・AGENTS.md は「設定されている場所」には出ない（ツリーで見る）。個人の指示（~/.claude など）も出ない（「ルール・スキル・メモリ」の範囲）。
