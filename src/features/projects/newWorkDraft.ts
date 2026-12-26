// 新しい作業（DEC-20261126-new-work）の純粋な部分。
import { tr } from "../../shared/i18n";

/** ブランチ名から作業フォルダ名（テーマ名）を作る：英小文字・数字・- _ . だけにし、先頭は英数字（Rust側の validate_slug と同じ規則） */
export function slugFromBranch(branch: string): string {
  const s = branch
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/-{2,}/g, "-")
    .replace(/^[^a-z0-9]+/, "")
    .replace(/[-._]+$/, "");
  return s.slice(0, 60).replace(/[-._]+$/, "");
}

/** 作業フォルダの計画で作成を止める理由（問題の1件目）。なければnull。既存の作業フォルダを共有する計画（DEC-20261127-second-task-same-branch）は止めない */
export function planProblem(p: any): string | null {
  if (!p) return null;
  const first: string | undefined = (p.problems ?? [])[0] ?? (p.repos ?? []).find((r: any) => r.problem)?.problem;
  if (first) return first;
  if (!p.planId && !p.sharedUnit) return tr("作業フォルダを計画できませんでした", "Couldn't plan the working folder");
  return null;
}

/** 依頼文からタスク名を作る（DEC-20261128-stress-free-usability）：最初の空でない行から Markdown の行頭記号を除き、60文字まで */
export function titleFromObjective(objective: string): string {
  const line = objective
    .split(/\r?\n/)
    .map((l) => l.replace(/^\s*(?:#{1,6}\s+|[-*+>]\s+|\d+[.)]\s+)*/, "").trim())
    .find((l) => l !== "");
  if (!line) return "";
  const chars = Array.from(line);
  return chars.length > 60 ? chars.slice(0, 60).join("").trimEnd() : line;
}

const pad = (n: number) => String(n).padStart(2, "0");

/**
 * 新しいブランチの名前を自動で付ける（DEC-20261128-stress-free-usability）：`yoke/<タスク名の英数字>`。英数字がなければ
 * `yoke/work-<月日>-<時分>`。既にある名前（known）とぶつかれば -2, -3… を付ける。
 */
export function autoBranchName(title: string, known: Set<string>, now: Date = new Date()): string {
  const words = slugFromBranch(title.replace(/[^\x20-\x7e]+/g, " ")).replace(/[._]+/g, "-").replace(/-{2,}/g, "-").slice(0, 40).replace(/-+$/, "");
  const stem = `yoke/${words || `work-${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}`}`;
  const taken = (b: string) => known.has(b) || known.has(`origin/${b}`);
  if (!taken(stem)) return stem;
  for (let i = 2; i < 100; i++) if (!taken(`${stem}-${i}`)) return `${stem}-${i}`;
  return `${stem}-${Date.now()}`;
}

/**
 * 新しい作業の最初のプロジェクトの既定（DEC-20261212-new-work-dialog）。稼働中のセッションが多いもの、同じなら一覧の先頭。
 * 入口が選んでいるプロジェクト・書きかけのプロジェクトがないときに使う。サイドメニューが選んでいないときに出すものと同じ。
 */
export function defaultProjectId(projects: { id: string; liveRuns?: number | null }[] | null | undefined): string | null {
  let best: { id: string; liveRuns?: number | null } | null = null;
  for (const p of projects ?? []) if (!best || (p.liveRuns ?? 0) > (best.liveRuns ?? 0)) best = p;
  return best?.id ?? null;
}
