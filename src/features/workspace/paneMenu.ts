// ペインの場所に関する項目（パスなどのコピー・Finder）を、右クリックメニューからも使う（DEC-20261201-copy-path-branch-session）。
// ペインのヘッダー（PaneTools）が描くたびに登録し、右クリックされたペインの項目を ContextMenu が読む。
import { useEffect } from "react";

export interface PaneMenuItem {
  label: string;
  icon: string;
  onClick: () => void;
  hint?: string;
  title?: string;
  danger?: boolean;
}

export type PaneMenuEntry = PaneMenuItem | "sep";

const menus = new Map<string, PaneMenuItem[]>();

/** 表示中のペインの項目を登録する（外れたら消す） */
export function usePaneMenu(paneId: string, items: PaneMenuItem[]) {
  useEffect(() => {
    menus.set(paneId, items);
    return () => {
      if (menus.get(paneId) === items) menus.delete(paneId);
    };
  });
}

/** 右クリックした場所のペインの項目。ペインの外なら空 */
export function paneMenuAt(el: Element | null): PaneMenuItem[] {
  const id = el?.closest("[data-pane-id]")?.getAttribute("data-pane-id");
  return (id && menus.get(id)) || [];
}

export interface CopyTarget {
  kind: "path" | "branch" | "session";
  value: string;
}

/** 写せる値（パス・ブランチ名・CLIのセッションID）。取れていないものは出さない */
export function copyTargets(r: { cwd?: string | null; branch?: string | null; nativeSessionId?: string | null }): CopyTarget[] {
  const out: CopyTarget[] = [];
  if (r.cwd) out.push({ kind: "path", value: r.cwd });
  if (r.branch && isBranchName(r.branch)) out.push({ kind: "branch", value: r.branch });
  if (r.nativeSessionId) out.push({ kind: "session", value: r.nativeSessionId });
  return out;
}

/** gitのブランチ名として書けるか。複数リポジトリの作業フォルダでは「repo: branch・…」の要約になるので、それは写さない */
export function isBranchName(s: string): boolean {
  // eslint-disable-next-line no-control-regex
  return s.length > 0 && !/[\s~^:?*[\\\u0000-\u001f\u007f]/.test(s);
}
