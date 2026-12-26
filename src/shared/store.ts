// 画面ルーティングとクライアント表示状態（サーバーの状態はIPCで取得する）。
import { create } from "zustand";
import { recordRecent } from "./recent";
import { openRunInWorkspace, paneNavTarget, sessionNavTarget, useWorkspace, wsApply } from "../features/workspace/store";
import * as L from "../features/workspace/layout";
import { clampSidebarWidth, readSidebarWidth, writeSidebarWidth } from "./sidebar";
import { readLastRoute, writeLastRoute } from "./lastScreen";

export type Screen =
  | "dashboard"
  | "workspace"
  | "projects"
  | "project"
  | "task"
  | "session"
  | "usage"
  | "knowledge"
  | "skills"
  | "tools"
  | "playbooks"
  | "profiles"
  | "automations"
  | "settings";

export interface Route {
  /** "session" はワークスペースで開く指示（ルートとしては "workspace" に置き換わる） */
  screen: Screen;
  id?: string;
}

/** 設定画面などへ寄り道した後に戻る先（「元の作業へ戻る」）。 */
export interface ReturnTo {
  route: Route;
  label: string;
  /** 戻ったときに起動ダイアログを開き直すタスク */
  relaunchTaskId?: string;
  /** 寄り道の目的のCLI（設定できたら戻る案内を強調する） */
  adapter?: string;
}

export interface Toast {
  id: number;
  kind: "info" | "error" | "success";
  text: string;
}

export type PaletteMode = "goto" | "command";

/** 「新しい作業」に入れておく値（アシスタントの変更案を画面で編集するとき。DEC-20261128-assistant-and-proposals） */
export interface NewWorkInitial {
  repos: string[];
  title: string;
  objective: string;
  branch: string;
  base: string;
  issues: string[];
  /** 画面の操作（DEC-20261129-assistant-screen-control）で入力した側の名前。人が開いたときはなし */
  by?: string;
}

/** 起動ダイアログに入れておく値（画面の操作。DEC-20261129-assistant-screen-control） */
export interface LaunchInitial {
  profileId: string | null;
  /** 起動ダイアログの作業場所の値（project／repo:名前／unit:ID／worktreeのID） */
  workspace: string | null;
  by: string;
}

const SIDEBAR_KEY = "yoke.ui.sidebarOpen";
const VIM_KEYS_KEY = "yoke.ui.vimKeys";
function readFlag(key: string, fallback: boolean): boolean {
  try {
    const v = localStorage.getItem(key);
    return v === null ? fallback : v === "1";
  } catch {
    return fallback;
  }
}
function writeFlag(key: string, v: boolean) {
  try {
    localStorage.setItem(key, v ? "1" : "0");
  } catch {
    /* 保存できなくても表示は切り替える */
  }
}

interface UiState {
  route: Route;
  history: Route[];
  /** 戻ったあとに進める先（⌘]） */
  future: Route[];
  mode: "real" | "demo";
  selectedProjectId: string | null;
  paletteOpen: boolean;
  /** クイックオープン（goto）かコマンドパレット（command）か */
  paletteMode: PaletteMode;
  helpOpen: boolean;
  /** エクスプローラー（左のサイドバー）。⌘Bで切り替え、この端末に保存する */
  sidebarOpen: boolean;
  /** サイドメニューの幅（px）。右端のドラッグで変え、この端末に保存する */
  sidebarWidth: number;
  setSidebarWidth: (w: number) => void;
  /** 1文字のショートカット（vim風の j/k・g系・/・:・?）。キー操作の支援技術と衝突する場合は設定で切れる */
  vimKeys: boolean;
  toasts: Toast[];
  fontScale: number;
  /** タイトルバー（題名と閉じる等のボタン）を隠しているか（DEC-20261128-hide-window-buttons。設定 windowTitleBarHidden）。隠しているときは上端の領域でウィンドウを動かす */
  titleBarHidden: boolean;
  setTitleBarHidden: (v: boolean) => void;
  returnTo: ReturnTo | null;
  /** 次にタスク詳細を表示したときに起動ダイアログを開く（「元の作業へ戻る」用。1回で消える） */
  pendingLaunchTaskId: string | null;
  /** 起動ダイアログで既定にする作業場所（「新しい作業」で作ったテーマ） */
  pendingLaunchUnitId: string | null;
  pendingLaunchInitial: LaunchInitial | null;
  /** 「新しい作業」ダイアログ（null＝閉じている） */
  newWork: { projectId: string | null; initial?: NewWorkInitial } | null;
  /** initial：課題（DEC-20261127-issues-in-app/DEC-20261129-ai-entry-and-library）・アシスタントの変更案（DEC-20261128-assistant-and-proposals）から開くときの値 */
  openNewWork: (projectId?: string | null, initial?: NewWorkInitial) => void;
  /** 自動化の画面で、このタスクを対象にした新しい自動化を開く（1回で消える） */
  newAutomationTaskId: string | null;
  openNewAutomation: (taskId: string) => void;
  takeNewAutomation: () => string | null;
  closeNewWork: () => void;
  /** from：会話を開く開始元のペイン（省略時はいまの場所から決める）。continues：再開した会話の前のrun（DEC-20261205-resume-in-previous-view） */
  navigate: (r: Route, from?: { tabId: string; paneId: string } | null, continues?: string[]) => void;
  back: () => void;
  forward: () => void;
  setMode: (m: "real" | "demo") => void;
  selectProject: (id: string | null) => void;
  setPalette: (v: boolean, mode?: PaletteMode) => void;
  setHelp: (v: boolean) => void;
  toggleSidebar: () => void;
  setVimKeys: (v: boolean) => void;
  toast: (kind: Toast["kind"], text: string) => void;
  dismissToast: (id: number) => void;
  setFontScale: (v: number) => void;
  /** 戻り先を覚えて別画面へ移動する */
  detour: (to: Route, ret: ReturnTo) => void;
  /** 覚えた戻り先へ戻る */
  returnBack: () => void;
  clearReturn: () => void;
  /** 起動ダイアログを開くべきなら、既定の作業場所（あれば）を返す。1回で消える */
  takePendingLaunch: (taskId: string) => { unitId: string | null; initial: LaunchInitial | null } | null;
  /** タスク詳細を開いたときに起動ダイアログを開く（タスク作成直後の「作成して作業開始」） */
  requestLaunch: (taskId: string, unitId?: string, initial?: LaunchInitial) => void;
}

