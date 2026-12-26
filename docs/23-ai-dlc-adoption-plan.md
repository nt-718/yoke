# AI-DLC の考え方を取り入れる計画（プレイブックのひな形・提案・止まる段・計画の印と判断）

AI-DLCの考え方を、プレイブック・計画・人が確認する段へ取り込む計画です。既存のプレイブック機能と、今後検討する工程ごとの提案・制御を分けて読みます。


![既存のプレイブックを選べるライブラリの一覧](screenshots/2026-12-20-playbooks.jpg)

写真は2026-12-20撮影の架空データです。操作と状態の定義は対応する画面設計書を参照してください。
## 先に押さえること

- 文書全体は採用計画です。工程ごとの自動提案や停止制御を実装済みとして扱いません。
- 現在のプレイブックはタスクへ写り、初回の作業場所で計画の「残り」に段が入ります。
- 手順の本文はスキルに置き、段には参照と終わりの条件を持たせます。

## 既存の流れと今後の計画

![既存の流れと今後の計画](diagrams/playbook-lifecycle.svg)

例：元のプレイブックを編集しても、既に始めたタスクの工程を暗黙に置き換えません。図の点線は今後の検討範囲です。

作成：2026-12-17。状態：**計画（未着手）**。担当者への引き継ぎ用。実装したら判断を `docs/adr/DEC-YYYYMMDD-短い名前.md` に残し、この文書の「状態」を更新する。

この文書だけで着手できるように、経緯・範囲・仕様・変更箇所・検証・決めていないことをまとめた。先に [CLAUDE.md](../CLAUDE.md)、[DEC-20261216-playbooks（プレイブック）](adr/DEC-20261216-playbooks.md)、[DEC-20261212-live-work-plan（作業の計画）](adr/DEC-20261212-live-work-plan.md) を読むこと。

## 1. 経緯

- ユーザーが awslabs の AI-DLC（AI-Driven Development Life Cycle）を yoke に取り入れたいと依頼した（2026-12-17）。
- 検討した案は4つ：A＝AI-DLC を使っているプロジェクトの状態を表示する、B＝型の中身を取り入れる、C＝考え方を取り入れる、D＝yoke の開発自体に AI-DLC を使う。
- ユーザーの決定は「**AI-DLC を使っている開発への対応（A）はしない。B と C を取り入れる**」。B・C の中身を具体的にした結果、この文書の範囲になった。

### AI-DLC とは（必要な分だけ）

