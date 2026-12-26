import { describe, expect, it } from "vitest";
import { MIN_CENTER, suspendedPanel, type PanelLayout } from "./panels";

const at = (over: Partial<PanelLayout> = {}): PanelLayout => ({
  width: 1440,
  navW: 236,
  assistant: { open: true, width: 400 },
  side: { open: true, width: 360 },
  last: null,
  ...over,
});

describe("右パネルとアシスタント（DEC-20261206-narrow-window-panels）", () => {
  it("1440px で両方を開くとエージェントが約440pxになるので、片方を隠す", () => {
    expect(1440 - 236 - 400 - 360).toBeLessThan(MIN_CENTER);
    expect(suspendedPanel(at({ last: "assistant" }))).toBe("side");
    expect(suspendedPanel(at({ last: "side" }))).toBe("assistant");
  });

  it("どちらが後か分からなければ右パネルを隠す", () => {
    expect(suspendedPanel(at())).toBe("side");
  });

  it("幅が足りていれば両方出す", () => {
    expect(suspendedPanel(at({ width: 1800 }))).toBeNull();
    // サイドメニューを隠すと 1440 - 45 - 400 - 360 = 635
    expect(suspendedPanel(at({ navW: 45 }))).toBeNull();
  });

  it("片方しか開いていなければ隠さない", () => {
    expect(suspendedPanel(at({ width: 900, side: { open: false, width: 360 } }))).toBeNull();
    expect(suspendedPanel(at({ width: 900, assistant: { open: false, width: 400 } }))).toBeNull();
  });
});
