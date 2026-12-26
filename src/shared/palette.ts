// デザイン（配色テーマ）と背景透過（DEC-20261128-color-themes-and-transparency）。純粋関数。
// 配色の元データは palettes.json（Rust側もウィンドウの背景色と設定の検証に同じファイルを読む）。
// - Iceberg（既定）は styles.css に手で調整した値があるので、CSS変数を上書きしない（builtin）。
// - ほかの配色は基本の色から部品の色（薄い背景・差分・識別色など）を作って、ルート要素のCSS変数を上書きする。
// - 文字に使う色は背景比4.5:1以上（palette.test.ts で全配色を確かめる）。
import PALETTES_JSON from "./palettes.json";
import type { ThemeMode } from "./theme";

export interface PaletteMode {
  bg: string;
  bgDeep: string;
  line: string;
  fg: string;
  comment: string;
  red: string;
  orange: string;
  green: string;
  cyan: string;
  blue: string;
  purple: string;
  text2: string;
  text3: string;
  visual?: string;
  pmenu?: string;
  onAccent?: string;
  selectionFg?: string;
  /** ANSI 16色（黒・赤・緑・黄・青・紫・シアン・白、その明るい色） */
  term: string[];
}
export interface Palette {
  label: string;
  source: string;
  builtin?: boolean;
  dark: PaletteMode;
  light: PaletteMode;
}

export const PALETTES = PALETTES_JSON as Record<string, Palette>;
export const PALETTE_IDS = Object.keys(PALETTES);
export const DEFAULT_PALETTE = "iceberg";

export function parsePalette(v: unknown): string {
  return typeof v === "string" && Object.hasOwn(PALETTES, v) ? v : DEFAULT_PALETTE;
}

