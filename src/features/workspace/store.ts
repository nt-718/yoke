// ワークスペースの表示状態（タブ・分割・右パネル）。この端末の表示上の便宜なのでlocalStorageへ保存する
// （モード別。読めない環境では空のワークスペースから始める）。CLIプロセスの状態はここに持たない。
import { create } from "zustand";
import { call } from "../../shared/api/ipc";
import { usePanels } from "../../shared/panels";
import * as reg from "../terminal/registry";
import * as L from "./layout";
import type { TaskDraft } from "../tasks/taskDraft";

/** 閉じる前の確認（未保存のタスク／実行中のプロセスがあるシェル）。 */
export interface CloseConfirm {
  title: string;
  confirmLabel: string;
  message: string;
  items: string[];
  onConfirm: () => void;
}

export type SideTab = "changes" | "files";

interface WsState {
  ws: L.Workspace;
  storageKey: string | null;
  sideOpen: boolean;
  /** 右パネルで見せるもの（DEC-20261221-workspace-files-tab）：変更（一覧と Git の操作）か、作業フォルダのファイルのツリー */
  sideTab: SideTab;
  /** runごとに、ユーザーが最後に見た活動の更新時刻（タブの「新着」表示用・保存しない） */
  seen: Record<string, string>;
  /** 編集内容はペイン別にメモリで保持。localStorageには保存しない。 */
  taskDrafts: Record<string, TaskDraft>;
  setTaskDraft: (key: string, draft: TaskDraft) => void;
  apply: (f: (ws: L.Workspace) => L.Workspace) => void;
  load: (mode: string, dataDir?: string) => void;
  setSideOpen: (v: boolean) => void;
  setSideTab: (v: SideTab) => void;
  markSeen: (entries: Record<string, string>) => void;
  confirm: CloseConfirm | null;
  setConfirm: (c: CloseConfirm | null) => void;
  /** 閉じたタブ・ペイン（新しいものが後ろ）。⇧⌘T で開き直す。アプリの実行中だけ持つ（DEC-20261223-reopen-closed-tabs） */
  closed: L.ClosedPanes[];
  /** ペイン領域の 幅/高さ（px）。一覧表示「自動」に使う。表示前は null */
  aspect: number | null;
  setAspect: (a: number) => void;
  setArrange: (a: L.Arrange) => void;
}

/** 縦横比のわずかな変化で並べ直さない（ウィンドウのリサイズ中の揺れを抑える） */
function aspectChanged(a: number | null, b: number): boolean {
  return !a || Math.abs(Math.log(b / a)) > 0.03;
}

// モード（実データ/デモ）と保存先ごとに分ける（YOKE_DATA_DIRで切り替えた検証用データの配置を混ぜない）
function keyFor(mode: string, dataDir = "") {
  let h = 0;
  for (let i = 0; i < dataDir.length; i++) h = (h * 31 + dataDir.charCodeAt(i)) >>> 0;
  return `yoke.workspace.v1.${mode}.${h.toString(36)}`;
}
let timer: ReturnType<typeof setTimeout> | null = null;

function writeNow() {
  const s = useWorkspace.getState();
  if (!s.storageKey) return;
  try {
    localStorage.setItem(s.storageKey, JSON.stringify({ ws: s.ws, sideOpen: s.sideOpen, sideTab: s.sideTab }));
  } catch {
    /* 保存できない環境では次回は空から始める */
  }
}

function persist() {
  if (timer) clearTimeout(timer);
  timer = setTimeout(writeNow, 300);
}

/** 待たずに保存する（別ウィンドウを開く前など。DEC-20261218-tab-windows） */
export function flushPersist() {
  if (timer) clearTimeout(timer);
  timer = null;
  writeNow();
}

export const useWorkspace = create<WsState>((set, get) => ({
  ws: L.emptyWorkspace(),
  storageKey: null,
  sideOpen: true,
  sideTab: "changes",
  seen: {},
  taskDrafts: {},
  setTaskDraft: (key, draft) => set((s) => ({ taskDrafts: { ...s.taskDrafts, [key]: draft } })),
  confirm: null,
  setConfirm: (c) => set({ confirm: c }),
  closed: [],
  aspect: null,
  setAspect: (a) => {
    if (!Number.isFinite(a) || a <= 0 || !aspectChanged(get().aspect, a)) return;
    set({ aspect: a });
  },
  setArrange: (a) => get().apply((ws) => L.setArrange(ws, a)),
  apply: (f) => {
    const cur = get().ws;
    const next = f(cur);
    if (next === cur) return;
    const paneIds = new Set(next.tabs.flatMap((t) => L.panesOf(t.root)).filter((p) => p.view?.type === "task").map((p) => p.id));
    const taskDrafts = Object.fromEntries(Object.entries(get().taskDrafts).filter(([key]) => key.startsWith("task:") || paneIds.has(key)));
    set({ ws: next, taskDrafts });
    persist();
    // ワークスペースから外れたシェルは終了する（閉じる操作は事前に実行中プロセスを確認している）。
    // シェルは一覧に出ないため、表示されないまま動き続けないようにする
    // 別ウィンドウ（DEC-20261218-tab-windows）へ移したシェルは終了しない
    const gone = L.allShellIdsWithWindows(cur).filter((id) => !L.allShellIdsWithWindows(next).includes(id));
    for (const id of gone) {
      call("shell_close", { id, force: true }).catch(() => {});
      reg.dispose(id);
    }
  },
  load: (mode, dataDir) => {
    const key = keyFor(mode, dataDir);
    if (get().storageKey === key) return;
    let ws = L.emptyWorkspace();
    let sideOpen = true;
    let sideTab: SideTab = "changes";
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        const v = JSON.parse(raw);
        ws = L.deserialize(v?.ws);
        sideOpen = v?.sideOpen !== false;
        if (v?.sideTab === "files") sideTab = "files";
      }
    } catch {
      ws = L.emptyWorkspace();
    }
    // 読込前に開かれたrun（起動直後の通知クリックなど）は失わない
    for (const r of L.allRunIds(get().ws)) ws = L.openRun(ws, r);
    for (const t of get().ws.tabs) for (const p of L.panesOf(t.root)) if (p.view) ws = L.openView(ws, p.view);
    set({ ws, sideOpen, sideTab, storageKey: key });
  },
  setSideOpen: (v) => {
    // 幅が足りないときは後から開いた方を出す（DEC-20261206-narrow-window-panels）
    if (v && !get().sideOpen) usePanels.getState().opened("side");
    set({ sideOpen: v });
    persist();
  },
  setSideTab: (v) => {
    set({ sideTab: v });
    persist();
  },
  markSeen: (entries) => {
    const cur = get().seen;
    if (Object.entries(entries).every(([k, v]) => cur[k] === v)) return;
    set({ seen: { ...cur, ...entries } });
  },
}));

