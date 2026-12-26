---
status: accepted
date: 2026-12-05
amends: [DEC-20261128-chat-image-input]
related: [DEC-20261128-chat-image-input]
---

# DEC-20261205-chat-file-attachments：チャットに CSV・テキスト・PDF などのファイルを添付する（Claude Code）

## Context and Problem Statement

ユーザーのメモ「csvを読み込めるようにする（現状アップロードできない）」。2026-12-05 の回答：CSV 以外も対象、細部はお任せ。Codex は対象外。これまでチャットの添付は PNG・JPEG・GIF・WebP の画像だけだった。

確認（実物の Claude Code 2.1.335 を偽の Messages API につないで PTY で起動。モデルは呼ばない）：
- 作業フォルダの外の CSV を `@"<絶対パス>" この表を集計して`（空白を含むパスを引用符で囲む）と貼り付けて送ると、CLI が自分で読み、依頼に「Called the Read tool … Result of calling the Read tool: <中身>」が入った。確認（許可）は求められなかった。
- PDF は同じ形で「PDF file read: <パス>（29KB）」の1行が入った（偽の API では中身の形までは確かめられない）。

## Considered Options

- yoke のデータフォルダに元の名前で置き、本文の前に `@"<パス>"` を付けて送る（採用）
- 作業フォルダの `config/docs/` へコピーして相対パスを書く（見直しのときの推奨 A）
- パスだけを書いて AI に Read させる

## Decision Outcome

採用：「yoke のデータフォルダに元の名前で置き、本文の前に `@"<パス>"` を付けて送る」。理由：チャットの添付が画像だけで CSV などを送れず、`@"…"` なら作業フォルダの外でも確認なしで CLI が読むと確かめたため。

**対象**：画像に加えて、csv・tsv・txt・md・json・yaml・yml・xml・log・pdf（Claude Code のセッションだけ）。拡張子と中身で確かめる（テキストは UTF-8 として読めること。BOM は許す。PDF は先頭が `%PDF-`）。Excel などは「CSV に書き出して」と理由を出して断る。1つ20MBまで、画像と合わせて1回10個まで。

**置き場所**：画像と同じ yoke のデータフォルダの `attachments/<runId>/<att_…>/<元の名前>`（フォルダ0700・ファイル0600）。名前は元のまま（AI が名前から中身を推し量れるように）で、引用符・バックスラッシュ・パスの区切りなどは `_` にする。作業フォルダ・リポジトリには置かない（git の変更に出さない・利用者のファイルに触れない）。7日で片付けるのは画像と同じ。

**送り方**：本文の前に `@"<パス>"` を付けて1回で貼り付ける（画像は今まで通り1枚ずつパスを貼り付ける）。CLI が送信時に読むので、作業フォルダの外でも確認は出ず、`--add-dir` も要らない。パスに引用符・バックスラッシュ・制御文字があれば添付の時点で断る。

**画面**：入力欄の「＋」・貼り付け・ドロップは、Claude Code では画像とファイル、Codex では画像だけを受け付ける（ファイルの選択ダイアログもその種類で絞る）。添付の札は、画像は縮小表示、ファイルは種類（CSV・PDF など）と名前。送った依頼をチャットに出すときは、先頭の yoke の添付を指す `@"…"` を長いパスの代わりにファイル名の札で出す（ほかの `@"…"` はそのまま）。

**IPC**：`session_attach_image`・`session_pick_images` を `session_attach_data`・`session_pick_attachments` に置き換えた（画像も扱う。結果に `kind`）。Rust の `session_attach_image`（画像だけ）はテストのために残す。

### Consequences

- 良い点：作業フォルダ・リポジトリには置かないので、git の変更に出さず、利用者のファイルに触れない。
- 良い点：CLI が送信時に読むので、作業フォルダの外でも確認は出ず、`--add-dir` も要らない。

### Confirmation

- Rust：`domain::attachment`（種類の判定・UTF-8・PDF・Excel を断る、保存名、`@"…"` の引用と断る文字）、結合テスト `chat_images_are_saved_and_pasted_as_paths_before_text` に追加（CSV を元の名前で `<att_…>/` に保存、画像は画像として保存、Excel・UTF-8 でないもの・名前なしを断る、送信で fixture に `@"<空白を含むパス>" 集計して` が届く、外すとフォルダごと消える）。`cargo test --workspace`、clippy、fmt。
- フロント：`attachments.test.ts`（Codex は画像だけ・Claude Code はファイルも、上限、種類名、送った依頼の指名の取り出し）。型検査、check:i18n、vitest 全件。
- 実物の claude 2.1.335（偽の API）：上の背景のとおり。
- GUI（別の識別子のデバッグ版・仮のデータ）：Claude Code のセッションの「＋」の説明が画像・ファイルになること。添付を指名した依頼の会話ログを置くと、チャットにファイル名の札と本文が分かれて出ること。

## Pros and Cons of the Options

### 作業フォルダの `config/docs/` へコピーして相対パスを書く（見直しのときの推奨 A）

- 悪い点：テーマ以外（本線のクローン・既存のフォルダ）では置き場所がなく、リポジトリの中に置くと git の変更に出る。

### パスだけを書いて AI に Read させる

- 悪い点：作業フォルダの外の Read は確認を求められうる。

## More Information

- 関連：DEC-20261128-chat-image-input（画像の添付）

### Unverified Points and Constraints

- 画面からの添付の操作（ネイティブのファイル選択・Finder からのドロップ・ファイルの貼り付け）は自動では動かせず、目で見ていない（同じ処理を結合テストで確認）。
- 実際の API で PDF の中身がモデルに届くか（偽の API では「PDF file read」の行だけ）。
- 大きなファイルは CLI が一部だけ読むことがある。続きを AI が読むときは、作業フォルダの外なので確認を求められることがある（チャットの承認で答える）。
