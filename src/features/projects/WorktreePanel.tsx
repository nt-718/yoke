// 以前の方式（DEC-20261125-worktree）で作った worktree の一覧・削除（dirty/未追跡/稼働中なら削除しない）。
// 新しく作るのは「新しい作業」の作業フォルダに一本化した（DEC-20261128-prune-weak-features）。作成の部品は外した。
import { useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { Button, Card, Empty, ErrorBox, Hint, KV, Modal, Pill } from "../../shared/ui";
import { fmtRelative } from "../../shared/format";
import { tr } from "../../shared/i18n";

export function WorktreePanel({ projectId, hasGit }: { projectId: string; hasGit: boolean }) {
  const toast = useUi((s) => s.toast);
  const q = useQuery(["worktrees", "runs"], () => call<any[]>("worktree_list", { projectId }), [projectId]);
  const [removing, setRemoving] = useState<any>(null);
  if (!hasGit) return <Card><Empty title={tr("Gitなし", "No Git")} /></Card>;
  return (
    <Card title={<Hint text={tr("以前の方式で作ったもの。新しくは作りません", "Created the old way. New ones aren't created here")}>{tr("旧作業フォルダ", "Old working folders")}</Hint>}>
      <ErrorBox error={q.error} onRetry={q.reload} />
      {(q.data ?? []).length === 0 ? (
        <div className="dim">{tr("なし", "None")}</div>
      ) : (
        <table className="tbl">
          <thead>
            <tr>
              <th>{tr("ブランチ", "Branch")}</th>
              <th>{tr("場所", "Location")}</th>
              <th>{tr("基準", "Base")}</th>
              <th>{tr("状態", "Status")}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {(q.data ?? []).map((w) => (
              <tr key={w.id}>
                <td>{w.branch}</td>
                <td className="mono dim ellipsis" style={{ maxWidth: 300 }} title={w.displayPath}>
                  {w.displayPath}
                </td>
                <td className="mono dim">{(w.baseCommit ?? "").slice(0, 10)}</td>
                <td>
                  {!w.exists && <Pill tone="red">{tr("フォルダなし", "Folder missing")}</Pill>}
                  {w.liveRuns > 0 && <Pill tone="teal">{tr("稼働中", "Running")}</Pill>}
                  {w.git && (w.git.staged + w.git.unstaged + w.git.untracked > 0) && <Pill tone="amber">{tr("変更あり", "Modified")}</Pill>}
                  <span className="dim small"> {fmtRelative(w.createdAt)}</span>
                </td>
                <td>
                  <Button
                    size="sm"
                    variant="danger"
                    onClick={async () => {
                      try {
                        setRemoving({ w, check: await call("worktree_check_remove", { worktreeId: w.id }) });
                      } catch (e) {
                        toast("error", errorMessage(e));
                      }
                    }}
                  >
                    {tr("削除", "Delete")}
                  </Button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {removing && (
        <Modal
          title={tr("作業フォルダを削除", "Delete working folder")}
          onClose={() => setRemoving(null)}
          footer={
            <>
              <Button onClick={() => setRemoving(null)}>{tr("キャンセル", "Cancel")}</Button>
              <Button
                variant="danger"
                disabled={!removing.check.canRemove}
                onClick={async () => {
                  try {
                    await call("worktree_remove", { worktreeId: removing.w.id });
                    toast("success", tr("作業フォルダを削除しました（ブランチは残しています）", "Deleted the working folder (the branch is kept)"));
                    setRemoving(null);
                  } catch (e) {
                    toast("error", errorMessage(e));
                  }
                }}
              >
                {tr("削除", "Delete")}
              </Button>
            </>
          }
        >
          <KV items={[[tr("場所", "Location"), <span className="mono">{removing.check.path}</span>], [tr("ブランチ", "Branch"), removing.w.branch]]} />
          {removing.check.canRemove ? (
            <p className="dim small">{tr("ブランチは残ります", "Branches are kept")}</p>
          ) : (
            <div className="notice notice-amber" style={{ marginTop: 10 }}>
              {removing.check.blockers.join(tr("、", ", "))}
              <ul className="mono small">
                {removing.check.dirty.map((d: any) => (
                  <li key={d.path}>
                    {d.untracked ? "?" : `${d.staged}${d.unstaged}`} {d.path}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </Modal>
      )}
    </Card>
  );
}
