# ライブラリ（Library） `lib`

ライブラリでは、ルール・スキル・ツール・メモリ・プレイブックを役割ごとに管理します。写真はルールを選び、本文と適用範囲を編集する例です。

## 画面から読む

![ライブラリの参考画面：領域と操作を確認する](../screenshots/2026-12-20-library.jpg)

1. 左の検索・絞り込み・一覧で原稿を選び、右の本文・履歴・反映先を確認します（写真は3列だった 2026-12-20 の画面です。今は2列です。DEC-20261226-library-two-columns）。
2. 原本への保存とCLIへの配置は別です。競合・版・読取専用の扱いを確認します。
3. プレイブックは工程とスキルの参照、エージェントは振る舞いを担当します。

## 仕様を調べる順番

画面の領域 → 要素のID → 操作と状態 → 実装コードの順に追います。HTMLの領域マップから各見出しへ移動できます。写真に出ていない空・失敗・未取得の状態も、以下の表で確認してください。

書き方は [INDEX.md](INDEX.md) §4。2026-12-12 のコード（main b1ee258）に合わせて書いています。エージェントに持たせるもの（ルール・スキル・ツール・メモリ）と、作業の進め方の型（プレイブック）を、1つの画面のタブにまとめたものです（DEC-20261129-ai-entry-and-library・DEC-20261202-tools-and-library・DEC-20261216-playbooks。名前はユーザーが選んだ）。

| 項目 | 内容 |
| --- | --- |
| ルート | ルール `{ screen: "knowledge", id: "rule" }`・メモリ `{ screen: "knowledge", id: "memory" }`・スキル `{ screen: "skills" }`・ツール `{ screen: "tools" }`・プレイブック `{ screen: "playbooks" }` |
| コード | `src/features/library/Library.tsx` › `Library`・`libraryTab`。見出し行の登録・作成は `LibraryActions.tsx`。`library/knowledge/Knowledge.tsx` › `Knowledge`・`Editor`・`History`・`ConflictModal`・`DeployModal`・`NativeRegister`・`PackModal`。`library/skills/Skills.tsx` › `Skills`・`SkillDetail`・`SkillFile`・`SkillDeployModal`・`ToggleModal`・`SourceModal`・`CreateSkill`。`library/tools/Tools.tsx` › `Tools`・`ToolDetail`・`ToolSettings`・`Endpoints`・`Content`。`library/playbooks/Playbooks.tsx` › `Playbooks`・`PlaybookDetail`・`PlaybookEditor`（形は `library/playbooks/model.ts`） |
| 入口 | サイドメニューの「ライブラリ」・g r（ルール）・g s（スキル）・g t（ツール）・g m（メモリ）・g b（プレイブック）・エージェントの画面のリンク・チャットのスキル名 |
| データ | `knowledge_*`・`deployment_plan`・`deployment_apply`・`context_pack`・`context_pack_send`・`skill_*`・`tool_*`・`playbook_*`・`project_list`・`session_list` |
| 参考画面 | [撮影時点を明記したデモ](../screenshots/README.md)。現行の要素・操作・状態は本書の表を正本とする |
| 要件 | docs/02 S05・S06・S06b、docs/07・docs/08。DEC-20261126-keep-drafts-and-selection・DEC-20261126-skill-usage-state・DEC-20261129-ai-entry-and-library・DEC-20261202-tools-and-library・DEC-20261202-skill-preview・DEC-20261206-remove-skill-placement-tab・DEC-20261208-archive-skills・DEC-20261216-playbooks |

## 領域の並び

