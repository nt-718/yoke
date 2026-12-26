// 配色（DEC-20261127-light-and-system-theme）とデザイン・背景透過（DEC-20261128-color-themes-and-transparency）。
// 配色の設定は「システムに合わせる／ダーク／ライト」、デザインは配色テーマ（palettes.json）。
// 適用はルート要素の data-theme・CSS変数（styles.css）と端末（xterm）。
// 起動直後のちらつきを防ぐため、最後に使った見た目をこの端末のブラウザ保存に覚え、描画前に当てる。
import { labels, tr } from "../i18n";
import { DEFAULT_PALETTE, OPACITY_DEFAULT, paletteVars, parseOpacity, parsePalette, transparencyVars, type Transparency } from "./palette";

export type ThemePref = "system" | "dark" | "light";
export type ThemeMode = "dark" | "light";

export const THEME_LABEL: Record<ThemePref, string> = labels(() => ({ system: tr("システムに合わせる", "Match system"), dark: tr("ダーク", "Dark"), light: tr("ライト", "Light") }));
const KEY = "yoke.ui.appearance";
/** DEC-20261127-light-and-system-theme のときの保存（配色だけ）。移行のために読む */
const OLD_KEY = "yoke.ui.theme";

export interface Appearance {
  mode: ThemeMode;
  palette: string;
  transparency: Transparency;
}

export function parseThemePref(v: unknown): ThemePref {
  return v === "dark" || v === "light" || v === "system" ? v : "system";
}

export function resolveTheme(pref: ThemePref, systemLight: boolean): ThemeMode {
  if (pref === "system") return systemLight ? "light" : "dark";
  return pref;
}

/** 設定値から見た目を決める（配色の「システムに合わせる」はmacOSの外観で決める） */
export function appearanceFromSettings(s: Record<string, unknown> | null | undefined, systemLight: boolean): Appearance {
  return {
    mode: resolveTheme(parseThemePref(s?.theme), systemLight),
    palette: parsePalette(s?.palette),
    transparency: { enabled: s?.windowTransparent === true, opacity: parseOpacity(s?.windowOpacity), blur: s?.windowBlur !== false },
  };
}

export function systemPrefersLight(): boolean {
  try {
    return window.matchMedia?.("(prefers-color-scheme: light)").matches ?? false;
  } catch {
    return false;
  }
}

const FALLBACK: Appearance = { mode: "dark", palette: DEFAULT_PALETTE, transparency: { enabled: false, opacity: OPACITY_DEFAULT, blur: true } };

/** 保存した見た目を読む。壊れている・読めないときはダークのIceberg（従来の見た目） */
export function parseCachedAppearance(raw: string | null, oldTheme: string | null): Appearance {
  if (raw) {
    try {
      const v = JSON.parse(raw);
      return {
        mode: v?.mode === "light" ? "light" : "dark",
        palette: parsePalette(v?.palette),
        transparency: { enabled: v?.transparency?.enabled === true, opacity: parseOpacity(v?.transparency?.opacity), blur: v?.transparency?.blur !== false },
      };
    } catch {
      /* 下の既定へ */
    }
  }
  return { ...FALLBACK, mode: oldTheme === "light" ? "light" : "dark" };
}

export function readCachedAppearance(): Appearance {
  try {
    return parseCachedAppearance(localStorage.getItem(KEY), localStorage.getItem(OLD_KEY));
  } catch {
    return FALLBACK;
  }
}

/** ルート要素へ設定するCSS変数（配色テーマの上書き＋背景透過） */
export function appearanceVars(a: Appearance): Record<string, string> {
  return { ...paletteVars(a.palette, a.mode), ...transparencyVars(a.palette, a.mode, a.transparency) };
}

let applied: string[] = [];

/** ルート要素へ当てる（端末の配色は呼び出し側で setTerminalTheme する） */
export function applyAppearanceToDocument(a: Appearance) {
  const root = document.documentElement;
  root.dataset.theme = a.mode;
  root.dataset.palette = a.palette;
  if (a.transparency.enabled) root.dataset.transparent = "";
  else delete root.dataset.transparent;
  const vars = appearanceVars(a);
  for (const k of applied) if (!(k in vars)) root.style.removeProperty(k);
  for (const [k, v] of Object.entries(vars)) root.style.setProperty(k, v);
  applied = Object.keys(vars);
  try {
    localStorage.setItem(KEY, JSON.stringify(a));
  } catch {
    /* 保存できなくても表示は変える */
  }
}
