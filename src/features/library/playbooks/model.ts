// プレイブックの編集の形（DEC-20261216-playbooks）。純粋関数だけ。

export interface PStep {
  text: string;
  /** 空ならスキルなし */
  skillId: string;
  doneWhen: string;
  /** 並べ替えても変わらない ID（管理実行の工程の ID）。新しい段は空で、保存時に付く */
  id: string;
  /** 管理実行で省ける段 */
  optional: boolean;
  /** 管理実行で出す成果物 */
  output: string;
  /** 管理実行の担当。空なら親と同じ */
  profileId: string;
  gates: PGate[];
}

/** 段の判定（DEC-20261226-task-orchestration） */
export interface PGate {
  id: string;
  kind: "check" | "review" | "approval";
  /** 何を見るか（レビュー・承認） */
  text: string;
  check: null | { type: "exists" } | { type: "format"; format: string } | { type: "columns"; columns: string[] };
}

export const EMPTY_STEP: PStep = { text: "", skillId: "", doneWhen: "", id: "", optional: false, output: "", profileId: "", gates: [] };

export interface PForm {
  name: string;
  useWhen: string;
  request: string;
  steps: PStep[];
  doneWhen: string;
  /** 空ならエージェントを指定しない */
  profileId: string;
}

export const EMPTY_PLAYBOOK: PForm = { name: "", useWhen: "", request: "", steps: [EMPTY_STEP], doneWhen: "", profileId: "" };

/** 保存済みのプレイブック → 編集の形 */
export function formOf(b: any): PForm {
  return {
    name: b.name ?? "",
    useWhen: b.useWhen ?? "",
    request: b.request ?? "",
    steps: (b.steps ?? []).map((s: any) => ({
      text: s.text ?? "",
      skillId: s.skillId ?? "",
      doneWhen: s.doneWhen ?? "",
      id: s.id ?? "",
      optional: !!s.optional,
      output: s.output ?? "",
      profileId: s.profileId ?? "",
      gates: (s.gates ?? []).map((g: any) => ({ id: g.id ?? "", kind: g.kind, text: g.text ?? "", check: g.check ?? null })),
    })),
    doneWhen: b.doneWhen ?? "",
    profileId: b.profileId ?? "",
  };
}

/** 同じ内容か（段は順番も含めて比べる） */
export function samePlaybook(a: PForm | null | undefined, b: PForm | null | undefined): boolean {
  if (!a || !b) return a === b;
  const key = (f: PForm) => JSON.stringify([f.name, f.useWhen, f.request, f.doneWhen, f.profileId, f.steps.map((s) => [s.text, s.skillId, s.doneWhen, s.optional ?? false, s.output ?? "", s.profileId ?? "", (s.gates ?? []).map((g) => [g.kind, g.text, g.check])])]);
  return key(a) === key(b);
}

/**
 * 「新しい作業」でプレイブックを選んだときに入れる値（DEC-20261216-playbooks）。
 * 頼むことは空のときだけひな形を入れ、エージェントは既定（空）のときだけプレイブックのものを入れる。
 */
export function applyPlaybook<T extends { objective: string; launch: { profileId: string } }>(f: T, b: { request?: string; profileId?: string | null; profileName?: string | null } | null): T {
  if (!b) return f;
  const objective = f.objective.trim() === "" && b.request ? b.request : f.objective;
  // エージェントがアーカイブされていれば（名前が取れない）入れない
  const profileId = f.launch.profileId === "" && b.profileId && b.profileName ? b.profileId : f.launch.profileId;
  return { ...f, objective, launch: { ...f.launch, profileId } };
}