/** サイドメニューの「すべてのプロジェクト」 */
export const ALL_PROJECTS = "__all__";

/**
 * 新しい作業を開く。ボタン・⌘N・右クリック・空のペインなど、どの入口もこれを使う（DEC-20261212-new-work-dialog）。
 * 渡すのはサイドメニューで選んでいるプロジェクトだけ。選んでいなければ、ダイアログが書きかけ→稼働中の多いもの→先頭の順で決める。
 */
export function openNewWorkForSelected() {
  const ui = useUi.getState();
  const sel = ui.selectedProjectId;
  ui.openNewWork(sel && sel !== ALL_PROJECTS ? sel : null);
}

let toastSeq = 1;

export const useUi = create<UiState>((set, get) => ({
  // 前回の画面から始める（DEC-20261128-stress-free-usability）
  route: readLastRoute(),
  history: [],
  future: [],
  mode: "real",
  // 起動時のサイドメニューは「すべてのプロジェクト」から始める
  selectedProjectId: ALL_PROJECTS,
  paletteOpen: false,
  paletteMode: "goto",
  helpOpen: false,
  sidebarOpen: readFlag(SIDEBAR_KEY, true),
  sidebarWidth: readSidebarWidth(),
  setSidebarWidth: (w) => {
    const v = clampSidebarWidth(w);
    writeSidebarWidth(v);
    set({ sidebarWidth: v });
  },
  vimKeys: readFlag(VIM_KEYS_KEY, true),
  toasts: [],
  fontScale: 1,
  titleBarHidden: true,
  setTitleBarHidden: (v) => set({ titleBarHidden: v }),
  returnTo: null,
  pendingLaunchTaskId: null,
  pendingLaunchUnitId: null,
  pendingLaunchInitial: null,
  newWork: null,
  openNewWork: (projectId = null, initial) => set({ newWork: { projectId, initial }, paletteOpen: false }),
  newAutomationTaskId: null,
  openNewAutomation: (taskId) => {
    set({ newAutomationTaskId: taskId });
    get().navigate({ screen: "automations" });
  },
  takeNewAutomation: () => {
    const t = get().newAutomationTaskId;
    set({ newAutomationTaskId: null });
    return t;
  },
  closeNewWork: () => set({ newWork: null }),
  navigate: (r, from, continues) => {
    // 全画面をタブで扱う（DEC-20261203-everything-in-tabs）。ページ・セッションはワークスペースのタブ・ペインに開き、
    // route はフォーカス中のペインから決まる（下の useWorkspace.subscribe）。
    const cur = get().route;
    set({ paletteOpen: false });
    // 最近開いたもの（⌘P の並び。DEC-20261205-quick-open-recents）
    if (r.screen !== "workspace") recordRecent(r);
    if (r.screen === "session") {
      // 表示中ならそこへ。再開は前のrunのペインで続ける。ページ内で開いた会話は、そのページのペインを使う。
      if (r.id) openRunInWorkspace(r.id, "auto", from === undefined ? sessionNavTarget() : from, continues);
    } else if (r.screen === "workspace") {
      wsApply(L.focusSessions);
    } else if (L.isPageScreen(r.screen)) {
      // ページのペインの中で押した操作なら、そのペインの中で移る（DEC-20261203-pages-in-tabs）
      const view = L.pageView(r.screen, r.id);
      const into = paneNavTarget();
      wsApply((ws) => L.placePage(ws, view, "auto", into));
    }
    const next = get().route;
    if (cur.screen !== next.screen || cur.id !== next.id) set({ history: [...get().history.slice(-30), cur], future: [] });
  },
  back: () => {
    const h = get().history;
    if (h.length === 0) return;
    const cur = get().route;
    set({ history: h.slice(0, -1), future: [cur, ...get().future].slice(0, 30) });
    showRoute(h[h.length - 1]);
  },
  forward: () => {
    const f = get().future;
    if (f.length === 0) return;
    const cur = get().route;
    set({ future: f.slice(1), history: [...get().history.slice(-30), cur] });
    showRoute(f[0]);
  },
  setMode: (m) => set({ mode: m }),
  selectProject: (id) => set({ selectedProjectId: id }),
  setPalette: (v, mode = "goto") => set({ paletteOpen: v, paletteMode: mode, helpOpen: v ? false : get().helpOpen }),
  setHelp: (v) => set({ helpOpen: v, paletteOpen: v ? false : get().paletteOpen }),
  toggleSidebar: () => {
    const v = !get().sidebarOpen;
    writeFlag(SIDEBAR_KEY, v);
    set({ sidebarOpen: v });
  },
  setVimKeys: (v) => {
    writeFlag(VIM_KEYS_KEY, v);
    set({ vimKeys: v });
  },
  toast: (kind, text) => {
    const id = toastSeq++;
    set({ toasts: [...get().toasts.slice(-4), { id, kind, text }] });
    setTimeout(() => get().dismissToast(id), kind === "error" ? 8000 : 4000);
  },
  dismissToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),
  setFontScale: (v) => set({ fontScale: v }),
  detour: (to, ret) => {
    set({ returnTo: ret });
    get().navigate(to);
  },
  returnBack: () => {
    const ret = get().returnTo;
    if (!ret) return;
    set({ returnTo: null, pendingLaunchTaskId: ret.relaunchTaskId ?? null, pendingLaunchUnitId: null, pendingLaunchInitial: null });
    get().navigate(ret.route);
  },
  clearReturn: () => set({ returnTo: null }),
  requestLaunch: (taskId, unitId, initial) => set({ pendingLaunchTaskId: taskId, pendingLaunchUnitId: unitId ?? null, pendingLaunchInitial: initial ?? null }),
  takePendingLaunch: (taskId) => {
    if (get().pendingLaunchTaskId !== taskId) return null;
    const { pendingLaunchUnitId: unitId, pendingLaunchInitial: initial } = get();
    set({ pendingLaunchTaskId: null, pendingLaunchUnitId: null, pendingLaunchInitial: null });
    return { unitId, initial };
  },
}));

