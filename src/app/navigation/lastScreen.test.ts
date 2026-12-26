import { describe, expect, it } from "vitest";
import { restorableRoute } from "./lastScreen";

describe("restorableRoute", () => {
  it("一覧の画面はそのまま戻す（ID は持たない）", () => {
    expect(restorableRoute({ screen: "workspace" })).toEqual({ screen: "workspace" });
    expect(restorableRoute({ screen: "settings", id: "cli" })).toEqual({ screen: "settings" });
  });
  it("個別のプロジェクト・タスクは一覧へ、セッションはワークスペースへ", () => {
    expect(restorableRoute({ screen: "task", id: "tsk_1" })).toEqual({ screen: "projects" });
    expect(restorableRoute({ screen: "project", id: "prj_1" })).toEqual({ screen: "projects" });
    expect(restorableRoute({ screen: "session", id: "run_1" })).toEqual({ screen: "workspace" });
  });
  it("知らない値・空はダッシュボード", () => {
    expect(restorableRoute(null)).toEqual({ screen: "dashboard" });
    expect(restorableRoute({ screen: "nope" as any })).toEqual({ screen: "dashboard" });
  });
});
