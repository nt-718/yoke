import { describe, expect, it } from "vitest";
import { PALETTES, PALETTE_IDS, contrast, mix, paletteVars, parseOpacity, parsePalette, resolveColors, terminalTheme, transparencyVars } from "./palette";

const MODES = ["dark", "light"] as const;
const HEX = /^#[0-9a-f]{6}$/;

describe("デザイン（配色テーマ。DEC-20261128-color-themes-and-transparency）", () => {
  it("どの配色もダーク・ライトの両方を持ち、色の書き方が正しい", () => {
    expect(PALETTE_IDS[0]).toBe("iceberg");
    expect(PALETTE_IDS).toEqual(["iceberg", "solarized", "gruvbox", "catppuccin", "tokyonight", "rosepine", "everforest", "github"]);
    for (const id of PALETTE_IDS) {
      for (const m of MODES) {
        const p = PALETTES[id][m];
        for (const [k, v] of Object.entries(p)) {
          if (k === "term") {
            expect(v, `${id}.${m}.term`).toHaveLength(16);
            for (const t of v as string[]) expect(t, `${id}.${m}.term`).toMatch(HEX);
          } else expect(v, `${id}.${m}.${k}`).toMatch(HEX);
        }
      }
    }
  });

  it("文字に使う色は、背景・サイドメニュー・選択行に対して4.5:1以上（DEC-20261127-light-and-system-themeと同じ基準）", () => {
    for (const id of PALETTE_IDS) {
      for (const m of MODES) {
        const c = resolveColors(id, m);
        const p = c.base;
        const bgs = [p.bg, p.bgDeep, p.line];
        for (const k of ["fg", "text2", "text3", "red", "orange", "green", "cyan", "blue", "purple"] as const) {
          for (const b of bgs) expect(contrast(p[k], b), `${id}.${m}.${k} / ${b}`).toBeGreaterThanOrEqual(4.5);
        }
        // 本文は7:1以上
        for (const b of bgs) expect(contrast(p.fg, b), `${id}.${m}.fg`).toBeGreaterThanOrEqual(7);
        // アクセントの上の文字・選択した文字・差分の文字
        expect(contrast(c.onAccent, p.blue), `${id}.${m}.onAccent`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(c.selectionFg, c.pmenu), `${id}.${m}.selection`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(c.diffAddFg, c.diffAddBg), `${id}.${m}.diffAdd`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(c.diffDelFg, c.diffDelBg), `${id}.${m}.diffDel`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(p.cyan, c.diffHunkBg), `${id}.${m}.hunk`).toBeGreaterThanOrEqual(4.5);
        // 承認待ち・失敗の薄い背景の上の状態の文字
        expect(contrast(p.orange, c.amberDim), `${id}.${m}.amber`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(p.red, c.redDim), `${id}.${m}.red`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(p.blue, c.accentDim), `${id}.${m}.accentDim`).toBeGreaterThanOrEqual(4.5);
        // 反転表示（文字色の背景に背景色の文字）
        expect(contrast(p.bg, p.fg), `${id}.${m}.inverse`).toBeGreaterThanOrEqual(7);
      }
    }
  });

  it("左上のペンギンの体は、サイドメニューの背景に対して3:1以上（DEC-20261202-penguin-status-icon）", () => {
    for (const id of PALETTE_IDS.filter((x) => x !== "iceberg")) {
      for (const m of MODES) expect(contrast(paletteVars(id, m)["--ms-coat"], PALETTES[id][m].bgDeep), `${id}.${m}`).toBeGreaterThanOrEqual(3);
    }
    // Iceberg は styles.css の値
    expect(contrast("#6b78a6", PALETTES.iceberg.dark.bgDeep)).toBeGreaterThanOrEqual(3);
    expect(contrast("#44507a", PALETTES.iceberg.light.bgDeep)).toBeGreaterThanOrEqual(3);
  });

  it("Iceberg以外はCSS変数を上書きし、未知の配色はIcebergに戻す", () => {
    expect(paletteVars("iceberg", "dark")).toEqual({});
    const v = paletteVars("gruvbox", "dark");
    expect(v["--ib-bg"]).toBe("#282828");
    expect(v["--proj-0"]).toBe(PALETTES.gruvbox.dark.blue);
    expect(Object.values(v).every((x) => HEX.test(x) || x.startsWith("rgba("))).toBe(true);
    expect(parsePalette("nope")).toBe("iceberg");
    expect(parsePalette("toString")).toBe("iceberg");
    expect(mix("#000000", "#ffffff", 0.5)).toBe("#808080");
  });

  it("端末の配色はANSI 16色と背景・文字色。透過中は背景を透明にする", () => {
    const t = terminalTheme("solarized", "light", false);
    expect(t.background).toBe("#fdf6e3");
    expect(t.foreground).toBe(PALETTES.solarized.light.fg);
    expect(t.brightWhite).toBe("#002b36");
    expect(terminalTheme("iceberg", "dark", true).background).toBe("rgba(0, 0, 0, 0)");
    // Icebergは従来の端末色のまま
    const ib = terminalTheme("iceberg", "dark", false);
    expect([ib.background, ib.selectionBackground, ib.red]).toEqual(["#161821", "#3d425b", "#e27878"]);
    expect(terminalTheme("iceberg", "light", false).selectionBackground).toBe("#c9cdd7");
  });
});

describe("背景透過（DEC-20261128-color-themes-and-transparency）", () => {
  it("ウィンドウの背景だけを半透明にし、同じ色の面は透明・浮く部品は対象外", () => {
    expect(transparencyVars("iceberg", "dark", { enabled: false, opacity: 0.8, blur: true })).toEqual({});
    const v = transparencyVars("iceberg", "dark", { enabled: true, opacity: 0.8, blur: true });
    expect(v["--window-bg"]).toBe("rgba(22, 24, 33, 0.8)");
    expect(v["--bg"]).toBe("transparent");
    expect(v["--term-bg"]).toBe("transparent");
    expect(v["--bg-deep"]).toMatch(/^rgba\(15, 17, 23, /);
    expect("--float-bg" in v).toBe(false);
    expect(Object.keys(v).some((k) => k.startsWith("--ib-"))).toBe(false);
  });

  it("不透明度は30%〜100%に収める", () => {
    expect(parseOpacity(0.1)).toBe(0.3);
    expect(parseOpacity(2)).toBe(1);
    expect(parseOpacity(0.55)).toBe(0.55);
    expect(parseOpacity(undefined)).toBe(0.85);
    expect(parseOpacity(Number.NaN)).toBe(0.85);
  });
});
