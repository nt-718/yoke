// タスクの目的（依頼文）の受け渡し。起動時に送る場合はCLIの引数で渡す（DEC-20261126-request-as-first-message、Rust側）。
// 起動後は端末へ自動入力せず、ユーザーの操作で端末へ貼り付ける・コピーする。
import { call, errorMessage } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import * as reg from "../terminal/registry";
import { tr } from "../../shared/i18n";

/** タスクの目的を端末へ貼り付ける（本文はyoke側がDBから読む）。Enterは送らないので、確認してから送信できる。 */
export async function pasteObjective(runId: string) {
  const toast = useUi.getState().toast;
  try {
    await call("session_paste_objective", { runId });
    reg.focus(runId);
    toast("success", tr("端末へ入力しました（Enterで送信）", "Typed into the terminal (press Enter to send)"));
  } catch (e) {
    toast("error", errorMessage(e));
  }
}

export function copyText(text: string, what = tr("頼むこと", "Request")) {
  const toast = useUi.getState().toast;
  navigator.clipboard.writeText(text).then(
    () => toast("success", tr(`${what}をコピーしました`, `Copied: ${what}`)),
    () => toast("error", tr("クリップボードへコピーできませんでした", "Couldn't copy to the clipboard")),
  );
}
