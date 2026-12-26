---
status: accepted
date: 2026-12-03
amends: [DEC-20261127-open-chat-file-refs, DEC-20261128-link-only-existing-files]
---

# DEC-20261203-open-outside-files：チャットに出た作業フォルダの外のファイルを開く

## Context and Problem Statement

ユーザーの指摘（memo の項目4）：「作業フォルダにないファイルが開けない」。チャットで、エージェントがデスクトップへコピーした資料のパス（`/Users/<ユーザー>/Desktop/AI-201_review_round3.md`）を示しても、クリックして開けなかった。ファイル参照の解決（`file_ref_resolve`・`file_ref_exists`）が作業フォルダの中だけを候補にしていたため、リンクにならなかった。開く口（`file_view`・`editor_open_file`・`open_in_app`）も、作業フォルダからの相対パスだけを受け取っていた。

docs/09 の「rendererから任意パスを読ませない」との関係：WebView から渡るパスは信頼しないので、どこでも開けるようにはしない。

## Considered Options

- チャットに絶対パスか `~/` で書かれた参照を、安全な場所の条件を満たすファイルに限って開く（採用）
- 作業フォルダの外をどこでも開けるようにする
- 会話ログにそのパスが出ていることを yoke 側で確かめる
- 開くたびに確認ダイアログを出す

## Decision Outcome

採用：「チャットに絶対パスか `~/` で書かれた参照を、安全な場所の条件を満たすファイルに限って開く」。理由：作業フォルダの外のファイル（デスクトップへコピーした資料など）がリンクにならず開けなかったが、WebView から渡るパスは信頼しないため。

**開ける場所**：チャットに絶対パスか `~/` で書かれた参照で、symlink を解決した実体が次をすべて満たすファイルだけ（純粋関数 `domain::outside_file::problem`）。
- ホームフォルダか一時フォルダ（`/tmp`・`$TMPDIR` の実体）の中。
- 途中に隠しフォルダ・隠しファイル（`.` で始まるもの）がない。ただしホーム直下の `.claude`・`.codex` の中は開ける（AIが計画・メモを書く場所。中の隠しファイルは開かない）。
- ホームの `Library` の中でない。yoke のデータのフォルダの中でない。
- 鍵・認証情報に使われる名前でない（`.pem`・`.key`・`.p12`・`.pfx`・`.keychain(-db)`・`.kdbx`・`.gpg`・`.asc`、`id_rsa` などの SSH 鍵、`credentials*`、`secrets.*`）。
- 大文字小文字の違いは同じ場所として扱う（APFS の既定）。

**解決**：`file_ref_resolve` は、作業フォルダの外の参照を実体の絶対パスで `outside: true` を付けて返す。`file_ref_exists` も同じ判定で、条件に合うものだけをリンクにする。相対パス（`..` を含むもの）は従来どおり作業フォルダの中だけ。

**開く口**：表示（`file_view`）・yoke のエディタ（`editor_open_file`・`editor_open`）・外部エディタ（`open_in_app`）は、絶対パスを受け取ったときだけ同じ判定で開く（`Core::file_to_open`）。フォルダの一覧（`file_tree`）には使わない。表示の既存の制限（種類・大きさ・`.git` の中・symlink の先の種類）はそのまま。

### Confirmation

- Rust：`domain::outside_file`（ホーム・`.claude`・一時フォルダは開く、`.ssh`・`.aws`・`.config`・`.env`・`.git`・ライブラリ・yoke のデータ・鍵の名前・別ユーザー・`/etc` は開かない）。結合テスト `outside_files_named_by_absolute_path_open_only_in_safe_places`（一時フォルダの資料を絶対パスで解決→表示、隠しファイル・鍵・yoke のデータ・`/etc/hosts` は候補にせず、直接渡しても表示・エディタで断る、`..` での脱出は従来どおり断る）。既存の DEC-20261127-open-chat-file-refs・DEC-20261128-link-only-existing-files・DEC-20261129-file-viewers のテスト。

## Pros and Cons of the Options

### 作業フォルダの外をどこでも開けるようにする

- 悪い点：WebView から渡るパスは信頼しない（docs/09 の「rendererから任意パスを読ませない」）。

### 会話ログにそのパスが出ていることを yoke 側で確かめる

- 悪い点：文書の中のリンク（DEC-20261129-view-text-files）など、会話ログ以外から開く経路に使えない。

### 開くたびに確認ダイアログを出す

- 悪い点：チャットのリンクをクリックするたびに確認が要り、使いにくい。読み取り専用で、秘密が置かれやすい場所を断るので、確認は出さない。

## More Information

- 変更する判断：[DEC-20261127-open-chat-file-refs](DEC-20261127-open-chat-file-refs.md)・[DEC-20261128-link-only-existing-files](DEC-20261128-link-only-existing-files.md) の一部（ファイル参照は作業フォルダ内だけ、とした点）

### Unverified Points and Constraints

- Tauri 実機でのクリック操作は未確認。
- デスクトップ・書類・ダウンロードのファイルを初めて開くとき、macOS のアクセス許可の確認が出ることがある。
- 作業フォルダの外のファイルを開いたペインの「戻る」などは、絶対パスのまま扱う。ホームと一時フォルダの外（外付けディスクなど）にある資料は開けない。
