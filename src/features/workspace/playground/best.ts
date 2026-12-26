// 魚とりゲーム（DEC-20261224-penguin-playground）の最高点。この端末だけの遊びの記録なので localStorage に置く。
const KEY = "yoke.ui.penguinBest";

export function readBest(): number {
  try {
    const n = Number(localStorage.getItem(KEY));
    return Number.isInteger(n) && n > 0 ? n : 0;
  } catch {
    return 0;
  }
}

/** 最高点を超えたときだけ保存する。超えたら true */
export function saveBest(score: number): boolean {
  if (score <= readBest()) return false;
  try {
    localStorage.setItem(KEY, String(score));
  } catch {
    /* 保存できなくても、記録を超えたことは伝える */
  }
  return true;
}
