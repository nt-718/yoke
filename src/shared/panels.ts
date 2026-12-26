// ウィンドウが狭いときの右パネルとアシスタント（DEC-20261206-narrow-window-panels）。
// 両方を開くとエージェントの画面が狭くなる（1440px のウィンドウで約440px）ので、幅が足りないときは
// 後から開いた方だけを出し、先に開いていた方は閉じずに一時的に隠す。後の方を閉じれば、また出る。
import { create } from "zustand";

/** エージェントの画面に残したい幅（px）。13px の文字で 76 桁ほど */
export const MIN_CENTER = 600;
/** サイドメニューを隠しているときの細い列（styles.css の --rail-w） */
export const RAIL_W = 45;

export type Panel = "assistant" | "side";

export interface PanelLayout {
  /** ウィンドウの幅 */
  width: number;
  /** サイドメニューの幅 */
  navW: number;
  assistant: { open: boolean; width: number };
  /** 右パネル（開いていて、フォーカス中のペインに右パネルがある） */
  side: { open: boolean; width: number };
  /** 後から開いた方（分からなければ null） */
  last: Panel | null;
  min?: number;
}

/** 幅が足りないときに隠す方。足りていれば、または片方しか開いていなければ null */
export function suspendedPanel(p: PanelLayout): Panel | null {
  if (!p.assistant.open || !p.side.open) return null;
  if (p.width - p.navW - p.assistant.width - p.side.width >= (p.min ?? MIN_CENTER)) return null;
  // 起動したときから両方開いていた（どちらが後か分からない）なら、右パネルを隠す
  return p.last === "side" ? "assistant" : "side";
}

interface PanelState {
  last: Panel | null;
  sideVisible: boolean;
  sideW: number;
  winW: number;
  opened: (p: Panel) => void;
  setSide: (visible: boolean, width: number) => void;
}

export const usePanels = create<PanelState>((set) => ({
  last: null,
  sideVisible: false,
  sideW: 360,
  winW: typeof window === "undefined" ? 1440 : window.innerWidth,
  opened: (p) => set({ last: p }),
  setSide: (visible, width) => set((s) => (s.sideVisible === visible && s.sideW === width ? s : { sideVisible: visible, sideW: width })),
}));

if (typeof window !== "undefined") {
  window.addEventListener("resize", () => usePanels.setState({ winW: window.innerWidth }));
}
