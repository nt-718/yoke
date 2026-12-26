// サイドメニューのセッションを状態でまとめる（DEC-20261223-group-sidebar-sessions）。状態の分け方はダッシュボードの表と同じ（dashboard/groups.ts）。
import { sessionGroup, type SessionGroup } from "../../features/dashboard/groups";
import type { ActiveWork } from "../../features/executions/active";

type Row = Parameters<typeof sessionGroup>[0] & { taskId: string; managedWorker?: number | boolean };

const waiting = (s: Row) => sessionGroup(s) === "attention";

/**
 * 1タスクにつき1行にする。同じタスクに対応待ちのセッションがあればそれを、なければ先に来たもの（最新）を出す。
 * 後から始めたセッションの陰に、答えを待っているセッションが隠れないようにする。
 * 任せた作業の担当（DEC-20261226-task-orchestration）が動いている間も、動いているまとめ役があればそれを出す。担当は、対応待ちのときだけ前に出る。
 */
export function onePerTask<T extends Row>(rows: T[]): T[] {
  const by = new Map<string, T>();
  for (const r of rows) {
    const cur = by.get(r.taskId);
    const parent = !!cur?.managedWorker && !r.managedWorker && sessionGroup(r) === "live";
    if (!cur || (!waiting(cur) && (waiting(r) || parent))) by.set(r.taskId, r);
  }
  return [...by.values()];
}

export interface NavSections<T> {
  attention: T[];
  favorites: T[];
  live: T[];
  ended: T[];
}

/** 任せたタスクの分け方（DEC-20261226-hand-off）：返事を待っていれば対応待ち。進んでいる間は、まとめ役が応答を終えていても稼働中 */
export function rowGroup(s: Row, work?: ActiveWork | null): SessionGroup {
  const own = sessionGroup(s);
  if (!work || own === "attention") return own;
  if (work.waitingFor) return "attention";
  return work.state === "paused" ? own : "live";
}

/**
 * 節に分ける：対応待ち → お気に入り → 稼働中 → 終了。同じタスクは1か所にだけ出す。
 * お気に入りも、対応待ちの間は「対応待ち」に出す（答えたら「お気に入り」へ戻る）。節の中の並びは元のまま。
 */
export function navSections<T extends Row>(sessions: T[], favorites: T[], work: Map<string, ActiveWork> = new Map()): NavSections<T> {
  const group = (s: T) => rowGroup(s, work.get(s.taskId));
  const waits = (s: T) => group(s) === "attention";
  const fav = onePerTask(favorites);
  const favTasks = new Set(fav.map((s) => s.taskId));
  const rest = onePerTask(sessions).filter((s) => !favTasks.has(s.taskId));
  const of = (g: SessionGroup) => rest.filter((s) => group(s) === g);
  return { attention: [...fav, ...rest].filter(waits), favorites: fav.filter((s) => !waits(s)), live: of("live"), ended: of("ended") };
}
