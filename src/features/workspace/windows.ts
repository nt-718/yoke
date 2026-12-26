// タブの別ウィンドウ（DEC-20261218-tab-windows）。タブを別のウィンドウに出し、閉じたらメインへ戻す。
// 状態の持ち主はメインの画面（保存もメイン）。別ウィンドウは中身が変わるたびに tab_window_sync で送る。
// 端末の購読は run ごとに1か所なので、移す側は購読を外さずに端末を捨て、受け取る側が付け直す（直近の出力を再送）。
import { listen } from "@tauri-apps/api/event";
import { call } from "../../shared/api/ipc";
import { toastError } from "../../shared/notify";
import { useUi } from "../../app/navigation/store";
import { tr } from "../../shared/i18n";
import * as reg from "../terminal/registry";
import { useBookmarkJump } from "../sessions/chat/bookmarks";
import * as L from "./layout";
import { flushPersist, openRunInWorkspace, setWindowFocuser, useWorkspace, wsApply } from "./store";

/** このウィンドウが別ウィンドウなら、その ID（URL の ?window=）。メインは null */
export function currentWindowId(): string | null {
  try {
    const id = new URLSearchParams(window.location.search).get("window");
    return id && /^w_[A-Za-z0-9_]{1,62}$/.test(id) ? id : null;
  } catch {
    return null;
  }
}

/** タブの端末（run・シェル）をこのウィンドウから外す。購読は移った先が付け直すので外さない */
function releaseTerminals(tab: L.Tab) {
  for (const p of L.panesOf(tab.root)) {
    const id = L.terminalIdOf(p);
    if (id) reg.dispose(id, false);
  }
}

/** タブの見出し（タブバーに出ている名前）。ウィンドウの題名に使う */
export function tabTitleInDom(tabId: string): string {
  const el = document.querySelector(`[data-tab-id="${CSS.escape(tabId)}"] .wtab-title`);
  return (el?.textContent ?? "").trim() || "yoke";
}

function openWindow(w: L.TabWindow, title: string, focus: { runId: string; itemId: string | null } | null = null) {
  return call("tab_window_open", { id: w.id, title, tabs: { tabs: w.tabs, active: w.active }, bounds: w.bounds ?? null, focus });
}

// ---- メインのウィンドウ ----

/** タブを別ウィンドウで開く（タブの右クリック・ペインのメニュー） */
export function detachTab(tabId: string) {
  const ws = useWorkspace.getState().ws;
  const tab = ws.tabs.find((t) => t.id === tabId);
  if (!tab) return;
  const r = L.detachTab(ws, tabId);
  if (!r.windowId) {
    useUi.getState().toast("info", tr(`別ウィンドウは${L.MAX_TAB_WINDOWS}つまでです。どれかを閉じてください`, `You can have up to ${L.MAX_TAB_WINDOWS} separate windows. Close one first`));
    return;
  }
  const title = tabTitleInDom(tabId);
  releaseTerminals(tab);
  wsApply(() => r.ws);
  flushPersist();
  const w = r.ws.windows!.find((x) => x.id === r.windowId)!;
  // 開けなければタブをメインへ戻す
  openWindow(w, title).catch((e) => {
    wsApply((x) => L.returnTabs(x, w.id));
    toastError(e);
  });
}

/** メインの画面で1回だけ：別ウィンドウからの知らせを受け、前回の別ウィンドウを開き直す */
export function startMainWindow(): () => void {
  setWindowFocuser((runId) => {
    const w = L.windowOfRun(useWorkspace.getState().ws, runId);
    if (!w) return false;
    // 開いていれば前に出し、その中で run へ移る。ブックマークから来たなら発言へ飛ぶ（DEC-20261218-chat-bookmarks）
    const j = useBookmarkJump.getState().jump;
    const itemId = j && j.runId === runId ? j.itemId : null;
    if (j && itemId) useBookmarkJump.getState().done(j.seq);
    openWindow(w, "", { runId, itemId }).catch(toastError);
    return true;
  });
  const offs = [
    listen<{ id: string; tabs: L.Tab[]; active: string | null }>("tab-window:sync", (e) => {
      const p = e.payload;
      if (Array.isArray(p.tabs)) wsApply((ws) => L.setWindowTabs(ws, p.id, p.tabs, p.active ?? null));
    }),
    listen<{ id: string; tab: L.Tab }>("tab-window:return", (e) => wsApply((ws) => L.returnTab(ws, e.payload.id, e.payload.tab))),
    listen<{ id: string }>("tab-window:closed", (e) => wsApply((ws) => L.returnTabs(ws, e.payload.id))),
    listen<{ id: string; x: number; y: number; w: number; h: number }>("tab-window:bounds", (e) => {
      const { id, x, y, w, h } = e.payload;
      wsApply((ws) => L.setWindowBounds(ws, id, { x, y, w, h }));
    }),
  ];
  return () => {
    setWindowFocuser(() => false);
    for (const o of offs) void o.then((f) => f());
  };
}

