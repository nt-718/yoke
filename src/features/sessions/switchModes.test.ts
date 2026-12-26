import { describe, expect, it } from "vitest";
import { blockedMessage, canSwitchModel, effortCommand, effortLabel, modeLabel, modelCommand, showsMode } from "./switchModes";

describe("modelCommand", () => {
  it("only builds a command for known aliases", () => {
    expect(modelCommand("opus")).toBe("/model opus");
    expect(modelCommand("sonnet")).toBe("/model sonnet");
    expect(modelCommand("opus; rm -rf /")).toBeNull();
    expect(modelCommand("")).toBeNull();
  });
});

describe("canSwitchModel", () => {
  it("shows the model choice only when the session reports it (not for Codex, not while loading)", () => {
    expect(canSwitchModel({ supported: true, modelSwitch: true })).toBe(true);
    expect(canSwitchModel({ supported: false, modelSwitch: false })).toBe(false);
    expect(canSwitchModel({ supported: false })).toBe(false);
    expect(canSwitchModel(null)).toBe(false);
  });
});

describe("blockedMessage", () => {
  it("is null when switchable and explains each reason otherwise", () => {
    expect(blockedMessage({ supported: true, switchable: true })).toBeNull();
    for (const blocked of ["unknown", "launchedLoose", "outOfCycle", "noSignal"] as const) {
      expect(blockedMessage({ supported: true, switchable: false, blocked })).toBeTruthy();
    }
  });
});

describe("modeLabel", () => {
  it("falls back to the raw value", () => {
    expect(modeLabel("plan")).toContain("plan");
    expect(modeLabel("something")).toBe("something");
  });
});

describe("effort の切り替え（DEC-20261218-reasoning-effort）", () => {
  it("決まった値だけ /effort にする", () => {
    expect(effortCommand("xhigh")).toBe("/effort xhigh");
    expect(effortCommand("high; rm")).toBeNull();
    expect(effortCommand("")).toBeNull();
  });
});

describe("取れない値を仮の文字で出さない（DEC-20261223-hide-unknown-input-values）", () => {
  it("effort は、送った値 → 起動時の指定 → 既定", () => {
    expect(effortLabel("max", "high")).toBe("effort max");
    expect(effortLabel(null, "high")).toBe("effort high");
    expect(effortLabel(null, null)).toBe("effort 既定");
    expect(effortLabel(null, undefined)).toBe("effort 既定");
  });
  it("権限モードは、分かるまで出さない", () => {
    expect(showsMode({ supported: true, mode: "plan" })).toBe(true);
    // 切り替えられなくても、分かっていれば見せる
    expect(showsMode({ supported: true, mode: "bypassPermissions", switchable: false, blocked: "outOfCycle" })).toBe(true);
    expect(showsMode({ supported: true, mode: null, source: "unknown" })).toBe(false);
    expect(showsMode({ supported: false })).toBe(false);
    expect(showsMode(null)).toBe(false);
  });
});
