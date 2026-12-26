// スマホの画面（DEC-20261224-phone-remote）の純粋な部分：一覧の分け方、画面の行き来、端末の名前の候補。
import { fmtRelative, sessionName } from "../shared/format";
import { tr } from "../shared/i18n";

export interface PhoneRun {
  runId: string;
  taskId: string;
  adapter: string;
  processState: string;
  activityState: string;
  activityUpdatedAt: string | null;
  startedAt: string | null;
  endedAt: string | null;
  failureMessage: string | null;
  sessionTitle: string | null;
  taskTitle: string | null;
  projectName: string;
  agentName: string | null;
  branch: string | null;
  openApprovals: number;
  openAttention: number;
  attached: boolean;
  features: { sendPrompt: boolean };
}

export interface PhoneAttention {
  id: string;
  runId: string;
  kind: string;
  /** 質問・計画のとき、summary には聞かれていること（質問の文・計画の見出し）が入る */
  asks: "question" | "plan" | null;
  summary: string | null;
  createdAt: string;
}

/** 見出し。名前がエージェント名のままなら、並んだときに見分けられるようタスク名を出す（エージェント名は会話の「⋯」にある） */
export const runName = (r: Pick<PhoneRun, "sessionTitle" | "taskTitle" | "agentName">) => sessionName(r.taskTitle && r.sessionTitle?.trim() === r.agentName ? { taskTitle: r.taskTitle } : r);

/** yoke が端末をつかんでいて、操作できる */
export const isLive = (r: Pick<PhoneRun, "processState" | "attached">) => r.attached && ["starting", "running", "stopping"].includes(r.processState);

export const needsAnswer = (r: PhoneRun) => isLive(r) && (r.openApprovals > 0 || r.activityState === "awaiting_approval" || r.activityState === "awaiting_input");

/** 状態の名前。質問・計画の確認は「承認待ち」と分ける（承認カードの見出しと同じ言葉） */
export const asksLabel = (a: Pick<PhoneAttention, "asks"> | undefined): string | null => (a?.asks === "question" ? tr("質問", "Question") : a?.asks === "plan" ? tr("計画の確認", "Plan review") : null);

/** 応答が終わり、次の指示を待っている（CLI は動いている） */
export const isIdle = (r: PhoneRun) => isLive(r) && !needsAnswer(r) && r.activityState === "response_finished";

export interface PhoneSections {
  waiting: PhoneRun[];
  idle: PhoneRun[];
  live: PhoneRun[];
  ended: PhoneRun[];
}

/** 対応待ち → 次の指示待ち → 作業中 → 終わったもの。それぞれの中は本体の順（新しい順） */
export function splitRuns(rows: PhoneRun[]): PhoneSections {
  const out: PhoneSections = { waiting: [], idle: [], live: [], ended: [] };
  for (const r of rows) (needsAnswer(r) ? out.waiting : isIdle(r) ? out.idle : isLive(r) ? out.live : out.ended).push(r);
  return out;
}

/** 今の会話のほかに、答えを待っているもの。一覧と同じ順の先頭と、その残りの数 */
export function nextWaiting(rows: PhoneRun[], runId: string): { run: PhoneRun | null; more: number } {
  const w = rows.filter((r) => r.runId !== runId && needsAnswer(r));
  return { run: w[0] ?? null, more: Math.max(0, w.length - 1) };
}

/** 一覧の行に状態を出すか。見出し（次の指示待ち・作業中・最近）で分かるものは出さない */
export function showsState(section: keyof PhoneSections, r: PhoneRun): boolean {
  if (section === "waiting") return true;
  if (section === "idle") return false;
  return section === "live" ? r.processState !== "running" || r.activityState !== "working" : r.processState !== "exited";
}

/** 行の時刻の文。作業中のものと、時刻が分からないものには出さない */
export function timeLabel(section: keyof PhoneSections, r: Pick<PhoneRun, "activityUpdatedAt" | "startedAt" | "endedAt">): string | null {
  if (section === "idle") return since(r.activityUpdatedAt, tr("応答終了", "responded"));
  if (section !== "ended") return null;
  // 終わった時刻が取れていないものを「終了」と書かない
  return r.endedAt ? since(r.endedAt, tr("終了", "ended")) : since(r.startedAt, tr("開始", "started"));
}

function since(iso: string | null, what: string): string | null {
  const t = Date.parse(iso ?? "");
  if (Number.isNaN(t)) return null;
  // 「たった今に」とはつながらない（境目は fmtRelative と同じ）
  if (Math.round((Date.now() - t) / 1000) < 5) return tr(`たった今、${what}`, `${what} just now`);
  return tr(`${fmtRelative(iso)}に${what}`, `${what} ${fmtRelative(iso)}`);
}

export type PhoneRoute = { screen: "list" } | { screen: "new" } | { screen: "run"; runId: string };

/** 行き来は URL の # で持つ（スマホの「戻る」で一覧に戻れるように。履歴の扱いは nav.ts） */
export function parseRoute(hash: string): PhoneRoute {
  if (hash === "#/new") return { screen: "new" };
  const m = /^#\/run\/([A-Za-z0-9_-]+)$/.exec(hash);
  return m ? { screen: "run", runId: m[1] } : { screen: "list" };
}

export function routeHash(r: PhoneRoute): string {
  return r.screen === "run" ? `#/run/${r.runId}` : r.screen === "new" ? "#/new" : "#/";
}

/** 端末の名前の候補（登録のときに直せる） */
export function deviceNameGuess(ua: string, touchPoints: number): string {
  if (/iPhone/.test(ua)) return "iPhone";
  // iPad の Safari は Mac と名乗る
  if (/iPad/.test(ua) || (/Macintosh/.test(ua) && touchPoints > 1)) return "iPad";
  if (/Android/.test(ua)) return "Android";
  if (/Macintosh/.test(ua)) return "Mac";
  return "";
}

/** 合言葉の欄：打つたびに大文字にし、4文字で区切る */
export function formatCode(s: string): string {
  const c = s.toUpperCase().replace(/[^A-Z0-9]/g, "").slice(0, 8);
  return c.length > 4 ? `${c.slice(0, 4)}-${c.slice(4)}` : c;
}

export const codeReady = (s: string) => s.replace("-", "").length === 8;

/** QR で開いた場所（`#/pair/ABCD2345`）に入っている合言葉。なければ空 */
export function pairCode(hash: string): string {
  const m = /^#\/pair\/([A-Za-z0-9]{8})$/.exec(hash);
  return m ? formatCode(m[1]) : "";
}
