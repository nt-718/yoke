// タスクのアーカイブ（DEC-20261127-archive-instead-of-status）。ステータスの代わりに「終わったタスクを一覧から外す」操作だけを持つ。
// CLIの応答終了・プロセス終了では自動でアーカイブしない（人の判断）。アーカイブしたタスクで起動すると戻る。
// 作業フォルダ（テーマ）があれば、アーカイブと一緒に片付けることもできる（未コミット・未push・稼働中があれば片付けない）。
import { useEffect, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { memoryAsk } from "../assistant/context";
import { useAssistant } from "../assistant/store";
import { closeTaskPanes } from "../workspace/actions";
import { Button, Modal, Pill, Toggle } from "../../shared/ui";
import { plural, tr } from "../../shared/i18n";

/** task を渡せば再取得しない（一覧の行など）。unitId はタスクの作業フォルダ（テーマ）。省略時は task.latestRunUnitId */
export function TaskArchiveActions({ taskId, task, unitId, showTitle = true, size = "sm" }: { taskId: string; task?: any; unitId?: string | null; showTitle?: boolean; size?: "sm" | "md" }) {
  const toast = useUi((s) => s.toast);
  const navigate = useUi((s) => s.navigate);
  const q = useQuery(["tasks"], () => (task ? Promise.resolve(null) : call<any>("task_get", { id: taskId })), [taskId, !!task]);
  const [asking, setAsking] = useState(false);
  const t = task ?? q.data;
  if (!t || t.id !== taskId) return null;
  const archived = !!t.archivedAt;
  const unit = unitId ?? t.latestRunUnitId ?? null;
  const restore = async () => {
    try {
      await call("task_update", { id: taskId, expectedRevision: t.revision, patch: { archived: false } });
      toast("success", tr(`「${t.title}」のアーカイブを戻しました`, `Restored “${t.title}” from the archive`));
    } catch (e) {
      toast("error", errorMessage(e));
      q.reload();
    }
  };
  return (
    <div className={showTitle ? "task-status-bar" : "row"}>
      {showTitle && <span className="dim small">{tr("タスク", "Task")}</span>}
      {showTitle ? (
        <a href="#" className="task-status-title ellipsis" title={t.title} onClick={(e) => { e.preventDefault(); navigate({ screen: "task", id: taskId }); }}>
          <b>{t.title}</b>
        </a>
      ) : null}
      {archived ? (
        <>
          <Pill tone="muted">{tr("アーカイブ済み", "Archived")}</Pill>
          <Button size={showTitle ? "sm" : size} onClick={restore}>
            {tr("戻す", "Restore")}
          </Button>
        </>
      ) : (
        <Button size={showTitle ? "sm" : size} title={tr("サイドメニュー・作業一覧・ダッシュボードから外します（いつでも戻せます）", "Removes it from the side menu, work list, and dashboard (you can restore it any time)")} onClick={() => setAsking(true)}>
          {tr("アーカイブ", "Archive")}
        </Button>
      )}
      {asking && <ArchiveDialog task={t} unitId={unit} onClose={() => setAsking(false)} onError={() => q.reload()} />}
    </div>
  );
}

function ArchiveDialog({ task: t, unitId, onClose, onError }: { task: any; unitId: string | null; onClose: () => void; onError: () => void }) {
  const toast = useUi((s) => s.toast);
  const [check, setCheck] = useState<any | null>(null);
  const [removeUnit, setRemoveUnit] = useState(false);
  // 覚えることをアシスタントに頼む（DEC-20261129-memory-proposals）。利用枠を使うので既定はオフ。入力欄に入れるだけで送信は人
  const [remember, setRemember] = useState(false);
  useEffect(() => {
    if (!unitId) return;
    call<any>("unit_check_remove", { id: unitId })
      .then(setCheck)
      .catch(() => setCheck({ canRemove: false, blockers: [tr("作業フォルダの状態を確認できませんでした", "Couldn't check the working folder")] }));
  }, [unitId]);
  const archive = async () => {
    try {
      await call("task_update", { id: t.id, expectedRevision: t.revision, patch: { archived: true } });
    } catch (e) {
      toast("error", errorMessage(e));
      onError();
      onClose();
      return;
    }
    let removed = false;
    if (removeUnit && unitId) {
      try {
        const r = await call<any>("unit_remove", { id: unitId });
        removed = true;
        toast("success", tr(`アーカイブし、作業フォルダを片付けました（config は ${r.archivedTo ?? ".archive"} に残し、ブランチは残しています）`, `Archived and cleaned up the working folder (config kept in ${r.archivedTo ?? ".archive"}; branches kept)`));
      } catch (e) {
        toast("error", tr(`アーカイブしましたが、作業フォルダは片付けられませんでした：${errorMessage(e)}`, `Archived, but the working folder couldn't be cleaned up: ${errorMessage(e)}`));
      }
    } else {
      toast("success", tr(`「${t.title}」をアーカイブしました（タスク詳細から戻せます）`, `Archived “${t.title}” (restore it from the task details)`));
    }
    // 表示の片付けに失敗しても、アーカイブはできている
    const closed = await closeTaskPanes(t.id, removed ? unitId : null).catch(() => 0);
    if (closed) toast("info", tr(`このタスクの表示を${closed}つ閉じました（稼働中のセッション・シェル・エディタは残します）`, `Closed ${plural(closed, "view")} of this task (running sessions, shells, and editors are kept)`));
    if (remember) useAssistant.getState().ask(memoryAsk({ projectId: t.projectId, taskId: t.id }));
    onClose();
  };
  return (
    <Modal
      title={tr(`「${t.title}」をアーカイブ`, `Archive “${t.title}”`)}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          <Button variant="primary" busyLabel={tr("アーカイブしています…", "Archiving…")} onClick={archive}>
            {tr("アーカイブ", "Archive")}
          </Button>
        </>
      }
    >
      <Toggle checked={remember} onChange={setRemember} label={tr("メモリに残す", "Save to memory")} hint={tr("アシスタントの入力欄に依頼を入れます。送信はあなたが行います", "Puts a request in the assistant's input. You send it")} />
      {unitId && (
        <div className="col" style={{ marginTop: 10 }}>
          <Toggle
            checked={removeUnit}
            disabled={!check?.canRemove}
            onChange={setRemoveUnit}
            label={tr("作業フォルダも片付ける", "Also clean up the working folder")}
            hint={[check?.displayPath, tr(`config は ${check?.archiveTo ?? ".archive"} に残し、ブランチは消しません`, `config is kept in ${check?.archiveTo ?? ".archive"}; branches aren't deleted`)].filter(Boolean).join("\n")}
          />
          {!check ? (
            <span className="dim small">{tr("確認中…", "Checking…")}</span>
          ) : check.canRemove ? null : (
            <span className="amber small">{(check.blockers ?? []).join(tr("、", ", "))}</span>
          )}
        </div>
      )}
    </Modal>
  );
}
