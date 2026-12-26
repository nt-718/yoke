import { describe, expect, it } from "vitest";
import { appearanceFromSettings, appearanceVars, parseCachedAppearance, parseThemePref, readCachedAppearance, resolveTheme } from "./theme";
import { projectColor } from "../format";

describe("配色（DEC-20261127-light-and-system-theme）", () => {
  it("設定値を読み、システムに合わせる場合はmacOSの外観で決める", () => {
    expect(parseThemePref("light")).toBe("light");
    expect(parseThemePref("dark")).toBe("dark");
    expect(parseThemePref("blue")).toBe("system");
    expect(parseThemePref(undefined)).toBe("system");
    expect(resolveTheme("system", true)).toBe("light");
    expect(resolveTheme("system", false)).toBe("dark");
    expect(resolveTheme("dark", true)).toBe("dark");
    expect(resolveTheme("light", false)).toBe("light");
  });

  it("保存がない・読めないときはダークのIceberg（従来の見た目）", () => {
    const a = readCachedAppearance();
    expect(a.mode).toBe("dark");
    expect(a.palette).toBe("iceberg");
    expect(a.transparency.enabled).toBe(false);
    expect(parseCachedAppearance("{壊れた", null).mode).toBe("dark");
    // DEC-20261127-light-and-system-theme のときの保存（配色だけ）も読む
    expect(parseCachedAppearance(null, "light").mode).toBe("light");
    const saved = parseCachedAppearance(JSON.stringify({ mode: "light", palette: "gruvbox", transparency: { enabled: true, opacity: 0.1, blur: false } }), null);
    expect(saved).toEqual({ mode: "light", palette: "gruvbox", transparency: { enabled: true, opacity: 0.3, blur: false } });
    expect(parseCachedAppearance(JSON.stringify({ palette: "nope" }), null).palette).toBe("iceberg");
  });

  it("プロジェクトの識別色は配色ごとのCSS変数", () => {
    expect(projectColor("prj_a")).toMatch(/^var\(--proj-[0-7]\)$/);
    expect(projectColor("prj_a")).toBe(projectColor("prj_a"));
    expect(projectColor(null)).toBe("var(--border)");
  });
});

describe("デザインと背景透過（DEC-20261128-color-themes-and-transparency）", () => {
  it("設定値から見た目を決める（未知の値は既定へ）", () => {
    expect(appearanceFromSettings({ theme: "system", palette: "solarized", windowTransparent: true, windowOpacity: 0.6 }, true)).toEqual({
      mode: "light",
      palette: "solarized",
      transparency: { enabled: true, opacity: 0.6, blur: true },
    });
    const d = appearanceFromSettings({ palette: 3, windowOpacity: "x" }, false);
    expect(d.palette).toBe("iceberg");
    expect(d.transparency).toEqual({ enabled: false, opacity: 0.85, blur: true });
    expect(appearanceFromSettings(null, false).mode).toBe("dark");
  });

  it("Icebergで透過しないときはCSS変数を上書きしない（styles.cssの値のまま）", () => {
    expect(appearanceVars(appearanceFromSettings({ theme: "dark" }, false))).toEqual({});
    expect(appearanceVars(appearanceFromSettings({ theme: "light" }, false))).toEqual({});
  });
});
