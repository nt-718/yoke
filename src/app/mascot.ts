// サイドメニュー左上のペンギン（DEC-20261202-penguin-status-icon）。状態の判定とドット絵。どちらも純粋関数。
// 状態は、稼働中のセッションの記録（hooks・プロセス）だけから決める。分からないときは「状態不明」にする。

export type MascotState = "working" | "waiting" | "finished" | "unknown" | "idle";

export interface MascotRun {
  adapter: string;
  processState: string;
  activityState: string;
  openApprovals: number;
}

const ALIVE = new Set(["starting", "running", "stopping"]);

/** 全体をまとめた1つの状態と稼働数。対応が要るものを最優先にする。シェルはAIのセッションではないため数えない（ステータスラインの「稼働」と同じ） */
export function mascotState(runs: readonly MascotRun[]): { state: MascotState; running: number } {
  const live = runs.filter((r) => r.adapter !== "shell" && ALIVE.has(r.processState));
  const some = (f: (r: MascotRun) => boolean) => live.some(f);
  const state: MascotState =
    live.length === 0
      ? "idle"
      : some((r) => r.openApprovals > 0 || r.activityState === "awaiting_approval" || r.activityState === "awaiting_input")
        ? "waiting"
        : some((r) => r.activityState === "working")
          ? "working"
          : some((r) => r.activityState === "response_finished")
            ? "finished"
            : "unknown";
  return { state, running: live.length };
}

// ---- ドット絵 ----
/** 1文字＝1ドット。C・c 体、W 腹、K 目、P くちばし・足、w・d ソリ、L・l 荷物、g 地面、O 承認待ち、I 応答終了、Q 補足（z・?） */
export type Dot = "C" | "c" | "W" | "K" | "P" | "w" | "d" | "L" | "l" | "g" | "O" | "I" | "Q";
export interface MascotFrame {
  ms: number;
  /** 色ごとのSVGパス */
  paths: [Dot, string][];
}

export const MASCOT_COLS = 31;
export const MASCOT_ROWS = 14;
/** ソリに載せる荷物（＝稼働数）の上限 */
export const MASCOT_MAX_LOAD = 3;

/** 印（!・?・吹き出し）を体より上に出すための余白 */
const TOP = 1;
const PENGUIN_X = 14;
const GROUND = "gg..ggg....g..ggg...gg....ggg...";
const CUBE = ["LLl", "LLl", "lll"];
const MARK = {
  sleep: ["QQQQ", "..Q.", ".Q..", "QQQQ"],
  bang: ["O", "O", "O", ".", "O"],
  question: ["QQQ", "..Q", ".QQ", "...", ".Q."],
  talk: ["IIIII", "IWIWI", "IIIII", ".I..."],
};

type Grid = string[][];

const blank = (cols: number, rows: number): Grid => Array.from({ length: rows }, () => Array<string>(cols).fill("."));

function put(grid: Grid, rows: string[], x: number, y: number) {
  rows.forEach((row, j) => {
    const line = grid[TOP + y + j];
    if (!line) return;
    [...row].forEach((ch, i) => {
      if (ch !== "." && x + i >= 0 && x + i < line.length) line[x + i] = ch;
    });
  });
}

/** ペンギン1羽の絵（12×12ドット。遊び場でも使う。DEC-20261224-penguin-playground） */
export function penguin(o: { eyes?: "open" | "shut"; feet?: "both" | "left" | "right" | "sit"; wave?: boolean } = {}): string[] {
  const { eyes = "open", feet = "both", wave = false } = o;
  const open = eyes === "open";
  return [
    "...CCCCCC...",
    "..CCCCCCCC..",
    "..CWWCCWWC..",
    open ? "..CWKWWKWC.." : "..CWWWWWWC..",
    open ? "..CWWPPWWC.." : "..CccPPccC..",
    "..CCWPPWCC..",
    wave ? "..CCWWWWCCCC" : ".CCWWWWWWCC.",
    wave ? ".CCWWWWWWC.." : "CCCWWWWWWCCC",
    wave ? "CCCWWWWWWC.." : "C.CWWWWWWC.C",
    wave ? "C.CWWWWWWC.." : "..CWWWWWWC..",
    "..cCWWWWCc..",
    { both: "...PP..PP...", left: "..PP........", right: "........PP..", sit: "..PPP..PPP.." }[feet],
  ];
}

function toPaths(grid: Grid): [Dot, string][] {
  const byDot = new Map<Dot, string>();
  grid.forEach((row, y) => {
    for (let x = 0; x < row.length; ) {
      const ch = row[x];
      let end = x + 1;
      while (end < row.length && row[end] === ch) end++;
      if (ch !== ".") byDot.set(ch as Dot, `${byDot.get(ch as Dot) ?? ""}M${x} ${y}h${end - x}v1h${x - end}z`);
      x = end;
    }
  });
  return [...byDot];
}

function frame(ms: number, o: { load: number; hitched?: boolean; shift?: number; rows: string[]; dx?: number; dy?: number; mark?: string[]; markX?: number; markY?: number; arm?: string[] }): MascotFrame {
  const grid = blank(MASCOT_COLS, MASCOT_ROWS);
  const shift = o.shift ?? 0;
  put(grid, [GROUND.slice(shift) + GROUND.slice(0, shift)], 0, MASCOT_ROWS - 1 - TOP);
  for (let i = 0; i < o.load; i++) put(grid, CUBE, 1 + i * 3, 6);
  put(grid, ["wwwwwwwwwww", ".d.......d.", "dddddddddddd"], 0, 9);
  if (o.hitched) put(grid, ["..ww", "ww.."], 11, 8);
  put(grid, o.rows, PENGUIN_X + (o.dx ?? 0), o.dy ?? 0);
  if (o.arm) put(grid, o.arm, PENGUIN_X + 10, 3);
  if (o.mark) put(grid, o.mark, PENGUIN_X + (o.markX ?? 12), o.markY ?? 0);
  return { ms, paths: toPaths(grid) };
}

