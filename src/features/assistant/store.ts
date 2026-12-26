// アシスタントのパネル（DEC-20261128-assistant-and-proposals）の開閉と幅。この端末のブラウザ保存に置く（表示の好みなので共有しない）。
import { create } from "zustand";
import { usePanels } from "../../shared/panels";

export const ASSISTANT_DEFAULT = 400;
export const ASSISTANT_MIN = 300;
export const ASSISTANT_MAX = 720;
const OPEN_KEY = "yoke.ui.assistantOpen";
const WIDTH_KEY = "yoke.ui.assistantWidth";
const CTX_KEY = "yoke.ui.assistantContext";

export function clampAssistantWidth(n: number): number {
  if (!Number.isFinite(n)) return ASSISTANT_DEFAULT;
  return Math.round(Math.min(ASSISTANT_MAX, Math.max(ASSISTANT_MIN, n)));
}

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function write(key: string, v: string) {
  try {
    localStorage.setItem(key, v);
  } catch {
    /* 保存できなくても表示は変える */
  }
}

interface AssistantUi {
  open: boolean;
  width: number;
  /** 送信時に画面の文脈を添える */
  withContext: boolean;
  /** 入力欄へ入れる依頼（DEC-20261129-ai-entry-and-library）。送信は人が行う。メモリだけに置く */
  pendingText: string | null;
  /** アシスタントを開いて、依頼を入力欄へ入れる（空なら開くだけ） */
  ask: (text: string) => void;
  clearPending: () => void;
  /** 起動前の入力欄の書きかけ（DEC-20261129-prepare-diff-review）。メモリだけに置く */
  startDraft: string;
  setStartDraft: (v: string) => void;
  /** 起動と一緒に渡した依頼。会話が始まるまで手元に残す（始まらずに終了したら入力欄へ戻す） */
  startSent: { runId: string; text: string } | null;
  setStartSent: (v: { runId: string; text: string } | null) => void;
  /** 開く操作をしたので、入力欄が出たら移る（1回で消える） */
  wantFocus: boolean;
  focused: () => void;
  setOpen: (v: boolean) => void;
  toggle: () => void;
  setWidth: (w: number) => void;
  setWithContext: (v: boolean) => void;
}

export const useAssistant = create<AssistantUi>((set, get) => ({
  open: read(OPEN_KEY) === "1",
  width: read(WIDTH_KEY) === null ? ASSISTANT_DEFAULT : clampAssistantWidth(Number(read(WIDTH_KEY))),
  withContext: read(CTX_KEY) !== "0",
  pendingText: null,
  ask: (text) => {
    get().setOpen(true);
    if (text.trim() !== "") set({ pendingText: text });
  },
  clearPending: () => set({ pendingText: null }),
  startDraft: "",
  setStartDraft: (v) => set({ startDraft: v }),
  startSent: null,
  setStartSent: (v) => set({ startSent: v }),
  wantFocus: false,
  focused: () => set({ wantFocus: false }),
  setOpen: (v) => {
    write(OPEN_KEY, v ? "1" : "0");
    // 幅が足りないときは後から開いた方を出す（DEC-20261206-narrow-window-panels）
    if (v && !get().open) usePanels.getState().opened("assistant");
    set({ open: v });
  },
  toggle: () => {
    const open = !get().open;
    get().setOpen(open);
    set({ wantFocus: open });
    // 入力欄がすぐ出ないとき（会話の前など）、後から受け先を奪わない
    if (open) setTimeout(() => set({ wantFocus: false }), 1500);
  },
  setWidth: (w) => {
    const v = clampAssistantWidth(w);
    write(WIDTH_KEY, String(v));
    set({ width: v });
  },
  setWithContext: (v) => {
    write(CTX_KEY, v ? "1" : "0");
    set({ withContext: v });
  },
}));
