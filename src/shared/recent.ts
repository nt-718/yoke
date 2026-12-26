// 最近開いたもの（DEC-20261205-quick-open-recents）。⌘P の候補で、お気に入りの次に並べる。この端末の localStorage に置く（表示の好み）。
const KEY = "yoke.ui.recent";
const MAX = 30;

export const routeKey = (r: { screen: string; id?: string }) => `${r.screen}:${r.id ?? ""}`;

/** 先頭に入れ、同じものは前から外す */
export function pushRecent(list: string[], key: string, max = MAX): string[] {
  return [key, ...list.filter((k) => k !== key)].slice(0, max);
}

export function readRecent(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

export function recordRecent(r: { screen: string; id?: string }) {
  try {
    localStorage.setItem(KEY, JSON.stringify(pushRecent(readRecent(), routeKey(r))));
  } catch {
    /* 覚えられなくても移動はする */
  }
}

/** 何も入力していないときの並び：お気に入り → 最近開いた順 → 元の順 */
export function orderByRecent<T extends { fav?: boolean; go?: { screen: string; id?: string } }>(items: T[], recent: string[]): T[] {
  const rank = new Map(recent.map((k, i) => [k, i]));
  const at = (it: T) => (it.go ? (rank.get(routeKey(it.go)) ?? Infinity) : Infinity);
  return items
    .map((it, i) => ({ it, i }))
    .sort((a, b) => Number(!!b.it.fav) - Number(!!a.it.fav) || at(a.it) - at(b.it) || a.i - b.i)
    .map((x) => x.it);
}

/** 一致の強さが同じときの順：お気に入り → 最近開いた順 */
export function recentTieBreak<T extends { fav?: boolean; go?: { screen: string; id?: string } }>(recent: string[]): (a: T, b: T) => number {
  const rank = new Map(recent.map((k, i) => [k, i]));
  const at = (it: T) => (it.go ? (rank.get(routeKey(it.go)) ?? Infinity) : Infinity);
  return (a, b) => Number(!!b.fav) - Number(!!a.fav) || at(a) - at(b);
}
