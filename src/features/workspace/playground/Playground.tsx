// ペンギンの遊び場（DEC-20261224-penguin-playground）。タブを1つも開いていないときの画面の中央に出す。
// 世界の計算は world.ts、絵は sprites.ts・draw.ts。ここは描画のループと、マウス・キー・ボタンだけを受け持つ。
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { tr } from "../../../shared/i18n";
import { Button } from "../../../shared/ui";
import { readBest, saveBest } from "./best";
import { type Colors, drawScene, drawWorld, readColors } from "./draw";
import { createWorld, dropFish, grab, hitsPenguin, isBusy, jump, moveHeld, pet, quitGame, release, resizeWorld, startGame, step, type World } from "./world";

/** 地面の高さ（px）。ボタンの列が載る */
const GROUND_PX = 58;
/** 1回に進める時間の上限（秒）。止まっていた間の分をまとめて進めない */
const MAX_DT = 0.05;
/** 寝ている間の描く間隔（ミリ秒） */
const SLEEP_MS = 250;

interface Hud {
  game: { left: number; score: number } | null;
  /** 直前のゲームの結果 */
  result: { score: number; record: boolean } | null;
}

/** 1ドットの大きさ（px）。広いほど大きくする。整数にして絵をにじませない */
const dotFor = (w: number, h: number) => Math.min(8, Math.max(4, Math.round(Math.min(w / 170, h / 95))));

