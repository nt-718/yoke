// ヒント（DEC-20261206-keyboard-only-operation）：画面上の押せる物に記号を付け、打った記号で押す（Vimium と同じ方式）。ここは純粋な判定だけ。

/** 記号に使う文字。打ちやすいホームポジションの列から並べる */
export const HINT_CHARS = "asdfjklghqweruioptyzxcvbnm";

/** n 個の記号。すべて同じ長さにする（どの記号もほかの記号の先頭にならない） */
export function hintLabels(n: number, chars = HINT_CHARS): string[] {
  if (n <= 0) return [];
  const base = chars.length;
  let len = 1;
  while (base ** len < n) len++;
  const out: string[] = [];
  for (let i = 0; i < n; i++) {
    let s = "";
    for (let k = len - 1, x = i; k >= 0; k--) {
      s = chars[x % base] + s;
      x = Math.floor(x / base);
    }
    out.push(s);
  }
  return out;
}

export type HintStep = { type: "none" } | { type: "narrow"; typed: string } | { type: "hit"; index: number };

/** 打った1文字で絞る。どれにも合わなければ none（打った文字は捨てる）、1つに決まれば hit */
export function hintStep(labels: string[], typed: string, ch: string): HintStep {
  const next = typed + ch;
  const exact = labels.indexOf(next);
  if (exact >= 0) return { type: "hit", index: exact };
  return labels.some((l) => l.startsWith(next)) ? { type: "narrow", typed: next } : { type: "none" };
}

/** 押したキーの文字。⌥を押したまま（記号の入力になる）や日本語の配列でも、キーの位置から英字を取る */
export function hintChar(e: { key: string; code: string }): string | null {
  if (/^[a-zA-Z]$/.test(e.key)) return e.key.toLowerCase();
  const m = /^Key([A-Z])$/.exec(e.code);
  return m ? m[1].toLowerCase() : null;
}

/** 記号を打ち終えたときの押し方。⇧＝⌘クリック（新しいタブで開く等）、⌥＝右クリックのメニュー */
export function hintHow(e: { shiftKey: boolean; altKey: boolean }): "click" | "new" | "menu" {
  return e.altKey ? "menu" : e.shiftKey ? "new" : "click";
}

/** 並びの次／前（端で反対側へ回る）。今の位置が分からなければ、次は先頭・前は末尾 */
export function cycleIndex(len: number, cur: number, delta: 1 | -1): number {
  if (len <= 0) return -1;
  if (cur < 0 || cur >= len) return delta > 0 ? 0 : len - 1;
  return (((cur + delta) % len) + len) % len;
}

export interface HintBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

/**
 * 中に押せる物がほぼ同じ大きさで入っている外側は除く（同じ場所に記号が2つ並ばないように）。
 * parents[i] は i を含む候補の番号の一覧。残す候補の番号を返す。
 */
export function dropWrappers(boxes: HintBox[], parents: number[][], ratio = 0.85): number[] {
  const area = (b: HintBox) => Math.max(0, b.width) * Math.max(0, b.height);
  const drop = new Set<number>();
  parents.forEach((ps, i) => {
    for (const p of ps) if (area(boxes[i]) >= area(boxes[p]) * ratio) drop.add(p);
  });
  return boxes.map((_, i) => i).filter((i) => !drop.has(i));
}
