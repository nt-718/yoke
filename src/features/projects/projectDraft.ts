// プロジェクト作成ダイアログの入力（純粋関数。vitestで検証）。DEC-20261126-project-repository-list。
// フォルダはネイティブのダイアログで選び（Rust側）、ここでは選択ID（pickId）と候補のリポジトリ名だけを扱う。

export interface FolderPick {
  pickId: string;
  displayPath: string;
  name?: string | null;
  isRepo: boolean;
  repos: { repo: string; folder: string; displayPath: string; branch?: string | null }[];
  sameBase: { id: string; displayName: string }[];
}

export interface ProjectDraft {
  name: string;
  /** 名前を自分で入力したか（していなければ最初のフォルダ名を入れる） */
  nameTouched: boolean;
  picks: FolderPick[];
  /** pickId → 選んだリポジトリ名 */
  chosen: Record<string, string[]>;
  /** 基準フォルダにする選択（null＝基準フォルダなし） */
  basePickId: string | null;
}

export function emptyProjectDraft(): ProjectDraft {
  return { name: "", nameTouched: false, picks: [], chosen: {}, basePickId: null };
}

/** フォルダを追加する。見つかったリポジトリは全部選んだ状態にし、最初のフォルダを基準フォルダ・名前の初期値にする。 */
export function addPick(d: ProjectDraft, p: FolderPick): ProjectDraft {
  if (d.picks.some((x) => x.pickId === p.pickId)) return d;
  const first = d.picks.length === 0;
  return {
    ...d,
    name: !d.nameTouched && first ? p.name ?? "" : d.name,
    picks: [...d.picks, p],
    chosen: { ...d.chosen, [p.pickId]: p.repos.map((r) => r.repo) },
    basePickId: first ? p.pickId : d.basePickId,
  };
}

export function removePick(d: ProjectDraft, pickId: string): ProjectDraft {
  const picks = d.picks.filter((p) => p.pickId !== pickId);
  const chosen = { ...d.chosen };
  delete chosen[pickId];
  return { ...d, picks, chosen, basePickId: d.basePickId === pickId ? picks[0]?.pickId ?? null : d.basePickId };
}

export function toggleChosen(d: ProjectDraft, pickId: string, repo: string, on: boolean): ProjectDraft {
  const cur = d.chosen[pickId] ?? [];
  const pick = d.picks.find((p) => p.pickId === pickId);
  if (!pick || !pick.repos.some((r) => r.repo === repo)) return d;
  const next = on ? (cur.includes(repo) ? cur : [...cur, repo]) : cur.filter((r) => r !== repo);
  // 候補の並び順を保つ
  return { ...d, chosen: { ...d.chosen, [pickId]: pick.repos.map((r) => r.repo).filter((r) => next.includes(r)) } };
}

export function chosenCount(d: ProjectDraft): number {
  return d.picks.reduce((n, p) => n + (d.chosen[p.pickId]?.length ?? 0), 0);
}

export function canCreate(d: ProjectDraft): boolean {
  return d.name.trim().length > 0 && (chosenCount(d) > 0 || d.basePickId !== null);
}

export function buildProjectRequest(d: ProjectDraft) {
  return {
    name: d.name.trim(),
    picks: d.picks.map((p) => ({ pickId: p.pickId, repos: d.chosen[p.pickId] ?? [] })).filter((p) => p.repos.length > 0),
    basePickId: d.basePickId,
  };
}

/**
 * 「フォルダを選んで始める」（DEC-20261128-stress-free-usability）：選んだフォルダだけで迷わず作れるなら、その下書きを返す。
 * 1つのリポジトリのフォルダ（名前はフォルダ名）なら作る。複数のリポジトリを含むフォルダ・リポジトリのないフォルダは
 * どれを入れるか・基準フォルダをどうするかの判断が要るため null（作成ダイアログで選んでもらう）。
 */
export function quickProjectDraft(p: FolderPick): ProjectDraft | null {
  if (!p.isRepo || p.repos.length !== 1) return null;
  const d = addPick(emptyProjectDraft(), p);
  return canCreate(d) ? d : null;
}

// ---- 本線の置き場から作る（DEC-20261203-read-only-main-clone） ----

/** 本線の置き場1つ（project_sources）。読めなければ problem だけ */
export interface SourceRoot extends Partial<FolderPick> {
  root: string;
  problem?: string | null;
  /** 置き場がGitではない（リポジトリ置き場）。CLAUDE.md・.claude/ の置き場（基準フォルダ）の候補 */
  baseCandidate?: boolean;
  hasClaude?: boolean;
}

/** 置き場を候補として並べた下書き。何も選んでいない状態から始める（置き場には関係のないリポジトリも多いため） */
export function draftFromSources(roots: SourceRoot[]): ProjectDraft {
  const picks = roots.filter((r): r is SourceRoot & FolderPick => !r.problem && !!r.pickId).map((r) => ({ ...r, sameBase: r.sameBase ?? [] }));
  return { ...emptyProjectDraft(), picks, chosen: Object.fromEntries(picks.map((p) => [p.pickId, []])) };
}

/**
 * 基準フォルダの既定：選んだリポジトリのある置き場のうち、リポジトリ置き場（Gitではない）で
 * CLAUDE.md か .claude/ があるもの（作業フォルダへ .claude/ をコピーする元）。なければ基準フォルダなし。
 */
export function autoBasePick(d: ProjectDraft, roots: SourceRoot[]): string | null {
  for (const p of d.picks) {
    if ((d.chosen[p.pickId] ?? []).length === 0) continue;
    const r = roots.find((x) => x.pickId === p.pickId);
    if (r?.baseCandidate && r.hasClaude) return p.pickId;
  }
  return null;
}

/** プロジェクト名から作業フォルダ名を作る（英数字だけを使う。英数字が3文字に満たない名前なら空＝入力してもらう） */
export function slugFromName(name: string): string {
  const s = name
    .replace(/[^\x20-\x7e]+/g, " ")
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/-{2,}/g, "-")
    .replace(/^[^a-z0-9]+/, "")
    .slice(0, 60)
    .replace(/[-._]+$/, "");
  return s.replace(/[^a-z0-9]/g, "").length >= 3 ? s : "";
}
