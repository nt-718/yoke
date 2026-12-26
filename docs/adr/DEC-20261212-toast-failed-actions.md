---
status: accepted
date: 2026-12-12
---

# DEC-20261212-toast-failed-actions：利用者が押した操作の失敗は、共通の関数でトーストに出す

## Context and Problem Statement

公開前の Issue #9（設計書の点検メモ：06-session 3・07-viewers 1・03-projects 2・04-task 1・08-usage 1・09-library 2・00-shared 2）。IPC の失敗を `.catch(() => {})` で捨てる・catch がない・`e.message` をそのまま出す操作があった。そのため、失敗してもトーストが出ないか、文が空や「undefined」になるおそれがあった。各画面が `toast("error", errorMessage(e))` を自分で書くので、書き忘れが起きていた。

## Considered Options

- 共通の関数（`toastError`・`notifyOnFail`）で、利用者が押した操作の失敗をトーストに出す（採用）
- `call` 自体が失敗をトーストに出す
- 検査のスクリプトで `.catch(() => {})` を禁止する

## Decision Outcome

採用：「共通の関数（`toastError`・`notifyOnFail`）で、利用者が押した操作の失敗をトーストに出す」。理由：失敗を捨てる・`e.message` をそのまま出す操作があり、各画面がトーストを自分で書くので書き忘れが起きていたため。

**共通の書き方**（`src/shared/notify.ts`。設計書 00-shared の `ui.notify`）：
- `toastError(e)`：`errorMessage(e)` の文でエラーのトーストを出す。`.catch(toastError)`・`catch (e) { toastError(e); }` で使う。
- `notifyOnFail(promise)`：失敗はトーストに出し、例外を投げずに undefined を返す。押したときの処理に `onClick={() => notifyOnFail(call(...))}` と渡す。
- `errorMessage(e)`（`ipc.ts`）：message がない・空・文字列でない値でも「不明なエラーが起きました」にし、空や「undefined」にしない。`{ message }` の形のただのオブジェクトも読む。

**直した操作**：セッションの承認待ち・エラーの帯の「消す」（`attention_dismiss`）、シェルの「中断」（`session_stop`）、課題の「ブラウザ」と成果物リンク（`open_external`）、利用枠の「取得」（`e.message` → `toastError`）、パックの「作成」（`context_pack`）。

**決まり**：利用者が押した操作の IPC は、失敗を捨てずにこの関数を通して知らせる（リポジトリの CLAUDE.md の実装原則に足した）。押していない裏の処理（外観の反映・下書きの数の通知・スキルの読み直しなど）は、これまでどおり知らせずに捨ててよい。

### Confirmation

- Web（unit）：`notify.test.ts`：`errorMessage` が message のない値でも空・undefined にならないこと、`toastError` がエラーのトーストを出すこと、`notifyOnFail` が失敗をトーストに出して undefined を返し、成功ならトーストを出さないこと。

## Pros and Cons of the Options

### `call` 自体が失敗をトーストに出す

- 悪い点：裏の処理や、失敗を画面の中に出す所（`ErrorBox`）でも出てしまい、二重に知らせることになる。

### 検査のスクリプトで `.catch(() => {})` を禁止する

- 悪い点：裏の処理で正当に使っている所がある。

## More Information

### Unverified Points and Constraints

- GUI で実際に失敗させての確認はしていない。
- 同じ形の書き忘れ（設定・開始ダイアログ・Markdown のリンクの `open_external`、クリップボードへのコピー）は、点検メモに挙がっていないので今回は直していない（別の issue にした）。
