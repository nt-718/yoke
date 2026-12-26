// チャットの検索（DEC-20261201-chat-terminal-search）。閉じているツールの出力・思考にも一致を数え、移ったときに開く。
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { buildPattern, step } from "./match";
import { clearPaint, findInItems, paint, rectOf, scrollTo, type FindItem, type FindMatch } from "./dom";
import { FindBar, type FindResult } from "./FindBar";
import { closeFind, useFind } from "./store";

const NONE: FindResult = { index: -1, count: 0, limited: false };

interface Anchor {
  itemId: string;
  nth: number;
  order: number;
}

/**
 * log：スクロールする要素。hiddenText：項目の、閉じていて画面に出ていない文（開いていれば null）。
 * version：会話が変わったら増える値。reveal：項目を開く。
 */
export function ChatFind({ log, version, hiddenText, reveal, focusBack }: { log: RefObject<HTMLElement | null>; version: unknown; hiddenText: (id: string, el: HTMLElement) => string | null; reveal: (id: string) => void; focusBack: () => void }) {
  const { query, caseSensitive, regex } = useFind();
  const [result, setResult] = useState<FindResult>(NONE);
  const pattern = buildPattern(query, { caseSensitive, regex });
  const invalid = query !== "" && !pattern;
  const anchor = useRef<Anchor | null>(null);
  const hidden = useRef(hiddenText);
  hidden.current = hiddenText;

  const search = useCallback((): { matches: FindMatch[]; limited: boolean } => {
    const p = buildPattern(query, { caseSensitive, regex });
    if (!p || !log.current) return { matches: [], limited: false };
    const items: FindItem[] = Array.from(log.current.querySelectorAll<HTMLElement>("[data-find-id]")).map((el) => {
      const id = el.dataset.findId!;
      return { id, el, hidden: hidden.current(id, el) };
    });
    return findInItems(items, p);
  }, [query, caseSensitive, regex, log]);

  const show = useCallback(
    (r: { matches: FindMatch[]; limited: boolean }, index: number, scroll: boolean) => {
      const m = r.matches[index];
      anchor.current = m ? { itemId: m.itemId, order: m.order, nth: r.matches.slice(0, index).filter((x) => x.itemId === m.itemId).length } : null;
      paint(r.matches, index);
      if (m && scroll && log.current) scrollTo(log.current, m);
      setResult({ index, count: r.matches.length, limited: r.limited });
    },
    [log],
  );

  const locate = (ms: FindMatch[]): number => {
    const a = anchor.current;
    if (!a) return -1;
    let nth = 0;
    for (let i = 0; i < ms.length; i++) if (ms[i].itemId === a.itemId && nth++ === a.nth) return i;
    return -1;
  };

  // 語・指定を変えたら、今見えている範囲の一番下の一致から（新しいものから遡る）。なければその下
  useEffect(() => {
    const r = search();
    const bottom = log.current?.getBoundingClientRect().bottom ?? 0;
    let i = r.matches.length - 1;
    while (i > 0 && rectOf(r.matches[i]).top > bottom) i--;
    show(r, r.matches.length ? i : -1, true);
  }, [search, show, log]);

  // 会話が増えても、選んでいる一致のまま（スクロールしない）
  useLayoutEffect(() => {
    if (!query) return;
    const r = search();
    show(r, locate(r.matches), false);
  }, [version]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => clearPaint, []);

  const move = (dir: 1 | -1) => {
    const r = search();
    const at = locate(r.matches);
    // 今の一致が閉じた項目の中なら、移らずにそこを開く
    const index = at >= 0 && !r.matches[at].range ? at : at >= 0 || !anchor.current ? step(at, r.matches.length, dir) : beside(r.matches, anchor.current.order, dir);
    const m = r.matches[index];
    if (!m) return show(r, -1, false);
    if (m.range) return show(r, index, true);
    // 閉じている項目：開いてから、その中の一致へ移る
    reveal(m.itemId);
    requestAnimationFrame(() => {
      const opened = search();
      const inItem = opened.matches.map((x, i) => ({ x, i })).filter(({ x }) => x.itemId === m.itemId && x.range);
      // 描かれている中に見つからない（省略されている等）ときは、その項目を示す
      const to = inItem.length ? inItem[dir === 1 ? 0 : inItem.length - 1].i : opened.matches.findIndex((x) => x.itemId === m.itemId);
      if (to >= 0) return show(opened, to, true);
      anchor.current = { itemId: m.itemId, order: m.order, nth: 0 };
      paint([m], 0);
      if (log.current) scrollTo(log.current, m);
      setResult({ index: -1, count: opened.matches.length, limited: opened.limited });
    });
  };

  return <FindBar result={result} invalid={invalid} onStep={move} onClose={() => closeFind(focusBack)} />;
}

/** 選んでいた一致がなくなったとき：その項目の次／前の一致 */
function beside(ms: FindMatch[], order: number, dir: 1 | -1): number {
  if (ms.length === 0) return -1;
  if (dir === 1) {
    const i = ms.findIndex((m) => m.order > order);
    return i >= 0 ? i : 0;
  }
  for (let i = ms.length - 1; i >= 0; i--) if (ms[i].order < order) return i;
  return ms.length - 1;
}
