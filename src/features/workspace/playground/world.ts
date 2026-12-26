// ペンギンの遊び場（DEC-20261224-penguin-playground）の世界。位置・魚・ゲームの計算だけで、画面・時計・保存には触らない。
// 長さの単位はドット、時間は秒。毎コマ作り直すと無駄が多いので、World を書き換えて進める。乱数は World の種から作る（テストで同じ動きになる）。

export type Act = "stand" | "walk" | "slide" | "air" | "held" | "eat" | "love" | "sit" | "sleep" | "dizzy";
export type ItemKind = "fish" | "gold" | "ice";
export type FxKind = "heart" | "note" | "puff" | "plus1" | "plus3";

export interface Item {
  kind: ItemKind;
  /** 中心 */
  x: number;
  y: number;
  vy: number;
  /** 地面に落ちてからの秒数。落ちている途中は null */
  landed: number | null;
}
export interface Fx {
  kind: FxKind;
  x: number;
  y: number;
  age: number;
}
export interface Game {
  left: number;
  score: number;
  /** 次の物が落ちるまでの秒数 */
  next: number;
}
export interface World {
  w: number;
  h: number;
  /** 地面の高さ（ペンギンの足の下端） */
  floor: number;
  time: number;
  seed: number;
  /** ペンギンの中心と足の下端 */
  x: number;
  y: number;
  vx: number;
  vy: number;
  face: -1 | 0 | 1;
  act: Act;
  /** 今の動作が終わるまで。立っているときは次に歩き出すまで */
  wait: number;
  goal: number | null;
  /** 最後に遊んでもらってからの秒数 */
  calm: number;
  /** 続けてなでた回数 */
  pets: number;
  items: Item[];
  fx: Fx[];
  game: Game | null;
  /** 直前のゲームの点。まだ遊んでいなければ null */
  last: number | null;
  pointer: { x: number; y: number } | null;
  /** ゲーム中の左右のキー */
  dir: -1 | 0 | 1;
  /** ゲーム中、マウスの位置へ動くか（キーを使ったら、次にマウスを動かすまで false） */
  follow: boolean;
  /** 「視差効果を減らす」：頼まれていない動きをしない */
  quiet: boolean;
}

export const PENGUIN = 12;
export const GAME_SECONDS = 30;
export const POINTS: Record<ItemKind, number> = { fish: 1, gold: 3, ice: 0 };
export const FX_LIFE = 1.1;
/** 置いておける魚の数 */
export const MAX_FISH = 12;
/** ゲームで物が落ちる幅。画面の広さで点の取りやすさが変わらないようにする */
export const FIELD = 150;
export const SIT_AFTER = 18;
export const SLEEP_AFTER = 40;

const HALF = PENGUIN / 2;
const WALK = 24;
const SLIDE = 85;
const RUN = 95;
const SLIDE_FROM = 45;
/** ふつうの落ち方（魚）と、羽ばたきながらの落ち方（ペンギン） */
const GRAVITY = 90;
const FLUTTER = 70;
const FLUTTER_MAX = 42;
const JUMP = 78;
const JUMP_GRAVITY = 210;

const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));

