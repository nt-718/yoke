// チャットのブックマーク（DEC-20261218-chat-bookmarks）：発言に付けた印の読み書きと、別の画面から発言へ飛ぶ合図。
// 印は yoke の DB にだけ持つ（会話ログは変えない）。会話（yoke のセッション）単位なので、再開した run でも同じ印が出る。
import { useEffect, useState } from "react";
import { create } from "zustand";
import { call, onDomainChanged } from "../../../shared/api/ipc";
import { toastError } from "../../../shared/notify";
import { tr } from "../../../shared/i18n";

export interface Bookmark {
  id: string;
  sessionId: string;
  itemId: string;
  role: "user" | "assistant";
  excerpt: string;
  itemTs: string | null;
  createdAt: string;
  taskId: string;
  sessionTitle: string | null;
  taskTitle: string;
  projectId: string;
  /** その会話のいちばん新しい run（開くときに使う） */
  runId: string | null;
}

/** 一覧の見出し：要約がなければ発言の種類 */
export function bookmarkLabel(b: Pick<Bookmark, "excerpt" | "role">): string {
  return b.excerpt.trim() || (b.role === "user" ? tr("（自分の発言）", "(your message)") : tr("（返答）", "(reply)"));
}

/** 項目 ID → 印。同じ発言に2つは付かない（DB で一意） */
export function byItem(list: Bookmark[]): Map<string, Bookmark> {
  return new Map(list.map((b) => [b.itemId, b]));
}

/** 印の一覧を読む。filter は runId か taskId。変更の知らせで読み直す */
export function useBookmarks(filter: { runId: string } | { taskId: string } | null): { list: Bookmark[]; reload: () => void } {
  const key = filter ? JSON.stringify(filter) : "";
  const [list, setList] = useState<Bookmark[]>([]);
  const [n, setN] = useState(0);
  useEffect(() => {
    if (!key) {
      setList([]);
      return;
    }
    let stopped = false;
    const load = () =>
      call<Bookmark[]>("bookmark_list", { filter: JSON.parse(key) })
        .then((r) => !stopped && setList(r))
        // 読めないとき（会話の削除の直後など）は空のまま。押した操作ではないのでトーストは出さない
        .catch(() => !stopped && setList([]));
    void load();
    const off = onDomainChanged((entity) => {
      if (entity === "bookmark") void load();
    });
    return () => {
      stopped = true;
      off();
    };
  }, [key, n]);
  return { list, reload: () => setN((x) => x + 1) };
}

/** 印を付ける・外す（押した操作なので失敗はトーストに出す。DEC-20261212-toast-failed-actions） */
export function toggleBookmark(runId: string, itemId: string, current: Bookmark | undefined): Promise<unknown> {
  const p = current ? call("bookmark_remove", { id: current.id }) : call("bookmark_add", { runId, itemId });
  return p.catch(toastError);
}

/** 別の画面（タスクの一覧）から、開いたチャットのその発言へ飛ぶ合図。チャットが読み込めたら1回だけ使う */
interface JumpState {
  jump: { runId: string; itemId: string; seq: number } | null;
  request: (runId: string, itemId: string) => void;
  done: (seq: number) => void;
}
let seq = 0;
export const useBookmarkJump = create<JumpState>((set, get) => ({
  jump: null,
  request: (runId, itemId) => set({ jump: { runId, itemId, seq: ++seq } }),
  done: (s) => {
    if (get().jump?.seq === s) set({ jump: null });
  },
}));
