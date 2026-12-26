// セッションの表示（チャット／端末）の切替（DEC-20261126-chat-view）。runごとにこの端末へ保存する。
import { create } from "zustand";

export type RunView = "chat" | "term";

const KEY = "yoke.ui.runView";
const MAX = 200;

function load(): Record<string, RunView> {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return v && typeof v === "object" ? v : {};
  } catch {
    return {};
  }
}

interface RunViewState {
  views: Record<string, RunView>;
  setView: (runId: string, v: RunView) => void;
}

export const useRunViews = create<RunViewState>((set, get) => ({
  views: load(),
  setView: (runId, v) => {
    const entries = Object.entries({ ...get().views, [runId]: v }).slice(-MAX);
    const views = Object.fromEntries(entries) as Record<string, RunView>;
    try {
      localStorage.setItem(KEY, JSON.stringify(views));
    } catch {
      /* 保存できなくても切り替える */
    }
    set({ views });
  },
}));

/** 会話ログを読めるCLI（Claude Code・Codex）は既定でチャット表示 */
export function defaultView(adapter: string): RunView {
  return adapter === "claude_code" || adapter === "codex" ? "chat" : "term";
}

export function viewOf(views: Record<string, RunView>, runId: string, adapter: string): RunView {
  return views[runId] ?? defaultView(adapter);
}

export function toggleRunView(runId: string, adapter: string) {
  const s = useRunViews.getState();
  s.setView(runId, viewOf(s.views, runId, adapter) === "chat" ? "term" : "chat");
}