/** タイトルバーを隠しているとき、その要素の空いた部分をウィンドウの移動・ダブルクリックで拡大に使う（DEC-20261128-hide-window-buttons）。
 * ボタン・入力欄・タブ等の操作できる要素の上では動かさない（Tauriのドラッグ領域の "deep"）。 */
export function useDragRegion(): { "data-tauri-drag-region"?: "deep" } {
  const hidden = useUi((s) => s.titleBarHidden);
  return hidden ? { "data-tauri-drag-region": "deep" } : {};
}

/** 戻る・進むで、履歴の画面を出す（履歴は増やさない） */
function showRoute(r: Route) {
  if (r.screen === "workspace" || r.screen === "session") wsApply(L.focusSessions);
  else if (L.isPageScreen(r.screen)) {
    const view = L.pageView(r.screen, r.id);
    wsApply((ws) => L.placePage(ws, view, "auto"));
  }
}

// 今の画面は、フォーカス中のペインのページ（DEC-20261203-everything-in-tabs）。タブ・ペインを移ったら合わせる（履歴は navigate だけが増やす）
useWorkspace.subscribe((s, prev) => {
  if (s.ws === prev.ws) return;
  const r: Route = L.routeOf(s.ws);
  const cur = useUi.getState().route;
  if (cur.screen !== r.screen || cur.id !== r.id) useUi.setState({ route: r });
});

// 画面が変わったら覚える（DEC-20261128-stress-free-usability）
useUi.subscribe((s, prev) => {
  if (s.route !== prev.route) writeLastRoute(s.route);
});
