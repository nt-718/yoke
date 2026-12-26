// 遊び場（DEC-20261224-penguin-playground）を低解像度の canvas に描く。1マス＝1ドットで描き、CSS で拡大する。
// 空は塗らない（背景透過の設定で、ウィンドウの地がそのまま見えるように）。
import { mix } from "../../../shared/theme/palette";
import { FX_ROWS, IGLOO, ITEM_ROWS, penguinRows, SLEEP_MARK } from "./sprites";
import { FX_LIFE, type World } from "./world";

export type Colors = Record<string, string>;

/** 配色テーマの CSS 変数から色を作る。絵の1文字と、景色の名前が鍵 */
export function readColors(root: HTMLElement): Colors {
  const css = getComputedStyle(root);
  const v = (name: string, fallback: string) => {
    const s = css.getPropertyValue(name).trim();
    return /^#[0-9a-f]{6}$/i.test(s) ? s : fallback;
  };
  const dark = root.dataset.theme !== "light";
  const bg = v("--ib-bg", dark ? "#161821" : "#e8e9ec");
  const blue = v("--ib-blue", "#84a0c6");
  const cyan = v("--ib-cyan", "#89b8c2");
  const text = v("--text-3", "#868da8");
  const belly = v("--ms-belly", "#e3e5ec");
  const beak = v("--ms-beak", "#dcc377");
  // 夜の雪は青みを足す（灰色の床に見えないように）
  const snowy = (t: number) => mix(bg, mix(belly, blue, 0.5), t);
  return {
    C: v("--ms-coat", "#6b78a6"),
    c: v("--ms-coat-dark", "#525d87"),
    W: belly,
    K: v("--ms-ink", "#11131b"),
    P: beak,
    Q: text,
    R: v("--ib-red", "#e27878"),
    S: cyan,
    s: mix(cyan, dark ? bg : "#000000", 0.3),
    G: beak,
    o: mix(beak, dark ? bg : "#000000", 0.3),
    B: mix(cyan, "#ffffff", dark ? 0.45 : 0.2),
    b: mix(cyan, blue, 0.6),
    N: v("--ib-fg", "#c6c8d1"),
    U: text,
    Y: dark ? snowy(0.5) : mix(blue, "#ffffff", 0.78),
    y: dark ? snowy(0.38) : mix(blue, "#ffffff", 0.55),
    H: dark ? mix(bg, "#000000", 0.35) : mix(bg, blue, 0.75),
    snow: dark ? snowy(0.36) : mix(bg, "#ffffff", 0.75),
    snowTop: dark ? snowy(0.72) : "#ffffff",
    snowDot: dark ? snowy(0.27) : mix(bg, blue, 0.18),
    far: mix(bg, blue, dark ? 0.1 : 0.14),
    farLit: mix(bg, blue, dark ? 0.16 : 0.08),
    near: mix(bg, blue, dark ? 0.2 : 0.3),
    nearLit: mix(bg, blue, dark ? 0.32 : 0.18),
    cap: dark ? snowy(0.7) : "#ffffff",
    capDark: dark ? snowy(0.48) : mix(blue, "#ffffff", 0.75),
    aurora: mix(v("--ib-green", "#b4be82"), cyan, 0.45),
    aurora2: cyan,
    star: mix(bg, belly, dark ? 0.6 : 0.3),
    orb: dark ? mix(beak, belly, 0.55) : mix(beak, "#ffffff", 0.25),
    orbDark: dark ? mix(mix(beak, belly, 0.55), bg, 0.25) : mix(beak, "#ffffff", 0.5),
    flake: dark ? snowy(0.6) : mix(bg, blue, 0.35),
    cloud: mix(bg, "#ffffff", 0.7),
    night: dark ? "1" : "",
  };
}

type Ctx = CanvasRenderingContext2D;

function sprite(g: Ctx, c: Colors, rows: string[], x: number, y: number) {
  const x0 = Math.round(x);
  const y0 = Math.round(y);
  rows.forEach((row, j) => {
    for (let i = 0; i < row.length; ) {
      const ch = row[i];
      let end = i + 1;
      while (end < row.length && row[end] === ch) end++;
      if (ch !== ".") {
        g.fillStyle = c[ch];
        g.fillRect(x0 + i, y0 + j, end - i, 1);
      }
      i = end;
    }
  });
}