// ---- 色の計算 ----
function rgb(h: string): [number, number, number] {
  return [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as [number, number, number];
}
function hex(c: number[]): string {
  return "#" + c.map((v) => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, "0")).join("");
}
/** a から b へ t（0〜1）だけ寄せた色 */
export function mix(a: string, b: string, t: number): string {
  const x = rgb(a);
  const y = rgb(b);
  return hex(x.map((v, i) => v * (1 - t) + y[i] * t));
}
export function rgba(h: string, alpha: number): string {
  const [r, g, b] = rgb(h);
  return `rgba(${r}, ${g}, ${b}, ${Math.round(alpha * 1000) / 1000})`;
}
function luminance(h: string): number {
  const [r, g, b] = rgb(h).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
/** WCAGのコントラスト比 */
export function contrast(a: string, b: string): number {
  const x = luminance(a);
  const y = luminance(b);
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/** 背景に色を薄く重ねる。重ねた上にその色の文字を置くので、文字が4.5:1を下回るなら薄くする */
function tint(bg: string, c: string, t: number): string {
  let x = mix(bg, c, t);
  for (let k = t; k > 0 && contrast(c, x) < 4.6; k -= 0.01) x = mix(bg, c, Math.max(0, k));
  return x;
}

/** 部品の色まで含めた、その配色の色一式 */
export interface ResolvedColors {
  base: PaletteMode;
  visual: string;
  pmenu: string;
  border: string;
  onAccent: string;
  selectionFg: string;
  accentDim: string;
  amberDim: string;
  redDim: string;
  diffAddBg: string;
  diffAddFg: string;
  diffDelBg: string;
  diffDelFg: string;
  diffHunkBg: string;
}

export function resolveColors(id: string, mode: ThemeMode): ResolvedColors {
  const p = PALETTES[parsePalette(id)][mode];
  const dark = mode === "dark";
  const toward = dark ? "#ffffff" : "#000000";
  return {
    base: p,
    visual: p.visual ?? mix(p.bg, p.fg, 0.12),
    pmenu: p.pmenu ?? mix(p.bg, p.blue, 0.28),
    border: mix(p.bg, p.fg, dark ? 0.2 : 0.24),
    onAccent: p.onAccent ?? (dark ? p.bg : mix(p.bg, "#ffffff", 0.5)),
    selectionFg: p.selectionFg ?? (dark ? mix(p.fg, "#ffffff", 0.6) : mix(p.fg, "#000000", 0.3)),
    accentDim: tint(p.bg, p.blue, dark ? 0.17 : 0.13),
    amberDim: tint(p.bg, p.orange, dark ? 0.14 : 0.12),
    redDim: tint(p.bg, p.red, dark ? 0.14 : 0.12),
    diffAddBg: mix(p.bg, p.green, dark ? 0.14 : 0.16),
    diffAddFg: mix(p.green, toward, dark ? 0.15 : 0.1),
    diffDelBg: mix(p.bg, p.red, dark ? 0.14 : 0.14),
    diffDelFg: mix(p.red, toward, dark ? 0.25 : 0.1),
    diffHunkBg: mix(p.bg, p.blue, dark ? 0.1 : 0.12),
  };
}

/** CSS変数の上書き。Iceberg（builtin）は styles.css の値を使うので空。 */
export function paletteVars(id: string, mode: ThemeMode): Record<string, string> {
  const pid = parsePalette(id);
  if (PALETTES[pid].builtin) return {};
  const c = resolveColors(pid, mode);
  const p = c.base;
  const dark = mode === "dark";
  // 識別色の5〜8番目は1〜4番目を明るくした色（Icebergと同じ作り方）
  const light = (x: string, t: number) => mix(x, "#ffffff", t);
  return {
    "--ib-bg": p.bg,
    "--ib-bg-deep": p.bgDeep,
    "--ib-line": p.line,
    "--ib-visual": c.visual,
    "--ib-pmenu": c.pmenu,
    "--ib-fg": p.fg,
    "--ib-comment": p.comment,
    "--ib-red": p.red,
    "--ib-orange": p.orange,
    "--ib-green": p.green,
    "--ib-cyan": p.cyan,
    "--ib-blue": p.blue,
    "--ib-purple": p.purple,
    "--border": c.border,
    "--text-2": p.text2,
    "--text-3": p.text3,
    "--accent-dim": c.accentDim,
    "--on-accent": c.onAccent,
    "--amber-dim": c.amberDim,
    "--red-dim": c.redDim,
    "--selection-fg": c.selectionFg,
    "--scroll-thumb": mix(p.bg, p.fg, dark ? 0.14 : 0.18),
    "--scroll-thumb-hover": mix(p.bg, p.fg, dark ? 0.26 : 0.32),
    "--red-border": mix(p.bg, p.red, 0.4),
    "--diff-add-bg": c.diffAddBg,
    "--diff-add-fg": c.diffAddFg,
    "--diff-del-bg": c.diffDelBg,
    "--diff-del-fg": c.diffDelFg,
    "--diff-hunk-bg": c.diffHunkBg,
    "--diff-hunk-fg": p.cyan,
    "--backdrop": dark ? "rgba(0, 0, 0, 0.6)" : rgba(p.fg, 0.35),
    "--backdrop-soft": dark ? "rgba(0, 0, 0, 0.35)" : rgba(p.fg, 0.2),
    "--bar-cache-read": mix(p.bg, p.blue, 0.6),
    "--bar-cache-write": mix(p.bg, p.orange, 0.65),
    "--proj-0": p.blue,
    "--proj-1": p.cyan,
    "--proj-2": p.purple,
    "--proj-3": p.green,
    "--proj-4": light(p.blue, dark ? 0.1 : 0.2),
    "--proj-5": light(p.cyan, dark ? 0.1 : 0.2),
    "--proj-6": light(p.purple, dark ? 0.1 : 0.2),
    "--proj-7": light(p.green, dark ? 0.1 : 0.2),
    // 左上のペンギン（DEC-20261202-penguin-status-icon）の体と荷物。ほかの色は styles.css の値のまま
    "--ms-coat": mix(p.blue, dark ? p.bg : p.fg, dark ? 0.3 : 0.4),
    "--ms-coat-dark": mix(p.blue, dark ? p.bg : p.fg, dark ? 0.48 : 0.62),
    "--ms-load": p.cyan,
    "--ms-load-dark": mix(p.cyan, dark ? p.bg : p.fg, 0.35),
  };
}

/** 背景透過の設定 */
export interface Transparency {
  enabled: boolean;
  /** 背景の不透明度（0.3〜1） */
  opacity: number;
  blur: boolean;
}
export const OPACITY_MIN = 0.3;
export const OPACITY_DEFAULT = 0.85;

export function parseOpacity(v: unknown): number {
  const n = typeof v === "number" && Number.isFinite(v) ? v : OPACITY_DEFAULT;
  return Math.min(1, Math.max(OPACITY_MIN, n));
}

/**
 * 背景透過のときのCSS変数。重なった面ごとに半透明を重ねると奥ほど不透明になるので、
 * ウィンドウ全体の背景（body）だけを半透明にし、同じ色の面（--bg・--panel・--term-bg）は透明、
 * 色の違う面（サイドメニュー・選択行など）は薄く色を重ねる。浮く部品（ダイアログ・メニュー等）は --float-bg で不透明のまま。
 */
export function transparencyVars(id: string, mode: ThemeMode, t: Transparency): Record<string, string> {
  if (!t.enabled) return {};
  const p = PALETTES[parsePalette(id)][mode];
  return {
    "--window-bg": rgba(p.bg, parseOpacity(t.opacity)),
    "--bg": "transparent",
    "--panel": "transparent",
    "--term-bg": "transparent",
    "--bg-deep": rgba(p.bgDeep, 0.5),
    "--panel-2": rgba(p.line, 0.75),
    "--status-bg": rgba(p.line, 0.6),
  };
}

/** 端末（xterm）の配色。背景透過のときは端末の背景も透明にする（ウィンドウの背景が透ける） */
export function terminalTheme(id: string, mode: ThemeMode, transparent: boolean) {
  const c = resolveColors(id, mode);
  const p = c.base;
  const [black, red, green, yellow, blue, magenta, cyan, white, brightBlack, brightRed, brightGreen, brightYellow, brightBlue, brightMagenta, brightCyan, brightWhite] = p.term;
  return {
    background: transparent ? "rgba(0, 0, 0, 0)" : p.bg,
    foreground: p.fg,
    cursor: p.fg,
    cursorAccent: p.bg,
    selectionBackground: mode === "dark" ? c.pmenu : c.visual,
    black,
    red,
    green,
    yellow,
    blue,
    magenta,
    cyan,
    white,
    brightBlack,
    brightRed,
    brightGreen,
    brightYellow,
    brightBlue,
    brightMagenta,
    brightCyan,
    brightWhite,
  };
}
export type TerminalTheme = ReturnType<typeof terminalTheme>;
