import { beforeEach, describe, expect, it } from "vitest";
import { sessionsEmptyKind, useDashboardFilters } from "./filters";

describe("ダッシュボードの絞り込み（DEC-20261213-dashboard-filters）", () => {
  beforeEach(() => useDashboardFilters.setState({ range: "today", projectId: "", adapter: "", sort: "updated" }));

  it("0件の理由：プロジェクト・CLI で絞っていれば、それを戻す操作を出す", () => {
    expect(sessionsEmptyKind({ range: "30d", projectId: "p1", adapter: "" })).toBe("scoped");
    expect(sessionsEmptyKind({ range: "today", projectId: "", adapter: "codex" })).toBe("scoped");
  });

  it("0件の理由：絞っていなくて期間が短ければ、期間を広げる操作を出す", () => {
    expect(sessionsEmptyKind({ range: "today", projectId: "", adapter: "" })).toBe("short-range");
    expect(sessionsEmptyKind({ range: "7d", projectId: "", adapter: "" })).toBe("short-range");
    expect(sessionsEmptyKind({ range: "30d", projectId: "", adapter: "" })).toBe("none");
  });

  it("選んだ絞り込みは画面を作り直しても残り、clearScope でプロジェクト・CLI だけ戻る", () => {
    useDashboardFilters.getState().set({ range: "7d", projectId: "p1", adapter: "codex", sort: "tokens" });
    expect(useDashboardFilters.getState()).toMatchObject({ range: "7d", projectId: "p1", adapter: "codex", sort: "tokens" });
    useDashboardFilters.getState().clearScope();
    expect(useDashboardFilters.getState()).toMatchObject({ range: "7d", projectId: "", adapter: "", sort: "tokens" });
  });
});
