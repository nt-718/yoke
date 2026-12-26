import { describe, expect, it } from "vitest";
import { FX_ROWS, IGLOO, ITEM_ROWS, mirror, penguinRows, SLEEP_MARK } from "./sprites";
import { type Act, createWorld } from "./world";

const ACTS: Act[] = ["stand", "walk", "slide", "air", "held", "eat", "love", "sit", "sleep", "dizzy"];

describe("遊び場のドット絵（DEC-20261224-penguin-playground）", () => {
  it("どの動作の絵も、行の長さがそろい、知らない色を使わない", () => {
    const w = createWorld(200, 90, 12);
    const all: string[][] = [...Object.values(ITEM_ROWS), ...Object.values(FX_ROWS), SLEEP_MARK, IGLOO];
    for (const act of ACTS) {
      for (const face of [-1, 0, 1] as const) {
        for (let t = 0; t < 4; t += 0.05) all.push(penguinRows({ ...w, act, face, time: t }));
      }
    }
    for (const rows of all) {
      for (const r of rows) {
        expect(r).toHaveLength(rows[0].length);
        expect(r).toMatch(/^[.CcWKPRSsGoBbNUYyHQ]+$/);
      }
    }
  });

  it("向きで絵が変わる。左向きの腹すべりは右向きを裏返したもの", () => {
    const w = createWorld(200, 90, 12);
    const at = (act: Act, face: -1 | 0 | 1) => penguinRows({ ...w, act, face, time: 1 });
    expect(new Set([-1, 0, 1].map((f) => at("stand", f as -1 | 0 | 1).join())).size).toBe(3);
    expect(at("slide", -1)).toEqual(mirror(at("slide", 1)));
  });
});
