// 管理実行（DEC-20261226-task-orchestration）の表示の言葉と、要求の形。純粋関数だけ。
import { tr } from "../../shared/i18n";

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
      return { label: tr("計画中", "Planning"), tone: "info" };
    case "awaiting_input":
      return { label: tr("確認待ち", "Needs your input"), tone: "amber" };
    case "ready":
      return { label: tr("着手前", "Ready"), tone: "info" };
    case "running":
      return { label: tr("進行中", "In progress"), tone: "teal" };
    case "final_review":
      return { label: tr("完了の承認待ち", "Completion needs approval"), tone: "amber" };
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
      return { label: tr("判定中", "Being judged"), tone: "info" };
    case "awaiting_approval":
      return { label: tr("承認待ち", "Needs approval"), tone: "amber" };
    case "rework":
      return { label: tr("差し戻し", "Sent back"), tone: "amber" };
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
  return k === "check" ? tr("検査", "Check") : k === "review" ? tr("レビュー", "Review") : tr("承認", "Approval");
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

/** 終わっていない管理実行の会話。続きは管理実行の「再開」から始める */
export function managedSessions(list: any[] | undefined): Set<string> {
  const open = (list ?? []).filter((e) => !FINISHED.includes(e.state));
  return new Set(open.flatMap((e) => [e.parentSessionId, ...(e.workerSessionIds ?? [])]).filter(Boolean));
}

/** ダッシュボードの「何を待っているか」 */
export function waitingLabel(k: string): string {
  switch (k) {
    case "plan":
      return tr("計画の確認", "Plan review");
    case "questions":
      return tr("質問", "Questions");
    case "final":
      return tr("完了の承認", "Completion approval");
    case "gate":
      return tr("成果物の承認", "Result approval");
    case "paused":
      return tr("停止中", "Paused");
    default:
      return k;
  }
}

export function actorLabel(a: string): string {
  return a === "yoke" ? "yoke" : a === "human" ? tr("自分", "You") : a === "orchestrator" ? tr("親", "Parent") : tr("担当", "Worker");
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
    delegate: tr("委任", "Delegated"),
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
    parent_replaced: tr("親の開き直し", "Parent reopened"),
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
