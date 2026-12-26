---
status: accepted
date: 2026-12-12
amends: [DEC-20261212-component-design-docs]
amended-by: [DEC-20261213-oss-release-docs]
---

# DEC-20261212-keep-component-docs-current：コンポーネント設計書を画面の変更と一緒に保つ（手順と check:components）

## Context and Problem Statement

ユーザーの依頼（2026-12-12）：「今回作った資料が正しく更新されるようにして下さい」。対象は DEC-20261212-component-design-docs のコンポーネント設計書（`docs/components/`）。

設計書は ID をコードに入れない方式（DEC-20261212-component-design-docs、ユーザーの判断）なので、コードとのつながりは「コード」の欄（パス・関数名）と呼び名（画面の文字）だけ。画面を変えても設計書を直し忘れると、気づく手段がなかった。CI はなく、検査は `npm run check` に集まっている。

## Considered Options

- 手順に足し、`check:components` で文言とつながりを検査する（採用）
- Claude Code のフックで、ソースを編集するたびに設計書の見直しを促す
- ID をコードに入れて機械的に照合する

## Decision Outcome

採用：「画面を変えたら設計書も直す手順を足し、`check:components` で文言とつながりを検査する」。理由：画面を変えても設計書を直し忘れると、気づく手段がなかったため。

**検査**：`tools/checks/check-components.mjs` を足し、`npm run check:components` として `npm run check` に入れる。ずれがあれば終了コード 1 で失敗する。見るものは次の5つ。

- 画面のファイル（`src/**/*.tsx`。`main.tsx` を除く）が、どれかの設計書に載っている。新しい部品のファイルの書き漏れを見つける。
- 設計書に書いたパスと「ファイル › 関数」が実在する。関数は宣言（function・const・type・Rust の fn など）で探す。
- IPC などの名前（snake_case の字句）が、TypeScript か Rust の文字列・fn として残っている。末尾の `_*` は前方一致。
- 要素の表の呼び名（「…」）が、画面のコードの文字として残っている。n・m を含むもの（件数の差し込み）は調べない。末尾の「…」は省略の印として、前の部分で探す。
- 要素の ID が重複せず、ページの頭文字で始まる。ほかの所から参照した ID（`pane.side.changes.*` など）が実在する。

**見直す設計書を出す**：`node tools/checks/check-components.mjs --changed [<基準>]` は、基準（既定 HEAD）から変えたソースのファイルと、それに触れている設計書のファイルを出す。失敗にはしない（内部の変更なら直さなくてよいため）。触れている設計書がないファイルは、最後にまとめて出す。

**手順**：CLAUDE.md の実装原則と、yoke-dec の手順（§3 一覧と状態の更新・§4 検査）に、「画面を変えたら設計書の当たるページも同じ変更で直す」を足した。`docs/components/INDEX.md` §6 に、直し方の4つの手順と検査の中身を書いた。

**検査が見ないもの**：「操作 → 結果」「出る条件」「状態」が今の動きと合っているか。ここは手順で人が直す。検査は文言とつながり（ファイル・関数・名前・ID）だけを見る。

**ついでに直した設計書の誤り**（検査を初めて動かして見つけたもの）：`fileLink.tsx` が載っていなかった（06 の `pane.chat.file-choose` に足した）。`focusDirection` の場所が `App.tsx` になっていた（`workspace/layout.ts`）。`CommentChips` のファイルが `comments/Comments.tsx` でなかった。呼び名の「シェル（zsh）」「推定 $…」を、画面の文字に合う書き方にした。

### Consequences

- 悪い点：検査は「操作 → 結果」「出る条件」「状態」が今の動きと合っているかを見ない。ここは手順で人が直す。

### Confirmation

- `node tools/checks/check-components.mjs`：今の設計書で 0件（ID 808・ファイル 16）。
- わざとずれを入れて失敗することを確かめた（6種類すべてを検出。終了コード 1）。入れたずれは、新しい画面ファイル・ID の重複・呼び名の変更・関数名の変更・ない ID の参照・IPC 名の変更。確かめたあと元に戻した。
- `--changed 0ee32f8`：DEC-20261210-show-subagents-and-background・DEC-20261210-context-size-breakdown・DEC-20261210-keep-links-on-agent-import・DEC-20261210-dashboard-visual-hierarchy の変更から、見直す設計書（App.tsx → 01・02・05・13 など）が出ることを確かめた。
- `npm run check:i18n` を通した。アプリのコードは変えていないので、typecheck・vitest・Rust のテストは回していない。
- `python3 tools/checks/validate_package.py` は、もとから（b1ee258 以来）落ちていた。原因の1つ目は、コードの書式（`…`）の中の書式の例をリンクとして調べていたこと（yoke-dec の手順書の一覧の例）。これは直した（コードのブロックと `…` の中は調べない）。2つ目は `docs/reports/session-logs/` のリンク切れ（ほかのマシンから書き出したログ）。ユーザーの判断（2026-12-12）で、このフォルダをリンク検査から外した（文書ではなく記録のため）。これで `npm run check` 全体が通る（typecheck・check:i18n・check:components 0件・vitest 416件・Rust 377件（1件 ignored）・validate_package）。

## Pros and Cons of the Options

### Claude Code のフックで、ソースを編集するたびに設計書の見直しを促す

- 悪い点：編集のたびに出てうるさい。手順と `npm run check` で足りる。

### ID をコードに入れて機械的に照合する

- 悪い点：DEC-20261212-component-design-docs でユーザーが不要とした。

## More Information

- 変更する判断：DEC-20261212-component-design-docs の「未確認・制約」（yoke-dec の手順への組み込みが未決だった点）

### Unverified Points and Constraints

- 呼び名の照合は文字の一致なので、同じ文字が別の画面に残っていれば、文言の変更を見逃す。
- 「操作 → 結果」「出る条件」「状態」のずれは検査で見つからない。手順に頼る。
- 検査そのもののテスト（vitest）はない（vitest の対象は `src/**/*.test.ts` だけ）。上の手で入れたずれで確かめた。