/**
 * ページのペイン（DEC-20261203-pages-in-tabs）の中で始まった操作。ペインの中のページは useUi の navigate でページを移るので、
 * 直前の操作がそのペインの中なら、メイン画面ではなくそのペインの中で移る。ほかの場所を押すと消える。
 */
let paneNav: { tabId: string; paneId: string } | null = null;
export function markPaneNav(tabId: string, paneId: string) {
  paneNav = { tabId, paneId };
}
export function clearPaneNav() {
  paneNav = null;
}
/** ページへ移る先のペイン（まだワークスペースにあるものだけ） */
export function paneNavTarget(): { tabId: string; paneId: string } | null {
  if (!paneNav) return null;
  const found = L.findPane(useWorkspace.getState().ws, paneNav.paneId);
  if (!found || found.pane.view?.type !== "page") {
    paneNav = null;
    return null;
  }
  return { tabId: found.tab.id, paneId: found.pane.id };
}

/**
 * 会話を開く場所。ページ内で押した場所を優先し、サイドメニューなどからはフォーカス中のページを使う。
 * 分割などで開いたタスクの表示も使う（DEC-20261205-resume-in-previous-view）。ただし未保存の編集があれば置き換えない（編集はペインごとに持つため）。
 */
export function sessionNavTarget(): { tabId: string; paneId: string } | null {
  const into = paneNavTarget();
  if (into) return into;
  const s = useWorkspace.getState();
  const p = L.focusedPane(s.ws);
  if (!s.ws.active || !p || !L.isSessionSource(p)) return null;
  if (p.view?.type === "task" && s.taskDrafts[p.id]?.dirty) return null;
  return { tabId: s.ws.active, paneId: p.id };
}

export function wsApply(f: (ws: L.Workspace) => L.Workspace) {
  useWorkspace.getState().apply(f);
}

/** 別ウィンドウ（DEC-20261218-tab-windows）で表示している run なら、そのウィンドウを前に出す（同じ端末を2か所に出さない）。出したら true */
let focusWindowOfRun: (runId: string) => boolean = () => false;
export function setWindowFocuser(f: (runId: string) => boolean) {
  focusWindowOfRun = f;
}

const MAX_CLOSED = 20;

/** 閉じる操作でペイン・タブを閉じる。⇧⌘T で開き直せるように控えを残す（DEC-20261223-reopen-closed-tabs）。アーカイブの片付けなど、yoke が外すペインには使わない */
export function closePanes(tabId: string, paneIds: string[], wholeTab = false) {
  const entry = L.closedPanes(useWorkspace.getState().ws, tabId, paneIds);
  if (entry) useWorkspace.setState((s) => ({ closed: [...s.closed, entry].slice(-MAX_CLOSED) }));
  wsApply((ws) => {
    if (wholeTab) return L.closeTab(ws, tabId);
    let next = ws;
    for (const p of paneIds) next = L.closePane(next, tabId, p);
    return next;
  });
}

/** 最後に閉じたタブ・ペインを開き直す。もう表示しているものは飛ばして、その前に閉じたものを戻す。戻すものがなければ false */
export function reopenClosed(): boolean {
  const left = [...useWorkspace.getState().closed];
  let next: L.Workspace | null = null;
  while (!next && left.length > 0) next = L.reopenPanes(useWorkspace.getState().ws, left.pop()!);
  useWorkspace.setState({ closed: left });
  if (!next) return false;
  const ws = next;
  wsApply(() => ws);
  return true;
}

export function openRunInWorkspace(runId: string, where: L.OpenWhere = "auto", into?: { tabId: string; paneId: string } | null, continues?: string[]) {
  if (focusWindowOfRun(runId)) return;
  wsApply((ws) => L.openRun(ws, runId, where, into, continues));
}

/** 新規タブ/分割。空のペインを作り、そこで開く内容を選ぶ。 */
export function newEmptyPane(where: "tab" | L.Dir) {
  wsApply((ws) => {
    const t = L.activeTab(ws);
    if (where === "tab" || !t) return L.addTab(ws, null);
    return L.splitPane(ws, t.id, t.focus, where, null);
  });
}