- リポジトリは [awslabs/aidlc-workflows](https://github.com/awslabs/aidlc-workflows)（確認時は v2.12.0、commit `df132f5`）。ライセンスは MIT-0（出典の表記も不要）。
- Claude Code・Codex・Cursor などの CLI に、決まった開発工程を守らせる仕組み。5つのフェーズに33の段があり、担当のエージェントは14体。
- 作業の種類ごとに「型（scope）」が11種類ある。例えば bugfix は「既存コードの読み解き → 要件 → コード生成 → ビルドとテスト → デプロイ」。依頼の文の言葉（`fix`・`bug` など）から型を提案する。
- 段が終わるたびに人の承認を求める。進みは `aidlc-state.md` に6種類の印で書く：`[ ]` 未着手、`[-]` 進行中、`[?]` 承認待ち、`[R]` 差し戻し、`[x]` 完了、`[S]` 飛ばした。決めたことは記録に残す。
- これらはエンジンとフック（`.claude/settings.json`）で強制している。**yoke はこの強制の仕組みは持ち込まない。** 借りるのは型の中身と、要所で人が止める考え方だけ。

## 2. 範囲

### 今回入れるもの

| ID | 内容 | 由来 |
| --- | --- | --- |
| B1 | よくある作業のプレイブックのひな形を6つ同梱し、「ひな形から作る」で自分のプレイブックにする | AI-DLC の型（scope） |
| B2 | 「新しい作業」で、頼むことの言葉からプレイブックを提案する | AI-DLC の型の提案（キーワード） |
| C1 | プレイブックの段に「終えたら止まる」を付けられるようにする | AI-DLC の承認ゲート |
| C2 | 計画に「止まっている」`[?]` と「飛ばした」`[S]` の印を足し、画面に出す | AI-DLC の6種類の印 |
| C3 | 計画に「決めたこと」（`## Decisions`）の節を足し、画面に出す | AI-DLC の記録 |

C1 と C2 は一緒に入れないと意味がない（止まっていることを画面で分かるようにするため）。B1 のひな形にも、初めから C1 の「止まる」を付けておく。

### 後回しにするもの（今回は作らない）

| ID | 内容 | 後回しにする理由 |
| --- | --- | --- |
| B3 | AI-DLC の段の手順書を yoke のスキルにして同梱する | 手順書はエンジン前提（成果物の置き場所・`aidlc-utility`）で写せず、書き直しになる。分量も大きい（段の定義だけで約4万語）。B1 を使って、足りない段だけ作るほうがよい |
| C4 | 決めてほしい質問を計画の `## Questions` に書き出し、件数を出す | チャットの質問と二重になる。C1 の「止まる」でかなり代わりになる |
| C5 | 人に直された内容を、作業の終わりにメモリの候補として出す | DEC-20261129-memory-proposals（メモリの候補）と仕組みが重なる。候補がノイズになりやすい |

### 入れないもの

| AI-DLC の機能 | 入れない理由 |
| --- | --- |
| エンジンとフックで段の進みを強制する | yoke は CLI の外にいる。既存のフックを黙って置き換えない原則（CLAUDE.md）にも反する |
| 33段・14体のエージェント・3段階の深さ | 手元の開発には重すぎる。B1 の段の数で足りる |
| 145種類の記録・フェーズの境目の検証 | 規制業務向け。C3 の軽い記録で足りる |
| 段ごとに別のエージェントが見直す | DEC-20261216-playbooks で「yoke が段ごとにセッションを切り替える」案（B）として見送り済み |
| 段の終わりに yoke が検査コマンドを流す | yoke が任意のコマンドを実行することになり、安全上の境界が広がる |
| デプロイ・運用の段 | yoke の範囲（手元の開発）の外 |

### 全体に共通する制約（ユーザーにも伝えてある）

yoke は CLI の外にいるので、止めるかどうかは **AI への指示と画面への表示まで**しかできない。AI が指示に従わなければ、止まらないし、印も書かれない。DEC-20261212-live-work-plan の計画と同じ弱点で、ADR の「Unverified Points and Constraints」に必ず書く。

## 3. 今の仕組み（変更の起点）

| 何 | 場所 | 要点 |
| --- | --- | --- |
| プレイブックの検証・写し・計画の雛形の文 | [domain/playbook.rs](../crates/yoke-core/src/domain/playbook.rs) | `validate`（段は1〜30、各300文字、秘密の検査）、`Snapshot`・`SnapStep`（タスクへの写し）、`step_line`・`plan_seed`（計画の Next の行） |
| プレイブックの保存・一覧 | [app/playbooks.rs](../crates/yoke-core/src/app/playbooks.rs) | `playbook_list / get / create / save / archive` |
| スキーマ | [021_playbooks.sql](../crates/yoke-core/src/persistence/migrations/021_playbooks.sql) | `playbooks` テーブル（段は `steps_json`）、`tasks.playbook_json` |
| 計画の雛形・読み取り・起動時の指示 | [domain/work_plan.rs](../crates/yoke-core/src/domain/work_plan.rs) | `skeleton_with`、`parse`（Now・Next・Done だけを読む。`[ ]` `[x]` `[-]` `[~]` `[>]` を外す）、`instructions` |
| 起動時に計画の雛形を置く | `app/sessions.rs`（`plan_seed`・`skeleton_with` を呼ぶ所） | 作業フォルダで起動し、計画がないときだけ置く |
| 計画を画面へ渡す | `app/context.rs`（`run_guidance` の `plan`） | `{file, exists, now[], next[], done[]}` |
| 画面（計画） | `src/features/sessions/activity/RunGuidance.tsx`（`RunGuidance`・`TaskPlan`・`PlanList`）、`guidance.ts`（`planLine`） | ペインの見出し `pane.guide.plan`、タスク画面のカード `task.plan` |
| 画面（プレイブック） | `src/features/library/playbooks/Playbooks.tsx`・`model.ts` | 一覧・編集（`lib.p.*`）。「新しい作業」へ入れる値は `applyPlaybook` |
| 画面（新しい作業） | `src/features/projects/NewWork.tsx` | `dlg.new-work.playbook` の選択 |
| yoke-cli | `crates/yoke-cli/src/commands/library.rs`（`playbook_cmd`） | `playbook list / get`（読むだけ） |

## 4. 仕様

### B1. ひな形を同梱する

**何をするか**：ライブラリのプレイブックに「ひな形から作る」を足す。ひな形を選ぶと、その中身を入れた**未保存の編集**が開く。保存は今の `playbook_create` を使う。保存したものはふつうのプレイブックで、自由に直せる。後で yoke の更新によりひな形が変わっても、保存済みのものは変わらない。

**入れる理由**：プレイブックは DEC-20261216-playbooks で入ったばかりで、ライブラリは空から始まる。AI-DLC の型は「作業の種類ごとに、段とそれぞれの終わりの条件を決めておく」もので、yoke のプレイブックと同じ形なので写せる。

- 良い点
  - すぐに使える型があり、プレイブックの使い方が伝わる。
  - AI-DLC で確かめられた段の切り方（特に「直ったと言える条件を先に書く」「再現するテストを先に書く」）が入る。
- 悪い点
  - 同梱物の保守（日英の文言、中身の見直し）が増える。
  - ユーザーのやり方に合わない段があれば、そのたびに削る手間が出る。

**置き場**：`crates/yoke-core/src/domain/playbook_presets.rs`（新規・純粋関数）。文言は `tr!` で日英を並べて書く（利用者にも AI にも渡る文なので、CLAUDE.md の i18n の決まりに従う）。返すのは、`validate` が受け取るのと同じ形の JSON に `presetId` を足したもの。**ひな形は DB に入れない**（入れるのはユーザーが保存したときだけ）。

**IPC**：`playbook_presets`（引数なし）→ `[{presetId, name, useWhen, request, steps[{text, doneWhen, stopAfter}], doneWhen, keywords[]}]`。今の言語の文で返す。

**画面**：

- `lib.p.head` に「ひな形から作る」を足す。押すと、ひな形の一覧（名前・使う場面・段の数）が出る。
- 選ぶと、新規の編集（`playbook:new`）にその中身が入った状態で開く。未保存の編集が別にあれば、上書きしてよいかを確かめる。
- プレイブックが1つもないときの空の表示にも、同じ入口を出す。

**同梱するひな形**：AI-DLC の型を元にした。デプロイの段は外し、段のスキルは空にする（B3 を後回しにしたため）。「止まる」は C1 の設定。

#### バグ修正（`bugfix`）

- 使う場面：原因の分かっていない不具合を直すとき
- キーワード：不具合・バグ・直して・動かない・エラー・bug・fix・broken

| # | やること | 終わりの条件 | 止まる |
| --- | --- | --- | --- |
| 1 | 不具合の起きる箇所を読み、原因の見当をつける | 原因の候補と、根拠のファイル・行を計画に書いた | |
| 2 | 直ったと言える条件を書く | 期待する振る舞いと、変えてはいけない振る舞いを書いた | ✓ |
| 3 | 不具合を再現するテストを書く | 修正前に失敗するテストがある | |
| 4 | 原因を直す | 3のテストが通る | |
| 5 | プロジェクトの検査を通す | テスト・lint など、プロジェクトの検査が通る | |

- 全体の終わり：不具合が再現しなくなり、再現テストを含む検査が通る。何を直したかを人に伝えた。

#### リファクタリング（`refactor`）

- 使う場面：振る舞いを変えずにコードを整理するとき
- キーワード：リファクタ・整理・共通化・書き直し・分割・refactor・clean up・simplify

| # | やること | 終わりの条件 | 止まる |
| --- | --- | --- | --- |
| 1 | 対象のコードと呼び出し元を読む | 変更の範囲（ファイル）を計画に書いた | |
| 2 | 変えない振る舞いを書き出す | 守る振る舞いと、それを確かめるテストを挙げた（足りないテストは足した） | |
| 3 | 変え方を決める | 方針と段取りを計画に書いた | ✓ |
| 4 | 段取りごとに変える | 段取りごとにテストが通る | |
| 5 | プロジェクトの検査を通す | 検査が通る | |

- 全体の終わり：振る舞いが変わらず、検査が通る。

#### 小さな変更（`express`）

- 使う場面：やることがはっきりした小さな追加・変更
- キーワード：ちょっと・少し・文言・small・tweak

| # | やること | 終わりの条件 | 止まる |
| --- | --- | --- | --- |
| 1 | 要件を書く | やること・やらないこと・受け入れ条件を書いた | ✓ |
| 2 | 実装する | 受け入れ条件を満たす | |
| 3 | テストを書いて通す | 受け入れ条件ごとにテストがあり、検査が通る | |

- 全体の終わり：受け入れ条件をすべて満たし、検査が通る。

#### 機能（`feature`。AI-DLC の feature を軽くしたもの）

- 使う場面：設計が要る新しい機能
- キーワード：機能・新しく・追加・実装・feature・implement

| # | やること | 終わりの条件 | 止まる |
| --- | --- | --- | --- |
| 1 | 要件を書く | 誰が何をできるようになるか、受け入れ条件、範囲外を書いた | ✓ |
| 2 | 設計する | 変えるモジュール・データ・画面と、選ばなかった案を書いた | ✓ |
| 3 | 作業を分ける | 確かめられる大きさに分け、順番を計画の Next に書いた | |
| 4 | 分けたものごとに実装とテストをする | それぞれのテストが通る | |
| 5 | プロジェクトの検査を通す | 検査が通る | |
| 6 | 見直す | 差分を受け入れ条件と照らし、残った課題を書いた | ✓ |

- 全体の終わり：受け入れ条件をすべて満たし、検査が通る。

#### セキュリティ修正（`security-patch`）

- 使う場面：脆弱性への対応
- キーワード：脆弱性・セキュリティ・CVE・security・vulnerability

| # | やること | 終わりの条件 | 止まる |
| --- | --- | --- | --- |
| 1 | 脆弱性と影響範囲を調べる | 影響するバージョン・ファイル・入力の経路を書いた | |
| 2 | 直す方針と、防げたと言える条件を書く | 方針・条件・互換性への影響を書いた | ✓ |
| 3 | 攻撃や不正な入力を再現するテストを書く | 修正前に失敗するテストがある | |
| 4 | 直す | 3のテストが通る | |
| 5 | 同じ型の箇所を探し、検査を通す | 他の箇所を調べた結果を書き、検査が通る | |

- 全体の終わり：再現テストを含む検査が通り、影響範囲と対応を人に伝えた。

#### 試作（`poc`）

- 使う場面：できるかどうかを確かめるとき
- キーワード：試作・検証・できるか・poc・prototype・spike

| # | やること | 終わりの条件 | 止まる |
| --- | --- | --- | --- |
| 1 | 確かめたいことと、成否の基準を書く | 基準を書いた | ✓ |
| 2 | 最小の実装で試す | 基準で成否を判定できる | |
| 3 | 結果をまとめる | 分かったこと・分からなかったこと・本実装へ進むかの提案を書いた | |

- 全体の終わり：成否の基準に答えが出た。

文言は着手時に [docs/20-glossary.md](20-glossary.md) と [docs/19-english-plan.md](19-english-plan.md) に合わせて直してよい。英語の文は担当者が書く。

### B2. 頼むことからプレイブックを提案する

**何をするか**：プレイブックに「キーワード」を持たせる。「新しい作業」で頼むことを書くと、キーワードが当たったプレイブックを候補として出す（例：「バグ修正のプレイブックで始めますか？」）。選ぶかどうかは人が決める。**自動では選ばない。**

**入れる理由**：DEC-20261216-playbooks で積み残しにした「頼むことからプレイブックを提案する」に当たり、選び忘れを防げる。

- 良い点
  - キーワードの照合だけなので、結果が決まっていて AI の費用もかからない。
  - 当たらなければ何も出ないので、今の操作は変わらない。
- 悪い点
  - 誤った提案が出る。日本語には単語の区切りがないので、部分一致の誤りは避けられない。
  - キーワードを持たせるためにスキーマを上げる（v22）。

**データ**：`playbooks.keywords_json TEXT NOT NULL DEFAULT '[]'`（文字列の配列）。

**検証**（`domain::playbook::validate` に足す）：

- 20個まで。1つは1〜40文字の1行。
- 大文字・小文字を区別せずに重複を除く。
- 秘密の検査の対象にも入れる。

**照合**：純粋関数 `suggestPlaybooks(request, playbooks)` を `src/features/library/playbooks/model.ts` に置く（vitest で確かめる）。

- 頼むことと各キーワードを NFKC で正規化し、小文字にしてから比べる。
- 英数字だけのキーワードは、単語の境目で一致させる。例えば `bug` は `debug` に当たらない（AI-DLC と同じ）。
- それ以外のキーワードは部分一致にする。
- 当たったキーワードの数が多い順に、最大3件を返す。アーカイブ済みは除く。

**画面**（`dlg.new-work`）：

- プレイブックを選んでいないときだけ、頼むことの欄の下に候補の行を出す（`dlg.new-work.playbook-suggest`）。
- 頼むことの入力が止まってから出す（遅延は 300ms 程度）。
- 押すと、今の選択（`applyPlaybook`）と同じ動きをする。「×」で、その作業の間は出さない。

**編集**：`lib.p.detail` に「キーワード」の入力欄を足す（区切り：読点・カンマ・改行）。ひな形には初めから入れておく。

### C1. 「終えたら止まる」段

**何をするか**：プレイブックの段ごとに「終えたら止まる」を付けられるようにする。付けた段は、計画の Next の行に印の文を入れる。AI はその段を終えたら、人の確認を待つ（下の C2 の印を使う）。

**入れる理由**：AI-DLC の一番の価値は、方向違いのまま先へ進むのを要所で止められること。要件や設計がずれたまま実装まで進むと、やり直しが大きくなる。

- 良い点
  - 決めておいた段だけで止まり、既定（DEC-20261212-live-work-plan の「確認を待たずに進める」）は変わらない。
  - B1 のひな形で、要件・条件・設計の段に初めから付けておける。
- 悪い点
  - 強制はできない。止まるかどうかは、AI が指示に従うか次第。
  - DEC-20261212-live-work-plan でユーザーが選んだ「待たない」を、段によっては変える（ADR に `amends: [DEC-20261212-live-work-plan, DEC-20261216-playbooks]` と書く）。
  - スキーマの版を上げる（`steps_json` の中身が増えるだけで列は増えないが、B2 と同じ v22 にまとめる）。

**データ**：`Step`・`SnapStep` に `stop_after: bool`（JSON は `stopAfter`、既定は false）を足す。古い `steps_json` は false として読む（`#[serde(default)]`）。

**計画の行**（`step_line`）：`stop_after` の段の末尾に `trf!("（終えたら止まる）", " (stop after this)")` を足す。`plan_seed` の説明のコメントに、「止まる段を終えたら、項目を Now に残して `[?]` を付け、確かめてほしいことを書いて止まる」を足す。

**起動時の指示**（`work_plan::instructions`）：次を足す。計画にプレイブックがなくても渡してよい（人が計画に印を書いた場合にも効かせるため）。

- 「（終えたら止まる）」の付いた項目を終えたら、その項目を Now に残し、`[?]` を付けて、何を確かめてほしいかを1行で添える。そこで止まり、人に確認を頼む。
- 人が進めてよいと言ったら、`[x]` にして Done へ移し、次へ進む。直すように言われたら、`[ ]` に戻して直す。
- 印のない項目は、これまでどおり確認を待たずに進める。

**画面**：`lib.p.detail.steps` の各段に、切り替え「終えたら止まる」を足す。タスク画面の `task.playbook.steps` にも印を出す。

**言葉**：「承認待ち」は CLI の権限の確認（DEC-20261212-dashboard-waiting-consistency・DEC-20261213-consistent-terms）、「確認待ち」はアシスタントの変更案（`src/features/assistant/context.ts`）で使っている。そのため、この機能では**別の言葉**を使う。案は、段の設定が「終えたら止まる（Stop after this step）」、状態が「止まっている（Paused for review）」。決めたら用語集に足す。

### C2. 計画の印を増やす（`[?]` 止まっている・`[S]` 飛ばした）

**何をするか**：計画の読み取りで、`[?]` の付いた項目を「止まっている」、`[S]` の付いた項目を「飛ばした」として分けて返し、画面に出す。

**入れる理由**：C1 で止まっていることを、ペインの見出しとタスク画面で分かるようにするため。また、段を飛ばしたこととその理由が残る（今の `plan_seed` の説明でも、要らない段は理由を書いて Done へ移してよいとしている）。

- 良い点
  - 計画のファイルの読み取りを広げるだけで、DB は変わらない。
  - 印のない古い計画も、これまでどおり読める。
- 悪い点
  - AI が書く印に頼るので、書かれなければ出ない。

**読み取り**（`work_plan::parse`）：

- `item_text` が外す印に `[?]`・`[S]`・`[s]` を足す。
- `Plan` に `paused: Vec<String>`（Now と Next のうち `[?]` の項目）と、`skipped: Vec<String>`（Done のうち `[S]` の項目）を足す。
- `now`・`next`・`done` には、これまでどおり印を外した本文も入れる。今の画面と件数を変えないため。

**IPC**：`run_guidance.plan` に `paused[]`・`skipped[]` を足す（古い画面は無視する）。[docs/14-ipc-contract.md](14-ipc-contract.md) を更新する。

**画面**：

- ペインの見出し（`planLine`）：`paused` があれば最優先で「止まっている …」と出し、注意の色にする。
- 一覧（`pane.guide-list.plan`）とタスク画面のカード（`task.plan`）では、止まっている項目に印を付け、飛ばした項目は「飛ばした」と分けて出す。
- 通知とダッシュボードの「対応待ち」に入れるかは、下の「決めていないこと」を参照。

**判定の扱い**：これは AI が書いた印を表示するだけで、セッションの状態（作業中・承認待ち・入力待ち）は変えない。CLAUDE.md の「PTY 出力の正規表現だけで承認待ちを確定しない」と同じ考え方で、**計画の印からセッションの状態を決めない**。

### C3. 計画に「決めたこと」の節を足す

**何をするか**：計画に `## Decisions` の節を足し、作業中に決めたこと（どの案を採ったか、なぜか）を AI に1行ずつ書かせる。yoke は読んで表示する。

**入れる理由**：新しいセッションへの引き継ぎ（DEC-20261205-continue-in-new-session）や、Claude Code と Codex の切り替え（DEC-20261212-handoff-between-clis）のとき、決めたことは会話と一緒に消えやすい。ADR を書くときの材料にもなる。

- 良い点：仕組みが小さく（指示と読み取りだけ）、引き継ぎの質が上がる。
- 悪い点
  - 計画のファイルが長くなる。
  - AI が書き漏らすことがある。

**雛形**（`skeleton_with`）：Done の後ろ（`## Done when` の前）に `## Decisions` を置き、記入例のコメントを入れる。例：`<!-- 決めたこと。1行に1件（- 決めたこと — 理由） -->`。見出しは他の節と同じく英語で固定する。**すでにある計画には足さない**（DEC-20261212-live-work-plan と同じく、人と AI が書いたものを上書きしない）。

**起動時の指示**：「方針を決めたら（案を選んだ・やらないと決めた・前提を置いた）、`## Decisions` に1行で足す。節がなければ作る」を足す。

**読み取り**：`parse` で `decisions` の節を読み、`Plan.decisions` に入れる。`run_guidance.plan.decisions[]` に足す。

**画面**：タスク画面の計画カードと、ペインの計画の一覧に「決めたこと（n）」を出す。ペインの見出しの1行には出さない（狭いため）。

## 5. スキーマ v22 のまとめ

`crates/yoke-core/src/persistence/migrations/022_playbook_keywords.sql`（名前は担当者が決めてよい）：

```sql
-- yoke schema v22. プレイブックのキーワード（頼むことからの提案。DEC-20261218-reasoning-effort）。
ALTER TABLE playbooks ADD COLUMN keywords_json TEXT NOT NULL DEFAULT '[]';
-- どのひな形から作ったか（任意。表示と、将来のひな形の更新の案内に使う）
ALTER TABLE playbooks ADD COLUMN preset_id TEXT;
```

- `stopAfter` は `steps_json` と `tasks.playbook_json` の中の値で、列は足さない。
- v21 までのアプリは v22 のデータを開けない。上げる前の DB は自動でバックアップされる（DEC-20261216-playbooks と同じ）。
- [docs/04-data-and-events.md](04-data-and-events.md) の ER 図・本文と、`docs/diagrams/er-library.mmd`（と生成される svg）を更新する。

## 6. 変更するファイル

| 区分 | ファイル | 内容 |
| --- | --- | --- |
| Rust（純粋） | `domain/playbook.rs` | `keywords` の検証、`stop_after`、`step_line`・`plan_seed` の文 |
| Rust（純粋・新規） | `domain/playbook_presets.rs` | 6つのひな形（`tr!`） |
| Rust（純粋） | `domain/work_plan.rs` | `[?]`・`[S]`・`## Decisions` の読み取り、雛形の Decisions の節、`instructions` の追記 |
| Rust（副作用） | `app/playbooks.rs`、`persistence/migrations/022_*.sql`、`persistence/db.rs` | 列の読み書き、`playbook_presets` |
| Rust（副作用） | `app/context.rs` | `run_guidance.plan` に `paused`・`skipped`・`decisions` |
| Tauri | `src-tauri/src/lib.rs` | `playbook_presets` の登録 |
| yoke-cli | `crates/yoke-cli/src/main.rs`、`assets/yoke-cli-skill*/SKILL.md` | `playbook get` にキーワードと「止まる」を出す（作成・変更は今までどおり画面だけ） |
| Web | `library/playbooks/Playbooks.tsx`・`model.ts`（＋test） | ひな形から作る、キーワード、止まる、`suggestPlaybooks` |
| Web | `projects/NewWork.tsx` | 候補の行 |
| Web | `sessions/activity/RunGuidance.tsx`・`guidance.ts`（＋test） | 止まっている・飛ばした・決めたこと |
| Web | `tasks/TaskDetail.tsx` | `task.playbook.steps` の止まる印 |

## 7. 文書の更新（同じ変更で）

CLAUDE.md の決まりどおり、要件・受け入れ条件・契約・画面仕様も一緒に直す。手順は `yoke-dec` スキルにある。

- `docs/adr/DEC-YYYYMMDD-短い名前.md`（`amends: [DEC-20261212-live-work-plan, DEC-20261216-playbooks]`、`related: [DEC-20261205-continue-in-new-session, DEC-20261212-handoff-between-clis]`）。ADR には、この文書の B3・C4・C5 を見送った理由と、「入れないもの」も書く。
- [docs/01-functional-requirements.md](01-functional-requirements.md)・[docs/11-acceptance-and-testing.md](11-acceptance-and-testing.md)：プレイブックと計画の要件・受け入れ条件。
- [docs/14-ipc-contract.md](14-ipc-contract.md)（`playbook_presets`、`playbook_*` の `keywords`・`stopAfter`・`presetId`、`run_guidance.plan`）と、`docs/generated/tauri-commands.md`（生成）。
- [docs/04-data-and-events.md](04-data-and-events.md)（スキーマ v22）。
- コンポーネント設計書：[09-library](components/09-library.md)（`lib.p.*`）、[14-dialogs](components/14-dialogs.md)（`dlg.new-work.playbook-suggest`）、[06-session](components/06-session.md)（`pane.guide.plan`・`pane.guide-list.plan`）、[04-task](components/04-task.md)（`task.plan`・`task.playbook`）。`node tools/checks/check-components.mjs --changed` で見直す対象を出す。
- [docs/20-glossary.md](20-glossary.md)（「終えたら止まる」「止まっている」「ひな形」）、[docs/22-usage.md](22-usage.md)・[英語版](22-usage.en.md)。
- この文書の「状態」を「実装済み（DEC の ID）」にする。

## 8. 検証

- 自動
  - `npm run check`
  - `npm run lint:rust`
- Rust（unit）
  - ひな形がすべて `validate` を通る（日英とも）。
  - キーワードの検証（数・長さ・重複・秘密）。
  - `stopAfter` の既定値（古い JSON を false で読む）。
  - `step_line` の文。
  - `parse` の `[?]`・`[S]`・`Decisions`（印のない古い計画で結果が変わらないこと）。
  - 雛形に Decisions の節がある。
  - `instructions` に止まる・飛ばす・決めたことの指示がある。
- Rust（fixture の結合テスト）：`playbook_create` で `keywords`・`stopAfter`・`presetId` を保存して読む。作業フォルダの起動で、計画の雛形に「（終えたら止まる）」と `## Decisions` が入る。`run_guidance.plan` に `paused`・`skipped`・`decisions` が出る。既存の計画は上書きしない。
- Web（vitest）：`suggestPlaybooks`（`bug` が `debug` に当たらない、日本語の部分一致、件数順で3件まで、アーカイブ除外）。`planLine` で止まっているときの表示。
- 画面：`yoke-gui-check` スキルの手順（`.dev-data/` の開発起動と fixture の CLI）で次を確かめ、画面写真を残す。
  1. ひな形から作る → 保存
  2. 新しい作業で候補が出る → 選ぶ
  3. 作業フォルダで起動 → 計画の雛形
  4. 計画に手で `[?]`・`[S]`・Decisions を書く → ペインの見出し・一覧・タスク画面に出る
- 実機の CLI：Claude Code と Codex で、止まる段で実際に止まって `[?]` を書くかを試す。結果（従った・従わなかった）を、そのまま ADR に書く。**fixture で確かめただけなら、実機で確かめたとは書かない。**

## 9. 受け入れ条件（チェックリスト）

- [ ] ライブラリで「ひな形から作る」を選ぶと、6つのひな形が日英どちらの言語でも出て、保存するとふつうのプレイブックになる。
- [ ] ひな形は、保存するまで DB に入らない。保存したものを直しても、ひな形は変わらない。
- [ ] プレイブックのキーワードを編集・保存でき、yoke-cli の `playbook get` にも出る。
- [ ] 「新しい作業」で頼むことにキーワードが入っていると、最大3件の候補が出る。自動では選ばれない。「×」で消せる。
- [ ] 段に「終えたら止まる」を付けられ、作業フォルダでの最初の起動で、計画の Next の行に印の文が入る。
- [ ] 計画の `[?]` の項目がペインの見出しに最優先で出て、`[S]` の項目は「飛ばした」として分けて出る。
- [ ] 計画の雛形に `## Decisions` があり、書いた行がタスク画面とペインの一覧に出る。
- [ ] 印のない既存の計画と、v21 で作ったプレイブックが、これまでどおり読めて動く。
- [ ] 計画の印から、セッションの状態（承認待ち・入力待ち）を変えていない。

## 10. 決めていないこと（担当者が決めてよいもの／ユーザーに聞くもの）

| 項目 | 案 | 誰が決めるか |
| --- | --- | --- |
| 「止まっている」をダッシュボードの「対応待ち」と通知に入れるか | 入れない（AI が書く印なので、対応待ちの件数の意味が変わる）。ペインとタスク画面だけに出す | **ユーザーに聞く** |
| 言葉（「終えたら止まる」「止まっている」） | 上の案。用語集と合わせて決める | 担当者（ADR に書く） |
| ひな形の段・キーワードの文 | 上の表。直してよい | 担当者 |
| `preset_id` を持つか | 持つ（将来「ひな形が新しくなりました」の案内に使える）。不要なら列ごと外してよい | 担当者 |
| `instructions` の追記を、止まる段がないときにも渡すか | 渡す（人が手で印を書く場合に効かせるため）。文が長くなるのが気になるなら、計画に止まる段があるときだけにしてよい | 担当者 |
| 自動化の「タスクを作って起動」（DEC-20261208-scheduled-tasks-and-pr-checks）でプレイブックを選べるようにするか | 今回は入れない（DEC-20261216-playbooks の積み残しのまま） | — |

## 11. 参考

- [awslabs/aidlc-workflows](https://github.com/awslabs/aidlc-workflows)：型の定義は `core/scopes/aidlc-*.md`、段の定義は `core/aidlc-common/stages/`、印の意味は `docs/guide/10-state-and-audit.md`、承認ゲートは `docs/guide/07-interaction-modes.md`。
- [AWS DevOps Blog: AI-Driven Development Life Cycle](https://aws.amazon.com/blogs/devops/ai-driven-development-life-cycle/)
- yoke の関連する判断：[DEC-20261212-live-work-plan](adr/DEC-20261212-live-work-plan.md)（作業の計画）、[DEC-20261216-playbooks](adr/DEC-20261216-playbooks.md)（プレイブック）、[DEC-20261205-continue-in-new-session](adr/DEC-20261205-continue-in-new-session.md)（新しいセッションで続ける）、[DEC-20261212-handoff-between-clis](adr/DEC-20261212-handoff-between-clis.md)（CLI の切り替え）、[DEC-20261129-memory-proposals](adr/DEC-20261129-memory-proposals.md)（メモリ）、[DEC-20261213-consistent-terms](adr/DEC-20261213-consistent-terms.md)（状態の言葉）。
