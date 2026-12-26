import { describe, expect, it } from "vitest";
import { autocompactFromArgv, bgBadgeLabel, bgStateOf, heavyLevel, runningCounts, shortModel, skillParts, sparkPath, turnGrowth, workStateLabel } from "./agentsView";

describe("agentsView", () => {
  it("バックグラウンドの状態とバッジの文（DEC-20261212-background-work-wording）", () => {
    expect(bgStateOf(null)).toBe("running");
    expect(bgStateOf("completed")).toBe("done");
    expect(bgStateOf("Failed")).toBe("failed");
    expect(bgStateOf("killed")).toBe("stopped");
    expect(bgBadgeLabel("running")).toBe("バックグラウンドで実行中");
    expect(bgBadgeLabel(bgStateOf("error"))).toBe("バックグラウンドで失敗");
    expect(bgBadgeLabel("unknown")).toBe("バックグラウンド");
    for (const st of ["running", "done", "failed", "stopped", "unknown"] as const) expect(bgBadgeLabel(st)).not.toContain("裏");
  });
  it("状態の文と色", () => {
    expect(workStateLabel("running").tone).toBe("teal");
    expect(workStateLabel("failed").mark).toBe("✗");
    expect(workStateLabel("unknown").tone).toBe("muted");
  });

  it("スキル名を分ける", () => {
    expect(skillParts("review")).toEqual({ plugin: null, skill: "review" });
    expect(skillParts("/yoke-agent:careercloud-code-review")).toEqual({ plugin: "yoke-agent", skill: "careercloud-code-review" });
    expect(skillParts("odd:")).toEqual({ plugin: null, skill: "odd:" });
  });

  it("重い出力の目安", () => {
    expect(heavyLevel(null)).toBe("none");
    expect(heavyLevel(4_999)).toBe("none");
    expect(heavyLevel(5_000)).toBe("heavy");
    expect(heavyLevel(20_000)).toBe("very");
    expect(shortModel("claude-opus-5-5")).toBe("opus-5-5");
  });

  it("依頼ごとの増え方：前の依頼の最後から、この依頼の最後まで", () => {
    const g = turnGrowth([
      { id: "u1", kind: "user" },
      { id: "a1", kind: "assistant", ctx: 20_000 },
      { id: "t1", kind: "tool", ctx: 26_000 },
      { id: "u2", kind: "user" },
      { id: "a2", kind: "assistant", ctx: 30_000 },
      { id: "t2", kind: "tool", ctx: 41_000 },
      { id: "u3", kind: "user" },
      { id: "a3", kind: "assistant" },
    ]);
    // 最初の依頼は、最初に測った量から
    expect(g.u1).toEqual({ delta: 6_000, compacted: false });
    expect(g.u2).toEqual({ delta: 15_000, compacted: false });
    // 測れていない依頼は出さない
    expect(g.u3).toBeUndefined();
  });

  it("依頼ごとの増え方：圧縮の後から数え直す", () => {
    const g = turnGrowth([
      { id: "u1", kind: "user" },
      { id: "a1", kind: "assistant", ctx: 180_000 },
      { id: "u2", kind: "user" },
      { id: "c", kind: "system", compact: true },
      { id: "a2", kind: "assistant", ctx: 15_000 },
      { id: "t2", kind: "tool", ctx: 19_000 },
      { id: "u3", kind: "user" },
      { id: "a3", kind: "assistant", ctx: 25_000 },
    ]);
    expect(g.u1).toBeUndefined();
    expect(g.u2).toEqual({ delta: 4_000, compacted: true });
    expect(g.u3).toEqual({ delta: 6_000, compacted: false });
  });

  it("引数から自動で圧縮する量", () => {
    expect(autocompactFromArgv(["--model", "x", "--autocompact", "200000"])).toBe(200_000);
    expect(autocompactFromArgv(["--autocompact=150000"])).toBe(150_000);
    expect(autocompactFromArgv(["--autocompact", "abc"])).toBeNull();
    expect(autocompactFromArgv(null)).toBeNull();
  });

  it("折れ線は圧縮の境目で切る", () => {
    const r = sparkPath(
      [
        { ts: null, tokens: 0, compact: false },
        { ts: null, tokens: 100, compact: false },
        { ts: null, tokens: 100, compact: true },
        { ts: null, tokens: 50, compact: false },
      ],
      30,
      10,
      100,
    );
    expect(r.d).toBe("M0.0 10.0 L10.0 0.0 M30.0 5.0");
    expect(r.compactX).toEqual([20]);
    expect(sparkPath([{ ts: null, tokens: 1, compact: false }], 10, 10, 10).d).toBe("");
  });

  it("動いているものの数", () => {
    expect(runningCounts({ agents: [1, 2], background: [] })).toEqual({ agents: 2, background: 0 });
    expect(runningCounts(null)).toEqual({ agents: 0, background: 0 });
  });
});
