import { Icon } from "../../shared/ui";
import { PageHeadSlot } from "../../app/window/PageHead";
import { projectColor } from "../../shared/format";
import { TaskDetail } from "../tasks/TaskDetail";
import { ChangesPanel } from "../sessions/changes/ChangesPanel";
import { openFileView } from "./actions";
import { PaneTools, type PaneCtx } from "./PaneTools";
import { FileView } from "../viewer/FileView";
import { pageTitle, replacePaneView, VIEW_ICON, VIEW_LABEL, type ViewRef } from "./layout";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { renderPage } from "../../app/pages";
import { markPaneNav, wsApply } from "./store";

export function ViewPane({ view, ctx }: { view: ViewRef; ctx: PaneCtx }) {
  if (view.type === "page") return <PageViewPane view={view} ctx={ctx} />;
  if (view.type === "task") {
    return (
      <div className="run-pane view-pane">
        <PaneBar ctx={ctx} title={`${VIEW_LABEL.task} · ${view.label}`} tip={`${view.projectName} / ${view.label}`} projectId={view.projectId} target={`project:${view.projectId}`}>
          <TaskDetail id={view.taskId} paneId={ctx.paneId} ctx={ctx} />
        </PaneBar>
      </div>
    );
  }
  const target = view.target;
  return (
    <div className="run-pane view-pane">
      <div className="pane-head">
        <div className="pane-head-row" title={view.type === "file" ? view.path : `${view.projectName} / ${view.label}`}>
          {view.type !== "file" && <span className="proj-chip" style={{ background: projectColor(view.projectId) }} aria-hidden="true" />}
          <Icon name={VIEW_ICON[view.type]} size={14} />
          <b className="ellipsis">{view.type === "file" ? view.label : `${VIEW_LABEL[view.type]} · ${view.label}`}</b>
          <div className="spacer" />
          <PaneTools ctx={ctx} target={target} />
        </div>
      </div>
      {view.type === "file" ? <FileView target={view.target} path={view.path} back={view.back ?? []} onOpen={(path, back) => openFileView(view.target, path, { paneId: ctx.paneId, back })} /> : (
        <div className="content"><ChangesPanel workspaceId={view.target} paneId={ctx.paneId} /></div>
      )}
    </div>
  );
}

/**
 * ページ・タスクのペインの見出し（DEC-20261204-single-header-row）。名前はタブに出ているので、タブにペインが1つのときは出さず、
 * ページの見出し行（PageHead のボタン・絞り込み）とペインの操作（⋯）を1行にまとめる。
 * 分割・一覧表示で並ぶときは、どのペインか分かるよう、ほかのペインと同じ見出し（名前・⋯・最大化・閉じる）を上に置き、
 * ページの見出し行はその下に置く（狭いペインで名前と絞り込みが1行を取り合わないように）。
 * 閉じるはタブの × と同じ動きなので、並ぶときだけ出す。ページの見出し行の置き場所（slot）は、並べ方が変わっても同じ要素のまま。
 */
function PaneBar({ ctx, title, tip, projectId, target, shellButton = true, children }: { ctx: PaneCtx; title: string; tip: string; projectId?: string; target?: string; shellButton?: boolean; children: ReactNode }) {
  const [slot, setSlot] = useState<HTMLDivElement | null>(null);
  const tools = <PaneTools ctx={ctx} target={target} shellButton={shellButton} closeButton={ctx.multi} />;
  return (
    <>
      {ctx.multi && (
        <div className="pane-head">
          <div className="pane-head-row" title={tip}>
            {projectId ? <span className="proj-chip" style={{ background: projectColor(projectId) }} aria-hidden="true" /> : <Icon name={VIEW_ICON.page} size={14} />}
            <b className="ellipsis">{title}</b>
            <div className="spacer" />
            {tools}
          </div>
        </div>
      )}
      <div className={`pane-bar ${ctx.multi ? "pane-bar-sub" : ""}`}>
        <div className="page-head pane-bar-main" ref={setSlot} />
        {!ctx.multi && tools}
      </div>
      <PageHeadSlot.Provider value={slot}>{children}</PageHeadSlot.Provider>
    </>
  );
}

/**
 * ページをペインで表示する（DEC-20261203-pages-in-tabs）。ペインの中で押したリンク・ボタンによるページの移動は、このペインの中で行う
 * （markPaneNav。メイン画面のページは変えない）。プロジェクト・タスクの名前は読み込んでタブ・見出しに出す。
 */
function PageViewPane({ view, ctx }: { view: Extract<ViewRef, { type: "page" }>; ctx: PaneCtx }) {
  const projects = useQuery(["projects"], () => (view.screen === "project" ? call<any[]>("project_list", {}) : Promise.resolve(null)), [view.screen]);
  const task = useQuery(["tasks"], () => (view.screen === "task" && view.id ? call<any>("task_get", { id: view.id }) : Promise.resolve(null)), [view.screen, view.id]);
  const named = view.screen === "project" ? (projects.data ?? []).find((p) => p.id === view.id) : null;
  const label: string | null = view.screen === "project" ? (named?.displayName ?? null) : view.screen === "task" ? (task.data?.title ?? null) : null;
  const projectId: string = view.screen === "project" ? (view.id ?? "") : view.screen === "task" ? (task.data?.projectId ?? view.projectId) : "";
  const projectName: string = view.screen === "project" ? (named?.displayName ?? view.projectName) : view.screen === "task" ? (task.data?.projectName ?? view.projectName) : "";
  // 見出し・タブに名前を出すため、分かった名前をワークスペースに残す
  useEffect(() => {
    if (label !== null && (label !== view.label || projectId !== view.projectId || projectName !== view.projectName)) {
      wsApply((ws) => replacePaneView(ws, ctx.paneId, { ...view, label, projectId, projectName }));
    }
  }, [label, projectId, projectName]); // eslint-disable-line react-hooks/exhaustive-deps
  const mark = () => markPaneNav(ctx.tabId, ctx.paneId);
  const title = pageTitle(view);
  return (
    <div className="run-pane view-pane page-pane" onPointerDownCapture={mark} onKeyDownCapture={mark}>
      <PaneBar ctx={ctx} title={title} tip={view.projectName ? `${view.projectName} / ${title}` : title} projectId={view.projectId || undefined} target={view.projectId ? `project:${view.projectId}` : undefined} shellButton={!!view.projectId}>
        <div className="page-pane-body">{renderPage({ screen: view.screen, id: view.id })}</div>
      </PaneBar>
    </div>
  );
}
