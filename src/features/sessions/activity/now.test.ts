import { describe, expect, it } from "vitest";
import { elapsedSec, stepKey, stepText, type NowStep } from "./now";

const tool = (over: Partial<Extract<NowStep, { kind: "tool" }>> = {}): NowStep => ({ kind: "tool", name: "Bash", title: "npm test", since: "2026-12-02T10:00:00.000Z", others: 0, ...over });

describe("stepText", () => {
  it("shows the tool name and what it works on", () => {
    expect(stepText(tool())).toEqual({ head: "Bash", detail: "npm test", full: "Bash npm test" });
  });
  it("shows only the file name for file tools, keeping the full path for the tooltip", () => {
    const t = stepText(tool({ name: "Edit", title: "/Users/me/repo/src/auth/session.ts" }));
    expect(t.detail).toBe("session.ts");
    expect(t.full).toBe("Edit /Users/me/repo/src/auth/session.ts");
    // ファイル以外のツールはパスを縮めない
    expect(stepText(tool({ title: "cat /etc/hosts" })).detail).toBe("cat /etc/hosts");
  });
  it("counts other tools running at the same time", () => {
    expect(stepText(tool({ others: 2 })).detail).toMatch(/2/);
  });
  it("shows thinking without detail", () => {
    const t = stepText({ kind: "thinking", since: null });
    expect(t.detail).toBe("");
    expect(t.head).toBe(t.full);
  });
});

describe("stepKey", () => {
  it("changes when the step changes, not when time passes", () => {
    expect(stepKey(tool())).toBe(stepKey(tool()));
    expect(stepKey(tool())).not.toBe(stepKey(tool({ title: "npm run lint" })));
    expect(stepKey(tool())).not.toBe(stepKey(tool({ since: "2026-12-02T10:00:05.000Z" })));
    expect(stepKey({ kind: "thinking", since: "a" })).not.toBe(stepKey({ kind: "thinking", since: "b" }));
  });
});

describe("elapsedSec", () => {
  it("counts whole seconds since the step started", () => {
    const t = Date.parse("2026-12-02T10:00:00.000Z");
    expect(elapsedSec("2026-12-02T10:00:00.000Z", t + 12_900)).toBe(12);
  });
  it("is null when the time is unknown, and never negative", () => {
    expect(elapsedSec(null, 0)).toBeNull();
    expect(elapsedSec("not a time", 0)).toBeNull();
    expect(elapsedSec("2026-12-02T10:00:10.000Z", Date.parse("2026-12-02T10:00:00.000Z"))).toBe(0);
  });
});