```text
ライブラリ
├ タブ lib.tabs                   … ルール・スキル・ツール・メモリ・プレイブック（未保存のバッジ）
├ ルール・メモリ（同じ部品）
│ ├ 見出し行 lib.k.head           … アーカイブ済み・パック・登録・作成
│ ├ 左：検索・絞り込み・一覧 lib.k.filter・lib.k.list … 種類・範囲・状態・タグは選択欄
│ └ 右：詳細 lib.k.detail         … 枠の上にタブ（編集・プレビュー・履歴・反映先）
├ スキル
│ ├ 見出し行 lib.s.head           … アーカイブ済み・再読み込み・yoke-cli を追加・登録・作成
│ ├ 左：検索・絞り込み・一覧・フォルダ lib.s.filter・lib.s.list
│ └ 右：詳細 lib.s.detail         … 枠の上にタブ（概要・編集・プレビュー・ファイル・履歴・互換性・呼出）
├ ツール
│ ├ 見出し行 lib.t.head           … アーカイブ済み・登録
│ ├ 左：検索・絞り込み・一覧 lib.t.list
│ └ 右：詳細 lib.t.detail         … 枠の上にタブ（設定・エンドポイント・中身）
└ プレイブック
  ├ 見出し行 lib.p.head           … アーカイブ済み・作成
  ├ 左：検索・一覧 lib.p.list
  └ 右：編集 lib.p.detail         … 名前・使う場面・工程・終わりの条件・頼むことのひな形・エージェント。未選択なら説明

ダイアログ：競合 lib.k.conflict・CLIへ反映 lib.k.deploy・登録 lib.k.register・パック lib.k.pack・配置 lib.s.deploy・有効化/無効化 lib.s.toggle・登録 lib.s.register・新しいスキル lib.s.create・補助ファイル lib.s.file
```

編集中の内容と選んでいる項目は、画面を移っても残します（DEC-20261126-keep-drafts-and-selection）。

骨組みは5タブとも、エージェントと同じ「一覧（280px）＋詳細」の2列です。列はそれぞれにスクロールします。ペインの幅が 640px 以下なら一覧の下に詳細を積み、タブに1行を使います（画面の幅ではなくペインの幅で切り替えます。`library.css`）。絞り込みの選択欄は「範囲：すべて」のように「名前：値」で出します（`library/LibrarySelect.tsx` › `LibrarySelect`）。一覧が空のときは「未選択」を出しません。ワークスペースのタブ名は5タブとも「ライブラリ」です（`features/workspace/layout.ts` › `pageTitle`。終了時の未保存の一覧では画面ごとの名前のままです）。

## 領域

### タブ（Tabs） `lib.tabs`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.tabs` | 「ルール」「スキル」「ツール」「メモリ」「プレイブック」 | タブ | 押す・← → Home End・⌥⌘[ ] → そのタブ（ルートも変わる）。タブにフォーカスがあれば移り先に残る | 未保存の編集があるタブに「未保存」 |

### ルール・メモリ：見出し行（Head） `lib.k.head`

| 項目 | 内容 |
| --- | --- |
| コード | `Knowledge.tsx` › `Knowledge` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.k.filter.archived` | 「アーカイブ済み」 | 切替 | 入れる → アーカイブしたものも出す | 見出し行の先頭 |
| `lib.k.head.pack` | 「パック」 | ボタン | 押す → `lib.k.pack` | ホバー → 選んだルール・メモリをまとめて端末へ貼り付けること |
| `lib.k.head.register` | 「登録」 | ボタン | 押す → `lib.k.register`（既存のファイルを参照。コピーしない） | |
| `lib.k.head.create` | 「作成」／「作成中」 | ボタン（主） | 押す → 新しいルール／メモリの編集 | 書きかけがあれば「作成中」 |

### ルール・メモリ：絞り込みと一覧（Filters and list） `lib.k.filter`・`lib.k.list`

| 項目 | 内容 |
| --- | --- |
| データ | `knowledge_list`（種類・範囲・タグ・状態・アーカイブ・検索） |
| 状態 | 0件は「なし」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.k.filter.kind` | 「種類」 | 選択 | 選ぶ → 絞る | メモリのタブのとき（メモリ・ネイティブ自動メモリ） |
| `lib.k.filter.scope` | 「範囲」 | 選択 | 選ぶ → 絞る | |
| `lib.k.filter.status` | 「状態」 | 選択 | 選ぶ → 絞る | |
| `lib.k.filter.tag` | 「タグ」 | 選択 | 選ぶ → 絞る | タグがあるとき。選んでいるタグは、一覧が0件でも選択肢に残す |
| `lib.k.list.search` | 「検索」 | 入力欄 | 書く → 絞る | |
| `lib.k.list.item` | 項目の行 | 行 | 押す → 右に詳細 | バッジ：「未保存」「自動」「常に」「必要なとき」「読取専用」「既存ファイル」「原本なし」「外部で変更」「アーカイブ済み」。文書の書き方のルール10件は最初から入っている（DEC-20261226-default-doc-rules） |
| `lib.k.detail.empty` | 「未選択」 | 表示 | — | 何も選んでおらず、一覧に項目があるとき |

