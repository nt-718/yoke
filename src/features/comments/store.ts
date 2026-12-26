// Markdownへのコメント（DEC-20261204-markdown-comments）の置き場。送り先ごと（セッションの入力欄・計画の確認カード）に分けて持つ。
// 下書きと同じく、アプリの実行中だけメモリに保持する（画面・ペインを移っても消さない。保存はしない）。
import { create } from "zustand";
import { newCommentId, type CommentSource, type LineSide, type MdComment } from "./model";

export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** 選んだ文字から作る、まだ書いていないコメント */
export interface Draft {
  source: CommentSource;
  quote: string;
  lines: [number, number] | null;
  side?: LineSide;
}

/** 選択のそばに出す［コメント］ */
export interface Offer extends Draft {
  box: string;
  rect: Rect;
}

/** 書いている・直しているコメント。id が null なら新しいもの */
export interface Editing extends Draft {
  box: string;
  id: string | null;
  note: string;
  rect: Rect;
}

interface State {
  boxes: Record<string, MdComment[]>;
  offer: Offer | null;
  editing: Editing | null;
  setOffer: (o: Offer | null) => void;
  setEditing: (e: Editing | null) => void;
  save: (box: string, id: string | null, d: Draft, note: string) => void;
  remove: (box: string, ids: string[]) => void;
  /** 送り先を替える（ファイル表示・差分）。source.key が一致するものを移し、見出しの名前（label）を付け直す */
  move: (from: string, to: string, sourceKey: string, label: string) => void;
}

function put(boxes: Record<string, MdComment[]>, box: string, list: MdComment[]): Record<string, MdComment[]> {
  const next = { ...boxes };
  if (list.length) next[box] = list;
  else delete next[box];
  return next;
}

export const useComments = create<State>((set) => ({
  boxes: {},
  offer: null,
  editing: null,
  setOffer: (offer) => set({ offer }),
  setEditing: (editing) => set({ editing, offer: null }),
  save: (box, id, d, note) =>
    set((s) => {
      const list = s.boxes[box] ?? [];
      const next = id && list.some((c) => c.id === id) ? list.map((c) => (c.id === id ? { ...c, note } : c)) : [...list, { id: newCommentId(), source: d.source, quote: d.quote, lines: d.lines, side: d.side, note }];
      return { boxes: put(s.boxes, box, next) };
    }),
  remove: (box, ids) =>
    set((s) => ({
      boxes: put(
        s.boxes,
        box,
        (s.boxes[box] ?? []).filter((c) => !ids.includes(c.id)),
      ),
      editing: s.editing && s.editing.box === box && s.editing.id && ids.includes(s.editing.id) ? null : s.editing,
    })),
  move: (from, to, sourceKey, label) =>
    set((s) => {
      if (from === to) return {};
      const moving = (s.boxes[from] ?? []).filter((c) => c.source.key === sourceKey).map((c) => ({ ...c, source: { ...c.source, label } }));
      if (moving.length === 0) return {};
      const boxes = put(
        s.boxes,
        from,
        (s.boxes[from] ?? []).filter((c) => c.source.key !== sourceKey),
      );
      return { boxes: put(boxes, to, [...(boxes[to] ?? []), ...moving]) };
    }),
}));

export const runBox = (runId: string) => `run:${runId}`;
export const planBox = (runId: string, approvalId: string) => `plan:${runId}:${approvalId}`;

const NONE: MdComment[] = [];

/** 送り先のコメント（なければ空の配列。同じ参照を返して描き直しを増やさない） */
export function useBoxComments(box: string | null): MdComment[] {
  return useComments((s) => (box ? (s.boxes[box] ?? NONE) : NONE));
}
