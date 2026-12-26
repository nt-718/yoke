// ワークスペース：複数のリポジトリ・ブランチのセッションを、タブと分割ペインで並べて操作する。
// - タブ/ペインを閉じてもCLIは停止しない（停止は各ペインの「停止」だけ）
// - 同じrunは1か所にだけ表示する（xtermのDOMは1つ）
// - 右パネルはフォーカス中のペインのrun（シェルならその作業フォルダの変更）を表示する
// - シェルペインは閉じるとシェルも終了する（実行中のプロセスがあれば確認する）
import { labels, tr } from "../../shared/i18n";
import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { call } from "../../shared/api/ipc";
import { useQuery, useTick } from "../../shared/api/useQuery";
import { openNewWorkForSelected, useDragRegion, useUi } from "../../app/navigation/store";
import { Button, Empty, ErrorBox, Icon, Loading, NavIcon, Pill, StatusDot } from "../../shared/ui";
import { ADAPTER, effectiveActivity, fmtRelative, projectColor, sessionLabel, sessionName } from "../../shared/format";
import { openRenameSession } from "../sessions/RenameSession";
import { useNowAll } from "../sessions/activity/now";
import { NowLine } from "../sessions/activity/NowLine";
import * as reg from "../terminal/registry";
import { LIVE_STATES, RunPane, RunSide } from "../sessions/RunPane";
import { placeOf, shownBranches, usePlace } from "./place";
import * as L from "./layout";
import { useWorkspace, wsApply } from "./store";
import { PaneTools, type PaneCtx } from "./PaneTools";
import { openEditorFor, openShellFor, requestClosePanes, runWsCommand } from "./actions";
import { CloseConfirmHost } from "./CloseConfirm";
import { ShellPane, ShellSide } from "./ShellPane";
import { ViewPane } from "./ViewPane";
import { Playground } from "./playground/Playground";
import { useEditorLabel } from "./editorName";
import { currentWsDrag, endWsDrag, isNoopDrop, sameDrop, startWsDrag, tabDropTarget, type TabDrop, type WsDrag } from "./dnd";
import { useSuspendedPanel } from "./panels";
import { usePanels } from "../../shared/panels";

const NEWS = ["response_finished", "awaiting_approval", "awaiting_input"];

interface Data {
  byId: Map<string, any>;
  attention: any[];
  loaded: boolean;
  shells: Map<string, any>;
  shellsLoaded: boolean;
}