export function Playground() {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const world = useRef<World | null>(null);
  /** 止まっているループを起こす */
  const wake = useRef<() => void>(() => {});
  /** 押した所。動かしたら「つかむ」、動かさなければ「なでる」 */
  const press = useRef<{ x: number; y: number } | null>(null);
  const [hud, setHud] = useState<Hud>({ game: null, result: null });
  const [best, setBest] = useState(readBest);
  const playing = !!hud.game;

  useEffect(() => {
    const el = box.current;
    const cv = canvas.current;
    const g = cv?.getContext("2d");
    if (!el || !cv || !g) return;
    const scene = document.createElement("canvas");
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
    let colors: Colors = readColors(document.documentElement);
    let raf = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let before: number | null = null;
    let shown = "";

    const paint = () => {
      if (world.current) drawWorld(g, colors, world.current, scene);
    };
    const redrawScene = () => {
      const w = world.current;
      const sg = scene.getContext("2d");
      if (!w || !sg) return;
      scene.width = w.w;
      scene.height = w.h;
      drawScene(sg, colors, w.w, w.h, w.floor);
      paint();
    };
    /** 点と残り時間は、見える値が変わったときだけ React へ渡す */
    const report = (w: World, wasPlaying: boolean) => {
      const game = w.game ? { left: Math.ceil(w.game.left), score: w.game.score } : null;
      const key = game ? `${game.left}:${game.score}` : "";
      if (key === shown) return;
      shown = key;
      if (game) return setHud({ game, result: null });
      if (!wasPlaying) return;
      const score = w.last ?? 0;
      const record = saveBest(score);
      if (record) setBest(score);
      setHud({ game: null, result: { score, record } });
    };
    const tick = (now: number) => {
      raf = 0;
      const w = world.current;
      if (!w || document.hidden) {
        before = null;
        return;
      }
      const dt = before === null ? 0 : (now - before) / 1000;
      before = now;
      const wasPlaying = !!w.game;
      step(w, Math.min(dt, w.act === "sleep" ? SLEEP_MS / 1000 : MAX_DT));
      report(w, wasPlaying);
      paint();
      if (w.quiet && !isBusy(w)) before = null;
      else if (w.act === "sleep") timer = setTimeout(() => (raf = requestAnimationFrame(tick)), SLEEP_MS);
      else raf = requestAnimationFrame(tick);
    };
    const start = () => {
      clearTimeout(timer);
      if (!raf) raf = requestAnimationFrame(tick);
    };
    wake.current = start;

    const ro = new ResizeObserver(() => {
      const W = el.clientWidth;
      const H = el.clientHeight;
      if (W < 40 || H < 40) return;
      const dot = dotFor(W, H);
      const w = Math.ceil(W / dot);
      const h = Math.ceil(H / dot);
      const ground = Math.round(GROUND_PX / dot);
      if (!world.current) world.current = createWorld(w, h, ground, (Math.random() * 2 ** 31) | 0, reduce.matches);
      else if (world.current.w === w && world.current.h === h) return;
      else resizeWorld(world.current, w, h, ground);
      cv.width = w;
      cv.height = h;
      cv.style.width = `${w * dot}px`;
      cv.style.height = `${h * dot}px`;
      redrawScene();
      start();
    });
    ro.observe(el);
    // 配色・明暗を変えたら塗り直す（theme.ts がルート要素の属性と CSS 変数を変える）
    const mo = new MutationObserver(() => {
      colors = readColors(document.documentElement);
      redrawScene();
    });
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["style", "data-theme", "data-palette"] });
    const onReduce = () => {
      if (world.current) world.current.quiet = reduce.matches;
      start();
    };
    reduce.addEventListener("change", onReduce);
    document.addEventListener("visibilitychange", start);
    return () => {
      cancelAnimationFrame(raf);
      clearTimeout(timer);
      ro.disconnect();
      mo.disconnect();
      reduce.removeEventListener("change", onReduce);
      document.removeEventListener("visibilitychange", start);
      wake.current = () => {};
    };
  }, []);

  const act = (f: (w: World) => void) => {
    if (!world.current) return;
    f(world.current);
    wake.current();
  };
  const at = (e: PointerEvent, w: World) => {
    const r = canvas.current!.getBoundingClientRect();
    return { x: ((e.clientX - r.left) / r.width) * w.w, y: ((e.clientY - r.top) / r.height) * w.h };
  };
  const play = () => {
    setHud((h) => ({ ...h, result: null }));
    act(startGame);
    box.current?.focus({ preventScroll: true });
  };
  const quit = () => {
    act(quitGame);
    setHud({ game: null, result: null });
    // 「やめる」は消えるので、フォーカスを遊び場に残す
    box.current?.focus({ preventScroll: true });
  };

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    act((w) => {
      const p = at(e, w);
      w.pointer = p;
      if (w.game) {
        w.follow = true;
        return jump(w);
      }
      if (!hitsPenguin(w, p.x, p.y)) return void dropFish(w, p.x, p.y);
      press.current = p;
      e.currentTarget.setPointerCapture(e.pointerId);
    });
  };
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) =>
    act((w) => {
      const p = at(e, w);
      w.pointer = p;
      w.follow = true;
      const from = press.current;
      if (from && w.act !== "held" && Math.hypot(p.x - from.x, p.y - from.y) > 2) grab(w);
      moveHeld(w, p.x, p.y);
    });
  const onPointerUp = () => {
    if (!press.current) return;
    press.current = null;
    act((w) => (w.act === "held" ? release(w) : pet(w)));
  };
  const onPointerLeave = () => act((w) => (w.pointer = null));

  // ゲーム中のキー。1文字のショートカット（j・g など）へも渡さない。渡すと一覧へフォーカスが移り、遊べなくなる。
  // Tab と、⌘ などの付いたキーは渡す
  const onKey = (e: KeyboardEvent, down: boolean) => {
    const w = world.current;
    if (!w?.game || e.metaKey || e.ctrlKey || e.altKey || e.target !== e.currentTarget) return;
    const dir = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
    if (dir) {
      w.follow = false;
      if (down) w.dir = dir;
      else if (w.dir === dir) w.dir = 0;
    } else if (e.key === " " || e.key === "ArrowUp") {
      if (down && !e.repeat) jump(w);
    } else if (e.key === "Escape") {
      if (down) quit();
    } else if (e.key.length > 1) return;
    e.preventDefault();
    e.stopPropagation();
  };

  return (
    <section className="pg" aria-label={tr("ペンギンの遊び場", "Penguin playground")}>
      <div
        ref={box}
        className={`pg-stage ${playing ? "pg-playing" : ""}`}
        role={playing ? "application" : undefined}
        aria-label={playing ? tr("魚とり：←→で動く、Spaceで跳ぶ、Escでやめる", "Catch the fish: ←→ to move, Space to jump, Esc to quit") : undefined}
        tabIndex={playing ? 0 : -1}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onPointerLeave={onPointerLeave}
        onKeyDown={(e) => onKey(e, true)}
        onKeyUp={(e) => onKey(e, false)}
        onBlur={() => act((w) => (w.dir = 0))}
      >
        <canvas ref={canvas} className="pg-canvas" aria-hidden="true" />
      </div>
      <div className="pg-hud">
        {hud.game && (
          <>
            <span className="pg-stat">
              <span className="dim small">{tr("残り", "Time")}</span> <b>{hud.game.left}</b>
            </span>
            <span className="pg-stat">
              <span className="dim small">{tr("点", "Score")}</span> <b>{hud.game.score}</b>
            </span>
          </>
        )}
        <span role="status">
          {hud.result && (
            <span className="pg-stat">
              <b>{tr(`${hud.result.score}点`, `${hud.result.score} pts`)}</b> {hud.result.record && <span className="pg-record">{tr("最高記録", "New best")}</span>}
            </span>
          )}
        </span>
      </div>
      <div className="pg-actions">
        {playing ? (
          <Button size="sm" title={tr("ゲームをやめる（Esc）", "Quit the game (Esc)")} onClick={quit}>
            {tr("やめる", "Quit")}
          </Button>
        ) : (
          <>
            <Button size="sm" title={tr("空いた所を押しても、そこに魚が落ちます", "You can also click any empty spot to drop a fish there")} onClick={() => act((w) => dropFish(w))}>
              {tr("魚をあげる", "Give a fish")}
            </Button>
            <Button size="sm" title={tr("ペンギンを押してもなでられます。ドラッグで持ち上げられます", "You can also click the penguin, or drag to pick it up")} onClick={() => act(pet)}>
              {tr("なでる", "Pet")}
            </Button>
            <Button size="sm" title={tr("30秒。マウスか←→で動き、クリックかSpaceで跳ぶ。金の魚は3点、氷はよける", "30 seconds. Move with the mouse or ←→, jump with a click or Space. Gold fish are worth 3; dodge the ice")} onClick={play}>
              {hud.result ? tr("もう一度", "Play again") : tr("魚とり", "Catch fish")}
            </Button>
          </>
        )}
        {best > 0 && <span className="pg-best small">{tr(`最高 ${best}点`, `Best ${best}`)}</span>}
      </div>
    </section>
  );
}
