// ダッシュボードのセッション表を状態でまとめる（DEC-20261210-dashboard-visual-hierarchy）。表示の文言はここで決めない（呼ぶ側で tr する）。

export type SessionGroup = "attention" | "live" | "ended";

export const GROUP_ORDER: SessionGroup[] = ["attention", "live", "ended"];

const LIVE = ["starting", "running", "stopping"];
const WAITING = ["awaiting_approval", "awaiting_input"];

/** 対応待ち（承認・入力を求めている）→ 稼働中 → 終了。終わったプロセスの古い活動では対応待ちにしない */
export function sessionGroup(s: { processState?: string | null; activityState?: string | null; openApprovals?: number | null }): SessionGroup {
  const live = LIVE.includes(s.processState ?? "");
  if ((s.openApprovals ?? 0) > 0) return "attention";
  if (live && WAITING.includes(s.activityState ?? "")) return "attention";
  return live ? "live" : "ended";
}

/** 並び順を保ったまま、空でないグループだけを決まった順に返す。of：分け方（任せた作業の会話は、作業の状態で分ける） */
export function groupSessions<T extends Parameters<typeof sessionGroup>[0]>(rows: T[], of: (r: T) => SessionGroup = sessionGroup): { group: SessionGroup; rows: T[] }[] {
  const by: Record<SessionGroup, T[]> = { attention: [], live: [], ended: [] };
  for (const r of rows) by[of(r)].push(r);
  return GROUP_ORDER.filter((g) => by[g].length > 0).map((g) => ({ group: g, rows: by[g] }));
}