export function Workspace() {
  const ws = useWorkspace((s) => s.ws);
  const sideOpen = useWorkspace((s) => s.sideOpen);
  const loadedLayout = useWorkspace((s) => s.storageKey !== null);
  const [sideW, setSideW] = useSideWidth();
  const setSideOpen = useWorkspace((s) => s.setSideOpen);
  const markSeen = useWorkspace((s) => s.markSeen);
  useTick(15000);
  const ids = L.allRunIds(ws);
  const idsKey = ids.join(",");
  const runs = useQuery(
    ["runs", "sessions", "usage", "attention", "tasks"],
    async () => {
      const req = idsKey ? idsKey.split(",") : [];
      const rows = req.length ? await call<any[]>("session_list", { filter: { runIds: req } }) : [];
      return { req, rows };
    },
    [idsKey],
  );
  // ブランチは CLI の動きがなくても変わる（端末・シェルでの git switch）。見えている間は読み直す（DEC-20261205-show-branch-and-folder）
  useEffect(() => {
    if (!idsKey) return;
    const t = setInterval(() => {
      if (!document.hidden) runs.reload();
    }, 10000);
    return () => clearInterval(t);
  }, [idsKey, runs.reload]); // eslint-disable-line react-hooks/exhaustive-deps
  const att = useQuery(["attention", "runs"], () => call<any[]>("attention_list", { includeClosed: false }), []);
  const shellIdsKey = L.allShellIds(ws).join(",");
  const shells = useQuery(["shells"], () => (shellIdsKey ? call<any[]>("shell_list", { ids: shellIdsKey.split(",") }) : Promise.resolve([])), [shellIdsKey]);
  // 前面プロセス（実行中/待機中）の表示を更新する
  useEffect(() => {
    if (!shellIdsKey) return;
    const t = setInterval(() => shells.reload(), 3000);
    return () => clearInterval(t);
  }, [shellIdsKey, shells.reload]); // eslint-disable-line react-hooks/exhaustive-deps
  const data: Data = useMemo(() => {
    const byId = new Map<string, any>();
    for (const r of runs.data?.rows ?? []) byId.set(r.runId, r);
    const sm = new Map<string, any>();
    for (const sh of shells.data ?? []) sm.set(sh.id, sh);
    return { byId, attention: att.data ?? [], loaded: !!runs.data, shells: sm, shellsLoaded: !!shells.data };
  }, [runs.data, att.data, shells.data]);

  // シェルで exit した（終了コード0・子プロセスなし）ペインは閉じる（ターミナルのタブと同じ）
  useEffect(() => {
    const done = [...data.shells.values()].filter((sh) => !sh.live && sh.exit?.exitCode === 0 && !sh.exit?.leftover).map((sh) => sh.id);
    if (done.length) wsApply((w) => L.removePanes(w, (p) => !!p.shell && done.includes(p.shell.id)));
  }, [data.shells]);

  // 存在しないrun（バックアップ復元などで消えたもの）のペインは閉じる。取得に失敗したときは何もしない
  useEffect(() => {
    if (!runs.data) return;
    const missing = runs.data.req.filter((id) => !data.byId.has(id));
    if (missing.length) wsApply((w) => L.removeRuns(w, (id) => missing.includes(id)));
  }, [runs.data, data.byId]);

  const tab = L.activeTab(ws);
  // 表示中のタブ（タブ表示ならアクティブなタブ、一覧表示なら並べるタブ）
  const shownTabs = L.visibleTabs(ws);
  const overview = shownTabs.length > 1;
  const visibleRuns = shownTabs.flatMap((t) =>
    L.panesOf(t.root)
      .filter((p) => (t.zoom ? p.id === t.zoom : true) && p.runId)
      .map((p) => p.runId!),
  );

  // 「新着」：表示中のrunは既読にする。初めて見るrunは現在の更新時刻を基準にする（起動直後に全タブを新着にしない）
  useEffect(() => {
    if (!data.loaded) return;
    const seen = useWorkspace.getState().seen;
    const upd: Record<string, string> = {};
    for (const [id, r] of data.byId) {
      const at = String(r.activityUpdatedAt ?? r.startedAt ?? "");
      if (seen[id] === undefined || visibleRuns.includes(id)) upd[id] = at;
    }
    markSeen(upd);
  }, [data, visibleRuns.join(","), markSeen]); // eslint-disable-line react-hooks/exhaustive-deps

  // フォーカス中のペインへキーボード入力を移す
  const focused = L.focusedPane(ws);
  const focusedTerm = focused ? L.terminalIdOf(focused) : null;
  useEffect(() => {
    if (!focusedTerm) return;
    const raf = requestAnimationFrame(() => reg.focus(focusedTerm));
    return () => cancelAnimationFrame(raf);
  }, [focused?.id, focusedTerm, ws.active]);

  const focusedRun = focused?.runId ? data.byId.get(focused.runId) : null;
  const focusedShell = focused?.shell ?? null;
  // ステータスラインの「いまの場所」（DEC-20261205-show-branch-and-folder）：最後にフォーカスしたセッション（そこから開いたシェルを含む）。
  // ページのタブに移っても残し、そのセッションのペインを閉じたら消す
  const lastRun = useRef<string | null>(null);
  const setPlace = usePlace((s) => s.setPlace);
  const shellRun = focusedShell?.target.startsWith("run:") ? focusedShell.target.slice(4) : null;
  useEffect(() => {
    if (!data.loaded) return;
    const id = focusedRun?.runId ?? (shellRun && data.byId.has(shellRun) ? shellRun : null);
    if (id) lastRun.current = id;
    const r = lastRun.current ? data.byId.get(lastRun.current) : undefined;
    if (!r) lastRun.current = null;
    setPlace(r ? placeOf(r) : null, shownBranches(data.byId.values()));
  }, [data, focusedRun?.runId, shellRun, setPlace]);
  const hasSide = !!(focusedRun || focusedShell);
  // 幅が足りないときは、右パネルとアシスタントの後から開いた方だけを出す（DEC-20261206-narrow-window-panels）
  const sideSuspended = useSuspendedPanel() === "side";
  const sideShown = sideOpen && hasSide && !sideSuspended;
  useEffect(() => usePanels.getState().setSide(sideOpen && hasSide, sideW), [sideOpen, hasSide, sideW]);
  const aspect = useWorkspace((s) => s.aspect);
  // 表示領域の縦横比（一覧表示「自動」で使う）
  const setAspect = useWorkspace((s) => s.setAspect);
  const bodyRef = useRef<HTMLDivElement | null>(null);
  const hasTab = !!tab;
  useEffect(() => {
    const el = bodyRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver((entries) => {
      const r = entries[0]?.contentRect;
      if (r && r.width > 0 && r.height > 0) setAspect(r.width / r.height);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [hasTab, setAspect]);
  return (
    <div className="content-full">
      <div className={`wsp ${sideShown ? "" : "collapsed"}`} style={{ "--side-w": `${sideW}px` } as React.CSSProperties}>
        <div className="wsp-center">
          <TabBar
            ws={ws}
            data={data}
            sideOpen={sideOpen && !sideSuspended}
            sideSuspended={sideOpen && hasSide && sideSuspended}
            // 幅が足りずに隠しているときは、押すと閉じずに前へ出す（DEC-20261206-narrow-window-panels）
            onToggleSide={() => (sideOpen && sideSuspended ? usePanels.getState().opened("side") : setSideOpen(!sideOpen))}
          />
          {runs.error && <ErrorBox error={runs.error} onRetry={runs.reload} />}
          {tab ? (
            <div className="wsp-body" ref={bodyRef}>
              {overview ? (
                <Overview tabs={shownTabs} active={ws.active} arrange={L.arrangeOf(ws)} aspect={aspect ?? 16 / 10} data={data} />
              ) : (
                <TabView tab={tab} data={data} multi={L.panesOf(tab.root).length > 1} active />
              )}
            </div>
          ) : (
            // 保存した配置を読むまでは、タブがないと決めつけない
            loadedLayout && <EmptyWorkspace />
          )}
        </div>
        {sideShown && (
          <aside className="side" aria-label={tr("フォーカス中のセッションの詳細", "Details of the focused session")}>
            <SideResizer width={sideW} onChange={setSideW} />
            {focusedRun ? <RunSide r={focusedRun} /> : focusedShell ? <ShellSide shell={focusedShell} info={data.shells.get(focusedShell.id)} /> : null}
          </aside>
        )}
      </div>
      <CloseConfirmHost />
    </div>
  );
}

// ---- タブバー ----

function tabSummary(t: L.Tab, data: Data, seen: Record<string, string>, active: boolean, shown: boolean) {
  const ps = L.panesOf(t.root);
  const rs = ps.map((p) => (p.runId ? data.byId.get(p.runId) : null)).filter(Boolean) as any[];
  const shellPanes = ps.filter((p) => p.shell);
  const focused = ps.find((p) => p.id === t.focus);
  const view = focused?.view ?? ps.find((p) => p.view)?.view;
  const main = (ps.find((p) => p.id === t.focus)?.runId && data.byId.get(ps.find((p) => p.id === t.focus)!.runId!)) || rs[0] || null;
  const open = (id: string) => data.attention.filter((a) => a.runId === id && a.state !== "closed");
  // 承認と入力の待ちは分けて数える。言葉はセッションの帯・ダッシュボードと同じ（DEC-20261213-consistent-terms）
  const approvalsOnly = rs.reduce((n, r) => n + open(r.runId).filter((a) => a.kind === "approval").length, 0);
  const inputs = rs.reduce((n, r) => n + open(r.runId).filter((a) => a.kind === "input").length, 0);
  // 件数のバッジは、画面に出ていないペインの分だけ。出ているペインには承認カードがあるので重ねない（DEC-20261223-group-sidebar-sessions）
  const waitingHidden = ps.filter((p) => p.runId && !(shown && (!t.zoom || t.zoom === p.id))).reduce((n, p) => n + open(p.runId!).filter((a) => a.kind === "approval" || a.kind === "input").length, 0);
  const errors = rs.reduce((n, r) => n + open(r.runId).filter((a) => a.kind === "error").length, 0);
  const acts = rs.map((r) => effectiveActivity(r.processState, r.activityState));
  let tone = "muted";
  let label = rs.length ? acts[0].label : tr("空のタブ", "Empty tab");
  if (approvalsOnly && inputs) [tone, label] = ["amber", tr(`承認待ち ${approvalsOnly}・入力待ち ${inputs}`, `Needs approval ${approvalsOnly} · Needs input ${inputs}`)];
  else if (approvalsOnly) [tone, label] = ["amber", tr(`承認待ち ${approvalsOnly}`, `Needs approval ${approvalsOnly}`)];
  else if (inputs) [tone, label] = ["amber", tr(`入力待ち ${inputs}`, `Needs input ${inputs}`)];
  else if (errors) [tone, label] = ["red", tr("エラー", "Error")];
  else if (rs.some((r) => LIVE_STATES.includes(r.processState) && r.activityState === "working")) [tone, label] = ["teal", tr("作業中", "Working")];
  else if (rs.some((r) => LIVE_STATES.includes(r.processState) && r.activityState === "response_finished")) [tone, label] = ["info", tr("応答終了", "Response finished")];
  else if (rs.some((r) => LIVE_STATES.includes(r.processState))) [tone, label] = ["muted", tr("稼働中", "Running")];
  else if (rs.length) [tone, label] = ["muted", tr("終了", "Exited")];
  else if (shellPanes.length) label = shellPanes.some((p) => !p.shell!.tool) ? tr("シェル", "Shell") : tr("エディタ", "Editor");
  else if (view) label = L.VIEW_LABEL[view.type];
  const unseen =
    !active &&
    rs.some((r) => {
      const at = String(r.activityUpdatedAt ?? "");
      return LIVE_STATES.includes(r.processState) && NEWS.includes(r.activityState) && seen[r.runId] !== undefined && at > seen[r.runId];
    });
  const firstShell = shellPanes[0]?.shell ?? null;
  const showView = !!view && (!!focused?.view || (!main && !firstShell));
  const title = showView ? view.type === "file" ? view.label : view.type === "page" ? L.pageTitle(view) : `${view.type === "task" ? tr("タスク", "Task") : tr("変更", "Changes")} · ${view.label}` : main ? sessionLabel(main) : firstShell ? (firstShell.tool === "editor" ? tr("エディタ", "Editor") : tr("シェル", "Shell")) : tr("新しいタブ", "New tab");
  const sub = showView ? (view.type === "file" ? view.path : view.type === "page" ? (view.projectName || L.PAGE_LABEL[view.screen]) : view.projectName) : main ? `${main.projectName}${main.branch ? ` · ${main.branch}` : ""}` : firstShell ? firstShell.label : "";
  const tipLines = [
    ...rs.map((r) => tr(`${r.sessionTitle ? `${r.sessionTitle}: ` : ""}${r.projectName} / ${r.branch ?? "branch不明"} / ${r.taskTitle}（${ADAPTER[r.adapter]}・${effectiveActivity(r.processState, r.activityState).label}）`, `${r.sessionTitle ? `${r.sessionTitle}: ` : ""}${r.projectName} / ${r.branch ?? "unknown branch"} / ${r.taskTitle} (${ADAPTER[r.adapter]} · ${effectiveActivity(r.processState, r.activityState).label})`)),
    ...shellPanes.map((p) => `${p.shell!.tool === "editor" ? tr("エディタ", "Editor") : tr("シェル", "Shell")}: ${p.shell!.label}`),
    ...ps.filter((p) => p.view).map((p) => `${L.VIEW_LABEL[p.view!.type]}: ${p.view!.type === "file" ? p.view!.path : p.view!.type === "page" ? L.pageTitle(p.view!) : `${p.view!.projectName} / ${p.view!.label}`}`),
  ];
  const tip = tipLines.length ? tipLines.join("\n") : tr("空のタブ", "Empty tab");
  const color = projectColor(showView ? view.projectId : main?.projectId ?? (firstShell ? data.shells.get(firstShell.id)?.projectId : null));
  // お気に入りのタスク（DEC-20261205-favorite-tasks）のセッションは、タブの名前の前に★を出す
  const fav = !showView && !!main?.taskFavoriteAt;
  return { main, count: ps.length, waitingHidden, tone, label, unseen, title, sub, tip, color, fav };
}

function TabBar({ ws, data, sideOpen, sideSuspended, onToggleSide }: { ws: L.Workspace; data: Data; sideOpen: boolean; sideSuspended: boolean; onToggleSide: () => void }) {
  const seen = useWorkspace((s) => s.seen);
  const [dragId, setDragId] = useState<string | null>(null);
  // ドラッグ中の落とす先（DEC-20261204-drag-pages-to-tabs）。すき間は縦線、タブに足すときはタブを強調する
  const [drop, setDrop] = useState<TabDrop | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const winDrag = useDragRegion();
  const shownTabs = new Set(L.visibleTabs(ws).map((t) => t.id));
  useEffect(() => {
    // ほかの所に落とした・やめたときに印を消す（左メニューからのドラッグの終わりもここへ届く）
    const clear = () => setDrop(null);
    window.addEventListener("dragend", clear);
    window.addEventListener("drop", clear);
    return () => {
      window.removeEventListener("dragend", clear);
      window.removeEventListener("drop", clear);
    };
  }, []);
  const targetOf = (e: React.DragEvent): { d: WsDrag; t: TabDrop | null } | null => {
    const d = currentWsDrag(e.dataTransfer);
    if (!d || !list.current) return null;
    const boxes = [...list.current.querySelectorAll<HTMLElement>("[data-tab-id]")].map((el) => {
      const r = el.getBoundingClientRect();
      return { id: el.dataset.tabId!, left: r.left, right: r.right };
    });
    const t = tabDropTarget(e.clientX, boxes, d.kind !== "tab");
    return { d, t: isNoopDrop(d, t, ws.tabs.map((x) => x.id)) ? null : t };
  };
  return (
    <div
      className="wtabs"
      {...winDrag}
      onDragOver={(e) => {
        const r = targetOf(e);
        if (!r) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = r.d.kind === "tab" ? "move" : "copy";
        setDrop((prev) => (sameDrop(prev, r.t) ? prev : r.t));
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDrop(null);
      }}
      onDrop={(e) => {
        const r = targetOf(e);
        setDrop(null);
        if (!r) return;
        e.preventDefault();
        endWsDrag();
        const { d, t } = r;
        if (!t) return;
        if (d.kind === "tab") {
          if ("gap" in t) wsApply((w) => L.moveTabToGap(w, d.tabId, t.gap));
        } else wsApply((w) => ("onto" in t ? L.addViewToTab(w, d.view, t.onto) : L.openViewAtGap(w, d.view, t.gap)));
      }}
    >
      <div ref={list} className="wtabs-list" role="tablist" aria-label={tr("ワークスペースのタブ", "Workspace tabs")}>
        {ws.tabs.map((t, i) => {
          const s = tabSummary(t, data, seen, t.id === ws.active, shownTabs.has(t.id));
          const mark = !drop ? "" : "onto" in drop ? (drop.onto === t.id ? "drop-onto" : "") : drop.gap === i ? "drop-before" : drop.gap === ws.tabs.length && i === ws.tabs.length - 1 ? "drop-after" : "";
          return (
            <div
              key={t.id}
              data-tab-id={t.id}
              role="tab"
              aria-selected={t.id === ws.active}
              tabIndex={0}
              className={`wtab ${t.id === ws.active ? "on" : ""} ${dragId === t.id ? "dragging" : ""} ${mark}`}
              title={`${s.title}\n${s.sub}\n${s.tip}${s.main ? tr("\nダブルクリックで名前を変更", "\nDouble-click to rename") : ""}${i < 8 || i === ws.tabs.length - 1 ? `\n(⌘${i < 8 ? i + 1 : 9})` : ""}`}
              draggable
              onDragStart={(e) => {
                setDragId(t.id);
                startWsDrag(e.dataTransfer, { kind: "tab", tabId: t.id });
              }}
              onDragEnd={() => {
                setDragId(null);
                endWsDrag();
              }}
              onClick={() => wsApply((w) => L.activateTab(w, t.id))}
              onDoubleClick={() => s.main && openRenameSession(s.main)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") wsApply((w) => L.activateTab(w, t.id));
              }}
              onAuxClick={(e) => {
                if (e.button === 1) void requestClosePanes(t.id, L.panesOf(t.root).map((p) => p.id), true);
              }}
            >
              <span className="wtab-stripe" style={{ background: s.color }} aria-hidden="true" />
              <StatusDot tone={s.tone} />
              <span className="wtab-text">
                <span className="wtab-title-row">
                  <span className="wtab-title ellipsis">
                    {s.fav && <span className="fav-mark" role="img" aria-label={tr("お気に入り", "Favorite")} />}
                    {s.title}
                  </span>
                  {s.count > 1 && <span className="wtab-count">{tr(<>＋{s.count - 1}</>, <>+{s.count - 1}</>)}</span>}
                </span>
              </span>
              <span className="sr-only">{s.label}</span>
              {s.waitingHidden > 0 && (
                <span className="wtab-badge" title={s.label}>
                  {s.waitingHidden}
                </span>
              )}
              {s.unseen && <span className="wtab-new" title={tr("未確認の更新（応答終了・承認待ちなど）があります", "There are unseen updates (response finished, waiting for approval, etc.)")} aria-label={tr("未確認の更新あり", "Unseen updates")} />}
              <button
                className="wtab-close"
                title={tr("タブを閉じる（セッションは停止しません）", "Close tab (sessions keep running)")}
                aria-label={tr("タブを閉じる", "Close tab")}
                onClick={(e) => {
                  e.stopPropagation();
                  void requestClosePanes(t.id, L.panesOf(t.root).map((p) => p.id), true);
                }}
              >
                <Icon name="close" size={12} />
              </button>
            </div>
          );
        })}
        <button className="iconbtn wtabs-add" title={tr("新しいタブ (⌘T)", "New tab (⌘T)")} aria-label={tr("新しいタブ", "New tab")} onClick={() => runWsCommand("new-tab")}>
          <Icon name="plus" size={14} />
        </button>
      </div>
      <div className="wtabs-tools">
        <ArrangeControl />
        <button
          className="iconbtn sidebar-toggle"
          onClick={onToggleSide}
          title={sideOpen ? tr("右パネルを隠す", "Hide right panel") : sideSuspended ? tr("右パネルを表示（幅が足りないので、アシスタントを隠します）", "Show right panel (hides the assistant, as there isn't room for both)") : tr("右パネルを表示", "Show right panel")}
          aria-label={sideOpen ? tr("右パネルを隠す", "Hide right panel") : tr("右パネルを表示", "Show right panel")}
          aria-pressed={sideOpen}
        >
          <NavIcon name="panel-right" filledSide={sideOpen} />
        </button>
      </div>
    </div>
  );
}

// ---- 表示：タブ／一覧（自動・横・縦） ----

const ARRANGE_LABEL: Record<L.Arrange, { label: string; tip: string }> = labels(() => ({
  tab: { label: tr("タブ表示", "Tabs"), tip: tr("タブ表示：選んだタブだけを表示（タブの中は ⌘D・⇧⌘D で分割）", "Tabs: show only the selected tab (split inside a tab with ⌘D / ⇧⌘D)") },
  auto: { label: tr("一覧（自動）", "Overview (auto)"), tip: tr("一覧（自動）：開いているタブを、画面の縦横比に合わせて横・縦・格子に並べて同時に表示", "Overview (auto): show open tabs side by side, stacked or in a grid to fit the screen") },
  row: { label: tr("一覧（横）", "Overview (row)"), tip: tr("一覧（横）：開いているタブを横一列に並べて同時に表示", "Overview (row): show open tabs side by side") },
  col: { label: tr("一覧（縦）", "Overview (column)"), tip: tr("一覧（縦）：開いているタブを縦一列に並べて同時に表示", "Overview (column): show open tabs stacked") },
}));

function ArrangeControl() {
  const ws = useWorkspace((s) => s.ws);
  const setArrange = useWorkspace((s) => s.setArrange);
  const cur = L.arrangeOf(ws);
  return (
    <div className="seg-icons" role="group" aria-label={tr("ワークスペースの表示", "Workspace layout")} title={tr(`表示：${ARRANGE_LABEL[cur].label}（一覧は最大${L.MAX_OVERVIEW_TABS}タブ。タブはそのままなので、タブ表示に戻せば元どおり）`, `Layout: ${ARRANGE_LABEL[cur].label} (overview shows up to ${L.MAX_OVERVIEW_TABS} tabs. Your tabs are kept, so switching back to Tabs restores them)`)}>
      {L.ARRANGES.map((a) => (
        <button key={a} className={`iconbtn ${cur === a ? "on" : ""}`} aria-pressed={cur === a} title={ARRANGE_LABEL[a].tip} aria-label={ARRANGE_LABEL[a].label} onClick={() => setArrange(a)}>
          <NavIcon name={`layout-${a}`} size={14} />
        </button>
      ))}
    </div>
  );
}

/**
 * 一覧表示：タブを格子に並べる。セルはタブのIDで固定した平らな並び（CSS grid）にして、
 * 並べ方が変わってもペイン（xterm）を作り直さない。最終行が埋まらないときは最後のセルを横に広げる。
 * 列・行の境目はドラッグで動かせる（DEC-20261218-resize-overview-tabs。ダブルクリックで均等）。
 */
function Overview({ tabs, active, arrange, aspect, data }: { tabs: L.Tab[]; active: string | null; arrange: L.Arrange; aspect: number; data: Data }) {
  const ws = useWorkspace((s) => s.ws);
  const ref = useRef<HTMLDivElement>(null);
  const rows = L.overviewRows(tabs, arrange, aspect);
  const cols = Math.max(1, ...rows.map((r) => r.length));
  const lastRow = rows[rows.length - 1] ?? [];
  const spare = cols - lastRow.length;
  const sizes = L.overviewSizes(ws, cols, rows.length);
  const fr = (xs: number[]) => xs.map((x) => `minmax(0, ${x}fr)`).join(" ");
  const sum = (xs: number[], n: number) => xs.slice(0, n).reduce((a, b) => a + b, 0);
  return (
    <div className="wov" ref={ref} style={{ gridTemplateColumns: fr(sizes.cols), gridTemplateRows: fr(sizes.rows) }}>
      {tabs.map((t) => {
        const isLast = t.id === lastRow[lastRow.length - 1]?.id;
        return (
          <div key={t.id} className={`wov-cell ${t.id === active ? "on" : ""}`} style={isLast && spare > 0 ? { gridColumn: `span ${spare + 1}` } : undefined}>
            <TabView tab={t} data={data} multi active={t.id === active} />
          </div>
        );
      })}
      {/* 列の境目：最終行が短いときは、その行（横に広げたセル）にかからない高さにする */}
      {sizes.cols.slice(0, -1).map((_, i) => {
        const fullRows = rows.filter((r) => r.length > i + 1).length;
        return <OverviewDivider key={`c${i}`} box={ref} axis="cols" index={i} sizes={sizes.cols} other={rows.length} style={{ left: `${sum(sizes.cols, i + 1) * 100}%`, top: 0, height: `${sum(sizes.rows, fullRows) * 100}%` }} />;
      })}
      {sizes.rows.slice(0, -1).map((_, i) => (
        <OverviewDivider key={`r${i}`} box={ref} axis="rows" index={i} sizes={sizes.rows} other={cols} style={{ top: `${sum(sizes.rows, i + 1) * 100}%`, left: 0, width: "100%" }} />
      ))}
    </div>
  );
}

/** 一覧表示の列・行の境目（DEC-20261218-resize-overview-tabs）。タブの中の分割の境目（Divider）と同じ操作：ドラッグ・ダブルクリックで均等・矢印キー */
function OverviewDivider({ box, axis, index, sizes, other, style }: { box: React.RefObject<HTMLDivElement | null>; axis: "cols" | "rows"; index: number; sizes: number[]; other: number; style: React.CSSProperties }) {
  const ref = useRef<HTMLDivElement>(null);
  const vertical = axis === "cols";
  const apply = (next: number[]) => wsApply((w) => L.setOverviewSizes(w, axis, next, other));
  const onPointerDown = (e: React.PointerEvent) => {
    const el = ref.current;
    const rect = box.current?.getBoundingClientRect();
    if (!el || !rect || e.button !== 0) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    const start = vertical ? e.clientX : e.clientY;
    const total = vertical ? rect.width : rect.height;
    const startSizes = [...sizes];
    document.body.classList.add(vertical ? "resizing-col" : "resizing-row");
    const move = (ev: PointerEvent) => apply(L.resizeSizes(startSizes, index, ((vertical ? ev.clientX : ev.clientY) - start) / Math.max(1, total)));
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      document.body.classList.remove("resizing-col", "resizing-row");
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  };
  return (
    <div
      ref={ref}
      className={`wov-divider wov-divider-${axis}`}
      style={style}
      role="separator"
      aria-orientation={vertical ? "vertical" : "horizontal"}
      tabIndex={0}
      title={tr("ドラッグでタブの大きさを変更（ダブルクリックで均等）", "Drag to resize the tabs (double-click to even out)")}
      onPointerDown={onPointerDown}
      onDoubleClick={() => apply(sizes.map(() => 1))}
      onKeyDown={(e) => {
        if (e.metaKey || e.ctrlKey || e.altKey) return;
        const keys: Record<string, number> = vertical ? { ArrowLeft: -1, ArrowRight: 1 } : { ArrowUp: -1, ArrowDown: 1 };
        const step = keys[e.key];
        if (e.key !== "Home" && !step) return;
        e.preventDefault();
        e.stopPropagation();
        apply(e.key === "Home" ? sizes.map(() => 1) : L.resizeSizes(sizes, index, step * 0.05));
      }}
    />
  );
}

function TabView({ tab, data, multi, active }: { tab: L.Tab; data: Data; multi: boolean; active: boolean }) {
  const node = tab.zoom ? (L.panesOf(tab.root).find((p) => p.id === tab.zoom) ?? tab.root) : tab.root;
  return <LayoutView node={node} tab={tab} data={data} multi={multi} active={active} />;
}

// ---- 分割レイアウト ----

function LayoutView({ node, tab, data, multi, active }: { node: L.LayoutNode; tab: L.Tab; data: Data; multi: boolean; active: boolean }) {
  if (node.kind === "pane") return <PaneSlot pane={node} tab={tab} data={data} multi={multi} active={active} />;
  return (
    <div className={`wsplit wsplit-${node.dir}`}>
      {node.children.map((c, i) => (
        <Fragment key={c.id}>
          {i > 0 && <Divider tabId={tab.id} split={node} index={i - 1} />}
          <div className="wsplit-cell" style={{ flexGrow: node.sizes[i], flexBasis: 0 }}>
            <LayoutView node={c} tab={tab} data={data} multi={multi} active={active} />
          </div>
        </Fragment>
      ))}
    </div>
  );
}

/** 境界のドラッグで大きさを変える。ダブルクリックで均等に戻す。 */
function Divider({ tabId, split, index }: { tabId: string; split: L.SplitNode; index: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const row = split.dir === "row";
  const onPointerDown = (e: React.PointerEvent) => {
    const el = ref.current;
    const box = el?.parentElement?.getBoundingClientRect();
    if (!el || !box) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    const start = row ? e.clientX : e.clientY;
    const total = row ? box.width : box.height;
    const startSizes = [...split.sizes];
    document.body.classList.add(row ? "resizing-col" : "resizing-row");
    const move = (ev: PointerEvent) => {
      const delta = ((row ? ev.clientX : ev.clientY) - start) / Math.max(1, total);
      wsApply((w) => L.setSplitSizes(w, tabId, split.id, L.resizeSizes(startSizes, index, delta)));
    };
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      document.body.classList.remove("resizing-col", "resizing-row");
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  };
  return (
    <div
      ref={ref}
      className={`wdivider wdivider-${split.dir}`}
      role="separator"
      aria-orientation={row ? "vertical" : "horizontal"}
      tabIndex={0}
      title={tr("ドラッグで大きさを変更（ダブルクリックで均等）", "Drag to resize (double-click to even out)")}
      onPointerDown={onPointerDown}
      onDoubleClick={() => wsApply((w) => L.setSplitSizes(w, tabId, split.id, split.sizes.map(() => 1)))}
      // キーでも動かせる（DEC-20261206-keyboard-only-operation。ヒントでフォーカスして矢印、Home で均等）
      onKeyDown={(e) => {
        if (e.metaKey || e.ctrlKey || e.altKey) return;
        const keys: Record<string, number> = row ? { ArrowLeft: -1, ArrowRight: 1 } : { ArrowUp: -1, ArrowDown: 1 };
        const step = keys[e.key];
        if (e.key !== "Home" && !step) return;
        e.preventDefault();
        e.stopPropagation();
        const total = split.sizes.reduce((a, b) => a + b, 0) || 1;
        const sizes = e.key === "Home" ? split.sizes.map(() => 1) : L.resizeSizes(split.sizes.map((x) => x / total), index, step * 0.05);
        wsApply((w) => L.setSplitSizes(w, tabId, split.id, sizes));
      }}
    />
  );
}

function PaneSlot({ pane, tab, data, multi, active }: { pane: L.PaneNode; tab: L.Tab; data: Data; multi: boolean; active: boolean }) {
  // 一覧表示では、アクティブなタブのフォーカス中のペインだけがフォーカス
  const focused = active && tab.focus === pane.id;
  const pointerFocus = useRef(false);
  const paneRef = useRef<HTMLElement>(null);
  const [compact, setCompact] = useState(false);
  // 表示モードではなく、実際のペイン幅で情報を省略する（CSSの640pxのコンテナクエリと揃える）。
  useLayoutEffect(() => {
    const el = paneRef.current;
    if (!el) return;
    const update = (width: number) => setCompact(width <= 640);
    update(el.getBoundingClientRect().width);
    const ro = new ResizeObserver(([entry]) => update(entry.contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const ctx: PaneCtx = { tabId: tab.id, paneId: pane.id, focused, multi, compact, zoomed: tab.zoom === pane.id };
  const r = pane.runId ? data.byId.get(pane.runId) : null;
  const attention = pane.runId ? data.attention.filter((a) => a.runId === pane.runId) : [];
  const sh = pane.shell ?? null;
  return (
    <section
      ref={paneRef}
      data-pane-id={pane.id}
      className={`wpane ${focused && multi ? "focused" : ""}`}
      aria-label={r ? `${r.projectName} ${sessionName(r)}` : sh ? `${sh.tool === "editor" ? tr("エディタ", "Editor") : tr("シェル", "Shell")} ${sh.label}` : pane.view ? `${L.VIEW_LABEL[pane.view.type]} ${pane.view.label}` : tr("空のペイン", "Empty pane")}
      // クリック完了前に右パネルを開閉すると、ボタンが移動して操作が空振りする。
      // ポインター操作はclickまで待ち、Tabキー等によるフォーカスは即座に反映する。
      onPointerDownCapture={() => { pointerFocus.current = true; }}
      onPointerUpCapture={() => { pointerFocus.current = false; }}
      onPointerCancel={() => { pointerFocus.current = false; }}
      onPointerLeave={() => { pointerFocus.current = false; }}
      onClickCapture={() => {
        if (!focused) wsApply((w) => L.focusPane(w, tab.id, pane.id));
      }}
      onFocusCapture={() => {
        if (!pointerFocus.current && !focused) wsApply((w) => L.focusPane(w, tab.id, pane.id));
      }}
    >
      {pane.view ? (
        <ViewPane key={L.viewKey(pane.view)} view={pane.view} ctx={ctx} />
      ) : sh ? (
        <ShellPane shell={sh} info={data.shells.get(sh.id)} loaded={data.shellsLoaded} ctx={ctx} />
      ) : pane.runId === null ? (
        <PanePicker ctx={ctx} tabRuns={L.panesOf(tab.root).map((p) => (p.runId ? data.byId.get(p.runId) : null)).filter(Boolean)} />
      ) : r ? (
        <RunPane run={r} attention={attention} ctx={ctx} />
      ) : data.loaded ? (
        <div className="content">
          <Empty title={tr("セッションなし", "No sessions")} />
        </div>
      ) : (
        <div className="content">
          <Loading />
        </div>
      )}
    </section>
  );
}

// ---- 空のペイン：開くセッションを選ぶ ----

function PanePicker({ ctx, tabRuns }: { ctx: PaneCtx; tabRuns: any[] }) {
  const editorName = useEditorLabel();
  const ws = useWorkspace((s) => s.ws);
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  const tasks = useQuery(["tasks", "projects"], () => call<any[]>("task_list", { filter: {} }), []);
  // シェルを開く候補：このタブのセッションの作業フォルダ（worktreeを含む）→ 登録済みのプロジェクト
  const shellTargets = useMemo(() => {
    const out: { target: string; label: string; sub: string; projectId: string | null }[] = [];
    const cwds = new Set<string>();
    for (const r of tabRuns) {
      if (cwds.has(r.cwd)) continue;
      cwds.add(r.cwd);
      out.push({ target: `run:${r.runId}`, label: `${r.projectName}${r.branch ? ` · ${r.branch}` : ""}`, sub: tr(`「${sessionName(r)}」の作業フォルダ`, `Working folder of “${sessionName(r)}”`), projectId: r.projectId });
    }
    for (const p of projects.data ?? []) {
      if (p.archivedAt) continue;
      out.push({ target: `project:${p.id}`, label: p.displayName, sub: tr("プロジェクトのフォルダ", "Project folder"), projectId: p.id });
    }
    return out.slice(0, 10);
  }, [tabRuns, projects.data]);
  const q = useQuery(["runs", "sessions", "attention"], () => call<any[]>("session_list", { filter: { limit: 60, hideArchived: true } }), []);
  const [text, setText] = useState("");
  const matches = (label: string) => label.toLowerCase().includes(text.trim().toLowerCase());
  const taskItems = (tasks.data ?? []).filter((t) => matches(`${t.title} ${t.projectName}`)).slice(0, 12);
  const reviewItems: L.ViewRef[] = [
    ...tabRuns.map((r): L.ViewRef => ({ type: "changes", target: `run:${r.runId}`, label: r.taskTitle, projectId: r.projectId, projectName: r.projectName })),
    ...(projects.data ?? []).filter((p) => (p.repos ?? []).length > 0 && !p.archivedAt).map((p): L.ViewRef => ({ type: "changes", target: `project:${p.id}`, label: p.displayName, projectId: p.id, projectName: p.displayName })),
  ].filter((v) => matches(`${v.label} ${v.projectName}`)).slice(0, 12);
  // ページ（DEC-20261203-pages-in-tabs）：画面の一覧と、各プロジェクトの画面
  const pageItems: L.ViewRef[] = (projects.data ?? [])
    .filter((p) => !p.archivedAt)
    .map((p) => L.pageView("project", p.id, p.displayName, p.id, p.displayName))
    .filter((v) => v.type === "page" && matches(`${L.pageTitle(v)} ${v.projectName} ${L.PAGE_LABEL[v.screen]}`))
    .slice(0, 12);
  const [idx, setIdx] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (ctx.focused) input.current?.focus();
  }, [ctx.focused]);
  const shown = new Set(L.allRunIds(ws));
  const items = useMemo(() => {
    const ql = text.trim().toLowerCase();
    const all = (q.data ?? []).filter((s) => LIVE_STATES.includes(s.processState) || !shown.has(s.runId));
    // 稼働中→最近終了（各タスクの最新runのみ）
    const seenTask = new Set<string>();
    const list = all.filter((s) => {
      if (LIVE_STATES.includes(s.processState)) return true;
      if (seenTask.has(s.taskId)) return false;
      seenTask.add(s.taskId);
      return true;
    });
    return (ql ? list.filter((s) => `${s.sessionTitle ?? ""} ${s.agentName ?? ""} ${s.taskTitle} ${s.projectName} ${s.branch ?? ""} ${ADAPTER[s.adapter]}`.toLowerCase().includes(ql)) : list).slice(0, 30);
  }, [q.data, text, shown.size]); // eslint-disable-line react-hooks/exhaustive-deps
  const pick = (runId: string) => wsApply((w) => L.setPaneRun(w, ctx.tabId, ctx.paneId, runId));
  const live = items.filter((s) => LIVE_STATES.includes(s.processState));
  const ended = items.filter((s) => !LIVE_STATES.includes(s.processState));
  const row = (s: any) => {
    const i = items.indexOf(s);
    const a = effectiveActivity(s.processState, s.activityState);
    const tone = s.openApprovals > 0 ? "amber" : a.tone;
    return (
      <button key={s.runId} className={`picker-item ${i === idx ? "on" : ""}`} onMouseEnter={() => setIdx(i)} onClick={() => pick(s.runId)}>
        <span className="proj-chip" style={{ background: projectColor(s.projectId) }} aria-hidden="true" />
        <span className="picker-main">
          <span className="ellipsis">
            <b>{sessionLabel(s)}</b>
          </span>
          <span className="dim small ellipsis">
            {s.sessionTitle ? `${s.taskTitle} · ` : ""}
            {s.projectName}
            {s.branch ? ` · ${s.branch}` : ""} · {ADAPTER[s.adapter]}
          </span>
        </span>
        {shown.has(s.runId) && <Pill tone="muted">{tr("表示中", "Shown")}</Pill>}
        <span className="picker-state small">
          <StatusDot tone={tone} /> {s.openApprovals > 0 ? tr("承認待ち", "Needs approval") : a.label}
        </span>
        <span className="dim small">{fmtRelative(s.activityUpdatedAt ?? s.startedAt)}</span>
      </button>
    );
  };
  return (
    <div className="run-pane picker">
      <div className="pane-head">
        <div className="pane-head-row">
          <b>{tr("開く", "Open")}</b>
          <div className="spacer" />
          <PaneTools ctx={ctx} />
        </div>
      </div>
      <div className="picker-body">
        <input
          ref={input}
          className="picker-search"
          value={text}
          placeholder={tr("検索", "Search")}
          onChange={(e) => {
            setText(e.target.value);
            setIdx(0);
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setIdx((i) => Math.min(items.length - 1, i + 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setIdx((i) => Math.max(0, i - 1));
            } else if (e.key === "Enter" && items[idx]) {
              pick(items[idx].runId);
            } else if (e.key === "Escape") {
              wsApply((w) => L.closePane(w, ctx.tabId, ctx.paneId));
            }
          }}
        />
        <PageChips onPick={(v) => wsApply((w) => L.setPaneView(w, ctx.tabId, ctx.paneId, v))} />
        {q.error && <ErrorBox error={q.error} onRetry={q.reload} />}
        {!q.data && !q.error && <Loading />}
        {q.data && items.length === 0 && (
          <div className="dim small" style={{ padding: "8px 2px" }}>
            {tr("なし", "None")}
          </div>
        )}
        {live.length > 0 && <div className="picker-group">{tr("稼働中", "Running")}</div>}
        {live.map(row)}
        {ended.length > 0 && <div className="picker-group" title={tr("タスクごとに最新のセッション", "Latest session of each task")}>{tr("最近", "Recent")}</div>}
        {ended.map(row)}
        {taskItems.length > 0 && <div className="picker-group">{tr("タスク", "Task")}</div>}
        {tasks.error && <ErrorBox error={tasks.error} onRetry={tasks.reload} />}
        {taskItems.map((t) => <button key={t.id} className="picker-item" onClick={() => wsApply((w) => L.setPaneView(w, ctx.tabId, ctx.paneId, { type: "task", taskId: t.id, label: t.title, projectId: t.projectId, projectName: t.projectName }))}>
          <Icon name="file" size={14} /><span className="picker-main"><b className="ellipsis">{t.title}</b><span className="dim small">{t.projectName}</span></span>
        </button>)}
        {reviewItems.length > 0 && <div className="picker-group">{tr("変更", "Changes")}</div>}
        {reviewItems.map((v) => <button key={L.viewKey(v)} className="picker-item" onClick={() => wsApply((w) => L.setPaneView(w, ctx.tabId, ctx.paneId, v))}>
          <Icon name="branch" size={14} /><span className="picker-main"><b className="ellipsis">{v.label}</b><span className="dim small">{v.projectName}</span></span>
        </button>)}
        {pageItems.length > 0 && <div className="picker-group">{tr("プロジェクトのページ", "Project pages")}</div>}
        {pageItems.map((v) => v.type === "page" && (
          <button key={L.viewKey(v)} className="picker-item" onClick={() => wsApply((w) => L.setPaneView(w, ctx.tabId, ctx.paneId, v))}>
            {v.projectId ? <span className="proj-chip" style={{ background: projectColor(v.projectId) }} aria-hidden="true" /> : <Icon name={L.VIEW_ICON.page} size={14} />}
            <span className="picker-main"><b className="ellipsis">{L.pageTitle(v)}</b>{v.projectId && <span className="dim small">{L.PAGE_LABEL.project}</span>}</span>
          </button>
        ))}
        {shellTargets.length > 0 && <div className="picker-group">{tr("シェル・エディタ", "Shells & editors")}</div>}
        <div className="shell-targets">
          {shellTargets.map((t) => (
            <span key={t.target} className="shell-target-pair">
              <button className="shell-target" title={tr(`${t.sub}でシェルを開く`, `Open a shell in: ${t.sub}`)} onClick={() => openShellFor(t.target, "auto", { tabId: ctx.tabId, paneId: ctx.paneId })}>
                <span className="proj-chip" style={{ background: projectColor(t.projectId) }} aria-hidden="true" />
                <Icon name="terminal" size={13} />
                <span className="ellipsis">{t.label}</span>
              </button>
              <button className="shell-target" title={tr(`${t.sub}を${editorName}で開く`, `Open in ${editorName}: ${t.sub}`)} aria-label={tr(`${t.label} を${editorName}で開く`, `Open ${t.label} in ${editorName}`)} onClick={() => openEditorFor(t.target, "auto", { tabId: ctx.tabId, paneId: ctx.paneId })}>
                <Icon name="code" size={13} />
              </button>
            </span>
          ))}
        </div>
        <div className="picker-foot">
          <Button icon="plus" title={tr("起動したセッションはこの空きペインに開きます", "The session you start opens in this empty pane")} onClick={openNewWorkForSelected}>
            {tr("新しい作業", "New work")}
          </Button>
        </div>
      </div>
    </div>
  );
}

/** ページ（DEC-20261203-pages-in-tabs）を開くボタンの並び。空のペイン・タブがないときの画面に出す */
const CHIP_SCREENS: { screen: L.PageScreen; icon: string }[] = [
  { screen: "dashboard", icon: "dashboard" },
  { screen: "projects", icon: "folder" },
  { screen: "usage", icon: "chart" },
  { screen: "knowledge", icon: "book" },
  { screen: "profiles", icon: "brain" },
  { screen: "automations", icon: "automation" },
  { screen: "settings", icon: "settings" },
];
function PageChips({ onPick }: { onPick: (v: L.ViewRef) => void }) {
  return (
    <div className="shell-targets page-chips" role="group" aria-label={tr("ページを開く", "Open a page")}>
      {CHIP_SCREENS.map((c) => (
        <button key={c.screen} className="shell-target" title={tr(`${L.PAGE_LABEL[c.screen]}をこのペインで開く`, `Open ${L.PAGE_LABEL[c.screen]} here`)} onClick={() => onPick(L.pageView(c.screen))}>
          <NavIcon name={c.icon} size={13} />
          <span className="ellipsis">{L.PAGE_LABEL[c.screen]}</span>
        </button>
      ))}
    </div>
  );
}

// ---- タブがないとき ----

/** 上に動いているもの（DEC-20261210-dashboard-visual-hierarchy）、中央にペンギンの遊び場（DEC-20261224-penguin-playground）、下に仕事の入口 */
function EmptyWorkspace() {
  const navigate = useUi((s) => s.navigate);
  const q = useQuery(["runs", "sessions"], () => call<any[]>("session_list", { filter: { liveOnly: true } }), []);
  const now = useNowAll();
  // 対応待ちを先頭に（並びはそれ以外保つ）
  const live = [...(q.data ?? [])].sort((a, b) => (b.openApprovals > 0 ? 1 : 0) - (a.openApprovals > 0 ? 1 : 0));
  return (
    <div className="ws-empty">
      <h1 className="sr-only">{tr("ワークスペース", "Workspace")}</h1>
      {live.length > 0 && (
        <div className="ws-empty-live">
          <h3 className="ws-empty-head">
            {tr("稼働中", "Running")} <span className="dim">{live.length}</span>
          </h3>
          <div className="run-grid">
            {live.map((s) => (
              <RunCard key={s.runId} s={s} step={now[s.runId]?.step ?? null} onOpen={() => navigate({ screen: "session", id: s.runId })} />
            ))}
          </div>
        </div>
      )}
      <Playground />
      <div className="ws-empty-foot">
        <div className="ws-empty-start">
          <Button variant="primary" onClick={openNewWorkForSelected}>
            {tr("新しい作業", "New work")}
          </Button>
          <Button icon="plus" onClick={() => runWsCommand("new-tab")}>
            {tr("新しいタブ", "New tab")}
          </Button>
          <PageChips onPick={(v) => wsApply((w) => L.openView(w, v, "tab"))} />
        </div>
        <div className="ws-keys dim small">
          {[
            ["⌘N", tr("新しい作業", "New work")],
            ["⌘T", tr("新しいタブ", "New tab")],
            ["⌘P", tr("クイックオープン", "Quick open")],
            ["?", tr("キー一覧", "Keyboard shortcuts")],
          ].map(([k, v]) => (
            <span key={k}>
              <kbd>{k}</kbd> {v}
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}

/** 稼働中のセッション1件のカード。状態・いまの動き・場所を1枚に。承認待ちは色の地で目立たせる（DEC-20261210-dashboard-visual-hierarchy） */
function RunCard({ s, step, onOpen }: { s: any; step: any; onOpen: () => void }) {
  const a = effectiveActivity(s.processState, s.activityState);
  const waiting = s.openApprovals > 0;
  const tone = waiting ? "amber" : a.tone;
  return (
    <button className={`run-card ${waiting ? "run-card-attn" : ""}`} onClick={onOpen} title={tr("クリックで開く", "Click to open")}>
      <span className="run-card-state small">
        <StatusDot tone={tone} live={!!step && !waiting} />
        <span className="ellipsis">{waiting ? tr("承認待ち", "Needs approval") : a.label}</span>
        <span className="spacer" />
        <span className="dim">{ADAPTER[s.adapter]}</span>
      </span>
      <b className="run-card-title ellipsis">{sessionLabel(s)}</b>
      <span className="run-card-now small">{step && !waiting ? <NowLine step={step} /> : <span className="dim">{s.sessionTitle ? s.taskTitle : "\u00a0"}</span>}</span>
      <span className="run-card-meta dim small">
        <span className="proj-chip" style={{ background: projectColor(s.projectId) }} aria-hidden="true" />
        <span className="ellipsis">
          {s.projectName}
          {s.branch ? ` · ${s.branch}` : ""}
        </span>
        {waiting && <span className="run-card-cta">{tr("開いて答える ›", "Open and answer ›")}</span>}
      </span>
    </button>
  );
}

// ---- 右パネルの幅 ----

const SIDE_KEY = "yoke.ui.workspaceSideWidth";
const SIDE_DEFAULT = 360;
const SIDE_MIN = 260;
const SIDE_MAX = 900;
const clampSide = (n: number) => (Number.isFinite(n) ? Math.round(Math.min(SIDE_MAX, Math.max(SIDE_MIN, n))) : SIDE_DEFAULT);

function useSideWidth(): [number, (n: number) => void] {
  const [w, setW] = useState(() => {
    try {
      const v = localStorage.getItem(SIDE_KEY);
      return v === null ? SIDE_DEFAULT : clampSide(Number(v));
    } catch {
      return SIDE_DEFAULT;
    }
  });
  const set = (n: number) => {
    const v = clampSide(n);
    setW(v);
    try {
      localStorage.setItem(SIDE_KEY, String(v));
    } catch {
      /* 保存できなくても表示は変える */
    }
  };
  return [w, set];
}

/** 右パネルの左端：ドラッグで幅を変える（ダブルクリックで元の幅、←→キーでも変えられる）。 */
function SideResizer({ width, onChange }: { width: number; onChange: (n: number) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const onPointerDown = (e: React.PointerEvent) => {
    const el = ref.current;
    const aside = el?.parentElement;
    const grid = aside?.parentElement;
    if (!el || !aside || !grid || e.button !== 0) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    // 表示倍率（body の zoom）があっても合うよう、CSS上の幅と画面上の幅の比で換算する
    const rect = aside.getBoundingClientRect().width;
    const ratio = rect > 0 ? width / rect : 1;
    const startX = e.clientX;
    let last = width;
    document.body.classList.add("resizing-col");
    const move = (ev: PointerEvent) => {
      last = clampSide(width - (ev.clientX - startX) * ratio);
      grid.style.setProperty("--side-w", `${last}px`);
    };
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      document.body.classList.remove("resizing-col");
      onChange(last);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  };
  return (
    <div
      ref={ref}
      className="side-resizer"
      role="separator"
      aria-orientation="vertical"
      aria-label={tr("右パネルの幅", "Side panel width")}
      aria-valuenow={width}
      tabIndex={0}
      title={tr("ドラッグで幅を変更（ダブルクリックで元の幅）", "Drag to resize (double-click to reset)")}
      onPointerDown={onPointerDown}
      onDoubleClick={() => onChange(SIDE_DEFAULT)}
      onKeyDown={(e) => {
        const next = e.key === "ArrowLeft" ? width + 16 : e.key === "ArrowRight" ? width - 16 : e.key === "Home" ? SIDE_DEFAULT : null;
        if (next === null) return;
        e.preventDefault();
        e.stopPropagation();
        onChange(next);
      }}
    />
  );
}
