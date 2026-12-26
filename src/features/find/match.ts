// 検索の一致（DEC-20261201-chat-terminal-search）。純粋関数。チャットの本文の検索に使う（端末は @xterm/addon-search が行う）。

export interface FindOptions {
  caseSensitive: boolean;
  regex: boolean;
}

/** 1回の検索で数える上限（これより多いときは、件数に「+」を付ける） */
export const MATCH_LIMIT = 1000;

/** 検索の式を作る。正規表現が書きかけ・誤りのときは null */
export function buildPattern(query: string, opts: FindOptions): RegExp | null {
  if (!query) return null;
  const src = opts.regex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  try {
    return new RegExp(src, opts.caseSensitive ? "gm" : "gim");
  } catch {
    return null;
  }
}

/** 本文の中の一致の範囲 [開始, 終了)。空の一致（a* など）は数えない */
export function findAll(text: string, pattern: RegExp, limit = MATCH_LIMIT): [number, number][] {
  const out: [number, number][] = [];
  pattern.lastIndex = 0;
  for (let m = pattern.exec(text); m && out.length < limit; m = pattern.exec(text)) {
    if (m[0].length === 0) {
      pattern.lastIndex++;
      continue;
    }
    out.push([m.index, m.index + m[0].length]);
  }
  return out;
}

export function hasMatch(text: string | null | undefined, pattern: RegExp): boolean {
  return !!text && findAll(text, pattern, 1).length > 0;
}

/** 次／前の番号（端まで行ったら反対側へ） */
export function step(index: number, count: number, dir: 1 | -1): number {
  if (count <= 0) return -1;
  if (index < 0) return dir === 1 ? 0 : count - 1;
  return (index + dir + count) % count;
}

/** 件数の表示（3/12、1000件で打ち切ったら 3/1000+） */
export function countLabel(index: number, count: number, limited: boolean): string {
  return `${index >= 0 ? index + 1 : "–"}/${count}${limited ? "+" : ""}`;
}
