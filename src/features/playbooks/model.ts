// プレイブックの編集の形（DEC-20261216-playbooks）。純粋関数だけ。

export interface PStep {
  text: string;
  /** 空ならスキルなし */
  skillId: string;
  doneWhen: string;
}

export interface PForm {
  name: string;
  useWhen: string;
  request: string;
  steps: PStep[];
  doneWhen: string;
  /** 空ならエージェントを指定しない */
  profileId: string;
}

export const EMPTY_PLAYBOOK: PForm = { name: "", useWhen: "", request: "", steps: [{ text: "", skillId: "", doneWhen: "" }], doneWhen: "", profileId: "" };

/** 保存済みのプレイブック → 編集の形 */
export function formOf(b: any): PForm {
  return {
    name: b.name ?? "",
    useWhen: b.useWhen ?? "",
    request: b.request ?? "",
    steps: (b.steps ?? []).map((s: any) => ({ text: s.text ?? "", skillId: s.skillId ?? "", doneWhen: s.doneWhen ?? "" })),
    doneWhen: b.doneWhen ?? "",
    profileId: b.profileId ?? "",
  };
}

/** 同じ内容か（段は順番も含めて比べる） */
export function samePlaybook(a: PForm | null | undefined, b: PForm | null | undefined): boolean {
  if (!a || !b) return a === b;
  const key = (f: PForm) => JSON.stringify([f.name, f.useWhen, f.request, f.doneWhen, f.profileId, f.steps.map((s) => [s.text, s.skillId, s.doneWhen])]);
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
