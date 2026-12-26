import { describe, expect, it } from "vitest";
import { isNoopDrop, sameDrop, tabDropTarget } from "./dnd";
import { pageView } from "./layout";

// 幅100のタブが3つ、間なしで並ぶ
const tabs = [
  { id: "a", left: 0, right: 100 },
  { id: "b", left: 100, right: 200 },
  { id: "c", left: 200, right: 300 },
];

describe("タブバーの落とす先（DEC-20261204-drag-pages-to-tabs）", () => {
  it("タブの並び替え：左半分は前、右半分は後ろ、右の余白は末尾", () => {
    expect(tabDropTarget(10, tabs, false)).toEqual({ gap: 0 });
    expect(tabDropTarget(60, tabs, false)).toEqual({ gap: 1 });
    expect(tabDropTarget(140, tabs, false)).toEqual({ gap: 1 });
    expect(tabDropTarget(290, tabs, false)).toEqual({ gap: 3 });
    expect(tabDropTarget(900, tabs, false)).toEqual({ gap: 3 });
    expect(tabDropTarget(-5, tabs, false)).toEqual({ gap: 0 });
  });

  it("ページ：タブの両端の 1/4 はすき間、真ん中はそのタブ", () => {
    expect(tabDropTarget(20, tabs, true)).toEqual({ gap: 0 });
    expect(tabDropTarget(50, tabs, true)).toEqual({ onto: "a" });
    expect(tabDropTarget(180, tabs, true)).toEqual({ gap: 2 });
    expect(tabDropTarget(250, tabs, true)).toEqual({ onto: "c" });
    expect(tabDropTarget(500, tabs, true)).toEqual({ gap: 3 });
    expect(tabDropTarget(10, [], true)).toEqual({ gap: 0 });
  });

  it("タブ同士に間があるときは、次のタブの前", () => {
    const spaced = [
      { id: "a", left: 0, right: 100 },
      { id: "b", left: 110, right: 210 },
    ];
    expect(tabDropTarget(105, spaced, true)).toEqual({ gap: 1 });
  });

  it("自分の前後へ動かすのは何もしない", () => {
    const ids = ["a", "b", "c"];
    expect(isNoopDrop({ kind: "tab", tabId: "b" }, { gap: 1 }, ids)).toBe(true);
    expect(isNoopDrop({ kind: "tab", tabId: "b" }, { gap: 2 }, ids)).toBe(true);
    expect(isNoopDrop({ kind: "tab", tabId: "b" }, { gap: 0 }, ids)).toBe(false);
    expect(isNoopDrop({ kind: "view", view: pageView("usage") }, { gap: 1 }, ids)).toBe(false);
  });

  it("同じ落とす先か", () => {
    expect(sameDrop({ gap: 1 }, { gap: 1 })).toBe(true);
    expect(sameDrop({ gap: 1 }, { onto: "a" })).toBe(false);
    expect(sameDrop({ onto: "a" }, { onto: "a" })).toBe(true);
    expect(sameDrop(null, null)).toBe(true);
    expect(sameDrop(null, { gap: 0 })).toBe(false);
  });
});