### ルール・メモリ：詳細（Detail） `lib.k.detail`

| 項目 | 内容 |
| --- | --- |
| コード | `Knowledge.tsx` › `Editor`・`History` |
| 部品 | `ui.Card`・`ui.Tabs`・`ui.Field`・`ui.Toggle`・`ui.KV`・`ui.Markdown` |
| データ | `knowledge_get`・`knowledge_save`（読んだときの hash を条件にする）・`knowledge_conflict`・`knowledge_archive`・`knowledge_copy_to_managed`・`knowledge_history`・`knowledge_revision`・`knowledge_restore` |
| 状態 | 索引と原本が違えば「不一致」。外部で変わったら「外部で変更 → r…」か「原本なし」。読取専用なら「読取専用」と「複製」 |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.k.detail.tabs` | 「編集」「プレビュー」「履歴」「反映先」 | タブ | 押す → そのタブ | 履歴・反映先は保存済みの項目だけ |
| `lib.k.detail.duplicate` | 「複製」 | ボタン | 押す → yoke の中にコピーを作る（編集できる） | 読取専用のとき |
| `lib.k.detail.title` | 「タイトル」 | 入力欄 | 書く | |
| `lib.k.detail.scope` | 「範囲」（個人・プロジェクト）・「プロジェクト」 | 選択 | 選ぶ | CLI の読み込み順は変わらない |
| `lib.k.detail.tags` | 「タグ」 | 入力欄 | 書く（カンマ区切り） | |
| `lib.k.detail.status` | 「状態」 | 選択 | 選ぶ | モデルの確信度ではない |
| `lib.k.detail.source` | 「出典」 | 入力欄 | 書く（会話ID・ファイルなど） | |
| `lib.k.detail.always` | 「常に渡す」 | 切替 | 入れる → エージェントで選ばなくても渡す | ホバー → 範囲ごとの渡り方 |
| `lib.k.detail.delivery` | 「渡し方」（全文・必要なときだけ） | 選択 | 選ぶ | |
| `lib.k.detail.use-when` | 「使う場面」 | 入力欄 | 書く（200字まで） | 「必要なときだけ」のとき。空なら題名から作る |
| `lib.k.detail.body` | 「本文」 | 入力欄 | 書く（Markdown） | 秘密は保存しない |
| `lib.k.detail.save` | 「保存」 | ボタン（主） | 押す → 保存。原本が変わっていれば `lib.k.conflict` | |
| `lib.k.detail.discard` | 「未保存」・「破棄」 | ボタン | 押す → 書きかけを捨てる | 書きかけがあるとき |
| `lib.k.detail.archive` | 「アーカイブ」／「参照を解除」／「戻す」 | ボタン | 押す → アーカイブ・参照の解除・戻す | 既存ファイルの参照なら「参照を解除」 |
| `lib.k.detail.preview` | プレビュー | 表示 | — | Markdown を整えて出す |
| `lib.k.detail.history` | 版の行・「表示」・「戻す」 | ボタン | 「表示」→ その版を見る。「戻す」→ その版の中身を新しい版として保存 | 読取専用では戻せない |
| `lib.k.detail.deploy` | 「場所」・「反映」・反映先の表（「反映先」「版」「状態」「更新」） | ボタン・表示 | 「反映」→ `lib.k.deploy` | 「配置済み」は読み込みの保証ではない（ホバー） |

### 競合（Conflict） `lib.k.conflict`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.k.conflict` | 「競合（未保存）」 | ダイアログ | 「編集に戻る」・「現在の内容にする」（編集は消える）・「保存」 | 「編集前」「保存する内容」と「編集前 → 現在」の差分を出す |

