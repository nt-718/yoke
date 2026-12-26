import { describe, expect, it } from "vitest";
import { applyPlaybook, EMPTY_PLAYBOOK, EMPTY_STEP, formOf, samePlaybook } from "./model";

describe("playbook form", () => {
  it("reads a saved playbook and compares steps in order", () => {
    const f = formOf({ name: "バグ修正", steps: [{ text: "再現する", skillId: "s1", doneWhen: "失敗する", skill: "debug" }, { text: "直す" }], profileId: null });
    expect(f.steps).toEqual([
      { ...EMPTY_STEP, text: "再現する", skillId: "s1", doneWhen: "失敗する" },
      { ...EMPTY_STEP, text: "直す" },
    ]);
    expect(f.profileId).toBe("");
    expect(samePlaybook(f, { ...f, steps: f.steps.map((s) => ({ ...s })) })).toBe(true);
    expect(samePlaybook(f, { ...f, steps: [f.steps[1], f.steps[0]] })).toBe(false);
    expect(samePlaybook(EMPTY_PLAYBOOK, null)).toBe(false);
  });

  it("keeps step IDs, gates and agents through the form", () => {
    const step = { id: "S1", text: "表を作る", skillId: null, doneWhen: "", optional: true, output: "比較表", profileId: "p1", gates: [{ id: "g1", kind: "check", check: { type: "columns", columns: ["項目"] } }, { id: "g2", kind: "approval", text: "見出し" }] };
    const f = formOf({ name: "比較", steps: [step] });
    expect(f.steps[0]).toMatchObject({ id: "S1", optional: true, output: "比較表", profileId: "p1", gates: [{ id: "g1", kind: "check", check: { type: "columns", columns: ["項目"] } }, { id: "g2", text: "見出し", check: null }] });
    const gates = f.steps[0].gates;
    expect(samePlaybook(f, { ...f, steps: [{ ...f.steps[0], gates: [gates[0]] }] })).toBe(false);
    // 前の版の書きかけ（項目がない）も、比べて落ちない
    const { gates: _g, optional: _o, output: _t, profileId: _p, id: _i, ...old } = EMPTY_STEP;
    expect(samePlaybook(EMPTY_PLAYBOOK, { ...EMPTY_PLAYBOOK, steps: [old as any] })).toBe(true);
  });

  it("fills the request and agent only when they are empty", () => {
    const base = { objective: "", launch: { profileId: "", model: "", permissionMode: "" } };
    const b = { request: "直す不具合：", profileId: "p1", profileName: "実装" };
    expect(applyPlaybook(base, b)).toMatchObject({ objective: "直す不具合：", launch: { profileId: "p1" } });
    expect(applyPlaybook({ ...base, objective: "書きかけ", launch: { ...base.launch, profileId: "p2" } }, b)).toMatchObject({ objective: "書きかけ", launch: { profileId: "p2" } });
    // アーカイブしたエージェント（名前が取れない）は入れない
    expect(applyPlaybook(base, { ...b, profileName: null }).launch.profileId).toBe("");
    expect(applyPlaybook(base, null)).toBe(base);
  });
});
