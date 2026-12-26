// Markdownへのコメント（DEC-20261204-markdown-comments）の画面の処理：選んだ文字からコメントの下書きを作る、付けた箇所に色を付ける。
// 色は CSS Custom Highlight API で付け、表示のDOMは書き換えない（2秒ごとの読み直しでReactの描画とぶつからない）。
// ないとき（macOS 14.0〜14.1 のWebKit）は、引用のある段落に印を付ける。
import { at, collect } from "../find/dom";
import { COMMENT_KINDS, findQuoteAll, normalizeQuote, pickInDiff, pickNear, placeOfRows, type CommentKind, type CommentSource, type MdComment, type Place } from "./model";
import type { Draft, Offer, Rect } from "./store";

/** コメントを付けられる文書の要素に付ける属性（Markdown・差分を囲む要素に付ける） */
export function cmtAttrs(source: CommentSource): Record<string, string> {
  return { "data-cmt-key": source.key, "data-cmt-kind": source.kind, "data-cmt-label": source.label };
}

/** コメントを付けられる範囲（チャットの会話・計画のカード・ファイル表示）→ 送り先 */
const roots = new Map<HTMLElement, string>();

export function registerRoot(el: HTMLElement, box: string): () => void {
  roots.set(el, box);
  return () => {
    if (roots.get(el) === box) roots.delete(el);
  };
}

function elOf(n: Node | null): Element | null {
  return n instanceof Element ? n : (n?.parentElement ?? null);
}

function linesOfEl(el: Element | null, host: Element): [number, number] | null {
  const b = el?.closest<HTMLElement>("[data-l0]");
  if (!b || !host.contains(b)) return null;
  const a = Number(b.dataset.l0);
  const z = Number(b.dataset.l1);
  return Number.isFinite(a) && Number.isFinite(z) ? [a, z] : null;
}