### CLI へ反映（Apply to CLI） `lib.k.deploy`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.k.deploy.adapter` | CLI（「Claude Code（CLAUDE.md）」「Codex（AGENTS.md）」） | 選択 | 選ぶ | |
| `lib.k.deploy.target` | 「反映先」（プロジェクト・個人）・「プロジェクト」 | 選択 | 選ぶ | |
| `lib.k.deploy.remove` | 「取り除く」 | 切替 | 入れる → 反映先からブロックを取り除く | |
| `lib.k.deploy.review` | 「確認」 | ボタン | 押す → 計画（反映先・既存ファイル・差分）を出す | |
| `lib.k.deploy.apply` | 「反映」／「取り除く」 | ボタン（主） | 押す → 書き込む。新しいセッションから効く | |

### 登録・パック（Register / Pack） `lib.k.register`・`lib.k.pack`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.k.register` | 「登録」 | ダイアログ | 「プロジェクト」（個人も）を選び、見つかった場所の「開く」「登録」、または「ファイルを選ぶ」 | 既存のファイルを参照する（コピーしない） |
| `lib.k.pack.items` | まとめる項目 | 切替（チェック） | 選ぶ | |
| `lib.k.pack.create` | 「作成」 | ボタン | 押す → まとめた Markdown を作る。失敗はトースト（DEC-20261212-toast-failed-actions） | 1つも選ばないと押せない |
| `lib.k.pack.copy` | 「コピー」 | ボタン | 押す → クリップボードへ | 作ったあと |
| `lib.k.pack.session` | 「セッション」 | 選択 | 選ぶ → 貼り付ける先 | 稼働中のセッション |
| `lib.k.pack.paste` | 「貼り付け」 | ボタン | 押す → そのセッションの端末へ貼り付ける（Enter は送らない） | セッションを選んだとき |

### スキル：見出し行（Head） `lib.s.head`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.s.filter.archived` | 「アーカイブ済み」 | 切替 | 入れる → アーカイブしたものも出す | 見出し行の先頭（DEC-20261208-archive-skills・DEC-20261226-library-two-columns） |
| `lib.s.head.reload` | 「再読み込み」 | ボタン | 押す → スキルを探し直す（`skill_scan`） | 画面を開いたときにも裏で探す |
| `lib.s.head.yoke-cli` | 「yoke-cli を追加」 | ボタン | 押す → yoke-cli の使い方のスキルを追加。追加後に配置先を選ぶ | 追加済みならその旨 |
| `lib.s.head.register` | 「登録」 | ボタン | 押す → `lib.s.register`（SKILL.md のあるフォルダを参照） | |
| `lib.s.head.create` | 「作成」 | ボタン（主） | 押す → `lib.s.create` | |

### スキル：絞り込みと一覧（Filters and list） `lib.s.filter`・`lib.s.list`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.s.filter.kind` | 「種類」（すべて・yoke・フォルダ・外部） | 選択 | 選ぶ → 絞る | ホバー → 原本の置き場の説明（「すべて」なら3種類とも） |
| `lib.s.filter.folder` | 「フォルダ」 | 折りたたみ | 開く → 登録したフォルダ | 一覧の下。なければ「なし」 |
| `lib.s.list.search` | 「検索」 | 入力欄 | 書く → 絞る | |
| `lib.s.list.item` | スキルの行 | 行 | 押す → 右に詳細 | 「未保存」「原本なし」「アーカイブ済み」「外部で変更」など |

### スキル：詳細（Detail） `lib.s.detail`

