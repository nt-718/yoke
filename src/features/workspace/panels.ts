// 右パネルとアシスタントのどちらを一時的に隠すか（DEC-20261206-narrow-window-panels）。判定は shared/panels.ts の純粋関数。
import { RAIL_W, suspendedPanel, usePanels, type Panel } from "../../shared/panels";
import { useUi } from "../../app/navigation/store";
import { useAssistant } from "../assistant/store";

function layout(a: { open: boolean; width: number }, nav: { sidebarOpen: boolean; sidebarWidth: number }, p: ReturnType<typeof usePanels.getState>) {
  return suspendedPanel({
    width: p.winW,
    navW: nav.sidebarOpen ? nav.sidebarWidth : RAIL_W,
    assistant: { open: a.open, width: a.width },
    side: { open: p.sideVisible, width: p.sideW },
    last: p.last,
  });
}

/** 今隠している方（画面の描画用） */
export function useSuspendedPanel(): Panel | null {
  const open = useAssistant((s) => s.open);
  const width = useAssistant((s) => s.width);
  const sidebarOpen = useUi((s) => s.sidebarOpen);
  const sidebarWidth = useUi((s) => s.sidebarWidth);
  const p = usePanels();
  return layout({ open, width }, { sidebarOpen, sidebarWidth }, p);
}

export function getSuspendedPanel(): Panel | null {
  return layout(useAssistant.getState(), useUi.getState(), usePanels.getState());
}

/** アシスタントの表示切替（⇧⌘I・ステータスライン）。隠れているときは閉じずに前へ出す */
export function toggleAssistant(): void {
  if (useAssistant.getState().open && getSuspendedPanel() === "assistant") {
    usePanels.getState().opened("assistant");
    useAssistant.setState({ wantFocus: true });
    setTimeout(() => useAssistant.setState({ wantFocus: false }), 1500);
    return;
  }
  useAssistant.getState().toggle();
}
