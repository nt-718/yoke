// クイックオープン（⌘P）のファイル（DEC-20261221-quick-open-files）の純粋な処理：探す作業フォルダ・名前と場所・一致の強さ。
import { fuzzyMatch } from "../../shared/keymap";
import type { FileKind } from "./model";

/** file_view_list の1件 */
export interface ListedFile {
  target: string;
  /** 作業フォルダの外のリポジトリの名前（中なら null） */
  place: string | null;
  path: string;
  kind: FileKind;
}

/** 探す作業フォルダ：フォーカス中のペインの作業フォルダ、なければサイドメニューで選んでいるプロジェクト */
export function quickFileTarget(paneTarget: string | null, selectedProjectId: string | null): string | null {
  if (paneTarget) return paneTarget;
  return selectedProjectId && selectedProjectId !== "__all__" ? `project:${selectedProjectId}` : null;
}

/** 名前（パスの最後）と、それより前の場所（外のリポジトリなら名前を前に付ける） */
export function fileParts(f: Pick<ListedFile, "place" | "path">): { name: string; dir: string } {
  const i = f.path.lastIndexOf("/");
  const name = i < 0 ? f.path : f.path.slice(i + 1);
  const dir = i < 0 ? "" : f.path.slice(0, i);
  return { name, dir: f.place ? (dir ? `${f.place} › ${dir}` : f.place) : dir };
}

/** パスにだけ一致したときに引く点（名前に一致したものを上に。画面・セッションの補足だけの一致（-1000）よりは上） */
const PATH_ONLY = 300;

/**
 * 入力とファイルの一致。名前に一致すれば、その位置を強調に使う。名前に無ければ、場所を含めたパス全体で探す
 * （「viewer model」のようにフォルダ名で絞れるように）。一致しなければ null。
 */
export function matchFile(q: string, f: Pick<ListedFile, "place" | "path">): { score: number; hits: number[] } | null {
  const { name } = fileParts(f);
  const m = fuzzyMatch(q, name);
  if (m) return { score: m.score, hits: m.indices };
  const p = fuzzyMatch(q, f.place ? `${f.place}/${f.path}` : f.path);
  return p ? { score: p.score - PATH_ONLY, hits: [] } : null;
}
