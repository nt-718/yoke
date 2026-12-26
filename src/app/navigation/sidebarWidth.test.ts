import { describe, expect, it } from "vitest";
import { SIDEBAR_DEFAULT, SIDEBAR_MAX, SIDEBAR_MIN, clampSidebarWidth, draggedWidth, readSidebarWidth } from "./sidebarWidth";

describe("サイドメニューの幅", () => {
  it("範囲に収める", () => {
    expect(clampSidebarWidth(100)).toBe(SIDEBAR_MIN);
    expect(clampSidebarWidth(9999)).toBe(SIDEBAR_MAX);
    expect(clampSidebarWidth(300.4)).toBe(300);
    expect(clampSidebarWidth(Number.NaN)).toBe(SIDEBAR_DEFAULT);
  });

  it("ドラッグの移動量を表示倍率で換算する", () => {
    // 倍率1：そのまま
    expect(draggedWidth(236, 236, 236, 300)).toBe(300);
    // 倍率1.25：画面上295pxがCSSの236px → 50px動かすとCSSでは40px
    expect(draggedWidth(236, 295, 295, 345)).toBe(276);
    // 狭めすぎ・広げすぎは止める
    expect(draggedWidth(236, 236, 236, 0)).toBe(SIDEBAR_MIN);
    expect(draggedWidth(236, 236, 236, 2000)).toBe(SIDEBAR_MAX);
  });

  it("保存がない・読めないときは既定の幅", () => {
    expect(readSidebarWidth()).toBe(SIDEBAR_DEFAULT);
  });
});
