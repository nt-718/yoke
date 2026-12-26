// パス・ブランチ名・CLIのセッションIDを写す項目（DEC-20261201-copy-path-branch-session）。ペインの「⋯」と右クリックに出す。
import { copyText } from "../sessions/objective";
import { tr } from "../../shared/i18n";
import { copyTargets, type PaneMenuItem } from "./paneMenu";

export function copyItems(r: Parameters<typeof copyTargets>[0]): PaneMenuItem[] {
  return copyTargets(r).map(({ kind, value }) => {
    const what = { path: tr("パス", "Path"), branch: tr("ブランチ名", "Branch name"), session: tr("セッションID", "Session ID") }[kind];
    const label = { path: tr("パスをコピー", "Copy path"), branch: tr("ブランチ名をコピー", "Copy branch name"), session: tr("セッションIDをコピー", "Copy session ID") }[kind];
    return { label, icon: "copy", title: value, onClick: () => copyText(value, what) };
  });
}
