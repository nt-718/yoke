// 任せた作業（内部の名前は管理実行。DEC-20261226-task-orchestration・DEC-20261226-hand-off）の表示の言葉と、要求の形。純粋関数だけ。
import { tr } from "../../shared/i18n";
import { stepName } from "./active";

/** 始めるときに人が選ぶ確認 */
export interface ManagedPolicy {
  /** 仕様と計画を、始める前に確かめる */
  confirmPlan: boolean;
  /** 完了の前に承認する */
  finalApproval: boolean;
  /** 確定した計画の工程は、担当の起動を毎回は確認しない */
  autoDelegate: boolean;
}

export const DEFAULT_POLICY: ManagedPolicy = { confirmPlan: false, finalApproval: false, autoDelegate: true };

export const FINISHED = ["completed", "cancelled", "failed"];

export function execState(s: string): { label: string; tone: string } {
  switch (s) {
    case "drafting":
      return { label: tr("進め方を考え中", "Planning"), tone: "info" };
    case "awaiting_input":
      return { label: tr("返事待ち", "Waiting for you"), tone: "amber" };
    case "ready":
      return { label: tr("着手前", "Ready"), tone: "info" };
    case "running":
      return { label: tr("進行中", "In progress"), tone: "teal" };
    case "final_review":
      return { label: tr("できあがりの確認待ち", "Ready for you to check"), tone: "amber" };
    case "paused":
      return { label: tr("停止中", "Paused"), tone: "amber" };
    case "completed":
      return { label: tr("完了", "Completed"), tone: "done" };
    case "cancelled":
      return { label: tr("取り消し", "Cancelled"), tone: "muted" };
    case "failed":
      return { label: tr("失敗", "Failed"), tone: "red" };
    default:
      return { label: s, tone: "muted" };
  }
}

export function stepState(s: string): { label: string; tone: string } {
  switch (s) {
    case "pending":
      return { label: tr("未着手", "Not started"), tone: "muted" };
    case "assigned":
      return { label: tr("起動中", "Starting"), tone: "info" };
    case "running":
      return { label: tr("作業中", "Working"), tone: "teal" };
    case "submitted":
    case "checking":
      return { label: tr("確かめ中", "Being checked"), tone: "info" };
    case "awaiting_approval":
      return { label: tr("返事待ち", "Waiting for you"), tone: "amber" };
    case "rework":
      return { label: tr("やり直し", "Being redone"), tone: "amber" };
    case "held":
      return { label: tr("保留", "On hold"), tone: "amber" };
    case "passed":
      return { label: tr("合格", "Passed"), tone: "done" };
    case "skipped":
      return { label: tr("省略", "Skipped"), tone: "muted" };
    default:
      return { label: s, tone: "muted" };
  }
}

export function gateKind(k: string): string {
  return k === "check" ? tr("検査", "Check") : k === "review" ? tr("別の担当の確認", "Second look") : tr("あなたの判断", "Your decision");
}

/** 工程が進んでいない理由。承認を待つ間は、前の版の差し戻しの理由を今の版のものと取り違えないよう出さない */
export function unmetText(s: { state: string; reason?: any }): string {
  const lines = (s.reason?.unmet ?? []).map((u: any) => [u.text, ...(s.state === "awaiting_approval" ? [] : (u.detail ?? []))].filter(Boolean).join(": "));
  return [...new Set(lines)].join(" / ");
}

/** ゲートの結果。まだ・不合格・検査できないを分ける */
export function gateOutcome(o: string): { label: string; tone: string } {
  switch (o) {
    case "passed":
      return { label: tr("合格", "Passed"), tone: "done" };
    case "failed":
      return { label: tr("不合格", "Failed"), tone: "red" };
    case "unavailable":
      return { label: tr("判定できません", "Couldn't judge"), tone: "amber" };
    default:
      return { label: tr("まだ", "Not yet"), tone: "muted" };
  }
}

/** 検査の中身。レビュー・承認は見るところ */
export function gateDetail(g: { kind: string; text?: string; check?: any }): string {
  const c = g.check;
  if (g.kind !== "check" || !c) return g.text ?? "";
  if (c.type === "exists") return tr("空でない", "Not empty");
  if (c.type === "columns") return tr(`列：${c.columns.join("・")}`, `Columns: ${c.columns.join(", ")}`);
  return c.format === "markdown_table" ? tr("Markdown の表", "Markdown table") : String(c.format).toUpperCase();
}

/** 終わっていない、任せた作業の会話。続きは進み具合の「再開」から始める */
export function managedSessions(list: any[] | undefined): Set<string> {
  const open = (list ?? []).filter((e) => !FINISHED.includes(e.state));
  return new Set(open.flatMap((e) => [e.parentSessionId, ...(e.workerSessionIds ?? [])]).filter(Boolean));
}

/** 自分で止めたのではなく、続けてよいかの返事を待って止まっている */
export function stopped(e: { state: string; stopReason?: { code?: string } | null }): boolean {
  return e.state === "paused" && e.stopReason?.code !== "PAUSED_BY_USER";
}

