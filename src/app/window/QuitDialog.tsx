import * as WL from "../../features/workspace/layout";
import { useMemo } from "react";
import { call } from "../../shared/api/ipc";
import { labels, tr } from "../../shared/i18n";
import { Button, Modal } from "../../shared/ui";
import { blockerText, quitText, type QuitBlocker } from "../quit";
import { useWorkspace } from "../../features/workspace/store";
import { useDrafts } from "../../shared/drafts";
import { hasNewWorkContent, useNewWorkDraft } from "../../features/projects/newWorkStore";
import { hasLaunchDraftContent, hasProjectCreateContent, useDialogDrafts } from "../../features/projects/dialogDrafts";
import { titleFromObjective } from "../../features/projects/newWorkDraft";

// ページの名前は PAGE_LABEL（サイドメニュー・タブ・アシスタントと同じ。DEC-20261213-consistent-terms）。ここに足すのはページでない画面だけ
const SCREEN_LABEL: Record<string, string> = labels(() => ({ ...WL.PAGE_LABEL, newwork: tr("新しい作業", "New work"), launch: tr("開始", "Start"), newproject: tr("新しいプロジェクト", "New project") }));

/** 未保存の下書き（メモリ・スキル・エージェント・タスク・ダイアログの書きかけ）。終了確認とナビの表示に使う。 */
export function useUnsaved(): { label: string; screen: string }[] {
  const drafts = useDrafts((s) => s.drafts);
  const taskDrafts = useWorkspace((s) => s.taskDrafts);
  const newWork = useNewWorkDraft((s) => s.draft);
  const launchDrafts = useDialogDrafts((s) => s.launch);
  const projectDraft = useDialogDrafts((s) => s.project);
  return useMemo(
    () => [
      ...Object.values(drafts).map((d) => ({ label: d.label, screen: d.screen })),
      ...Object.values(taskDrafts).filter((d) => d.dirty).map((d) => ({ label: d.title || tr("（無題のタスク）", "(Untitled task)"), screen: "task" })),
      // 「新しい作業」の書きかけ（閉じても残る。DEC-20261128-stress-free-usability）
      ...(hasNewWorkContent(newWork) ? [{ label: newWork!.title.trim() || titleFromObjective(newWork!.objective) || tr("（書きかけ）", "(Draft)"), screen: "newwork" }] : []),
      // 起動ダイアログ・プロジェクトの作成の書きかけ（DEC-20261206-keep-dialog-drafts）
      ...Object.values(launchDrafts).filter(hasLaunchDraftContent).map((d) => ({ label: d.taskTitle || tr("（無題のタスク）", "(Untitled task)"), screen: "launch" })),
      ...(hasProjectCreateContent(projectDraft) ? [{ label: projectDraft!.name.trim() || tr("（書きかけ）", "(Draft)"), screen: "newproject" }] : []),
    ],
    [drafts, taskDrafts, newWork, launchDrafts, projectDraft],
  );
}

export function QuitDialog({ blockers, unsaved, onClose }: { blockers: QuitBlocker[]; unsaved: { label: string; screen: string }[]; onClose: () => void }) {
  const hasDrafts = unsaved.length > 0;
  const t = quitText(blockers, unsaved.length);
  const careful = t.careful;
  return (
    <Modal
      title={t.title}
      onClose={onClose}
      footer={
        <>
          <Button variant={careful ? "primary" : "secondary"} onClick={onClose}>
            {tr("キャンセル", "Cancel")}
          </Button>
          <Button onClick={() => call("window_hide").then(onClose)}>{t.keep}</Button>
          <Button variant="danger" onClick={() => call("app_quit", { confirm: true })}>
            {t.quit}
          </Button>
        </>
      }
    >
      {hasDrafts && (
        <>
          <p>{tr("未保存の編集は失われます。", "Unsaved changes will be lost.")}</p>
          <ul>
            {unsaved.map((u, i) => (
              <li key={i}>
                {u.label} <span className="dim small">{tr(<>（{SCREEN_LABEL[u.screen] ?? u.screen}）</>, <>({SCREEN_LABEL[u.screen] ?? u.screen})</>)}</span>
              </li>
            ))}
          </ul>
        </>
      )}
      {blockers.length > 0 && (
        <>
          {t.leads.map((l) => (
            <p key={l}>{l}</p>
          ))}
          <ul>
            {blockers.map((b) => {
              const x = blockerText(b);
              return (
                <li key={b.id}>
                  {x.name} <span className="dim small">{tr(<>（{x.reason}）</>, <>({x.reason})</>)}</span>
                </li>
              );
            })}
          </ul>
        </>
      )}
    </Modal>
  );
}
