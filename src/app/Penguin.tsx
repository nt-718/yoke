// サイドメニュー左上のペンギン（DEC-20261202-penguin-status-icon）と、アシスタントのペンギン（DEC-20261213-assistant-penguin）。稼働中のセッション全体の状態を、動きで見せる飾り。
// 件数・状態の文字はステータスラインとセッションの一覧にあるので、これだけに頼らせない。
import { useEffect, useMemo, useState } from "react";
import { call } from "../shared/api/ipc";
import { useQuery } from "../shared/api/useQuery";
import { labels, tr } from "../shared/i18n";
import { BUDDY_COLS, BUDDY_ROWS, type BuddyState, type Dot, MASCOT_COLS, MASCOT_ROWS, type MascotFrame, type MascotRun, type MascotState, buddyFrames, mascotFrames, mascotState } from "./mascot";

/** 1ドットの大きさ(px)。2pxだと頭がヘッダー上端に付くので1.5px（Retinaなら3物理px） */
const DOT_PX = 1.5;

const MASCOT_LABEL: Record<MascotState, string> = labels(() => ({
  working: tr("作業中", "Working"),
  waiting: tr("承認・入力待ち", "Needs approval or input"),
  finished: tr("応答終了", "Response finished"),
  unknown: tr("状態不明", "Status unknown"),
  idle: tr("稼働なし", "Nothing running"),
}));

const FILL: Record<Dot, string> = {
  C: "var(--ms-coat)",
  c: "var(--ms-coat-dark)",
  W: "var(--ms-belly)",
  K: "var(--ms-ink)",
  P: "var(--ms-beak)",
  w: "var(--ms-sled)",
  d: "var(--ms-sled-dark)",
  L: "var(--ms-load)",
  l: "var(--ms-load-dark)",
  g: "var(--ms-ground)",
  O: "var(--amber)",
  I: "var(--info)",
  Q: "var(--text-3)",
};

/** 動かさないとき：macOSの「視差効果を減らす」がオン、またはウィンドウが見えていない */
function useStill(): boolean {
  const [still, setStill] = useState(false);
  useEffect(() => {
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
    const update = () => setStill(reduce.matches || document.hidden);
    update();
    reduce.addEventListener("change", update);
    document.addEventListener("visibilitychange", update);
    return () => {
      reduce.removeEventListener("change", update);
      document.removeEventListener("visibilitychange", update);
    };
  }, []);
  return still;
}

function useFrame(frames: MascotFrame[]): MascotFrame {
  const still = useStill();
  const [i, setI] = useState(0);
  useEffect(() => setI(0), [frames, still]);
  const current = frames[i % frames.length];
  useEffect(() => {
    if (still || frames.length < 2) return;
    const timer = setTimeout(() => setI((n) => (n + 1) % frames.length), current.ms);
    return () => clearTimeout(timer);
  }, [still, frames, current]);
  return current;
}

export function Penguin() {
  const runs = useQuery(["runs", "attention"], () => call<MascotRun[]>("session_list", { filter: { liveOnly: true, includeAssistant: true } }), []);
  if (runs.error) return <PenguinView state="unknown" running={0} />;
  if (!runs.data) return null; // 取得するまでは、動いていないと決めつけない
  return <PenguinView {...mascotState(runs.data)} />;
}

function PenguinView({ state, running }: { state: MascotState; running: number }) {
  const frames = useMemo(() => mascotFrames(state, running), [state, running]);
  const label = running > 0 ? tr(`${MASCOT_LABEL[state]}（稼働 ${running}）`, `${MASCOT_LABEL[state]} (${running} running)`) : MASCOT_LABEL[state];
  return <Sprite className="mascot" frames={frames} cols={MASCOT_COLS} rows={MASCOT_ROWS} dot={DOT_PX} label={label} />;
}

/** アシスタントのペンギン（DEC-20261213-assistant-penguin）。アシスタントの run 1つの状態を見せる。label が null なら飾り（読み上げない） */
export function AssistantPenguin({ state, dot, label, className }: { state: BuddyState; dot: number; label: string | null; className?: string }) {
  const frames = useMemo(() => buddyFrames(state), [state]);
  return <Sprite className={className ?? "ast-penguin"} frames={frames} cols={BUDDY_COLS} rows={BUDDY_ROWS} dot={dot} label={label} />;
}

function Sprite({ className, frames, cols, rows, dot, label }: { className: string; frames: MascotFrame[]; cols: number; rows: number; dot: number; label: string | null }) {
  const { paths } = useFrame(frames);
  const a11y = label === null ? { "aria-hidden": true as const } : { role: "img", "aria-label": label, title: label };
  return (
    <span className={className} {...a11y}>
      <svg width={cols * dot} height={rows * dot} viewBox={`0 0 ${cols} ${rows}`} shapeRendering="crispEdges" aria-hidden="true">
        {paths.map(([d, path]) => (
          <path key={d} d={path} fill={FILL[d]} />
        ))}
      </svg>
    </span>
  );
}