/** 場所だけで決まる乱数（景色が描き直しで動かないように） */
const hash = (n: number) => {
  const s = Math.sin(n * 127.1 + 311.7) * 43758.5453;
  return s - Math.floor(s);
};

function peak(g: Ctx, c: Colors, name: "far" | "near", cx: number, base: number, height: number, slope: number) {
  for (let j = 0; j < height; j++) {
    const half = Math.floor((j + 1) * slope + (hash(cx + j) - 0.5) * 2);
    if (half <= 0) continue;
    const y = base - height + j;
    const ridge = Math.round((hash(cx * 3 + Math.floor(j / 3)) - 0.5) * 3);
    g.fillStyle = c[`${name}Lit`];
    g.fillRect(cx - half, y, half + ridge, 1);
    g.fillStyle = c[name];
    g.fillRect(cx + ridge, y, half - ridge, 1);
    if (name === "far") continue;
    // 頂の雪。下の縁は、列ごとに長さを変えてぎざぎざにする
    for (let x = -half; x < half; x++) {
      if (j > height * 0.24 + hash(Math.floor((cx + x) / 2) * 7) * height * 0.2) continue;
      g.fillStyle = x < ridge ? c.cap : c.capDark;
      g.fillRect(cx + x, y, 1, 1);
    }
  }
}

/** 夜空のオーロラ。縦の筋を薄く重ねる */
function aurora(g: Ctx, c: Colors, w: number, floor: number) {
  for (const [color, top, phase] of [[c.aurora2, 0.3, 0], [c.aurora, 0.22, 1.7]] as const) {
    for (let x = 0; x < w; x++) {
      const k = x / w;
      const y = floor * (top + 0.07 * Math.sin(k * 7 + phase) + 0.03 * Math.sin(k * 19 + phase));
      const len = floor * (0.14 + 0.1 * Math.sin(k * 11 + phase * 2) + 0.05 * hash(x + 300));
      const edge = Math.sin(Math.PI * Math.min(1, Math.max(0, (k - 0.22) / 0.7)));
      for (let j = 0; j < len; j += 2) {
        g.globalAlpha = 0.2 * edge * (1 - Math.abs(j / len - 0.65) / 0.65);
        if (g.globalAlpha <= 0) continue;
        g.fillStyle = color;
        g.fillRect(x, Math.round(y + j), 1, 2);
      }
    }
  }
  g.globalAlpha = 1;
}

/** 動かない景色。大きさか配色が変わったときだけ描き直す */
export function drawScene(g: Ctx, c: Colors, w: number, h: number, floor: number) {
  g.clearRect(0, 0, w, h);
  if (c.night) aurora(g, c, w, floor);
  const orbX = Math.round(w * 0.16);
  const orbY = Math.max(9, Math.round(floor * 0.24));
  for (let j = -6; j <= 6; j++) {
    const half = Math.round(Math.sqrt(42 - j * j));
    g.fillStyle = c.orb;
    g.fillRect(orbX - half, orbY + j, half * 2, 1);
  }
  g.fillStyle = c.orbDark;
  if (c.night) {
    g.fillRect(orbX - 3, orbY - 3, 3, 2);
    g.fillRect(orbX + 1, orbY + 1, 2, 2);
    g.fillRect(orbX - 2, orbY + 3, 2, 1);
  } else {
    // 昼は雲
    for (const [fx, fy, len] of [[0.34, 0.2, 20], [0.62, 0.12, 26], [0.88, 0.3, 18]]) {
      const x = Math.round(w * fx);
      const y = Math.round(floor * fy);
      g.fillStyle = c.cloud;
      g.fillRect(x, y, len, 3);
      g.fillRect(x + 4, y - 2, len - 11, 2);
      g.fillRect(x + 7, y - 3, 6, 1);
    }
  }
  const tall = Math.min(floor * 0.62, 58);
  for (let i = 0, x = -6; x < w + 30; i++, x += 26 + hash(i) * 22) peak(g, c, "far", Math.round(x), floor, Math.round(tall * (0.55 + hash(i + 40) * 0.45)), 0.75);
  for (let i = 0, x = 14; x < w + 30; i++, x += 48 + hash(i + 9) * 50) peak(g, c, "near", Math.round(x), floor, Math.round(tall * (0.35 + hash(i + 70) * 0.35)), 0.95);
  g.fillStyle = c.snow;
  g.fillRect(0, floor, w, h - floor);
  g.fillStyle = c.snowTop;
  g.fillRect(0, floor, w, 1);
  g.fillStyle = c.snowDot;
  for (let i = 0; i < (w * (h - floor)) / 60; i++) g.fillRect(Math.floor(hash(i) * w), floor + 2 + Math.floor(hash(i + 500) * (h - floor - 2)), 1 + Math.floor(hash(i + 900) * 3), 1);
  if (w > 110) sprite(g, c, IGLOO, w * 0.8 - 13, floor - IGLOO.length + 1);
}

