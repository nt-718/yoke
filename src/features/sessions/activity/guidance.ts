// セッションが従っているもの（DEC-20261212-show-effective-instructions）：run_guidance の値を、ペインの見出しの下の1行と一覧に直す。純粋関数。
// 取れないもの（null）と 0件を分ける。null は「—」で、0件は「0」。
import { tr } from "../../../shared/i18n";

export interface Guidance {
  runId: string;
  adapter: string;
  /** 作業フォルダで起動したときだけ。text は TASK.md の Current focus（空なら未設定） */
  focus: { file: string; exists: boolean; text: string } | null;
  /** 作業の計画（DEC-20261212-live-work-plan）。作業フォルダで起動したときだけ。AI と人が書く config/plans/<タスク>.md */
  plan?: { file: string; exists: boolean; now: string[]; next: string[]; done: string[] } | null;
  agent: { id: string | null; name: string; icon?: string | null } | null;
  knowledge: { id: string; title: string | null; layer: string; delivery: string }[];
  /** Claude Code だけ。ほかの CLI は null */
  skills: string[] | null;
  /** Claude Code だけ（CLI が読んだと知らせたもの）。ほかの CLI は null */
  instructions: { path: string; memoryType: string | null }[] | null;
}

/** 見出しの下の「今やること」。作業フォルダでなければ null（行に出さない） */
export function focusText(g: Guidance): string | null {
  if (!g.focus) return null;
  if (!g.focus.exists) return tr("TASK.md がありません", "No TASK.md");
  return g.focus.text.trim() || tr("未設定", "Not set");
}

/** 見出しの下の計画の1行（DEC-20261212-live-work-plan）。label は薄く出す見出し、left は残りの件数 */
export interface PlanLine {
  label: string;
  text: string;
  left: number;
}

/** 計画の今・残り。まだ何も書かれていなければ null。スマホの画面でも使う（DEC-20261226-phone-fewer-taps） */
export function planProgress(now: string[], next: string[], done: number): PlanLine | null {
  if (now.length > 0) return { label: tr("今", "Now"), text: now[0], left: next.length };
  if (next.length > 0) return { label: tr("次", "Next"), text: next[0], left: next.length };
  if (done > 0) return { label: tr("計画", "Plan"), text: tr("すべて済み", "All done"), left: 0 };
  return null;
}

/** 計画の今の状態。作業フォルダでなければ null（TASK.md の「今やること」を出す） */
export function planLine(g: Guidance): PlanLine | null {
  const p = g.plan;
  if (!p) return null;
  const plan = tr("計画", "Plan");
  if (!p.exists) return { label: plan, text: tr("ファイルなし", "No file"), left: 0 };
  return planProgress(p.now, p.next, p.done.length) ?? { label: plan, text: tr("まだ", "Not yet"), left: 0 };
}

const count = (n: number | null) => (n == null ? "—" : String(n));

/** 「知識 2・スキル 1・指示 3」。取れないものは「—」 */
export function countsLabel(g: Guidance): string {
  return [
    `${tr("知識", "Knowledge")} ${count(g.knowledge.length)}`,
    `${tr("スキル", "Skills")} ${count(g.skills?.length ?? null)}`,
    `${tr("指示", "Instructions")} ${count(g.instructions?.length ?? null)}`,
  ].join(tr("・", " · "));
}