| 項目 | 内容 |
| --- | --- |
| コード | `Skills.tsx` › `SkillDetail` |
| データ | `skill_get`・`skill_save_file`・`skill_archive`・`skill_duplicate`・`skill_undeploy`・`skill_file_read` |
| 状態 | アーカイブ済み・原本なしは、その理由の帯 |
| 関連 | DEC-20261126-skill-usage-state・DEC-20261202-skill-preview・DEC-20261206-remove-skill-placement-tab・DEC-20261208-archive-skills |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.s.detail.tabs` | 「概要」「編集」「プレビュー」「ファイル」「履歴」「互換性」「呼出」 | タブ | 押す → そのタブ | 互換性にエラーがあれば「互換性 ⚠」 |
| `lib.s.detail.facts` | 「説明」「場所」「hash」「更新」・「同名」 | 表示 | — | 索引と原本が違えば「不一致」 |
| `lib.s.detail.avail` | CLI ごとの利用状態（未配置・配置済み・読み込み確認済み・無効・配置に問題） | バッジ | ホバー → 「配置済み」は読み込みの保証ではないこと | 次の操作と配置先を同じ行に出す（DEC-20261126-skill-usage-state・DEC-20261206-remove-skill-placement-tab） |
| `lib.s.detail.undeploy` | 「外す」 | ボタン | 押す → その配置を外す | 配置先ごと |
| `lib.s.detail.deploy` | 「配置」 | ボタン | 押す → `lib.s.deploy` | 未配置のとき |
| `lib.s.detail.enable` | 「有効化」／「無効化」 | ボタン | 押す → `lib.s.toggle` | CLI の設定で切り替えられるとき |
| `lib.s.detail.duplicate` | 「複製」 | ボタン | 押す → yoke の中にコピーを作る（編集できる） | |
| `lib.s.detail.archive` | 「アーカイブ」／「戻す」 | ボタン | 押す → 一覧とエージェントから外す（ファイルは消さない）／戻す | 配置中なら先に「外す」 |
| `lib.s.detail.body` | SKILL.md・「保存」・「未保存」「破棄」 | 入力欄・ボタン | 書いて「保存」→ yoke のものは新しい版、フォルダのものは原本を書き換える | 読取専用なら「読取専用」。別の所で更新されたら「別の場所で更新」 |
| `lib.s.detail.ref` | 「＋ 参照を挿入」 | 選択 | 選ぶ → 本文のカーソル位置に、知識を読む手順（`yoke-ref:<ID>`）を入れる。本文は写さない | 知識が1件以上あるとき。読取専用なら押せない。`SkillRefPicker.tsx` › `SkillRefPicker`（DEC-20261226-task-orchestration） |
| `lib.s.detail.preview` | プレビュー | 表示 | — | frontmatter は表にする（DEC-20261202-skill-preview） |
| `lib.s.detail.files` | 補助ファイルの行 | 行 | 押す → `lib.s.file` | 「ルート外」「symlink」「スクリプト」のバッジ |
| `lib.s.detail.history` | 版の一覧 | 表示 | — | |
| `lib.s.detail.check` | 「チェック」・指摘（エラー・警告・情報） | ボタン・表示 | 押す → 構造だけを検査（LLM・外部コマンドは動かさない） | 指摘がなければ「指摘なし」 |
| `lib.s.detail.calls` | 呼出の記録 | 表示 | — | CLI の公式イベントで確かめた呼出だけ |

### スキルのダイアログ（Skill dialogs） `lib.s.deploy`・`lib.s.toggle`・`lib.s.register`・`lib.s.create`・`lib.s.file`

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.s.deploy` | 「配置」 | ダイアログ | CLI・「配置先」（個人・プロジェクト）を選び「確認」→ 配置先・操作（新規・更新）を見て「配置」 | 配置は CLI の新しいセッションから使える |
| `lib.s.toggle` | 有効化・無効化 | ダイアログ | 「範囲」（個人：~/.claude/settings.json、プロジェクト：settings.local.json）を選び「確認」→「保存」 | CLI の再起動が要ることがある |
| `lib.s.register` | 「登録」 | ダイアログ | 「プロジェクト」（個人も）を選び、候補の「登録」か「フォルダを選ぶ」 | 登録済みは「登録済み」 |
| `lib.s.create` | 「新しいスキル」 | ダイアログ | 「名前」（小文字英数字とハイフン）・「説明」（いつ使うか）・「本文」を書いて「作成」。本文には「＋ 参照を挿入」で知識を読む手順を入れられる | 名前・説明が空だと押せない |
| `lib.s.file` | 補助ファイル | ダイアログ | Markdown なら「原文」／「プレビュー」 | バイナリは「バイナリ」 |

### ツール（Tools） `lib.t.head`・`lib.t.list`・`lib.t.detail`

AI が使うスクリプト・OpenAPI です。元の場所のファイルを参照するだけで、写し・編集・実行はしません（DEC-20261202-tools-and-library）。

