// プロジェクトの「ファイル」タブ（DEC-20261129-project-files-tab）のツリーの純粋な処理。
import { tr } from "../../shared/i18n";
export interface TreeEntry {
  name: string;
  /** file_view と同じ起点からの相対パス */
  path: string;
  dir: boolean;
  link: boolean;
  /** 実体が作業フォルダの中にあるか（symlinkで外を指すものは開かない） */
  inside: boolean;
  ignored: boolean;
}
export interface PlaceFile {
  adapter: string;
  label: string;
  name: string;
  path: string;
  dir: boolean;
  inside: boolean;
}
export interface PlaceRoot {
  target: string;
  base: boolean;
  repo: string | null;
  exists: boolean;
  displayPath: string;
  /** 起点から見た、この場所のフォルダ（同じなら空文字） */
  start: string;
  files: PlaceFile[];
  missing: string[];
}

/** 開いているフォルダの印。対象ごとに区別する（パスの空文字はその場所自身） */
export function nodeKey(target: string, path: string): string {
  return `${target}\n${path}`;
}

/** path を見せるために開くべきフォルダ（その場所自身・途中のフォルダ・path 自身）。start の外なら空 */
export function keysToReveal(root: Pick<PlaceRoot, "target" | "start">, path: string): string[] {
  const inside = root.start === "" || path === root.start || path.startsWith(`${root.start}/`);
  if (!inside) return [];
  const keys = [nodeKey(root.target, "")];
  const rest = path.slice(root.start.length).split("/").filter(Boolean);
  let cur = root.start;
  for (const seg of rest) {
    cur = cur ? `${cur}/${seg}` : seg;
    keys.push(nodeKey(root.target, cur));
  }
  return keys;
}

export function rootTitle(r: Pick<PlaceRoot, "base" | "repo">): string {
  if (r.base && r.repo) return tr(`${r.repo}（基準フォルダ・リポジトリ）`, `${r.repo} (base folder, repository)`);
  return r.base ? tr("基準フォルダ", "Base folder") : (r.repo ?? "");
}

export function toggleKey(keys: string[], key: string): string[] {
  return keys.includes(key) ? keys.filter((k) => k !== key) : [...keys, key];
}
