// チャットの長い依頼（貼り付けた長文・圧縮のあとの引き継ぎ文など）を、先頭だけ出して閉じる（DEC-20261223-collapse-long-requests）。
// 行数は画面の幅で変わるので、半角100字（全角50字）で折り返すとみなして数える。描画の高さは測らない。

/** これより多い行数になる依頼を閉じる */
export const FOLD_ROWS = 12;
/** 閉じたときに出す行数 */
export const HEAD_ROWS = 5;
const ROW_WIDTH = 100;

/** 1文字の幅（半角1・全角2）。おおよその見積もりなので、ラテン文字より後ろを全角とみなす */
const widthOf = (ch: string): number => (ch.codePointAt(0)! < 0x1100 ? 1 : 2);

/** 先頭から rows 行ぶんの終わりの位置（文字の途中では切らない）。収まるなら text.length */
function endOfRows(text: string, rows: number): number {
  let row = 1;
  let width = 0;
  let pos = 0;
  for (const ch of text) {
    if (ch === "\n") {
      if (++row > rows) return pos;
      width = 0;
    } else {
      const w = widthOf(ch);
      if (width + w > ROW_WIDTH) {
        if (++row > rows) return pos;
        width = 0;
      }
      width += w;
    }
    pos += ch.length;
  }
  return pos;
}

/** 長い文を、閉じたときに出す先頭と残りに分ける。閉じるほど長くなければ null */
export function foldLongText(text: string): { head: string; rest: string } | null {
  if (endOfRows(text, FOLD_ROWS) === text.length) return null;
  const end = endOfRows(text, HEAD_ROWS);
  return { head: text.slice(0, end).trimEnd(), rest: text.slice(end) };
}
