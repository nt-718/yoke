// 任せていること（DEC-20261226-hand-off）を、利用者に伝える文にする。ホーム・サイドメニュー・会話・タスクの画面が同じ文を使う。純粋関数だけ。
import { tr } from "../../shared/i18n";

export interface WorkStep {
  id: string;
  title: string;
  /** 1から数えた順番 */
  index: number;
  state: string;
  agent?: { id: string; name: string; icon?: string | null } | null;
  runId?: string | null;
  startedAt?: string | null;
}

export type WaitingFor = "plan" | "questions" | "gate" | "final" | "paused" | "worker" | "lead";

export interface AskQuestion {
  text: string;
  note?: string;
  options: string[];
  recommended?: string;
}

/** 決めてもらうこと。担当が結果と一緒に出したもの（AI の書いた文なので、文字としてだけ出す） */
export interface Ask {
  title: string;
  recommend?: string;
  why?: string;
  tradeoff?: string;
  unverified?: string[];
  questions?: AskQuestion[];
  open?: { label: string; path: string }[];
  /** 出した担当の run。開くファイルは、その作業場所から読む */
  runId?: string | null;
}

/** `executions_active` の1行 */
export interface ActiveWork {
  id: string;
  taskId: string;
  taskTitle: string;
  projectId: string;
  projectName: string;
  adapter: string | null;
  state: string;
  parentRunId: string | null;
  parentSessionId: string | null;
  updatedAt: string;
  workerRunIds: string[];
  finalApproval: boolean;
  stepsTotal?: number;
  stepsDone?: number;
  step?: WorkStep | null;
  nextAsk?: WorkStep | null;
  waitingFor: WaitingFor | null;
  ask?: Ask;
}

/** 担当の呼び名。エージェントを選んでいない工程は「担当」 */
export function agentName(s: { agent?: { name: string } | null } | null | undefined): string {
  return s?.agent?.name || tr("担当", "The worker");
}

/** 「工程4 デザイナー」。内部の ID（S4）は出さない */
export function stepName(s: { index: number; agent?: { name: string } | null }): string {
  return tr(`工程${s.index} ${s.agent?.name || "担当"}`, `Step ${s.index} ${s.agent?.name || "worker"}`);
}

/** いま何をしているか */
export function nowText(w: ActiveWork): string {
  if (w.waitingFor === "worker" || w.waitingFor === "lead" || w.waitingFor === "paused") return tr("止まっています。ご確認ください", "Stopped. Please take a look");
  if (w.waitingFor) return tr("あなたの返事を待っています", "Waiting for your answer");
  if (w.state === "paused") return tr("一時停止しています", "Paused");
  const s = w.step;
  if (!s) return w.stepsTotal ? tr("仕上げています", "Finishing up") : tr("進め方を考えています", "Working out how to proceed");
  switch (s.state) {
    case "submitted":
    case "checking":
      return tr(`「${s.title}」の結果を確かめています`, `Checking the result of “${s.title}”`);
    case "rework":
      return tr(`「${s.title}」を直しています`, `Reworking “${s.title}”`);
    case "held":
      return tr(`「${s.title}」を保留しています`, `“${s.title}” is on hold`);
    case "assigned":
    case "running":
      return tr(`${agentName(s)}が「${s.title}」を進めています`, `${agentName(s)} is working on “${s.title}”`);
    default:
      return tr(`「${s.title}」に取りかかります`, `About to start “${s.title}”`);
  }
}

/** 次に声をかけるのはいつか */
export function nextText(w: ActiveWork): string {
  if (w.waitingFor) return "";
  if (!w.stepsTotal) return tr("聞くことがあればお知らせします", "You'll hear if there's something to ask");
  if (w.nextAsk) return tr(`次に声をかけるのは、「${w.nextAsk.title}」ができたときです`, `You'll be asked next when “${w.nextAsk.title}” is ready`);
  if (w.finalApproval) return tr("次に声をかけるのは、できあがりを見ていただくときです", "You'll be asked next when it's ready for you to look at");
  return tr("できあがりまで、決めていただく予定はありません", "Nothing for you to decide until it's done");
}

/** サイドメニューの1行。狭いので、進み具合と担当だけ */
export function shortText(w: ActiveWork): string {
  if (w.waitingFor || w.state === "paused" || !w.step || !w.stepsTotal) return nowText(w);
  const n = `${w.step.index}/${w.stepsTotal}`;
  switch (w.step.state) {
    case "assigned":
    case "running":
      return tr(`${n} ${agentName(w.step)}が作業中`, `${n} ${agentName(w.step)} working`);
    case "submitted":
    case "checking":
      return tr(`${n} 結果を確認中`, `${n} checking the result`);
    default:
      return tr(`${n} 次の準備中`, `${n} getting ready`);
  }
}