| 項目 | 内容 |
| --- | --- |
| コード | `library/tools/Tools.tsx` › `Tools`・`ToolDetail`・`ToolSettings`・`Endpoints`・`Content`・`FileState` |
| データ | `tool_list`・`tool_register_dialog`・`tool_get`・`tool_save`・`tool_relink_dialog`・`tool_archive`・`tool_read` |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.t.filter.archived` | 「アーカイブ済み」 | 切替 | 入れる → アーカイブしたものも出す | 見出し行の先頭 |
| `lib.t.head.register` | 「登録」 | ボタン | 押す → ファイルを選んで参照する（コピー・実行しない） | 登録済みなら「登録済みです」 |
| `lib.t.filter.kind` | 「種類」（すべて・スクリプト・OpenAPI・ファイル） | 選択 | 選ぶ → 絞る | |
| `lib.t.list.search` | 「検索」 | 入力欄 | 書く → 絞る | |
| `lib.t.list.item` | ツールの行 | 行 | 押す → 右に詳細 | 「未保存」「アーカイブ済み」「ファイルなし」「読めません」 |
| `lib.t.detail.tabs` | 「設定」「エンドポイント」「中身」 | タブ | 押す → そのタブ | エンドポイントは OpenAPI のとき |
| `lib.t.detail.name` | 「名前」 | 入力欄 | 書く | |
| `lib.t.detail.purpose` | 「用途」 | 入力欄 | 書く（いつ使うか。起動時に AI へ渡す） | |
| `lib.t.detail.usage` | 「呼び方」 | 入力欄 | 書く（コマンドや接続の仕方。秘密は環境変数の名前で） | |
| `lib.t.detail.save` | 「保存」・「未保存」「破棄」 | ボタン | 押す → 保存（起動済みのセッションには影響しない） | |
| `lib.t.detail.archive` | 「アーカイブ」／「戻す」 | ボタン | 押す → アーカイブ／戻す | |
| `lib.t.detail.file` | 「ファイル」・「変更」 | 表示・ボタン | 「変更」→ 別のファイルを選び直す | |
| `lib.t.detail.api` | 「接続先」・エンドポイントの数 | 表示 | — | OpenAPI のとき |
| `lib.t.detail.agents` | 「エージェント」 | 表示 | — | このツールを持たせているエージェント。なければ「なし」 |
| `lib.t.detail.endpoints` | エンドポイントの一覧・「検索」 | 表示・入力欄 | 書く → 絞る | 0件は「なし」 |
| `lib.t.detail.content` | 中身 | 表示 | — | 大きさ。途中までなら「途中まで」。バイナリは「バイナリ」 |

### プレイブック（Playbooks） `lib.p.head`・`lib.p.list`・`lib.p.detail`

作業の進め方の型です。工程・終わりの条件・エージェント・頼むことのひな形を持ち、手順の本文はスキルに置いて工程から選びます。「新しい作業」で選ぶとタスクへ写し、計画の「残り」に段が入ります（DEC-20261216-playbooks）。よくある作業の6つは最初から入っています（DEC-20261219-default-playbooks）。

| 項目 | 内容 |
| --- | --- |
| コード | `library/playbooks/Playbooks.tsx` › `Playbooks`・`PlaybookDetail`・`PlaybookEditor`。編集の形・比較・「新しい作業」へ入れる値は `library/playbooks/model.ts` |
| データ | `playbook_list`・`playbook_get`・`playbook_create`・`playbook_save`・`playbook_archive`・`skill_list`・`profile_list` |
| 状態 | 編集中の内容は画面を移っても残す（キー `playbook:<ID>`、新規は `playbook:new`） |

| ID | 呼び名 | 種類 | 操作 → 結果 | 出る条件・状態 |
| --- | --- | --- | --- | --- |
| `lib.p.head.create` | 「作成」 | ボタン（主） | 押す → 右に新しいプレイブックの編集 | |
| `lib.p.filter.archived` | 「アーカイブ済み」 | 切替 | 入れる → アーカイブしたものも出す | 見出し行の先頭 |
| `lib.p.detail.guide` | 使い方と、最初から入っている型の説明 | 表示 | — | 何も選んでいないときの右の列。一度選ぶと、アプリを起動し直すまで出ない |
| `lib.p.list.search` | 「検索」 | 入力欄 | 書く → 名前・使う場面・工程で絞る | |
| `lib.p.list.item` | プレイブックの行 | 行 | 押す → 右に編集 | 「工程 n」・エージェント・「スキルなし」・「未保存」・「アーカイブ済み」 |
| `lib.p.detail.name` | 「名前」 | 入力欄 | 書く | |
| `lib.p.detail.use-when` | 「使う場面」 | 入力欄 | 書く（「新しい作業」で選ぶときの説明） | |
| `lib.p.detail.steps` | 「工程」：やること・「終わり」（条件。2行）・「スキル」を縦に並べる、↑↓×、「工程を足す」 | 入力欄・選択・ボタン | 書く・選ぶ・並べ替える・外す | 1つは残す。30工程まで。見つからないスキルは「（見つかりません）」 |
| `lib.p.detail.managed` | 「任せるときの設定」（工程ごと。確かめ方の数） | 切替（開閉） | 開く → 下の欄。ふつうの起動では使わない | `library/playbooks/StepManaged.tsx` › `StepManaged`（DEC-20261226-task-orchestration） |
| `lib.p.detail.managed.output` | 「成果物」 | 入力欄 | 書く | |
| `lib.p.detail.managed.worker` | 「担当」 | 選択 | 選ぶ → その工程を任せるエージェント | 既定は「まとめ役と同じ」。ないものは「（見つかりません）」 |
| `lib.p.detail.managed.gate` | 「確かめ方の種類」：「yoke が検査する」「別の担当が確かめる」「自分が決める」 | 選択・入力欄 | 検査は「検査」（空でない・JSON・CSV・Markdown の表・列）と「必要な列」、レビューと承認は「見るところ」を書く。× で外す | 最初の工程では「別の担当が確かめる」を選べない |
| `lib.p.detail.managed.gate-add` | 「確かめ方を足す」 | ボタン | 押す → 確かめ方の行を足す | 10件まで |
| `lib.p.detail.managed.optional` | 「省略できる」 | 切替（チェック） | 入れる → まとめ役が理由を付けて省ける | |
| `lib.p.detail.done-when` | 「終わりの条件」 | 入力欄 | 書く（計画の「Done when」に入る） | |
| `lib.p.detail.request` | 「頼むことのひな形」 | 入力欄 | 書く（「新しい作業」の頼むことが空のときに入る） | |
| `lib.p.detail.agent` | 「エージェント」 | 選択 | 選ぶ（「新しい作業」でエージェントが既定のときに選ぶ） | 「指定しない」も選べる |
| `lib.p.detail.save` | 「作成」／「保存」・「未保存」「破棄」 | ボタン | 押す → 作成・保存（始めた作業には影響しない）。失敗はトースト | 名前と工程がないと押せない |
| `lib.p.detail.tasks` | 「タスク n」 | 表示 | — | このプレイブックで始めた、アーカイブしていないタスク |
| `lib.p.detail.archive` | 「アーカイブ」／「戻す」 | ボタン | 押す → アーカイブ／戻す（写したタスクはそのまま） | |

## 点検メモ

書いていて見つけたものです。直すかどうかは未決です。

- [ ] **1. スキルのタブの名前が docs/02 と違う**。docs/02 S06 は「概要・編集・プレビュー・補助ファイル・履歴・互換性・利用履歴」。画面は「ファイル」「呼出」。
- [x] **2. パックの「作成」の失敗が分からない**（DEC-20261212-toast-failed-actions で直した。失敗はトースト）。`PackModal` の「作成」は `context_pack` の失敗を受けない（トーストが出ない）。
- [x] **3. ルール・メモリとスキル・ツールで、見出し行のボタンの並びが違う**。タブ固有の操作の右に「登録」、作成できるタブはその右に主ボタン「作成」を置く（DEC-20261226-screen-consistency）。
- [x] **4. 同じ「アーカイブ」に2つの文言**（DEC-20261213-consistent-terms で直した。状態のバッジは「アーカイブ済み」、ボタンは「アーカイブ」）。一覧の行のバッジは「アーカイブ」、絞り込みは「アーカイブ済み」。タスクのバッジは「アーカイブ済み」。
