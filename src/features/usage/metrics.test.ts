import { expect, it } from "vitest";
import { tokenColumns, usageMetrics } from "./metrics";

const tokens = {
  categories: { inputUncached: 1000, cacheRead: 0, cacheWrite: 30, outputTotal: 12 },
  derived: { total: 1042, totalDerived: true, partial: false, notes: [] },
};

it("表と合計は同じ内訳順で、0と未取得・報告値と導出値を区別する", () => {
  const metrics = usageMetrics({ tokens, costUsd: null }, { measured: 2, runs: 2 });
  expect(tokenColumns().map((c) => c.key)).toEqual(["inputUncached", "cacheRead", "cacheWrite", "outputTotal"]);
  expect(metrics.map((m) => m.value)).toEqual([1000, 0, 30, 12, 1042, null]);
  expect(metrics[1]).toMatchObject({ quality: "reported", status: "available" });
  expect(metrics[4]).toMatchObject({ quality: "derived", status: "available" });
  expect(metrics[5].status).toBe("unavailable");
});

it("欠けた内訳を補わず、部分計測の説明を残す", () => {
  const incomplete = {
    categories: { ...tokens.categories, cacheWrite: null },
    derived: { total: null, totalDerived: false, partial: true, notes: ["missing cache"] },
  };
  const metrics = usageMetrics({ tokens: incomplete, costUsd: 0 }, { measured: 1, runs: 2 });
  expect(metrics[2]).toMatchObject({ value: null, status: "unavailable" });
  expect(metrics[4]).toMatchObject({ value: null, status: "partial" });
  expect(metrics[4].notes).toContain("missing cache");
  expect(metrics[5]).toMatchObject({ value: 0, status: "partial" });
  expect(metrics[5].coverage).toContain("1/2");
});
