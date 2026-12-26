import { describe, expect, it } from "vitest";
import { createWorld, dropFish, GAME_SECONDS, grab, hitsPenguin, isBusy, jump, MAX_FISH, moveHeld, PENGUIN, pet, quitGame, release, resizeWorld, SIT_AFTER, SLEEP_AFTER, startGame, step, type World } from "./world";

const DT = 1 / 60;
function run(w: World, seconds: number, each?: (w: World) => void) {
  for (let i = 0; i < Math.round(seconds / DT); i++) {
    step(w, DT);
    each?.(w);
  }
}
const world = (quiet = false) => createWorld(200, 90, 12, 7, quiet);

describe("遊び場のペンギン（DEC-20261224-penguin-playground）", () => {
  it("落ちた魚を取りに行って食べ、ハートを出す", () => {
    const w = world();
    expect(dropFish(w, 20, 5)).toBe(true);
    const acts = new Set<string>();
    let hearts = 0;
    run(w, 6, () => {
      acts.add(w.act);
      hearts = Math.max(hearts, w.fx.filter((f) => f.kind === "heart").length);
    });
    expect(w.items).toEqual([]);
    expect(hearts).toBe(1);
    // 遠い魚へは腹ですべり、近づいたら歩いて食べる
    for (const a of ["slide", "walk", "eat"]) expect(acts).toContain(a);
  });

  it("続けて落としても、全部食べる。置ける数には上限がある", () => {
    const w = world();
    for (let i = 0; i < MAX_FISH; i++) expect(dropFish(w, 10 + i * 15, 0)).toBe(true);
    expect(dropFish(w, 50, 0)).toBe(false);
    run(w, 40);
    expect(w.items).toEqual([]);
  });

  it("場所を決めずにあげた魚は、画面の中に落ちる", () => {
    for (const x of [6, 100, 194]) {
      const w = world();
      w.x = x;
      for (let i = 0; i < MAX_FISH; i++) dropFish(w);
      for (const f of w.items) {
        expect(f.x).toBeGreaterThanOrEqual(4);
        expect(f.x).toBeLessThanOrEqual(196);
      }
    }
  });

  it("なでるとハート。5回続けると音符を出して跳ねる", () => {
    const w = world();
    pet(w);
    expect(w.act).toBe("love");
    expect(w.fx.map((f) => f.kind)).toEqual(["heart"]);
    for (let i = 0; i < 4; i++) pet(w);
    expect(w.act).toBe("air");
    expect(w.fx.filter((f) => f.kind === "note")).toHaveLength(2);
    run(w, 2);
    expect(w.y).toBe(w.floor);
  });

  it("つかんで持ち上げ、放すと地面まで落ちる。枠の外へは出ない", () => {
    const w = world();
    expect(hitsPenguin(w, w.x, w.y - 5)).toBe(true);
    expect(hitsPenguin(w, w.x + 20, w.y - 5)).toBe(false);
    grab(w);
    moveHeld(w, -50, -50);
    expect(w.x).toBe(PENGUIN / 2);
    expect(w.y).toBe(PENGUIN);
    run(w, 1);
    expect(w.act).toBe("held");
    release(w);
    expect(w.act).toBe("air");
    run(w, 4);
    expect(w.y).toBe(w.floor);
    expect(w.act).not.toBe("air");
  });

  it("放っておくと歩き、座り、寝る。遊ぶと起きる", () => {
    const w = world();
    const start = w.x;
    let moved = false;
    run(w, SIT_AFTER - 1, () => (moved ||= w.x !== start));
    expect(moved).toBe(true);
    run(w, 6);
    expect(w.act).toBe("sit");
    run(w, SLEEP_AFTER);
    expect(w.act).toBe("sleep");
    expect(isBusy(w)).toBe(false);
    dropFish(w, 100, 0);
    expect(w.act).toBe("stand");
  });

  it("動きを減らす設定では、頼まれるまで動かず、頼まれた動きは終わる", () => {
    const w = world(true);
    const start = w.x;
    run(w, SIT_AFTER - 1, () => expect(isBusy(w)).toBe(false));
    expect(w.x).toBe(start);
    dropFish(w, 30, 0);
    expect(isBusy(w)).toBe(true);
    run(w, 10);
    expect(w.items).toEqual([]);
    expect(isBusy(w)).toBe(false);
  });

  it("大きさが変わっても、地面の上・枠の中にいる", () => {
    const w = world();
    w.x = 190;
    dropFish(w, 180, 10);
    resizeWorld(w, 80, 60, 10);
    expect(w.y).toBe(50);
    expect(w.x).toBeCloseTo(74);
    expect(w.items[0].x).toBeCloseTo(72);
    run(w, 5);
    expect(w.items).toEqual([]);
  });
});

