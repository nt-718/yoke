// チャットの表示（DOM）の中を探す（DEC-20261201-chat-terminal-search）。閉じている項目（ツールの出力・思考）は、元の文で一致だけ調べる。
import { findAll, hasMatch, MATCH_LIMIT } from "./match";

/** 検索する項目：画面の要素と、閉じていて画面に出ていない文 */
export interface FindItem {
  id: string;
  el: HTMLElement;
  hidden: string | null;
}

export type FindMatch = { itemId: string; order: number; el: HTMLElement; range: Range | null };

const BLOCK = new Set(["P", "DIV", "LI", "UL", "OL", "PRE", "TABLE", "TR", "TD", "TH", "BLOCKQUOTE", "H1", "H2", "H3", "H4", "H5", "H6", "BR", "HR", "SUMMARY", "DETAILS", "BUTTON"]);

function skipped(el: Element): boolean {
  // 長い依頼の開閉ボタン（DEC-20261223-collapse-long-requests）は発言の文、差分のハンクのボタンは差分の文ではない
  return el.getAttribute("aria-hidden") === "true" || el.classList.contains("ln") || el.classList.contains("sr-only") || el.classList.contains("msg-fold-btn") || el.classList.contains("dl-tools");
}

export interface Segment {
  node: Text;
  start: number;
}

/** 見えている文を1本にする。段落などの境目には改行を入れ、語をまたいで一致させない（コメントの引用探しでも使う。DEC-20261204-markdown-comments） */
export function collect(root: Element): { text: string; segs: Segment[] } {
  let text = "";
  const segs: Segment[] = [];
  const walk = (n: Node) => {
    if (n.nodeType === Node.TEXT_NODE) {
      const t = (n as Text).data;
      if (t) {
        segs.push({ node: n as Text, start: text.length });
        text += t;
      }
      return;
    }
    if (!(n instanceof Element) || skipped(n)) return;
    const block = BLOCK.has(n.tagName);
    if (block && text && !text.endsWith("\n")) text += "\n";
    const closed = n.tagName === "DETAILS" && !(n as HTMLDetailsElement).open;
    for (const c of Array.from(n.childNodes)) if (!closed || (c instanceof Element && c.tagName === "SUMMARY")) walk(c);
    if (block && text && !text.endsWith("\n")) text += "\n";
  };
  walk(root);
  return { text, segs };
}

export function at(segs: Segment[], pos: number): Segment | null {
  let lo = 0;
  let hi = segs.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (segs[mid].start <= pos) lo = mid;
    else hi = mid - 1;
  }
  const s = segs[lo];
  return s && pos >= s.start && pos < s.start + s.node.length ? s : null;
}

/** 表示の順に一致を並べる */
export function findInItems(items: FindItem[], pattern: RegExp): { matches: FindMatch[]; limited: boolean } {
  const matches: FindMatch[] = [];
  for (let order = 0; order < items.length; order++) {
    const it = items[order];
    // 隠した要素（まとめて閉じたツールの札など。DEC-20261215-group-tool-calls）の中は画面に出ていないので、閉じた項目と同じく hidden の文だけで調べる
    const { text, segs } = it.el.closest("[hidden]") ? { text: "", segs: [] } : collect(it.el);
    for (const [s, e] of findAll(text, pattern, MATCH_LIMIT - matches.length)) {
      const a = at(segs, s);
      const b = at(segs, e - 1);
      // 境目の改行に当たった一致（正規表現の \s など）は、画面に示せないので数えない
      if (!a || !b) continue;
      const range = document.createRange();
      range.setStart(a.node, s - a.start);
      range.setEnd(b.node, e - b.start);
      matches.push({ itemId: it.id, order, el: it.el, range });
    }
    if (it.hidden && matches.length < MATCH_LIMIT && hasMatch(it.hidden, pattern)) matches.push({ itemId: it.id, order, el: it.el, range: null });
    if (matches.length >= MATCH_LIMIT) return { matches, limited: true };
  }
  return { matches, limited: false };
}

// ---- 強調 ----
// CSS Custom Highlight API（WebKit 17.2以降）：表示のDOMを書き換えないので、Reactの描画とぶつからない。
// ないとき（macOS 14.0〜14.1）は、今の一致のある項目に枠を付ける。

const ALL = "yoke-find";
const CURRENT = "yoke-find-current";

function highlights(): any | null {
  return typeof CSS !== "undefined" && "highlights" in CSS && typeof (globalThis as any).Highlight === "function" ? (CSS as any).highlights : null;
}

export function paint(matches: FindMatch[], index: number) {
  clearPaint();
  const cur = matches[index] ?? null;
  const reg = highlights();
  if (!reg) {
    cur?.el.classList.add("find-current");
    return;
  }
  const H = (globalThis as any).Highlight;
  const rest = matches.filter((m, i) => i !== index && m.range).map((m) => m.range);
  reg.set(ALL, new H(...rest));
  if (cur?.range) {
    const h = new H(cur.range);
    h.priority = 1;
    reg.set(CURRENT, h);
  } else cur?.el.classList.add("find-current");
}

export function clearPaint() {
  const reg = highlights();
  reg?.delete(ALL);
  reg?.delete(CURRENT);
  document.querySelectorAll(".find-current").forEach((el) => el.classList.remove("find-current"));
}

export function rectOf(m: FindMatch): DOMRect {
  return m.range ? m.range.getBoundingClientRect() : m.el.getBoundingClientRect();
}

/** 一致が見えるところまでスクロールする（検索バーに隠れない高さ） */
export function scrollTo(log: HTMLElement, m: FindMatch) {
  const node = m.range?.startContainer.parentElement;
  // 横に長い行・高さを区切った出力の中も見えるようにする
  node?.scrollIntoView({ block: "nearest", inline: "nearest" });
  const box = log.getBoundingClientRect();
  // 表示倍率（body の zoom）がかかっていても、スクロール量の単位に直す
  const scale = log.offsetHeight ? box.height / log.offsetHeight : 1;
  const r = rectOf(m);
  if (r.top < box.top + 48 * scale || r.bottom > box.bottom - 24 * scale) log.scrollTop += (r.top - box.top - box.height / 3) / (scale || 1);
}
