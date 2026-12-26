// プロジェクトの「エディタ」タブ（DEC-20261129-project-page-editor）の純粋な処理：開ける場所と、その場所で動いているエディタを選ぶ。
import { rootTitle, type PlaceRoot } from "./fileTree";

export interface EditorInfo {
  id: string;
  target: string;
  label: string;
  projectId: string | null;
  tool: "editor" | null;
  editor: string | null;
  live: boolean;
  busy: boolean;
  foreground: string | null;
  unsaved: number | null;
  exit: { exitCode: number | null; signal: string | null; leftover: number } | null;
}

export interface EditorPlace {
  target: string;
  title: string;
  path: string;
}

/** プロジェクトの場所（基準フォルダ・リポジトリ）で開いたエディタか。セッションの作業フォルダなどで開いたものは含めない */
export function isProjectEditor(s: EditorInfo, projectId: string): boolean {
  return s.tool === "editor" && s.projectId === projectId && (s.target === `project:${projectId}` || s.target.startsWith(`repo:${projectId}/`));
}

/** 選べる場所。リポジトリを外した後も、動いているエディタがあればその場所を出す（見えないまま残さない） */
export function editorPlaces(roots: PlaceRoot[], shells: EditorInfo[], projectId: string): EditorPlace[] {
  const out = roots.filter((r) => r.exists).map((r) => ({ target: r.target, title: rootTitle(r), path: r.displayPath }));
  for (const s of shells) if (s.live && isProjectEditor(s, projectId) && !out.some((p) => p.target === s.target)) out.push({ target: s.target, title: s.label, path: "" });
  return out;
}

/** 表示する場所：選んだもの → エディタが動いているもの → 先頭 */
export function currentPlace(places: EditorPlace[], shells: EditorInfo[], projectId: string, picked: string | null): EditorPlace | null {
  return places.find((p) => p.target === picked) ?? places.find((p) => shells.some((s) => s.live && isProjectEditor(s, projectId) && s.target === p.target)) ?? places[0] ?? null;
}

/** その場所のエディタ：動いているもの（新しい順）→ 終了したもの。shells は開いた順 */
export function editorAt(shells: EditorInfo[], projectId: string, target: string): EditorInfo | null {
  const own = shells.filter((s) => isProjectEditor(s, projectId) && s.target === target).reverse();
  return own.find((s) => s.live) ?? own[0] ?? null;
}

/** 自分で終えた（:q など。残ったプロセスなし）ので、片付けてよいもの */
export function endedCleanly(s: EditorInfo): boolean {
  return !s.live && s.exit?.exitCode === 0 && !s.exit.leftover;
}