function toRect(r: DOMRect): Rect {
  return { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
}

function sourceOf(host: HTMLElement): CommentSource | null {
  const kind = host.dataset.cmtKind as CommentKind;
  return COMMENT_KINDS.includes(kind) ? { kind, key: host.dataset.cmtKey ?? "", label: host.dataset.cmtLabel ?? "" } : null;
}

// ---- 差分の行（DEC-20261223-diff-line-comments）。行の要素は UnifiedDiff の .dl（data-l0＝行番号、消した行は data-side="old"） ----

function rowOf(el: Element | null, host: Element): HTMLElement | null {
  const row = el?.closest<HTMLElement>(".dl[data-l0]") ?? null;
  return row && host.contains(row) ? row : null;
}

const rowLine = (row: HTMLElement) => ({ line: Number(row.dataset.l0), old: row.dataset.side === "old" });

/** 選んだ範囲に1文字でも入っている行。行全体を選ぶと範囲の終わりが次の行の先頭になるので、その行は数えない */
function selectedRows(range: Range, host: HTMLElement): HTMLElement[] {
  const out: HTMLElement[] = [];
  const rows = Array.from(host.querySelectorAll<HTMLElement>(".dl[data-l0]"));
  const first = rowOf(elOf(range.startContainer), host);
  for (let i = first ? rows.indexOf(first) : 0; i < rows.length; i++) {
    const t = rows[i].querySelector(".dt")?.firstChild;
    if (!(t instanceof Text) || t.length === 0) continue;
    if (range.comparePoint(t, 1) > 0) break;
    if (range.comparePoint(t, t.length - 1) >= 0) out.push(rows[i]);
  }
  return out;
}

/** 差分の1行への、まだ書いていないコメント */
export function draftFromRow(row: HTMLElement): Draft | null {
  const host = row.closest<HTMLElement>("[data-cmt-key]");
  const source = host && sourceOf(host);
  if (!source) return null;
  return { source, quote: normalizeQuote(row.querySelector(".dt")?.textContent ?? ""), ...placeOfRows([rowLine(row)]) };
}

/** いまの選択から、コメントの下書きを作る。1つの文書の中だけを選んでいるときに限る */
export function offerFromSelection(): Offer | null {
  const sel = typeof window === "undefined" ? null : window.getSelection();
  if (!sel || sel.isCollapsed || sel.rangeCount === 0) return null;
  const range = sel.getRangeAt(0);
  const host = elOf(range.commonAncestorContainer)?.closest<HTMLElement>("[data-cmt-key]");
  if (!host) return null;
  let box: string | null = null;
  for (const [root, b] of roots) if (root.contains(host)) box = b;
  if (!box) return null;
  const source = sourceOf(host);
  const quote = normalizeQuote(sel.toString());
  if (!quote || !source) return null;
  const place = source.kind === "diff" ? placeOfRows(selectedRows(range, host).map(rowLine)) : blockPlace(range, host);
  const rects = range.getClientRects();
  const rect = rects.length ? toRect(rects[rects.length - 1]) : toRect(range.getBoundingClientRect());
  return { box, rect, source, quote, ...place };
}

/** Markdown で選んだ範囲の、原文の行 */
function blockPlace(range: Range, host: HTMLElement): Place {
  const a = linesOfEl(elOf(range.startContainer), host);
  const b = linesOfEl(elOf(range.endContainer), host);
  return { lines: a && b ? [Math.min(a[0], b[0]), Math.max(a[1], b[1])] : (a ?? b) };
}

// ---- 色付け ----

const NAME = "yoke-comment";
const CURRENT = "yoke-comment-current";
/** 描いている画面（owner）→ コメントID → 範囲 */
const painted = new Map<string, Map<string, Range>>();
const marked = new Map<string, Element[]>();

function highlights(): any | null {
  return typeof CSS !== "undefined" && "highlights" in CSS && typeof (globalThis as any).Highlight === "function" ? (CSS as any).highlights : null;
}

function repaint() {
  const reg = highlights();
  if (!reg) return;
  const all = [...painted.values()].flatMap((m) => [...m.values()]);
  if (all.length) reg.set(NAME, new (globalThis as any).Highlight(...all));
  else reg.delete(NAME);
}

/** 文書の要素（範囲の要素そのものが文書のこともある：計画のカード） */
function hostOf(root: HTMLElement, source: CommentSource): HTMLElement | null {
  for (const el of [root, ...root.querySelectorAll<HTMLElement>("[data-cmt-key]")]) if (el.dataset.cmtKey === source.key && el.dataset.cmtKind === source.kind) return el;
  return null;
}

/** root の中にある文書へのコメントに色を付ける。見つけたコメントのIDを返す */
export function paintComments(owner: string, root: HTMLElement, comments: MdComment[]): Set<string> {
  const found = new Map<string, Range>();
  const blocks: Element[] = [];
  const cache = new Map<HTMLElement, ReturnType<typeof collect>>();
  for (const c of comments) {
    const host = hostOf(root, c.source);
    if (!host) continue;
    let t = cache.get(host);
    if (!t) cache.set(host, (t = collect(host)));
    const { text, segs } = t;
    const diff = c.source.kind === "diff";
    const cands = findQuoteAll(text, c.quote, diff ? Infinity : undefined)
      .map(([s, e]) => ({ a: at(segs, s), b: at(segs, e - 1), s, e }))
      .filter((x) => x.a && x.b);
    const rowPlace = (n: Text) => {
      const row = rowOf(n.parentElement, host);
      return row ? [placeOfRows([rowLine(row)])] : [];
    };
    const hit = diff ? pickInDiff(cands, (x) => [...rowPlace(x.a!.node), ...rowPlace(x.b!.node)], c) : pickNear(cands, (x) => linesOfEl(x.a!.node.parentElement, host), c.lines);
    if (!hit) continue;
    const range = document.createRange();
    range.setStart(hit.a!.node, hit.s - hit.a!.start);
    range.setEnd(hit.b!.node, hit.e - hit.b!.start);
    found.set(c.id, range);
    const block = hit.a!.node.parentElement?.closest("[data-l0]") ?? hit.a!.node.parentElement;
    if (block) blocks.push(block);
  }
  painted.set(owner, found);
  if (highlights()) repaint();
  else {
    for (const el of marked.get(owner) ?? []) el.classList.remove("cmt-marked");
    for (const el of blocks) el.classList.add("cmt-marked");
    marked.set(owner, blocks);
  }
  return new Set(found.keys());
}

export function unpaint(owner: string) {
  painted.delete(owner);
  for (const el of marked.get(owner) ?? []) el.classList.remove("cmt-marked");
  marked.delete(owner);
  repaint();
}

let flashTimer: ReturnType<typeof setTimeout> | null = null;

/** コメントを付けた箇所を見せる（見えるところまでスクロールし、少しの間だけ濃く出す）。見つからなければ false */
export function revealComment(id: string): boolean {
  for (const m of painted.values()) {
    const r = m.get(id);
    if (!r || !r.startContainer.isConnected) continue;
    r.startContainer.parentElement?.scrollIntoView({ block: "center", inline: "nearest" });
    const reg = highlights();
    if (reg) {
      const h = new (globalThis as any).Highlight(r);
      h.priority = 1;
      reg.set(CURRENT, h);
      if (flashTimer) clearTimeout(flashTimer);
      flashTimer = setTimeout(() => reg.delete(CURRENT), 1500);
    }
    return true;
  }
  return false;
}