/** 状態ごとのコマ。動きを止めるときは先頭のコマだけを使うため、先頭だけで状態が分かるようにする */
export function mascotFrames(state: MascotState, running: number): MascotFrame[] {
  const load = Math.min(MASCOT_MAX_LOAD, Math.max(0, running));
  switch (state) {
    case "working":
      // 地面の模様が一周するまでを1組にして、つなぎ目をなくす
      return Array.from({ length: GROUND.length }, (_, i) => frame(260, { load, hitched: true, shift: i, rows: penguin({ feet: i % 2 ? "right" : "left" }), dx: i % 2 }));
    case "waiting":
      return [
        [".CC.", ".CC.", ".CC."],
        ["..CC", "..CC", ".CC."],
      ].map((arm) => frame(520, { load, hitched: true, rows: penguin({ wave: true }), arm, mark: MARK.bang, markX: 15 }));
    case "finished": {
      const f = (ms: number, eyes: "open" | "shut") => frame(ms, { load, rows: penguin({ eyes }), mark: MARK.talk });
      return [f(3100, "open"), f(140, "shut")];
    }
    case "unknown": {
      // 首をかしげる：頭だけ1ドット横へずらす
      const lean = penguin().map((r, j) => (j < 5 ? `.${r.slice(0, -1)}` : r));
      return [frame(2200, { load, rows: lean, mark: MARK.question, markX: 13 }), frame(900, { load, rows: penguin(), mark: MARK.question, markX: 13 })];
    }
    case "idle": {
      const up = penguin({ eyes: "shut", feet: "sit" });
      const down = up.filter((_, j) => j !== 9); // 息を吐いて1ドット縮む
      return [3, 2, 1, 0].map((markY, i) => frame(900, { load: 0, rows: i < 2 ? up : down, dy: i < 2 ? 0 : 1, mark: MARK.sleep, markX: i < 2 ? 12 : 13, markY }));
    }
  }
}

// ---- アシスタントのペンギン（DEC-20261213-assistant-penguin） ----
// ソリも荷物も引かない1羽。アシスタントの run 1つの状態を見せる。状態の決め方は mascotState と同じ。
/** hello は起動前（まだ何も頼んでいない）のあいさつ */
export type BuddyState = MascotState | "hello";
export const BUDDY_COLS = 18;
export const BUDDY_ROWS = 13;
const BUDDY_X = 1;
const WAVE_ARMS = [
  [".CC.", ".CC.", ".CC."],
  ["..CC", "..CC", ".CC."],
];

function buddy(ms: number, o: { rows: string[]; dx?: number; dy?: number; arm?: string[]; mark?: string[]; markX?: number; markY?: number }): MascotFrame {
  const grid = blank(BUDDY_COLS, BUDDY_ROWS);
  put(grid, o.rows, BUDDY_X + (o.dx ?? 0), o.dy ?? 0);
  if (o.arm) put(grid, o.arm, BUDDY_X + 10, 3);
  if (o.mark) put(grid, o.mark, BUDDY_X + (o.markX ?? 12), o.markY ?? 0);
  return { ms, paths: toPaths(grid) };
}

/** アシスタントのペンギンのコマ。先頭のコマだけで状態が分かるようにする（動きを減らす設定で使う） */
export function buddyFrames(state: BuddyState): MascotFrame[] {
  switch (state) {
    case "hello":
      // 手を振って、ときどきまばたき
      return [
        buddy(480, { rows: penguin({ wave: true }), arm: WAVE_ARMS[0] }),
        buddy(480, { rows: penguin({ wave: true }), arm: WAVE_ARMS[1] }),
        buddy(480, { rows: penguin({ wave: true }), arm: WAVE_ARMS[0] }),
        buddy(1600, { rows: penguin({ wave: true }), arm: WAVE_ARMS[1] }),
        buddy(140, { rows: penguin({ wave: true, eyes: "shut" }), arm: WAVE_ARMS[1] }),
      ];
    case "working":
      // 考え中：その場で足踏みし、吹き出しの点が1つずつ増える
      // 先頭のコマで点を全部出しておく（止めたときも「考え中」と分かる）
      return ["I.I.I", ".....", "I....", "I.I.."].map((dots, i) => buddy(360, { rows: penguin({ feet: i % 2 ? "right" : "left" }), dx: i % 2, mark: [dots], markX: 12, markY: 2 }));
    case "waiting":
      return WAVE_ARMS.map((arm) => buddy(520, { rows: penguin({ wave: true }), arm, mark: MARK.bang, markX: 15 }));
    case "finished": {
      const f = (ms: number, eyes: "open" | "shut") => buddy(ms, { rows: penguin({ eyes }), mark: MARK.talk });
      return [f(3100, "open"), f(140, "shut")];
    }
    case "unknown": {
      const lean = penguin().map((r, j) => (j < 5 ? `.${r.slice(0, -1)}` : r));
      return [buddy(2200, { rows: lean, mark: MARK.question, markX: 13 }), buddy(900, { rows: penguin(), mark: MARK.question, markX: 13 })];
    }
    case "idle": {
      const up = penguin({ eyes: "shut", feet: "sit" });
      const down = up.filter((_, j) => j !== 9);
      return [3, 2, 1, 0].map((markY, i) => buddy(900, { rows: i < 2 ? up : down, dy: i < 2 ? 0 : 1, mark: MARK.sleep, markX: i < 2 ? 12 : 13, markY }));
    }
  }
}