/** 返事を待っているもの */
export function waitingWork(list: ActiveWork[] | undefined): ActiveWork[] {
  return (list ?? []).filter((w) => w.waitingFor);
}

/** 任せたことに入っている会話の run。応答を終えていても、人の番とは限らない */
export function workRunIds(list: ActiveWork[] | undefined): Set<string> {
  return new Set((list ?? []).flatMap((w) => [w.parentRunId, ...w.workerRunIds]).filter((x): x is string => !!x));
}

/** おすすめを選んだ状態から始める。おすすめのない質問は、選ぶまで空 */
export function initialPicks(ask: Ask | null | undefined): (number | null)[] {
  return (ask?.questions ?? []).map((q) => {
    const i = q.recommended ? q.options.indexOf(q.recommended) : -1;
    return i < 0 ? null : i;
  });
}

/** 返事として伝わる行。Rust の Ask::reply と同じ形（「質問 → 答え」と、伝えること） */
export function replyLines(ask: Ask | null | undefined, picks: (number | null)[], note: string): string[] {
  const lines = (ask?.questions ?? []).flatMap((q, i) => {
    const o = picks[i] == null ? undefined : q.options[picks[i]!];
    return o === undefined ? [] : [`${q.text} → ${o}`];
  });
  return note.trim() ? [...lines, note.trim()] : lines;
}

/** まだ答えを選んでいない質問 */
export function unanswered(ask: Ask | null | undefined, picks: (number | null)[]): string | null {
  return (ask?.questions ?? []).find((_, i) => picks[i] == null)?.text ?? null;
}

/** 返事のあとに始まること */
export function afterText(steps: { id: string; title: string; state: string; agent?: { name: string } | null }[], stepId?: string): string {
  const next = steps.find((s) => s.id !== stepId && !["passed", "skipped"].includes(s.state));
  return next ? tr(`このあと、${agentName(next)}が「${next.title}」を始めます`, `Next, ${agentName(next)} starts “${next.title}”`) : tr("このあと、仕上げに入ります", "Next, it gets finished up");
}

/** 次の「あなたの番」へ移る順番：返事を待つもの（古い順）→ エラー → 応答を終えた会話 */
export interface Turn {
  kind: "run" | "task";
  id: string;
  /** task のとき：まとめ役の会話。決める画面は、そのペインに重ねて出す */
  parentRunId?: string | null;
}
export function sameTurn(a: Turn, b: Turn | null): boolean {
  return a.kind === b?.kind && a.id === b.id;
}
export function turns(work: ActiveWork[], attention: any[], live: any[]): Turn[] {
  const out: Turn[] = [];
  const push = (kind: Turn["kind"], id: string | null | undefined, more?: Pick<Turn, "parentRunId">) => {
    if (id && !out.some((t) => t.kind === kind && t.id === id)) out.push({ kind, id, ...more });
  };
  const at = (v: unknown) => String(v ?? "");
  const ask = [
    ...attention.filter((a) => a.kind === "approval" || a.kind === "input").map((a) => ({ at: at(a.createdAt), kind: "run" as const, id: a.runId, more: undefined })),
    ...waitingWork(work).map((w) => ({ at: at(w.updatedAt), kind: "task" as const, id: w.taskId, more: { parentRunId: w.parentRunId } })),
  ];
  ask.sort((a, b) => a.at.localeCompare(b.at)).forEach((a) => push(a.kind, a.id, a.more));
  attention
    .filter((a) => a.kind === "error")
    .sort((a, b) => at(a.createdAt).localeCompare(at(b.createdAt)))
    .forEach((a) => push("run", a.runId));
  const mine = workRunIds(work);
  live
    .filter((s) => s.activityState === "response_finished" && !mine.has(s.runId))
    .sort((a, b) => at(a.activityUpdatedAt).localeCompare(at(b.activityUpdatedAt)))
    .forEach((s) => push("run", s.runId));
  return out;
}

/** 済んだ工程の数。サイドバーの「2/6」は今の工程の番号なので、取り違えないように「済み」を付ける */
export const doneText = (done: number, total: number) => tr(`${done} / ${total} 済み`, `${done} of ${total} done`);