function random(w: World): number {
  // mulberry32
  w.seed = (w.seed + 0x6d2b79f5) | 0;
  let t = Math.imul(w.seed ^ (w.seed >>> 15), 1 | w.seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}

export function createWorld(w: number, h: number, ground: number, seed = 1, quiet = false): World {
  const floor = h - ground;
  return { w, h, floor, time: 0, seed, x: w / 2, y: floor, vx: 0, vy: 0, face: 0, act: "stand", wait: 2, goal: null, calm: 0, pets: 0, items: [], fx: [], game: null, last: null, pointer: null, dir: 0, follow: true, quiet };
}

/** 大きさが変わったとき。横は割合を保ち、縦は地面からの高さを保つ */
export function resizeWorld(w: World, width: number, height: number, ground: number) {
  const floor = height - ground;
  const kx = width / w.w;
  const dy = floor - w.floor;
  w.x = clampX(w.x * kx, width);
  w.y += dy;
  for (const o of [...w.items, ...w.fx]) {
    o.x *= kx;
    o.y += dy;
  }
  if (w.goal !== null) w.goal = clampX(w.goal * kx, width);
  w.pointer = null;
  w.w = width;
  w.h = height;
  w.floor = floor;
}

const clampX = (x: number, w: number) => (w <= PENGUIN ? w / 2 : clamp(x, HALF, w - HALF));

/** ペンギンの上か（押しやすいように2ドット広げる） */
export function hitsPenguin(w: World, x: number, y: number): boolean {
  return Math.abs(x - w.x) <= HALF + 2 && y >= w.y - PENGUIN - 2 && y <= w.y + 2;
}

/** 頼まれた動きの途中か。動きを減らす設定では、この間だけ描き続ける */
export function isBusy(w: World): boolean {
  return !!w.game || w.items.length > 0 || w.fx.length > 0 || ["air", "held", "eat", "love", "dizzy", "slide"].includes(w.act) || w.goal !== null;
}

function setAct(w: World, act: Act, wait = 0) {
  w.act = act;
  w.wait = wait;
}

function touch(w: World) {
  w.calm = 0;
  if (w.act === "sleep" || w.act === "sit") setAct(w, "stand", 1);
}

function addFx(w: World, kind: FxKind, x = w.x, y = w.y - PENGUIN) {
  w.fx.push({ kind, x, y, age: 0 });
}

// ---- 遊ぶ操作 ----

/** 魚を落とす。場所を省くと、ペンギンから少し離れた空から落とす。置ける数を超えたら false */
export function dropFish(w: World, x?: number, y?: number): boolean {
  if (w.game) return false;
  touch(w);
  if (w.items.length >= MAX_FISH) return false;
  let at = x;
  if (at === undefined) {
    const away = 25 + random(w) * 45;
    const side = w.x + away > w.w - 4 ? -1 : w.x - away < 4 ? 1 : random(w) < 0.5 ? -1 : 1;
    at = w.x + side * away;
  }
  w.items.push({ kind: "fish", x: clamp(at, 4, Math.max(4, w.w - 4)), y: Math.min(y ?? 2, w.floor - 2), vy: 0, landed: null });
  return true;
}

export function pet(w: World) {
  if (w.game || w.act === "held" || w.act === "air") return;
  touch(w);
  w.pets++;
  w.goal = null;
  w.vx = 0;
  // 5回続けてなでると、音符を出して跳ねる
  if (w.pets % 5 === 0) {
    addFx(w, "note", w.x - 7);
    addFx(w, "note", w.x + 7);
    if (!w.quiet) return jumpUp(w);
  } else addFx(w, "heart", w.x + (w.pets % 2 ? 4 : -4));
  setAct(w, "love", 0.9);
}

export function grab(w: World) {
  if (w.game) return;
  touch(w);
  w.goal = null;
  w.vx = w.vy = 0;
  setAct(w, "held");
}

/** つかんでいる所（ペンギンの頭のあたり）を動かす */
export function moveHeld(w: World, x: number, y: number) {
  if (w.act !== "held") return;
  w.x = clampX(x, w.w);
  w.y = clamp(y + 4, PENGUIN, w.floor);
}

export function release(w: World) {
  if (w.act !== "held") return;
  touch(w);
  setAct(w, w.y < w.floor ? "air" : "stand", 1);
}

function jumpUp(w: World) {
  w.vy = -JUMP;
  setAct(w, "air");
}

export function startGame(w: World) {
  touch(w);
  w.items = [];
  w.fx = [];
  w.goal = null;
  w.vx = w.vy = 0;
  w.y = w.floor;
  w.dir = 0;
  w.follow = false;
  w.pets = 0;
  setAct(w, "stand");
  w.game = { left: GAME_SECONDS, score: 0, next: 0.6 };
}

/** やめる。点は残さない */
export function quitGame(w: World) {
  if (!w.game) return;
  w.game = null;
  w.items = [];
  w.vx = 0;
  if (w.act !== "air") setAct(w, "stand", 1);
}

export function jump(w: World) {
  if (w.game && w.act !== "air" && w.act !== "dizzy") jumpUp(w);
}

// ---- 時間を進める ----

export function step(w: World, dt: number) {
  w.time += dt;
  w.calm += dt;
  for (const f of w.fx) f.age += dt;
  w.fx = w.fx.filter((f) => f.age < FX_LIFE);
  if (w.game) stepGame(w, w.game, dt);
  else stepFish(w, dt);
  // ゲームは上で終わることがある
  if (w.game) stepRunner(w, dt);
  else stepFree(w, dt);
  w.x = clampX(w.x, w.w);
}

/** 取れる位置か（頭の少し上から足まで） */
function catches(w: World, o: Item): boolean {
  return Math.abs(o.x - w.x) < HALF + 2 && o.y > w.y - PENGUIN - 2 && o.y <= w.y + 1;
}

function stepFish(w: World, dt: number) {
  const canEat = w.act !== "held" && w.act !== "eat" && w.act !== "dizzy";
  let eaten = false;
  w.items = w.items.filter((o) => {
    if (o.landed === null) {
      o.vy += GRAVITY * dt;
      o.y += o.vy * dt;
      if (o.y >= w.floor - 1) {
        o.y = w.floor - 1;
        o.landed = 0;
      }
    } else o.landed += dt;
    if (!canEat || eaten || !catches(w, o)) return true;
    eaten = true;
    return false;
  });
  if (!eaten) return;
  w.calm = 0;
  addFx(w, "heart");
  if (w.act === "air") return;
  w.vx = 0;
  w.goal = null;
  setAct(w, "eat", 0.7);
}

function stepGame(w: World, g: Game, dt: number) {
  g.left -= dt;
  if (g.left <= 0) {
    w.last = g.score;
    w.game = null;
    w.items = [];
    w.vx = 0;
    w.calm = 0;
    if (w.act !== "air") setAct(w, "love", 1.4);
    return;
  }
  const progress = 1 - g.left / GAME_SECONDS;
  g.next -= dt;
  if (g.next <= 0) {
    g.next = 0.85 - 0.4 * progress;
    const r = random(w);
    // はじめの4秒は氷を落とさない
    const kind: ItemKind = r < 0.12 ? "gold" : r < 0.36 && progress > 4 / GAME_SECONDS ? "ice" : "fish";
    const field = Math.min(FIELD, w.w) - 10;
    // 落ちきるまでの時間は、画面の高さによらず 2.3秒 → 1.4秒
    const speed = w.floor / (2.3 - 0.9 * progress);
    w.items.push({ kind, x: w.w / 2 + (random(w) - 0.5) * field, y: -3, vy: kind === "gold" ? speed * 1.25 : speed, landed: null });
  }
  w.items = w.items.filter((o) => {
    if (o.landed !== null) {
      o.landed += dt;
      return o.landed < 0.35;
    }
    o.y += o.vy * dt;
    if (catches(w, o) && w.act !== "dizzy") {
      if (o.kind === "ice") {
        addFx(w, "puff");
        w.y = w.floor;
        w.vx = w.vy = 0;
        setAct(w, "dizzy", 0.9);
      } else {
        g.score += POINTS[o.kind];
        addFx(w, o.kind === "gold" ? "plus3" : "plus1", o.x, w.y - PENGUIN - 3);
      }
      return false;
    }
    if (o.y >= w.floor - 1) {
      o.y = w.floor - 1;
      o.landed = 0;
      if (o.kind === "ice") {
        addFx(w, "puff", o.x, w.floor - 2);
        return false;
      }
    }
    return true;
  });
}

/** ゲーム中のペンギン：キーかマウスで動く */
function stepRunner(w: World, dt: number) {
  if (w.act === "dizzy") {
    w.wait -= dt;
    if (w.wait > 0) return;
    setAct(w, "stand");
  }
  const to = w.dir === 0 && w.follow && w.pointer ? w.pointer.x - w.x : 0;
  const way = w.dir !== 0 ? w.dir : Math.abs(to) > 1.5 ? Math.sign(to) : 0;
  const reach = w.dir !== 0 ? Infinity : Math.abs(to);
  w.vx = way * RUN;
  w.x += way * Math.min(RUN * dt, reach);
  w.face = way as -1 | 0 | 1;
  if (w.act === "air") {
    fall(w, dt, JUMP_GRAVITY, Infinity);
    if (w.y < w.floor) return;
  }
  setAct(w, way ? "walk" : "stand");
}

/** 落とす。地面に着いたら足をそろえる */
function fall(w: World, dt: number, gravity: number, max: number) {
  w.vy = Math.min(max, w.vy + gravity * dt);
  w.y = Math.min(w.floor, w.y + w.vy * dt);
  if (w.y >= w.floor) w.vy = 0;
}

/** ゲームのないとき：魚を追い、なければ気ままに過ごす */
function stepFree(w: World, dt: number) {
  switch (w.act) {
    case "held":
      return;
    case "air":
      fall(w, dt, w.vy < 0 ? JUMP_GRAVITY : FLUTTER, FLUTTER_MAX);
      if (w.y >= w.floor) {
        if (!w.quiet) addFx(w, "puff", w.x, w.floor - 2);
        setAct(w, "stand", 1.2);
      }
      return;
    case "eat":
    case "love":
    case "dizzy":
      w.wait -= dt;
      if (w.wait <= 0) setAct(w, "stand", 1.5 + random(w) * 2);
      return;
  }
  const near = w.items.reduce<Item | null>((a, o) => (!a || Math.abs(o.x - w.x) < Math.abs(a.x - w.x) ? o : a), null);
  if (near) w.goal = clampX(near.x, w.w);
  if (w.goal !== null) return walkTo(w, w.goal, dt, !!near);

  w.vx = 0;
  lookAtPointer(w);
  if (w.act === "sleep") return;
  if (w.calm > SLEEP_AFTER) return setAct(w, "sleep");
  if (w.calm > SIT_AFTER) return setAct(w, "sit");
  if (w.quiet) return setAct(w, "stand");
  w.wait -= dt;
  if (w.wait <= 0) w.goal = clampX(w.x + (random(w) - 0.5) * 90, w.w);
  else w.act = "stand";
}

function walkTo(w: World, goal: number, dt: number, hurry: boolean) {
  const d = goal - w.x;
  const dist = Math.abs(d);
  if (dist < 1) {
    w.goal = null;
    w.vx = 0;
    return setAct(w, "stand", 1.5 + random(w) * 4);
  }
  // 遠い魚へは腹ですべる。近づいたら起き上がる
  const slide = hurry && (w.act === "slide" ? dist > 9 : dist > SLIDE_FROM);
  w.act = slide ? "slide" : "walk";
  const speed = slide ? SLIDE : hurry ? WALK * 1.6 : WALK;
  w.face = d > 0 ? 1 : -1;
  w.vx = w.face * speed;
  w.x += w.face * Math.min(speed * dt, dist);
}

function lookAtPointer(w: World) {
  const d = w.pointer ? w.pointer.x - w.x : 0;
  w.face = Math.abs(d) < HALF ? 0 : d > 0 ? 1 : -1;
}
