import { beforeEach, describe, expect, it, vi } from "vitest";
import { readBest, saveBest } from "./best";

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) });
});

describe("魚とりの最高点（DEC-20261224-penguin-playground）", () => {
  it("超えたときだけ保存する", () => {
    expect(readBest()).toBe(0);
    expect(saveBest(0)).toBe(false);
    expect(saveBest(12)).toBe(true);
    expect(saveBest(12)).toBe(false);
    expect(saveBest(5)).toBe(false);
    expect(readBest()).toBe(12);
  });

  it("壊れた値・保存できない環境でも遊べる", () => {
    store.set("yoke.ui.penguinBest", "abc");
    expect(readBest()).toBe(0);
    vi.stubGlobal("localStorage", {
      getItem: () => {
        throw new Error("denied");
      },
      setItem: () => {
        throw new Error("denied");
      },
    });
    expect(readBest()).toBe(0);
    expect(saveBest(3)).toBe(true);
  });
});
