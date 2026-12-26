// 任せた作業の「進み具合」を、会話のペインに重ねて出す（DEC-20261226-work-sheet）。どのペインに何を出しているかだけを持つ（保存しない）。
import { createContext } from "react";
import { create } from "zustand";
import { call } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import * as L from "../workspace/layout";
import { useWorkspace } from "../workspace/store";
import type { ActiveWork } from "./active";

export interface WorkSheetState {
  taskId: string;
  /** 見せる回。null なら、そのタスクの新しい回 */
  execId: string | null;
  /** 中で見ている会話の run。null なら進み具合 */
  talk: string | null;
}

/** ペインに出ている会話の run → 重ねているもの（同じ run は1か所にしか出ないので、ペインを動かしても付いていく） */
export const useWorkSheets = create<{ open: Record<string, WorkSheetState> }>(() => ({ open: {} }));

const put = (f: (open: Record<string, WorkSheetState>) => Record<string, WorkSheetState>) => useWorkSheets.setState((s) => ({ open: f(s.open) }));

export function showSheet(runId: string, at: { taskId: string; execId: string | null }) {
  put((open) => ({ ...open, [runId]: { ...at, talk: null } }));
}

export function closeSheet(runId: string) {
  put(({ [runId]: _, ...rest }) => rest);
}

/** 重ねた中で会話を見る（null で進み具合へ戻る） */
export function talkIn(runId: string, talk: string | null) {
  put((open) => (open[runId] ? { ...open, [runId]: { ...open[runId], talk } } : open));
}

// ペインを閉じたら、重ねていたものも忘れる（次に開いた会話へ、いきなり重ねない）
useWorkspace.subscribe((s, prev) => {
  if (s.ws === prev.ws) return;
  const runs = L.allRunIds(s.ws);
  if (Object.keys(useWorkSheets.getState().open).some((id) => !runs.includes(id))) put((open) => Object.fromEntries(Object.entries(open).filter(([id]) => runs.includes(id))));
});

/** 会話の中の「決めていただくこと」の帯から、それを出している画面へ戻る。重ねて見ている会話だけが持つ */
export const SheetBack = createContext<(() => void) | null>(null);

/**
 * 任せた作業を見る・決める所を開く：まとめ役の会話のペインへ移り、その上に進み具合を重ねる。
 * まとめ役の会話がまだないか、別のウィンドウにあるときは、タスクの画面で出す。
 * continues：起動し直したまとめ役の、前の run（出ていれば、そのペインで続ける）
 */
export function openWork(w: { taskId: string; id?: string | null; parentRunId?: string | null }, continues?: string[]) {
  const { navigate } = useUi.getState();
  const runId = w.parentRunId;
  if (!runId || L.windowOfRun(useWorkspace.getState().ws, runId)) return navigate({ screen: "task", id: w.taskId });
  navigate({ screen: "session", id: runId }, undefined, continues);
  showSheet(runId, { taskId: w.taskId, execId: w.id ?? null });
}

/** 通知から（タスクだけが分かっている） */
export async function openWorkOfTask(taskId: string) {
  // 読めないとき・もう終わっているときは、タスクの画面が今の状態か理由を出す
  const list = await call<ActiveWork[]>("executions_active").catch(() => []);
  openWork(list.find((w) => w.taskId === taskId) ?? { taskId });
}
