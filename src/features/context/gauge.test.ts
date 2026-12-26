import { describe, expect, it } from "vitest";
import { ctxLevel, ctxRatio, ctxText, effectiveGauge, estimateTokens, lastCtxTokens } from "./gauge";

describe("ctx gauge", () => {
  it("warns by percentage or by the token guide", () => {
    expect(ctxLevel(null, 200_000)).toBe("ok");
    expect(ctxLevel({ usedPercentage: 12, usedTokens: 120_000 }, 200_000)).toBe("ok");
    // 100万の窓では % が低いまま量が増える
    expect(ctxLevel({ usedPercentage: 21, usedTokens: 210_000 }, 200_000)).toBe("warn");
    expect(ctxLevel({ usedPercentage: 21, usedTokens: 210_000 }, 0)).toBe("ok");
    expect(ctxLevel({ usedPercentage: 72, usedTokens: null }, 200_000)).toBe("warn");
    expect(ctxLevel({ usedPercentage: 91, usedTokens: 182_000 }, 200_000)).toBe("high");
  });

  it("shows tokens with the percentage when known", () => {
    expect(ctxText(null, false)).toBe("—");
    expect(ctxText({ usedPercentage: 12.5 }, false)).toBe("13%");
    expect(ctxText({ usedPercentage: 18, usedTokens: 182_300 }, false)).toBe("182.3k · 18%");
    expect(ctxText({ usedPercentage: 18, usedTokens: 182_300 }, true)).toBe("182.3k");
    expect(ctxText({ usedPercentage: null, usedTokens: 5_000 }, false)).toBe("5.0k");
  });

  it("estimates tokens like the Rust side", () => {
    expect(estimateTokens("")).toBe(0);
    expect(estimateTokens("abcde")).toBe(2);
    expect(estimateTokens("ab日本")).toBe(3);
  });

  it("status line がないときは会話ログの量と窓から作る", () => {
    const run = { usedPercentage: 10, usedTokens: 20_000, windowSize: 200_000 };
    expect(effectiveGauge(run, 5, 10)).toBe(run);
    expect(effectiveGauge(null, 47_500, 475_000)).toEqual({ usedTokens: 47_500, windowSize: 475_000, usedPercentage: 10 });
    expect(effectiveGauge(null, 1_000, null)).toEqual({ usedTokens: 1_000, windowSize: null, usedPercentage: null });
    expect(effectiveGauge(undefined, null, 1)).toBeNull();
  });

  it("円の目盛りの割合", () => {
    expect(ctxRatio({ usedPercentage: 150 }, 0)).toBe(1);
    expect(ctxRatio({ usedPercentage: null, usedTokens: 50_000 }, 200_000)).toBe(0.25);
    expect(ctxRatio({ usedTokens: 50_000 }, 0)).toBeNull();
    expect(ctxRatio(null, 1)).toBeNull();
  });
});

describe("状態行と円で同じ ctx（DEC-20261212-same-context-value）", () => {
  it("最後の応答の量を取り、圧縮の印は飛ばす", () => {
    expect(lastCtxTokens([{ tokens: 10 }, { tokens: 30 }, { tokens: 5, compact: true }])).toBe(30);
    expect(lastCtxTokens([{ tokens: 5, compact: true }])).toBeNull();
    expect(lastCtxTokens([])).toBeNull();
    expect(lastCtxTokens(undefined)).toBeNull();
  });
  it("status line がない Codex でも、会話ログの量から状態行の文が出る（円と同じ値）", () => {
    const g = effectiveGauge(null, lastCtxTokens([{ tokens: 47_500 }]), 475_000);
    expect(ctxText(g, false)).toBe(ctxText(effectiveGauge(undefined, 47_500, 475_000), false));
    expect(ctxText(g, false)).not.toBe("—");
    expect(ctxRatio(g, 200_000)).toBeCloseTo(0.1);
  });
});
