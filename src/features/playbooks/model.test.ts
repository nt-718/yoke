import { describe, expect, it } from "vitest";
import { applyPlaybook, EMPTY_PLAYBOOK, formOf, samePlaybook } from "./model";

describe("playbook form", () => {
  it("reads a saved playbook and compares steps in order", () => {
    const f = formOf({ name: "バグ修正", steps: [{ text: "再現する", skillId: "s1", doneWhen: "失敗する", skill: "debug" }, { text: "直す" }], profileId: null });
    expect(f.steps).toEqual([
      { text: "再現する", skillId: "s1", doneWhen: "失敗する" },
      { text: "直す", skillId: "", doneWhen: "" },
    ]);
    expect(f.profileId).toBe("");
    expect(samePlaybook(f, { ...f, steps: f.steps.map((s) => ({ ...s })) })).toBe(true);
    expect(samePlaybook(f, { ...f, steps: [f.steps[1], f.steps[0]] })).toBe(false);
    expect(samePlaybook(EMPTY_PLAYBOOK, null)).toBe(false);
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
