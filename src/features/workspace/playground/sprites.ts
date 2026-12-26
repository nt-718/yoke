// 遊び場（DEC-20261224-penguin-playground）のドット絵。文字は左上のペンギンと同じ（C・c 体、W 腹、K 目、P くちばし・足）。
// 遊び場だけの色：R ハート、S・s 魚、G・o 金の魚、B・b 氷、N 音符・星、U 煙、Y・y かまくら、H 入口の影。
import { penguin } from "../../../app/mascot";
import type { FxKind, ItemKind, World } from "./world";

/** 向いている方へ、目とくちばしを1ドット寄せる */
function look(rows: string[], face: -1 | 0 | 1): string[] {
  if (face === 0) return rows;
  const right = face > 0;
  return rows.map((r) =>
    r
      .replace("CWKWWKWC", right ? "CWWKWWKC" : "CKWWKWWC")
      .replace("CWWPPWWC", right ? "CWWWPPWC" : "CWPPWWWC")
      .replace("CCWPPWCC", right ? "CCWWPPCC" : "CCPPWWCC"),
  );
}

export function mirror(rows: string[]): string[] {
  return rows.map((r) => [...r].reverse().join(""));
}

const WINGS_UP = ["C..CCCCCC..C", "CCCCCCCCCCCC", ".CCWWCCWWCC.", "..CWKWWKWC..", "..CWWPPWWC..", "..CCWPPWCC..", "..CWWWWWWC..", "..CWWWWWWC..", "..CWWWWWWC..", "..CWWWWWWC..", "..cCWWWWCc..", "...PP..PP..."];
/** 口を開けて、もぐもぐする */
const CHEW = ["...CCCCCC...", "..CCCCCCCC..", "..CWWCCWWC..", "..CccWWccC..", "..CWPPPPWC..", "..CCPccPCC..", "..CCWPPWCC..", ".CCWWWWWWCC.", ".CCWWWWWWCC.", "..CWWWWWWC..", "..cCWWWWCc..", "...PP..PP..."];
const DIZZY = ["...CCCCCC...", "..CCCCCCCC..", "..CKWKKWKC..", "..CWKWWKWC..", "..CKWKKWKC..", "..CCWPPWCC..", ".CCWWWWWWCC.", "CCCWWWWWWCCC", "C.CWWWWWWC.C", "..CWWWWWWC..", "..cCWWWWCc..", "..PPP..PPP.."];
/** 腹ですべる（右向き） */
const SLIDE = ["...........CCCC.", "..........CCCCCC", "...CCCCCCCCCWWKC", "PPCCCCCCCCCCWWPP", ".PcCCCCcCCCWWWC.", "PPcCcccWWWWWWC..", "...WWWWWWWWWW..."];

/** 今の動作の絵。横はペンギンの中心、縦は下端を足に合わせて置く */
export function penguinRows(w: World): string[] {
  const t = w.time;
  const blink = t % 3.4 > 3.25;
  switch (w.act) {
    case "walk":
      return look(penguin({ feet: Math.floor(t * 7) % 2 ? "right" : "left" }), w.face);
    case "slide":
      return w.face < 0 ? mirror(SLIDE) : SLIDE;
    case "held":
    case "air":
      return Math.floor(t * 9) % 2 ? WINGS_UP : penguin();
    case "eat":
      return Math.floor(t * 8) % 2 ? penguin({ eyes: "shut" }) : CHEW;
    case "love":
      return Math.floor(t * 6) % 2 ? penguin({ eyes: "shut" }) : penguin({ eyes: "shut", wave: true });
    case "dizzy":
      return DIZZY;
    case "sit":
      return look(penguin({ eyes: blink ? "shut" : "open", feet: "sit" }), blink ? 0 : w.face);
    case "sleep": {
      const up = penguin({ eyes: "shut", feet: "sit" });
      return t % 2.4 < 1.2 ? up : up.filter((_, j) => j !== 9); // 息を吐いて1ドット縮む
    }
    default:
      return look(penguin({ eyes: blink ? "shut" : "open" }), blink ? 0 : w.face);
  }
}

export const ITEM_ROWS: Record<ItemKind, string[]> = {
  fish: ["S..SSS..", "SSSSSKS.", "SSSSSSSS", "S..sss.."],
  gold: ["G..GGG..", "GGGGGKG.", "GGGGGGGG", "G..ooo.."],
  ice: ["bBBBBb", "BBNBBb", ".BBBb.", ".BBBb.", "..Bb..", "..Bb..", "..b..."],
};

export const FX_ROWS: Record<FxKind, string[]> = {
  heart: [".R.R.", "RRRRR", "RRRRR", ".RRR.", "..R.."],
  note: ["..NN", "..N.", "..N.", "NNN.", "NN.."],
  puff: [".UU..UU.", "U......U"],
  plus1: [".N...N", "NNN.NN", ".N...N", ".....N"],
  plus3: [".G..GGG", "GGG..GG", ".G....G", "....GGG"],
};
export const SLEEP_MARK = ["QQQQ", "..Q.", ".Q..", "QQQQ"];

export const IGLOO = [
  ".........YYYYYYYY.........",
  "......YYYYyYYYYyYYYY......",
  "....YYYYYYyYYYYyYYYYYY....",
  "...yyyyyyyyyyyyyyyyyyyy...",
  "..YYYyYYYYYyYYYYYyYYYYyY..",
  "..YYYyYYYYYyYYYYYyYYYYyY..",
  ".yyyyyyyyyyyyyyyyyyyyyyyy.",
  ".YYyYYYYyYYYHHHHHHYYyYYYY.",
  ".YYyYYYYyYYHHHHHHHHYyYYYY.",
  "yyyyyyyyyyyHHHHHHHHyyyyyyy",
  "YYYYyYYYYyYHHHHHHHHYYYyYYY",
  "YYYYyYYYYyYHHHHHHHHYYYyYYY",
];