/** 工程の一覧の印：済み・いま・あなた待ち・これから */
export function stepMark(s: string): { mark: string; tone: "done" | "now" | "wait" | "todo" } {
  switch (s) {
    case "passed":
      return { mark: "✓", tone: "done" };
    case "skipped":
      return { mark: "–", tone: "done" };
    case "awaiting_approval":
      return { mark: "!", tone: "wait" };
    case "pending":
      return { mark: "·", tone: "todo" };
    default:
      return { mark: "▸", tone: "now" };
  }
}

/** 始める前の質問への返事。まとめ役の会話に送る文 */
export function answersText(questions: string[], answers: string[]): string {
  const lines = questions.map((q, i) => `${i + 1}. ${q}\n→ ${answers[i]?.trim() || tr("（任せます）", "(up to you)")}`);
  return [tr("質問への返事です。これで進めてください。", "Here are my answers. Please go ahead."), ...lines].join("\n");
}

/** 会話ごとの呼び名（まとめ役・工程4 デザイナー）。セッションの一覧で使う */
export function sessionRoles(e: any | null): Map<string, string> {
  const out = new Map<string, string>();
  if (!e) return out;
  for (const r of e.runs ?? []) {
    out.set(r.sessionId, runRole(e, r.id));
  }
  if (e.parentSessionId) out.set(e.parentSessionId, tr("まとめ役", "Lead"));
  return out;
}

/** 会話1つの呼び名。前にやったときの会話も、その工程の名前で呼ぶ */
export function runRole(e: any | null, runId: string): string {
  if (e?.parentRunId === runId) return tr("まとめ役", "Lead");
  const steps: any[] = e?.steps ?? [];
  const indices = steps.flatMap((s, i) => s.attempts?.some((a: any) => a.runId === runId) ? [i + 1] : []);
  if (!indices.length) return tr("担当", "Worker");
  const first = indices[0], last = indices[indices.length - 1];
  const agent = steps[first - 1].agent;
  if (first === last) return stepName({ index: first, agent });
  return tr(`工程${first}〜${last} ${agent?.name || "担当"}`, `Steps ${first}–${last} ${agent?.name || "worker"}`);
}

export function actorLabel(a: string): string {
  return a === "yoke" ? "yoke" : a === "human" ? tr("自分", "You") : a === "orchestrator" ? tr("まとめ役", "Lead") : tr("担当", "Worker");
}

/** 履歴の1件に出す語。知らないものは、そのまま出す */
export function eventLabel(kind: string): string {
  const words: Record<string, string> = {
    created: tr("作成", "Created"),
    started: tr("着手", "Work started"),
    propose: tr("計画の提出", "Plan submitted"),
    questions: tr("質問", "Questions"),
    plan_waiting: tr("計画の確認待ち", "Plan needs review"),
    plan_confirmed: tr("計画の確定", "Plan confirmed"),
    plan_rejected: tr("計画の差し戻し", "Plan sent back"),
    decide_plan: tr("計画の判断", "Plan decision"),
    delegate: tr("担当に依頼", "Given to a worker"),
    handoff: tr("次の担当へ引き継ぎ", "Handed back for reassignment"),
    read: tr("資料の読み取り", "Reference read"),
    submit: tr("提出", "Submitted"),
    checked: tr("検査", "Checked"),
    decide_gate: tr("成果物の判断", "Result decision"),
    step: tr("工程", "Step"),
    skip: tr("省略", "Skipped"),
    request_completion: tr("完了の申告", "Completion requested"),
    completion_refused: tr("完了できない", "Not complete yet"),
    final_waiting: tr("完了の承認待ち", "Completion needs approval"),
    decide_final: tr("完了の判断", "Completion decision"),
    completed: tr("完了", "Completed"),
    pause: tr("一時停止", "Pause"),
    paused: tr("停止", "Paused"),
    resume: tr("再開", "Resume"),
    resumed: tr("再開", "Resumed"),
    plan: tr("計画", "Plan"),
    parent_replaced: tr("まとめ役の開き直し", "Lead reopened"),
    cancel: tr("取り消し", "Cancel"),
    cancelled: tr("取り消し", "Cancelled"),
  };
  return words[kind] ?? kind;
}

/** 更新の要求。見ていた版を付け、古い画面からの操作は競合にする */
export function request(e: { id: string; revision: number }, requestId: string, extra: Record<string, unknown> = {}) {
  return { executionId: e.id, expectedRevision: e.revision, requestId, ...extra };
}

export interface PlanChange {
  id: string;
  title: string;
  change: "added" | "removed" | "changed";
}

/** 前の計画から変わった工程（版を選び直した人が、どこを見るか） */
export function planChanges(before: { steps: any[] } | null | undefined, after: { steps: any[] }): PlanChange[] {
  if (!before) return [];
  const old = new Map(before.steps.map((s) => [s.id, s]));
  const now = new Set(after.steps.map((s) => s.id));
  const out: PlanChange[] = [];
  for (const s of after.steps) {
    const b = old.get(s.id);
    if (!b) out.push({ id: s.id, title: s.title, change: "added" });
    else if (JSON.stringify(b) !== JSON.stringify(s)) out.push({ id: s.id, title: s.title, change: "changed" });
  }
  for (const s of before.steps) if (!now.has(s.id)) out.push({ id: s.id, title: s.title, change: "removed" });
  return out;
}