export function drawWorld(g: Ctx, c: Colors, w: World, scene: CanvasImageSource) {
  g.clearRect(0, 0, w.w, w.h);
  const t = w.quiet ? 0 : w.time;
  if (c.night)
    for (let i = 0; i < w.w / 9; i++) {
      // またたき：それぞれ違う間合いで、ときどき消える
      if (Math.sin(t * (0.6 + hash(i)) + i * 2) < -0.8) continue;
      g.fillStyle = hash(i + 33) > 0.75 ? c.orb : c.star;
      g.fillRect(Math.floor(hash(i + 100) * w.w), Math.floor(hash(i + 200) * w.floor * 0.6), 1, 1);
    }
  g.drawImage(scene, 0, 0);

  for (const o of w.items) {
    const rows = ITEM_ROWS[o.kind];
    sprite(g, c, rows, o.x - rows[0].length / 2, o.landed === null ? o.y - rows.length / 2 : w.floor - rows.length + 1);
  }

  const rows = penguinRows(w);
  // 地面から離れているときは影で高さを見せる
  if (w.y < w.floor - 1) {
    const half = Math.max(2, 5 - Math.floor((w.floor - w.y) / 14));
    g.fillStyle = c.snowDot;
    g.fillRect(Math.round(w.x) - half, w.floor + 1, half * 2, 1);
  }
  const hop = w.act === "love" && !w.quiet ? Math.floor(w.time * 6) % 2 : 0;
  sprite(g, c, rows, w.x - rows[0].length / 2, w.y - rows.length + 1 - hop);
  if (w.act === "sleep") {
    const k = w.quiet ? 0 : (w.time % 3.6) / 3.6;
    sprite(g, c, SLEEP_MARK, w.x + 6 + k * 3, w.y - 13 - k * 7);
  }
  if (w.act === "dizzy") {
    g.fillStyle = c.G;
    for (let i = 0; i < 3; i++) {
      const a = w.time * 7 + i * 2.1;
      g.fillRect(Math.round(w.x + Math.cos(a) * 7), Math.round(w.y - 14 + Math.sin(a) * 2), 1, 1);
    }
  }
  for (const f of w.fx) {
    const k = f.age / FX_LIFE;
    const art = FX_ROWS[f.kind];
    if (f.kind === "puff") {
      if (k < 0.35) sprite(g, c, art, f.x - 4, f.y);
    } else if (k < 0.75 || Math.floor(f.age * 14) % 2) sprite(g, c, art, f.x - art[0].length / 2, f.y - art.length - (w.quiet ? 0 : k * 9));
  }

  g.fillStyle = c.flake;
  for (let i = 0; i < w.w / 7; i++) {
    const fall = (hash(i + 7) * w.floor + t * (4 + hash(i + 17) * 5)) % w.floor;
    const x = (hash(i + 27) * w.w + Math.sin(t * 0.5 + i) * 3 + w.w) % w.w;
    g.fillRect(Math.floor(x), Math.floor(fall), 1, 1);
  }
}
