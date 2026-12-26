// 一覧のキーボード移動（j/k・gg/G・Enter）。既存のクリックできる行・項目をDOMから探し、フォーカスを移す（DEC-20261126-editor-style-controls）。
// 各画面の部品に手を入れずに済むよう、項目はクラス名で見つける。
import { cycleIndex } from "./hints";

/** キーで移動できる項目（クリックで開く行・一覧の項目） */
export const NAV_ITEM = [
  ".nav-section",
  ".nav-item",
  ".work-item",
  "tr.click",
  ".list-item",
  ".file",
  ".picker-item",
  ".palette-item",
  ".tree-row",
].join(", ");

/** 何も選んでいないときに最初に使う一覧（画面の主な一覧を優先する） */
const PRIMARY_ORDER = [".list-item", "tr.click", ".picker-item", ".file"];

function visible(el: HTMLElement): boolean {
  return el.offsetParent !== null || el.getClientRects().length > 0;
}

function scopeOf(item: HTMLElement): HTMLElement {
  return (item.closest("[data-nav-scope]") as HTMLElement | null) ?? (item.closest(".side") as HTMLElement | null) ?? (item.closest("tbody") as HTMLElement | null) ?? item.parentElement ?? document.body;
}

function itemsIn(scope: ParentNode): HTMLElement[] {
  return Array.from(scope.querySelectorAll<HTMLElement>(NAV_ITEM)).filter(visible);
}

export function currentItem(): HTMLElement | null {
  const a = document.activeElement as HTMLElement | null;
  return (a?.closest?.(NAV_ITEM) as HTMLElement | null) ?? null;
}

function defaultItems(): HTMLElement[] {
  const main = document.querySelector(".main");
  if (main) {
    for (const sel of PRIMARY_ORDER) {
      const found = Array.from(main.querySelectorAll<HTMLElement>(sel)).filter(visible);
      if (found.length) return itemsIn(scopeOf(found[0]));
    }
  }
  const explorer = document.querySelector<HTMLElement>('[data-nav-scope="explorer"]');
  return explorer ? itemsIn(explorer) : [];
}

export function focusItem(el: HTMLElement | undefined) {
  if (!el) return;
  // div・trはそのままではフォーカスできないため、Tab順に入れずにフォーカスだけ可能にする
  if (!el.hasAttribute("tabindex") && !/^(A|BUTTON|INPUT|SELECT|TEXTAREA)$/.test(el.tagName)) el.tabIndex = -1;
  el.focus({ preventScroll: true });
  el.scrollIntoView({ block: "nearest" });
}

/** 次／前の項目へ。どこにもフォーカスがなければ画面の主な一覧の先頭（↑なら末尾）へ。 */
export function moveFocus(delta: 1 | -1): boolean {
  const cur = currentItem();
  const items = cur ? itemsIn(scopeOf(cur)) : defaultItems();
  if (items.length === 0) return false;
  const i = cur ? items.indexOf(cur) : -1;
  const next = i < 0 ? (delta > 0 ? 0 : items.length - 1) : Math.max(0, Math.min(items.length - 1, i + delta));
  focusItem(items[next]);
  return true;
}

export function focusEdge(to: "first" | "last"): boolean {
  const cur = currentItem();
  const items = cur ? itemsIn(scopeOf(cur)) : defaultItems();
  if (items.length === 0) return false;
  focusItem(to === "first" ? items[0] : items[items.length - 1]);
  return true;
}

/** フォーカス中の項目を開く（クリックと同じ）。ボタン・リンクのEnterはブラウザに任せる。 */
export function openFocused(viaEnter: boolean): boolean {
  const cur = currentItem();
  if (!cur) return false;
  if (viaEnter && /^(A|BUTTON)$/.test(cur.tagName)) return false;
  cur.click();
  return true;
}

/** 画面の検索欄へ。なければ false。 */
export function focusScreenSearch(): boolean {
  const el = Array.from(document.querySelectorAll<HTMLInputElement>('.main input[type="search"]')).find(visible);
  if (!el) return false;
  el.focus();
  el.select();
  return true;
}

/** エクスプローラー（サイドバー）の選択中の項目、なければ先頭へ。 */
export function focusExplorer(): boolean {
  const explorer = document.querySelector<HTMLElement>('[data-nav-scope="explorer"]');
  if (!explorer) return false;
  const items = itemsIn(explorer);
  focusItem(items.find((el) => el.classList.contains("on")) ?? items[0]);
  return items.length > 0;
}

/**
 * ページの中のタブ（Tabs 部品）を次／前へ（DEC-20261206-keyboard-only-operation）。scope の中の見えているタブの並びのうち、
 * フォーカスのある並び、なければ先頭（外側）の並びを使う。端で反対側へ回る。切り替えたら true。
 */
export function cyclePageTabs(scope: ParentNode, delta: 1 | -1): boolean {
  const lists = Array.from(scope.querySelectorAll<HTMLElement>('.tabs[role="tablist"]')).filter(visible);
  if (lists.length === 0) return false;
  const active = document.activeElement;
  const list = lists.find((l) => active && l.contains(active)) ?? lists[0];
  const tabs = Array.from(list.querySelectorAll<HTMLElement>('[role="tab"]')).filter(visible);
  const next = tabs[cycleIndex(tabs.length, tabs.findIndex((t) => t.getAttribute("aria-selected") === "true"), delta)];
  if (!next) return false;
  next.click();
  if (active && list.contains(active)) next.focus();
  return true;
}
