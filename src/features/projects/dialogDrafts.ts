// 起動ダイアログとプロジェクトの作成の書きかけ（DEC-20261206-keep-dialog-drafts）。「新しい作業」（DEC-20261128-stress-free-usability）と同じく、
// 閉じても（Esc・外側のクリック・キャンセル）捨てず、次に開いたときに戻す。起動・作成したときだけ消す。
// 本文はlocalStorageへ保存せず、アプリの実行中だけメモリに置く（DEC-20261126-non-terminal-panes/DEC-20261126-keep-drafts-and-selection）。未保存のまま終了しようとしたら、終了前の確認に出す。
import { create } from "zustand";
import { draftFromSources, type ProjectDraft, type SourceRoot } from "./projectDraft";

/** 起動ダイアログの書きかけ。タスクごと（会話の再開は依頼文を送らないので対象外） */
export interface LaunchDraft {
  /** タスクの依頼文が空のときに、その場で書く「頼むこと」 */
  objective: string;
  /** 自分で書いたセッションの名前（null＝書いていない。エージェントの名前を入れる） */
  sessionName: string | null;
  /** 終了前の確認に出すタスク名 */
  taskTitle: string;
}

export function hasLaunchDraftContent(d: LaunchDraft | undefined): boolean {
  return !!d && (d.objective.trim() !== "" || (d.sessionName ?? "").trim() !== "");
}

/**
 * プロジェクトの作成の書きかけ。リポジトリの選択は置き場のパス（root）で覚える
 * （pickId は project_sources を呼ぶたびに変わるため）。
 */
export interface ProjectCreateDraft {
  name: string;
  nameTouched: boolean;
  /** 置き場のパス → 選んだリポジトリ名 */
  chosenByRoot: Record<string, string[]>;
  withUnit: boolean;
  slug: string;
  branch: string;
  base: string;
  fetch: boolean;
  /** 基準フォルダにする置き場のパス（undefined＝自動、null＝なし） */
  baseRoot: string | null | undefined;
}

export function hasProjectCreateContent(d: ProjectCreateDraft | null): boolean {
  if (!d) return false;
  return (d.nameTouched && d.name.trim() !== "") || Object.values(d.chosenByRoot).some((r) => r.length > 0) || [d.slug, d.branch, d.base].some((v) => v.trim() !== "");
}

/** 選択を置き場のパスで覚える */
export function chosenByRoot(d: ProjectDraft, roots: SourceRoot[]): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  for (const [pickId, repos] of Object.entries(d.chosen)) {
    const root = roots.find((r) => r.pickId === pickId)?.root;
    if (root && repos.length > 0) out[root] = [...repos];
  }
  return out;
}

/** 置き場のパスから pickId を引く（なければ undefined。null はそのまま） */
export function pickIdOfRoot(root: string | null | undefined, roots: SourceRoot[]): string | null | undefined {
  if (root === undefined || root === null) return root;
  return roots.find((r) => r.root === root)?.pickId ?? undefined;
}

export function rootOfPickId(pickId: string | null | undefined, roots: SourceRoot[]): string | null | undefined {
  if (pickId === undefined || pickId === null) return pickId;
  return roots.find((r) => r.pickId === pickId)?.root ?? undefined;
}

/**
 * 置き場を読み直した結果に、書きかけを重ねる。今はないリポジトリ・置き場の選択は捨てる。
 */
export function restoreProjectDraft(roots: SourceRoot[], saved: ProjectCreateDraft | null): ProjectDraft {
  const d = draftFromSources(roots);
  if (!saved) return d;
  const chosen = { ...d.chosen };
  for (const p of d.picks) {
    const root = roots.find((r) => r.pickId === p.pickId)?.root;
    const want = root ? (saved.chosenByRoot[root] ?? []) : [];
    chosen[p.pickId] = want.filter((repo) => p.repos.some((r) => r.repo === repo));
  }
  return { ...d, name: saved.name, nameTouched: saved.nameTouched, chosen };
}

interface DialogDraftState {
  launch: Record<string, LaunchDraft>;
  project: ProjectCreateDraft | null;
  saveLaunch: (taskId: string, d: LaunchDraft) => void;
  clearLaunch: (taskId: string) => void;
  saveProject: (d: ProjectCreateDraft) => void;
  clearProject: () => void;
}

export const useDialogDrafts = create<DialogDraftState>((set) => ({
  launch: {},
  project: null,
  saveLaunch: (taskId, d) =>
    set((s) => {
      if (!hasLaunchDraftContent(d)) {
        if (!(taskId in s.launch)) return s;
        const { [taskId]: _drop, ...rest } = s.launch;
        return { launch: rest };
      }
      return { launch: { ...s.launch, [taskId]: d } };
    }),
  clearLaunch: (taskId) =>
    set((s) => {
      if (!(taskId in s.launch)) return s;
      const { [taskId]: _drop, ...rest } = s.launch;
      return { launch: rest };
    }),
  saveProject: (d) => set({ project: hasProjectCreateContent(d) ? d : null }),
  clearProject: () => set({ project: null }),
}));
