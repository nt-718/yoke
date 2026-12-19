import { describe, expect, it } from "vitest";
import { applyBehavior, behaviors, canApplyBehavior } from "./behaviors";

const EMPTY = { name: "", icon: "", summary: "", instructions: "" };

describe("behaviors", () => {
  it("どの例も保存できる長さで、名前が重ならない", () => {
    const list = behaviors();
    expect(new Set(list.map((b) => b.name)).size).toBe(list.length);
    for (const b of list) {
      expect(b.icon.length).toBeLessThanOrEqual(8);
      expect(b.summary.length).toBeLessThanOrEqual(100);
      expect(b.instructions.trim()).toBe(b.instructions);
    }
  });

  it("空の欄に入り、別の例へ選び直せる", () => {
    const [a, b] = behaviors();
    const first = applyBehavior(EMPTY, a);
    expect(first).toEqual(a);
    expect(applyBehavior(first, b)).toEqual(b);
  });

  it("人が書いたものは上書きしない", () => {
    const [a, b] = behaviors();
    expect(applyBehavior({ ...a, name: "自分の名前" }, b)).toEqual({ ...b, name: "自分の名前" });
    const edited = { ...a, instructions: `${a.instructions}\n- 追記` };
    expect(canApplyBehavior(edited)).toBe(false);
    expect(applyBehavior(edited, b)).toBe(edited);
  });
});
