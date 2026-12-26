// ダッシュボードの絞り込み（DEC-20261213-dashboard-filters）。表示の文言はここで決めない（呼ぶ側で tr する）。
// 画面の中だけで覚える（保存しない）。ページを離れて戻っても、アプリを閉じるまでは選んだままにする（docs/02 S01「フィルタは画面内で保持する」）。
import { create } from "zustand";

export type RangeKey = "today" | "7d" | "30d";
export type SessionSort = "updated" | "tokens";

interface DashboardFilters {
  /** セッション表の期間。セッション表だけに効く（件数・一覧は「いま」のもの） */
  range: RangeKey;
  /** プロジェクト・CLI はページ全体（件数カード・対応待ち・レビュー待ち・セッション・重い会話）に効く。"" はすべて */
  projectId: string;
  adapter: string;
  sort: SessionSort;
  set: (patch: Partial<Omit<DashboardFilters, "set" | "clearScope">>) => void;
  /** プロジェクト・CLI の絞り込みを戻す */
  clearScope: () => void;
}

export const useDashboardFilters = create<DashboardFilters>((set) => ({
  range: "today",
  projectId: "",
  adapter: "",
  sort: "updated",
  set: (patch) => set(patch),
  clearScope: () => set({ projectId: "", adapter: "" }),
}));

/** セッション表が0件のときに出すもの。絞り込みで0件なら戻す操作、期間が短いなら広げる操作、どちらでもなければ新しい作業 */
export type SessionsEmpty = "scoped" | "short-range" | "none";

export function sessionsEmptyKind(f: { range: RangeKey; projectId: string; adapter: string }): SessionsEmpty {
  if (f.projectId || f.adapter) return "scoped";
  if (f.range !== "30d") return "short-range";
  return "none";
}
