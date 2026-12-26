// ⌘F の検索バー（DEC-20261201-chat-terminal-search）。チャット・端末がそれぞれ検索できる場所（surface）を登録し、開くのは同時に1つだけ。
// 検索の語と指定は覚えておき、次に開いたときに選んだ状態で出す（アプリの実行中だけ）。
import { useEffect, type RefObject } from "react";
import { create } from "zustand";
import type { FindOptions } from "./match";

interface FindState extends FindOptions {
  /** 開いている場所 */
  open: string | null;
  /** 開き直すたびに増える（入力欄へ移り直す） */
  nonce: number;
  query: string;
  set: (p: Partial<FindOptions & { query: string }>) => void;
  close: () => void;
}

export const useFind = create<FindState>((set) => ({
  open: null,
  nonce: 0,
  query: "",
  caseSensitive: false,
  regex: false,
  set: (p) => set(p),
  close: () => set({ open: null }),
}));

const surfaces = new Map<string, HTMLElement>();
/** 検索を開く前にいた場所（閉じたら戻る） */
let before: HTMLElement | null = null;

/** 検索できる場所として登録する。外れたら検索も閉じる */
export function useFindSurface(key: string, ref: RefObject<HTMLElement | null>, enabled: boolean) {
  useEffect(() => {
    const el = ref.current;
    if (!enabled || !el) return;
    surfaces.set(key, el);
    return () => {
      surfaces.delete(key);
      if (useFind.getState().open === key) useFind.getState().close();
    };
  }, [key, enabled, ref]);
}

/** いちばん内側の場所を選ぶ（チャットの中の端末など） */
function innermost(match: (el: HTMLElement) => boolean): string | null {
  let found: { key: string; el: HTMLElement } | null = null;
  // 上に別のものを重ねて隠している会話（inert）は探さない
  for (const [key, el] of surfaces) if (!el.closest("[inert]") && match(el) && (!found || found.el.contains(el))) found = { key, el };
  return found?.key ?? null;
}

/** キーの受け先がある場所、なければフォーカス中のペインの検索を開く。開けたら true */
export function openFind(paneId: string | null): boolean {
  const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const pane = paneId ? document.querySelector(`[data-pane-id="${CSS.escape(paneId)}"]`) : null;
  const key = innermost((el) => !!active && el.contains(active)) ?? innermost((el) => !!pane && pane.contains(el));
  if (!key) return false;
  const s = useFind.getState();
  if (s.open !== key) before = active;
  useFind.setState({ open: key, nonce: s.nonce + 1 });
  return true;
}

/** 閉じて、開く前にいた場所へ戻る。戻れなければ fallback */
export function closeFind(fallback: () => void) {
  const back = before;
  before = null;
  useFind.getState().close();
  if (back && back.isConnected && back !== document.body) back.focus();
  else fallback();
}
