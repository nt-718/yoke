// どこからでも yoke を呼ぶキーを押したとき（DEC-20261201-global-hotkey）。前面に出すのは本体が済ませている。ここでは行き先だけを決める。
import { create } from "zustand";
import { call, errorMessage } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import { hotkeyAction } from "../../shared/hotkey";
import { turns, type ActiveWork, type Turn } from "../executions/active";
import { focusedTurn, openTurn } from "./actions";

/** 設定でキーを登録している最中。今のキーを押しても、隠したり移ったりしない */
export const useHotkeyCapture = create<{ capturing: boolean }>(() => ({ capturing: false }));

export async function onHotkey(front: boolean) {
  if (useHotkeyCapture.getState().capturing) return;
  const ui = useUi.getState();
  const hide = () => call("app_hide").catch((e) => ui.toast("error", errorMessage(e)));
  // ダイアログを開いている間は、その下の画面を動かさない
  if (document.querySelector('.modal, [role="dialog"]')) {
    if (front) await hide();
    return;
  }
  try {
    const [list, work] = await Promise.all([call<any[]>("attention_list", { includeClosed: false }), call<ActiveWork[]>("executions_active")]);
    const key = (t: Turn) => `${t.kind}:${t.id}`;
    const waiting = new Map(turns(work, list.filter((a) => a.kind === "approval" || a.kind === "input"), []).map((t) => [key(t), t]));
    const cur = focusedTurn();
    const act = hotkeyAction([...waiting.keys()], cur && key(cur), front);
    if (act === "hide") await hide();
    else if (act !== "stay") openTurn(waiting.get(act.go)!);
  } catch (e) {
    ui.toast("error", errorMessage(e));
  }
}
