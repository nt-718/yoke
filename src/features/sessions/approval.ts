// チャットからの承認・質問への回答（DEC-20261130-chat-approvals-questions）・計画の承認（DEC-20261202-plan-approval-in-chat）：型と、答えの組み立て（純粋関数）。

export interface ApprovalQuestion {
  question: string;
  header: string;
  multiSelect: boolean;
  options: { label: string; description: string; preview: string | null }[];
}
export interface ApprovalPreview {
  answerable: "tool" | "question" | "plan" | "terminal";
  reason: string | null;
  tool: string;
  command: string | null;
  path: string | null;
  diff: { tag: string; text: string; oldNo: number | null; newNo: number | null }[];
  fields: { key: string; value: string }[];
  questions: ApprovalQuestion[];
  /** 計画の本文（Markdown。answerable = plan） */
  plan: string | null;
}

/** 計画の承認後のモード（端末の「Yes, auto-accept edits」「Yes, manually approve edits」） */
export type PlanMode = "acceptEdits" | "default";

/**
 * 計画を整えて表示すると見えなくなる部分があるか（HTMLのタグ・コメント、リンクの参照定義）。
 * あれば最初から原文で見せる（承認するものを隠さない。DEC-20261202-plan-approval-in-chat）。
 */
export function planHidesText(text: string): boolean {
  return /<[!?/a-zA-Z]/.test(text) || /^ {0,3}\[[^\]]+\]:\s*\S/m.test(text);
}
export interface PendingApproval {
  id: string;
  attentionId: string;
  receivedAt: string;
  answered: boolean;
  preview: ApprovalPreview;
}

/** 質問1つへの答え。other は「その他」を選んでいるときだけ使う */
export interface Choice {
  selected: number[];
  otherOn: boolean;
  other: string;
}

export const emptyChoice = (): Choice => ({ selected: [], otherOn: false, other: "" });

/** 選択肢を押したとき：1つだけの質問は入れ替え、複数の質問は付け外し */
export function toggleOption(q: ApprovalQuestion, c: Choice, i: number): Choice {
  if (!q.multiSelect) return { ...c, selected: [i], otherOn: false };
  const on = c.selected.includes(i);
  return { ...c, selected: on ? c.selected.filter((x) => x !== i) : [...c.selected, i].sort((a, b) => a - b) };
}

/** 自由入力：書くと選ばれる。1つだけの質問では選択肢を外す */
export function setOther(q: ApprovalQuestion, c: Choice, text: string): Choice {
  const on = text.trim().length > 0;
  return { selected: on && !q.multiSelect ? [] : c.selected, otherOn: on, other: text };
}

export function choiceDone(c: Choice): boolean {
  return c.selected.length > 0 || (c.otherOn && c.other.trim().length > 0);
}

/** 全部に答えていれば送る形にする。足りなければ null */
export function buildAnswers(qs: ApprovalQuestion[], cs: Choice[]): { selected: number[]; other?: string }[] | null {
  if (qs.length === 0 || qs.length !== cs.length || !cs.every(choiceDone)) return null;
  return cs.map((c) => (c.otherOn && c.other.trim() ? { selected: c.selected, other: c.other.trim() } : { selected: c.selected }));
}
