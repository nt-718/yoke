import { createContext, useContext, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useDragRegion } from "../navigation/store";

/**
 * ページの見出し行の置き場所（DEC-20261204-single-header-row）。ペインで描くページは、見出し行をペインの見出し行へ描いて1行にまとめる。
 * undefined はペインの外（自分で行を描く）、null は置き場所の準備中（何も描かない）。
 */
export const PageHeadSlot = createContext<HTMLElement | null | undefined>(undefined);

/** 画面の見出し行（ボタン・絞り込み）。タイトルバーを隠しているときは空いた部分でウィンドウを動かせる（DEC-20261128-hide-window-buttons） */
export function PageHead({ children }: { children: ReactNode }) {
  const slot = useContext(PageHeadSlot);
  const drag = useDragRegion();
  if (slot !== undefined) return slot ? createPortal(children, slot) : null;
  return (
    <div className="page-head" {...drag}>
      {children}
    </div>
  );
}
