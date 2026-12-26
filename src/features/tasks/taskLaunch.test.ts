import { beforeAll, describe, expect, it } from "vitest";
import { setLang } from "../../shared/i18n";
import { EMPTY_LAUNCH, launchFields, launchPatch, launchSummary, sameLaunch } from "./taskLaunch";

beforeAll(() => setLang("ja"));

describe("taskLaunch", () => {
  it("保存した値（null・欠け）を欄の値にする", () => {
    expect(launchFields(null)).toEqual(EMPTY_LAUNCH);
    expect(launchFields({ model: "opus" })).toEqual({ profileId: "", model: "opus", permissionMode: "", effort: "" });
  });
  it("すべて既定なら保存しない。Codex はモデル・モードを外す", () => {
    expect(launchPatch(EMPTY_LAUNCH, false)).toBeNull();
    expect(launchPatch({ profileId: "", model: "opus", permissionMode: "plan", effort: "high" }, false)).toEqual({ profileId: null, model: "opus", permissionMode: "plan", effort: "high" });
    expect(launchPatch({ profileId: "p", model: "opus", permissionMode: "plan", effort: "max" }, true)).toEqual({ profileId: "p", model: null, permissionMode: null, effort: null });
    expect(launchPatch({ profileId: "", model: "opus", permissionMode: "", effort: "low" }, true)).toBeNull();
  });
  it("要約は既定の中身も出す。Codex はエージェントだけ", () => {
    expect(launchSummary(EMPTY_LAUNCH, { agentName: null, defaultModel: "sonnet", codex: false })).toBe("エージェントなし · 既定のモデル（sonnet） · 既定のモード");
    expect(launchSummary({ profileId: "p", model: "opus", permissionMode: "plan", effort: "" }, { agentName: "レビュー係", defaultModel: "sonnet", codex: false })).toBe("レビュー係 · opus · 計画（plan）");
    expect(launchSummary({ profileId: "p", model: "opus", permissionMode: "plan", effort: "xhigh" }, { agentName: "レビュー係", defaultModel: "sonnet", codex: false })).toBe("レビュー係 · opus · 計画（plan） · effort xhigh");
    expect(launchSummary(EMPTY_LAUNCH, { agentName: "codex係", defaultModel: null, codex: true })).toBe("codex係");
  });
  it("同じ設定か", () => {
    expect(sameLaunch(EMPTY_LAUNCH, { ...EMPTY_LAUNCH })).toBe(true);
    expect(sameLaunch(EMPTY_LAUNCH, { ...EMPTY_LAUNCH, model: "opus" })).toBe(false);
  });
});
