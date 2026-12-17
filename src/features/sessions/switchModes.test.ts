import { describe, expect, it } from "vitest";
import { blockedMessage, canSwitchModel, effortCommand, modeLabel, modelCommand } from "./switchModes";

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

describe("effort の切り替え（DEC-205）", () => {
  it("決まった値だけ /effort にする", () => {
    expect(effortCommand("xhigh")).toBe("/effort xhigh");
    expect(effortCommand("high; rm")).toBeNull();
    expect(effortCommand("")).toBeNull();
  });
});
