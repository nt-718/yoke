// ステータスラインに出す「いまの場所」（DEC-20261205-show-branch-and-folder）：最後にフォーカスしたセッションのプロジェクト・作業フォルダ・ブランチ。
// ワークスペースが持っているセッションの行から作り、ページのタブに移っても最後のセッションのものを残す。
import { create } from "zustand";
import { tr } from "../../shared/i18n";

export interface Place {
  runId: string;
  projectId: string;
  projectName: string;
  /** 作業フォルダ（テーマ）の名前。テーマでなければ null */
  unitSlug: string | null;
  /** 今のブランチ（テーマは各リポジトリの要約） */
  branch: string | null;
  /** 作成時に記録したブランチ。今と違うときだけ入る */
  branchRecorded: string | null;
  cwd: string | null;
}

const str = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);

/** session_list の行から場所を作る */
export function placeOf(r: any): Place {
  return {
    runId: String(r.runId),
    projectId: String(r.projectId ?? ""),
    projectName: String(r.projectName ?? ""),
    unitSlug: str(r.unitSlug),
    branch: str(r.branch),
    branchRecorded: str(r.branchRecorded),
    cwd: str(r.cwd),
  };
}

/** 「プロジェクト / 作業フォルダ」 */
export function placeName(p: Pick<Place, "projectName" | "unitSlug">): string {
  return p.unitSlug ? `${p.projectName} / ${p.unitSlug}` : p.projectName;
}

/** ホバーの説明：場所・ブランチ・作成時のブランチ（違うときだけ） */
export function placeTip(p: Place): string {
  const lines = [p.cwd ?? placeName(p)];
  if (p.branch) lines.push(tr(`ブランチ: ${p.branch}`, `Branch: ${p.branch}`));
  if (p.branchRecorded) lines.push(recordedTip(p.branchRecorded));
  return lines.join("\n");
}

/** 作成時のブランチ（今のブランチと違うときに添える） */
export function recordedTip(recorded: string): string {
  return tr(`作成時: ${recorded}`, `When created: ${recorded}`);
}

/** ワークスペースで表示中のセッションの今のブランチ。左の一覧も同じ値を出す（表示が食い違わないように） */
export type ShownBranches = Record<string, Pick<Place, "branch" | "branchRecorded">>;

export function shownBranches(rows: Iterable<any>): ShownBranches {
  const out: ShownBranches = {};
  for (const r of rows) {
    const p = placeOf(r);
    out[p.runId] = { branch: p.branch, branchRecorded: p.branchRecorded };
  }
  return out;
}

export const usePlace = create<{ place: Place | null; branches: ShownBranches; setPlace: (place: Place | null, branches: ShownBranches) => void }>((set) => ({
  place: null,
  branches: {},
  setPlace: (place, branches) => set({ place, branches }),
}));