/** 前回の別ウィンドウを開き直す（ワークスペースを読み込んだ後に1回） */
export function reopenWindows() {
  for (const w of useWorkspace.getState().ws.windows ?? []) {
    openWindow(w, "").catch(() => {
      // 開けなければメインへ戻す（起動時なのでトーストは出さない）
      wsApply((x) => L.returnTabs(x, w.id));
    });
  }
}

// ---- 別ウィンドウ ----

let syncTimer: ReturnType<typeof setTimeout> | null = null;

/** 別ウィンドウの中身をメインへ送る。タブがなくなったらウィンドウを閉じる */
function syncNow(id: string) {
  if (syncTimer) clearTimeout(syncTimer);
  syncTimer = null;
  const ws = useWorkspace.getState().ws;
  if (ws.tabs.length === 0) {
    // 先に「空」を送る（閉じた知らせでメインが最後の写しのタブを戻さないように）
    return call("tab_window_sync", { id, tabs: [], active: null })
      .catch(() => {})
      .finally(() => call("tab_window_close", { id }).catch(() => {}));
  }
  return call("tab_window_sync", { id, tabs: ws.tabs, active: ws.active }).catch(() => {});
}

/** 別ウィンドウの画面で1回だけ：中身を読み、変わったらメインへ送る */
export async function startTabWindow(id: string): Promise<() => void> {
  const init = await call<{ tabs: L.Tab[]; active: string | null } | null>("tab_window_state", { id });
  const tabs = init?.tabs ?? [];
  useWorkspace.setState({ ws: L.windowWorkspace({ tabs, active: init?.active ?? null }), storageKey: null });
  if (tabs.length === 0) {
    // 渡された中身がない（古い状態）。閉じてメインに任せる
    void call("tab_window_close", { id });
    return () => {};
  }
  // メインから「この run へ移る（発言へ飛ぶ）」が届く
  const offFocus = listen<{ id: string; runId: string; itemId: string | null }>("tab-window:focus", (e) => {
    if (e.payload.id !== id || !e.payload.runId) return;
    openRunInWorkspace(e.payload.runId);
    if (e.payload.itemId) useBookmarkJump.getState().request(e.payload.runId, e.payload.itemId);
  });
  const off = useWorkspace.subscribe((s, prev) => {
    if (s.ws === prev.ws) return;
    if (syncTimer) clearTimeout(syncTimer);
    syncTimer = setTimeout(() => void syncNow(id), 200);
  });
  return () => {
    off();
    void offFocus.then((f) => f());
    if (syncTimer) clearTimeout(syncTimer);
  };
}

/** 別ウィンドウのタブを1つメインへ戻す */
export async function returnTabToMain(id: string, tabId: string) {
  const ws = useWorkspace.getState().ws;
  const tab = ws.tabs.find((t) => t.id === tabId);
  if (!tab) return;
  const rest = ws.tabs.filter((t) => t.id !== tabId);
  releaseTerminals(tab);
  // タブは中身ごと渡す（先に届いた中身の送信でメインの写しから消えても失わない）
  useWorkspace.setState({ ws: { ...ws, tabs: rest, active: rest.some((t) => t.id === ws.active) ? ws.active : (rest[0]?.id ?? null) } });
  try {
    await call("tab_window_return", { id, tab });
    await syncNow(id);
  } catch (e) {
    toastError(e);
  }
}
