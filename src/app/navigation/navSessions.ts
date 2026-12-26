// サイドメニューのセッションを状態でまとめる（DEC-20261223-group-sidebar-sessions）。状態の分け方はダッシュボードの表と同じ（dashboard/groups.ts）。
import { sessionGroup } from "../../features/dashboard/groups";

type Row = Parameters<typeof sessionGroup>[0] & { taskId: string };

const waiting = (s: Row) => sessionGroup(s) === "attention";

/**
 * 1タスクにつき1行にする。同じタスクに対応待ちのセッションがあればそれを、なければ先に来たもの（最新）を出す。
 * 後から始めたセッションの陰に、答えを待っているセッションが隠れないようにする。
 */
export function onePerTask<T extends Row>(rows: T[]): T[] {
  const by = new Map<string, T>();
  for (const r of rows) {
    const cur = by.get(r.taskId);
    if (!cur || (!waiting(cur) && waiting(r))) by.set(r.taskId, r);
  }
  return [...by.values()];
}

export interface NavSections<T> {
  attention: T[];
  favorites: T[];
  live: T[];
  ended: T[];
}

/**
 * 節に分ける：対応待ち → お気に入り → 稼働中 → 終了。同じタスクは1か所にだけ出す。
 * お気に入りも、対応待ちの間は「対応待ち」に出す（答えたら「お気に入り」へ戻る）。節の中の並びは元のまま。
 */
export function navSections<T extends Row>(sessions: T[], favorites: T[]): NavSections<T> {
  const fav = onePerTask(favorites);
  const favTasks = new Set(fav.map((s) => s.taskId));
  const rest = onePerTask(sessions).filter((s) => !favTasks.has(s.taskId));
  const of = (g: ReturnType<typeof sessionGroup>) => rest.filter((s) => sessionGroup(s) === g);
  return { attention: [...fav, ...rest].filter(waiting), favorites: fav.filter((s) => !waiting(s)), live: of("live"), ended: of("ended") };
}
