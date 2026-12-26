// ワークスペースのタブバーへのドラッグ（DEC-20261204-drag-pages-to-tabs）。HTML5 のドラッグを使い、運ぶ中身はこのモジュールに持つ。
// dataTransfer には独自の型だけを入れる（入力欄・端末へ落としても文字が入らない）。
import { viewKey, type ViewRef } from "./layout";

export const WS_DRAG_TYPE = "application/x-yoke-workspace";

/** タブの並び替え、またはページなどをタブバーへ */
export type WsDrag = { kind: "tab"; tabId: string } | { kind: "view"; view: ViewRef };

let current: WsDrag | null = null;

export function startWsDrag(dt: DataTransfer, d: WsDrag) {
  current = d;
  dt.effectAllowed = d.kind === "tab" ? "move" : "copy";
  dt.setData(WS_DRAG_TYPE, d.kind === "tab" ? d.tabId : viewKey(d.view));
}

export function endWsDrag() {
  current = null;
}

/** いまのドラッグがワークスペースのものなら返す（Finder からのファイルなどは null） */
export function currentWsDrag(dt: DataTransfer): WsDrag | null {
  if (!current || dt.types.includes("Files")) return null;
  return current;
}

/** 落とす先：gap は gap 番目のタブの前のすき間（タブの数なら末尾）、onto はそのタブに足す */
export type TabDrop = { gap: number } | { onto: string };

export interface TabBox {
  id: string;
  left: number;
  right: number;
}

/**
 * マウスの横位置 x から落とす先を決める。tabs は左から順のタブの左右端。
 * onto が false（タブの並び替え）：タブの左半分はその前、右半分は後ろのすき間。
 * onto が true（ページなど）：タブの両端の 1/4 は前後のすき間、真ん中はそのタブ。最後のタブより右は末尾。
 */
export function tabDropTarget(x: number, tabs: TabBox[], onto: boolean): TabDrop {
  for (let i = 0; i < tabs.length; i++) {
    const t = tabs[i];
    if (x < t.left) return { gap: i };
    if (x > t.right) continue;
    const rel = (x - t.left) / Math.max(1, t.right - t.left);
    if (!onto) return { gap: rel < 0.5 ? i : i + 1 };
    if (rel < 0.25) return { gap: i };
    if (rel > 0.75) return { gap: i + 1 };
    return { onto: t.id };
  }
  return { gap: tabs.length };
}

/** タブを自分の前後のすき間へ動かすのは何もしないのと同じ */
export function isNoopDrop(d: WsDrag, t: TabDrop, tabIds: string[]): boolean {
  if (d.kind !== "tab" || !("gap" in t)) return false;
  const from = tabIds.indexOf(d.tabId);
  return t.gap === from || t.gap === from + 1;
}

export function sameDrop(a: TabDrop | null, b: TabDrop | null): boolean {
  if (!a || !b) return a === b;
  return "gap" in a ? "gap" in b && a.gap === b.gap : "onto" in b && a.onto === b.onto;
}
