// サイドメニュー（エクスプローラー）の幅（DEC-20261127-side-menu-icons）。この端末のブラウザ保存に置く（表示の好みなので共有しない）。

export const SIDEBAR_DEFAULT = 236;
export const SIDEBAR_MIN = 180;
export const SIDEBAR_MAX = 480;
/** キーボード（←→）で変える量 */
export const SIDEBAR_STEP = 16;
const KEY = "yoke.ui.sidebarWidth";

export function clampSidebarWidth(n: number): number {
  if (!Number.isFinite(n)) return SIDEBAR_DEFAULT;
  return Math.round(Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, n)));
}

/**
 * ドラッグ中の幅。表示倍率（body の zoom）があっても合うよう、
 * 開始時のCSS上の幅と画面上の幅の比でポインタの移動量を換算する。
 */
export function draggedWidth(startCss: number, startRect: number, startX: number, x: number): number {
  const ratio = startRect > 0 ? startCss / startRect : 1;
  return clampSidebarWidth(startCss + (x - startX) * ratio);
}

export function readSidebarWidth(): number {
  try {
    const v = localStorage.getItem(KEY);
    return v === null ? SIDEBAR_DEFAULT : clampSidebarWidth(Number(v));
  } catch {
    return SIDEBAR_DEFAULT;
  }
}

export function writeSidebarWidth(n: number) {
  try {
    localStorage.setItem(KEY, String(clampSidebarWidth(n)));
  } catch {
    /* 保存できなくても表示は変える */
  }
}
