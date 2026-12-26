import { describe, expect, it } from "vitest";
import { gateDetail, managedSessions, planChanges, request, runRole, sessionRoles, stepState, unmetText } from "./model";

describe("managed task view", () => {
  it("labels a shared conversation with the steps it actually handled", () => {
    const step = { agent: { name: "QA" }, attempts: [{ runId: "w" }] };
    const e = { steps: [step, step, { attempts: [] }], runs: [{ id: "w", sessionId: "s" }] };
    expect(runRole(e, "w")).toBe("工程1〜2 QA");
    expect(sessionRoles(e).get("s")).toBe("工程1〜2 QA");
  });

  it("sends the revision the person saw", () => {
    expect(request({ id: "exe_1", revision: 7 }, "r1", { decision: "approve" })).toEqual({ executionId: "exe_1", expectedRevision: 7, requestId: "r1", decision: "approve" });
  });

  it("lists added, changed and removed steps against the previous plan", () => {
    const s = (id: string, title = id) => ({ id, title, gates: [] });
    expect(planChanges(null, { steps: [s("S1")] })).toEqual([]);
    expect(planChanges({ steps: [s("S1"), s("S2"), s("S3")] }, { steps: [s("S1"), s("S2", "直す"), s("S4")] })).toEqual([
      { id: "S2", title: "直す", change: "changed" },
      { id: "S4", title: "S4", change: "added" },
      { id: "S3", title: "S3", change: "removed" },
    ]);
  });

  it("treats only unfinished runs' conversations as managed", () => {
    const list = [
      { state: "paused", parentSessionId: "s1", workerSessionIds: ["s2"] },
      { state: "completed", parentSessionId: "s3", workerSessionIds: ["s4"] },
    ];
    expect([...managedSessions(list)]).toEqual(["s1", "s2"]);
    expect(managedSessions(undefined).size).toBe(0);
  });

  it("doesn't show an earlier rejection while a new version waits for approval", () => {
    const reason = { unmet: [{ text: "承認待ち", detail: ["前の理由"] }, { text: "承認待ち", detail: [] }] };
    expect(unmetText({ state: "awaiting_approval", reason })).toBe("承認待ち");
    expect(unmetText({ state: "rework", reason: { unmet: [reason.unmet[0]] } })).toBe("承認待ち: 前の理由");
  });

  it("describes checks and keeps unknown states visible", () => {
    expect(gateDetail({ kind: "check", check: { type: "columns", columns: ["項目", "価格"] } })).toBe("列：項目・価格");
    expect(gateDetail({ kind: "approval", text: "見出し" })).toBe("見出し");
    expect(stepState("something").label).toBe("something");
  });
});
