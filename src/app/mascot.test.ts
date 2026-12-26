import { describe, expect, it } from "vitest";
import { BUDDY_COLS, BUDDY_ROWS, type BuddyState, buddyFrames, MASCOT_COLS, MASCOT_ROWS, type Dot, type MascotFrame, type MascotRun, type MascotState, mascotFrames, mascotState } from "./mascot";

const run = (activityState: string, over: Partial<MascotRun> = {}): MascotRun => ({ adapter: "claude_code", processState: "running", activityState, openApprovals: 0, ...over });

/** 1つの色のドット数 */
function dots(f: MascotFrame, dot: Dot): number {
  const d = f.paths.find(([k]) => k === dot)?.[1] ?? "";
  return [...d.matchAll(/h(\d+)v1/g)].reduce((n, m) => n + Number(m[1]), 0);
}

describe("左上のペンギンの状態（DEC-20261202-penguin-status-icon）", () => {
  it("動いているセッションがなければ「稼働なし」", () => {
    expect(mascotState([])).toEqual({ state: "idle", running: 0 });
    expect(mascotState([run("working", { processState: "exited" }), run("working", { processState: "lost" })])).toEqual({ state: "idle", running: 0 });
  });

  it("シェルは数えない", () => {
    expect(mascotState([run("unknown", { adapter: "shell" })])).toEqual({ state: "idle", running: 0 });
    expect(mascotState([run("unknown", { adapter: "shell" }), run("working")])).toEqual({ state: "working", running: 1 });
  });

  it("承認・入力待ち、作業中、応答終了、状態不明の順に優先する", () => {
    expect(mascotState([run("working"), run("awaiting_input")]).state).toBe("waiting");
    expect(mascotState([run("working"), run("awaiting_approval")]).state).toBe("waiting");
    expect(mascotState([run("response_finished"), run("working"), run("unknown")])).toEqual({ state: "working", running: 3 });
    expect(mascotState([run("unknown"), run("response_finished")]).state).toBe("finished");
    expect(mascotState([run("unknown")]).state).toBe("unknown");
    // 未知の状態を、作業中や終了と決めつけない
    expect(mascotState([run("something_new")]).state).toBe("unknown");
  });

  it("開いている承認があれば、活動の記録が作業中でも承認待ちにする", () => {
    expect(mascotState([run("working", { openApprovals: 1 })]).state).toBe("waiting");
  });
});

describe("左上のペンギンのコマ", () => {
  const STATES: MascotState[] = ["working", "waiting", "finished", "unknown", "idle"];

  it("どのコマも枠からはみ出さず、時間を持つ", () => {
    for (const s of STATES) {
      for (const f of mascotFrames(s, 3)) {
        expect(f.ms).toBeGreaterThan(0);
        for (const [, d] of f.paths) {
          for (const m of d.matchAll(/M(\d+) (\d+)h(\d+)/g)) {
            expect(Number(m[1]) + Number(m[3])).toBeLessThanOrEqual(MASCOT_COLS);
            expect(Number(m[2])).toBeLessThan(MASCOT_ROWS);
          }
        }
      }
    }
  });

  it("荷物は稼働数と同じで、3つまで。寝ているときは載せない", () => {
    const cubes = (s: MascotState, n: number) => dots(mascotFrames(s, n)[0], "L") / 4;
    expect([1, 2, 3, 8].map((n) => cubes("working", n))).toEqual([1, 2, 3, 3]);
    expect(cubes("idle", 0)).toBe(0);
  });

  it("先頭のコマだけで状態が分かる印がある（動きを減らす設定で使う）", () => {
    const first = (s: MascotState) => mascotFrames(s, 1)[0];
    expect(dots(first("waiting"), "O")).toBeGreaterThan(0);
    expect(dots(first("finished"), "I")).toBeGreaterThan(0);
    expect(dots(first("unknown"), "Q")).toBeGreaterThan(0);
    expect(dots(first("idle"), "Q")).toBeGreaterThan(0);
    for (const s of ["working", "finished", "unknown", "idle"] as const) expect(dots(first(s), "O")).toBe(0);
  });

  it("作業中は地面が途切れず、足を交互に動かす", () => {
    const fs = mascotFrames("working", 1);
    expect(fs.length % 2).toBe(0);
    expect(fs[0].paths).not.toEqual(fs[1].paths);
  });
});

describe("アシスタントのペンギンのコマ（DEC-20261213-assistant-penguin）", () => {
  const STATES: BuddyState[] = ["hello", "working", "waiting", "finished", "unknown", "idle"];

  it("どのコマも枠からはみ出さず、時間を持つ。ソリと荷物は描かない", () => {
    for (const s of STATES) {
      const fs = buddyFrames(s);
      expect(fs.length).toBeGreaterThan(1);
      for (const f of fs) {
        expect(f.ms).toBeGreaterThan(0);
        for (const ch of ["w", "d", "L", "l", "g"] as Dot[]) expect(dots(f, ch)).toBe(0);
        for (const [, d] of f.paths) {
          for (const m of d.matchAll(/M(\d+) (\d+)h(\d+)/g)) {
            expect(Number(m[1]) + Number(m[3])).toBeLessThanOrEqual(BUDDY_COLS);
            expect(Number(m[2])).toBeLessThan(BUDDY_ROWS);
          }
        }
      }
    }
  });

  it("先頭のコマだけで状態が分かる（動きを減らす設定で使う）", () => {
    const first = (s: BuddyState) => buddyFrames(s)[0];
    expect(dots(first("waiting"), "O")).toBeGreaterThan(0);
    expect(dots(first("working"), "I")).toBe(3);
    expect(dots(first("finished"), "I")).toBeGreaterThan(3);
    expect(dots(first("unknown"), "Q")).toBeGreaterThan(0);
    expect(dots(first("idle"), "Q")).toBeGreaterThan(0);
    for (const s of ["hello", "working", "finished", "unknown", "idle"] as const) expect(dots(first(s), "O")).toBe(0);
    expect(new Set(STATES.map((s) => JSON.stringify(first(s).paths))).size).toBe(STATES.length);
  });
});
