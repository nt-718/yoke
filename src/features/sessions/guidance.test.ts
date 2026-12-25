import { describe, expect, it } from "vitest";
import { countsLabel, focusText, planLine, planProgress, type Guidance } from "./guidance";

const base: Guidance = { runId: "r", adapter: "claude_code", focus: null, agent: null, knowledge: [], skills: [], instructions: [] };

describe("focusText", () => {
  it("is null outside a working folder and says when the focus is empty or the file is missing", () => {
    expect(focusText(base)).toBeNull();
    expect(focusText({ ...base, focus: { file: "f", exists: true, text: "  #5 直す " } })).toBe("#5 直す");
    expect(focusText({ ...base, focus: { file: "f", exists: true, text: "" } })).toMatch(/未設定|Not set/);
    expect(focusText({ ...base, focus: { file: "f", exists: false, text: "" } })).toMatch(/TASK\.md/);
  });
});

describe("countsLabel", () => {
  it("keeps zero apart from not reported", () => {
    const k = { id: "k", title: "t", layer: "common", delivery: "always" };
    expect(countsLabel({ ...base, knowledge: [k, k], skills: ["s"], instructions: [] })).toMatch(/2.*1.*0/);
    const codex = countsLabel({ ...base, adapter: "codex", skills: null, instructions: null });
    expect(codex).toMatch(/0.*—.*—/);
  });
});

describe("planLine", () => {
  const plan = (now: string[], next: string[], done: string[], exists = true) => ({ ...base, plan: { file: "f", exists, now, next, done } });
  it("is null outside a working folder", () => {
    expect(planLine(base)).toBeNull();
    expect(planLine({ ...base, plan: null })).toBeNull();
  });
  it("shows what is being done now and how many are left", () => {
    expect(planLine(plan(["テストを書く"], ["直す", "通す"], ["読む"]))).toEqual({ label: expect.stringMatching(/今|Now/), text: "テストを書く", left: 2 });
    expect(planLine(plan([], ["直す"], []))).toMatchObject({ text: "直す", left: 1 });
  });
  it("tells a blank plan, a finished plan and a missing file apart", () => {
    expect(planLine(plan([], [], []))?.text).toMatch(/まだ|Not yet/);
    expect(planLine(plan([], [], ["読む"]))?.text).toMatch(/すべて済み|All done/);
    expect(planLine(plan([], [], [], false))?.text).toMatch(/ファイルなし|No file/);
  });
});

describe("planProgress", () => {
  it("is null while nothing is written, so a screen can leave the line out", () => {
    expect(planProgress([], [], 0)).toBeNull();
    expect(planProgress(["a"], ["b"], 3)).toMatchObject({ text: "a", left: 1 });
    expect(planProgress([], [], 2)).toMatchObject({ left: 0 });
  });
});
