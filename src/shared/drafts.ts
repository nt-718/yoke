// 編集中の下書きと、画面ごとの選択状態（選択中の項目・タブ・絞り込み）。
// 承認待ちへの対応で画面を頻繁に往復しても編集を失わないよう、アプリの実行中はメモリに保持する。
// 本文はlocalStorageへ保存しない（DEC-20261126-non-terminal-panesと同じ方針）。終了時は未保存の下書きを確認する（DEC-20261126-keep-drafts-and-selection）。
import { useCallback } from "react";
import { create } from "zustand";
import type { Screen } from "./store";

export interface Draft<T = any> {
  value: T;
  /** 編集を始めたときの版。保存時の競合検出と「別の場所で更新」の表示に使う */
  baseRevision: number | null;
  baseHash: string | null;
  /** 一覧・ナビ・終了確認での表示名 */
  label: string;
  screen: Screen;
}

interface DraftState {
  drafts: Record<string, Draft>;
  view: Record<string, unknown>;
  put: (key: string, draft: Draft) => void;
  drop: (key: string) => void;
  setView: (key: string, value: unknown) => void;
}

export const useDrafts = create<DraftState>((set) => ({
  drafts: {},
  view: {},
  put: (key, draft) => set((s) => ({ drafts: { ...s.drafts, [key]: draft } })),
  drop: (key) =>
    set((s) => {
      if (!(key in s.drafts)) return s;
      const drafts = { ...s.drafts };
      delete drafts[key];
      return { drafts };
    }),
  setView: (key, value) => set((s) => (s.view[key] === value ? s : { view: { ...s.view, [key]: value } })),
}));

/** useStateと同じ使い方で、画面を離れても値を保持する（アプリ終了まで）。 */
export function useViewState<T>(key: string, initial: T): [T, (v: T) => void] {
  const stored = useDrafts((s) => s.view[key]) as T | undefined;
  const setView = useDrafts((s) => s.setView);
  const set = useCallback((v: T) => setView(key, v), [key, setView]);
  return [stored === undefined ? initial : stored, set];
}

/** 画面ごとの未保存の下書き数（ナビの表示用）。 */
export function useDraftCount(screen: Screen): number {
  return useDrafts((s) => Object.values(s.drafts).filter((d) => d.screen === screen).length);
}

/** 2つのフォームが同じ内容か（キーの順序に依存しない浅い比較）。 */
export function sameFields(a: Record<string, unknown> | null | undefined, b: Record<string, unknown> | null | undefined): boolean {
  if (!a || !b) return a === b;
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const k of keys) {
    const x = a[k];
    const y = b[k];
    if (x === y) continue;
    if (Array.isArray(x) && Array.isArray(y) && x.length === y.length && x.every((v, i) => v === y[i])) continue;
    if (x && y && typeof x === "object" && typeof y === "object" && !Array.isArray(x) && !Array.isArray(y) && sameFields(x as any, y as any)) continue;
    return false;
  }
  return true;
}
