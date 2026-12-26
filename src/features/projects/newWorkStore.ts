// 「新しい作業」の書きかけ（DEC-20261128-stress-free-usability）。ダイアログを閉じても（Esc・外側のクリック・×）捨てず、次に開いたときに戻す。
// 作成したときだけ消す。本文はlocalStorageへ保存せず、アプリの実行中だけメモリに置く（DEC-20261126-non-terminal-panes/DEC-20261126-keep-drafts-and-selectionと同じ）。
// 未作成のまま終了しようとしたら、他の下書きと同じく終了前に確認する。
import { create } from "zustand";
import { EMPTY_LAUNCH, type LaunchFields } from "../tasks/taskLaunch";
import type { ManagedPolicy } from "../executions/model";

export interface NewWorkDoc {
  pickId: string;
  name: string;
  size: number;
  displayPath: string;
}

export interface NewWorkFields {
  projectId: string;
  chosen: string[];
  /** 空なら依頼文の1行目から付ける */
  title: string;
  objective: string;
  /** 空なら自動で付ける（yoke/…） */
  branch: string;
  base: string;
  /** 空ならブランチ名から付ける */
  slug: string;
  fetch: boolean;
  reviewLaunch: boolean;
  docs: NewWorkDoc[];
  /** ブランチ・タスク名などの欄を開いている */
  showDetails: boolean;
  /** プロジェクトの既定の作業フォルダがあっても、新しい作業フォルダを作る（DEC-20261203-read-only-main-clone） */
  newFolder: boolean;
  /** 作業場所は開始時に選び、今はタスクだけを作る */
  deferWorkspace: boolean;
  /** タスクの起動の設定（エージェント・モデル・権限モード。空は既定。DEC-20261205-task-agent-model-mode） */
  launch: LaunchFields;
  /** プレイブック（空なら使わない。DEC-20261216-playbooks）。作成時にタスクへ写す */
  playbookId: string;
  /** 管理実行で始めるときの確認（null は通常の起動。DEC-20261226-task-orchestration） */
  managed: ManagedPolicy | null;
}

export const EMPTY_NEW_WORK: NewWorkFields = {
  projectId: "",
  chosen: [],
  title: "",
  objective: "",
  branch: "",
  base: "",
  slug: "",
  fetch: true,
  reviewLaunch: false,
  docs: [],
  showDetails: false,
  newFolder: false,
  deferWorkspace: false,
  launch: EMPTY_LAUNCH,
  playbookId: "",
  managed: null,
};

/** 捨てると困る内容があるか（終了前の確認に使う） */
export function hasNewWorkContent(d: NewWorkFields | null): boolean {
  if (!d) return false;
  return [d.objective, d.title, d.branch].some((v) => v.trim() !== "") || d.docs.length > 0;
}

interface NewWorkDraftState {
  draft: NewWorkFields | null;
  save: (d: NewWorkFields) => void;
  clear: () => void;
}

export const useNewWorkDraft = create<NewWorkDraftState>((set) => ({
  draft: null,
  save: (d) => set({ draft: d }),
  clear: () => set({ draft: null }),
}));