describe("魚とりゲーム（DEC-20261224-penguin-playground）", () => {
  /** いちばん低い魚へ動く（氷は見ない） */
  const chase = (w: World) => {
    const f = w.items.filter((o) => o.kind !== "ice" && o.landed === null).sort((a, b) => b.y - a.y)[0];
    w.dir = !f || Math.abs(f.x - w.x) < 2 ? 0 : f.x > w.x ? 1 : -1;
  };

  it("30秒で終わり、点が残る。止まっているより動いた方が点が高い", () => {
    const still = world();
    startGame(still);
    run(still, GAME_SECONDS + 0.1);
    const w = world();
    startGame(w);
    run(w, GAME_SECONDS - 0.5, chase);
    expect(w.game).not.toBeNull();
    run(w, 0.6, chase);
    expect(w.game).toBeNull();
    expect(w.items).toEqual([]);
    expect(w.last).toBeGreaterThan(15);
    expect(w.last!).toBeGreaterThan(still.last! * 2);
  });

  it("魚は1点、金の魚は3点。氷に当たると点は増えず、しばらく動けない", () => {
    const w = world();
    startGame(w);
    const put = (kind: "fish" | "gold" | "ice") => w.items.push({ kind, x: w.x, y: w.floor - 10, vy: 10, landed: null });
    put("fish");
    step(w, DT);
    expect(w.game!.score).toBe(1);
    put("gold");
    step(w, DT);
    expect(w.game!.score).toBe(4);
    put("ice");
    step(w, DT);
    expect(w.game!.score).toBe(4);
    expect(w.act).toBe("dizzy");
    const x = w.x;
    w.dir = 1;
    run(w, 0.5);
    expect(w.x).toBe(x);
    run(w, 0.6);
    expect(w.x).toBeGreaterThan(x);
  });

  it("キーが先。マウスは動かしたときだけ追う", () => {
    const w = world();
    startGame(w);
    w.pointer = { x: 20, y: 40 };
    const x = w.x;
    run(w, 0.2);
    expect(w.x).toBe(x);
    w.follow = true;
    run(w, 0.2);
    expect(w.x).toBeLessThan(x);
    w.dir = 1;
    const y = w.x;
    run(w, 0.2);
    expect(w.x).toBeGreaterThan(y);
  });

  it("跳べる。跳んでいる間は二度跳べない", () => {
    const w = world();
    startGame(w);
    jump(w);
    let top = w.floor;
    run(w, 0.2, () => (top = Math.min(top, w.y)));
    const vy = w.vy;
    jump(w);
    expect(w.vy).toBe(vy);
    run(w, 1, () => (top = Math.min(top, w.y)));
    expect(top).toBeLessThan(w.floor - 10);
    expect(w.y).toBe(w.floor);
  });

  it("やめると点は残らず、ゲーム中は魚をあげられない", () => {
    const w = world();
    startGame(w);
    expect(dropFish(w, 10, 0)).toBe(false);
    run(w, 3);
    quitGame(w);
    expect(w.game).toBeNull();
    expect(w.last).toBeNull();
    expect(w.items).toEqual([]);
  });
});
