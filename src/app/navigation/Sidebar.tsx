import { useMemo, useRef, useState } from "react";
import { openNewWorkForSelected, useDragRegion, useUi, type Route } from "./store";
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { tr, plural } from "../../shared/i18n";
import { Branch, Button, Icon, NavIcon, Pill, StatusDot } from "../../shared/ui";
import { SIDEBAR_DEFAULT, SIDEBAR_MAX, SIDEBAR_MIN, SIDEBAR_STEP, draggedWidth } from "./sidebarWidth";
import { ADAPTER, effectiveActivity, projectColor, sessionLabel } from "../../shared/format";
import { Penguin } from "../Penguin";
import { navSections } from "./navSessions";
import { recordedTip, usePlace } from "../../features/workspace/place";
import { useWorkspace, openRunInWorkspace } from "../../features/workspace/store";
import * as WL from "../../features/workspace/layout";
import { openViewInWorkspace } from "../../features/workspace/actions";
import { endWsDrag, startWsDrag } from "../../features/workspace/dnd";
import { useNowAll, type NowEntry } from "../../features/sessions/activity/now";
import { runningCounts } from "../../features/sessions/activity/agentsView";
import { ctxLevel, ctxRatio, ctxText } from "../../features/context/gauge";
import { NowLine } from "../../features/sessions/activity/NowLine";
import { useDrafts } from "../../shared/drafts";
import { defaultProjectId } from "../../features/projects/newWorkDraft";
import { FavoriteToggle } from "../../features/tasks/FavoriteToggle";
import { inNav, nav, ALL, GO_KEY_OF } from "./screens";
import { shortText, type ActiveWork } from "../../features/executions/active";
import { openWork } from "../../features/executions/sheet";
import { useActiveWork } from "../../features/executions/useActive";

/**
 * サイドメニューを隠しているときの細い列（DEC-20261129-side-menu-collapsed-icons）。画面のアイコンと「新しい作業」だけを、開いているときと同じ位置に残す。
 * タイトルバーを隠しているときは、空いた所でウィンドウを動かせる。
 */
export function NavRail() {
  return (
    <nav className="nav-rail" aria-label={tr("サイドメニュー", "Side menu")} data-nav-scope="explorer" {...useDragRegion()}>
      <SidebarToggle rail />
      <BackForward rail />
      <NavScreens rail />
      <div className="spacer" />
      <button className="rail-new" onClick={openNewWorkForSelected} aria-label={tr("新しい作業", "New work")} data-tip={tr("新しい作業 (⌘N)", "New work (⌘N)")}>
        <Icon name="plus" />
      </button>
    </nav>
  );
}

/** 画面の名前（戻る・進むのツールチップ用） */
function screenName(r: Route): string {
  const n = nav().find((x) => x.screen === r.screen);
  if (n) return n.label;
  switch (r.screen) {
    case "project":
      return tr("プロジェクトの詳細", "Project details");
    case "task":
      return tr("タスク", "Task");
    case "skills":
      return tr("スキル", "Skills");
    case "tools":
      return tr("ツール", "Tools");
    case "playbooks":
      return tr("プレイブック", "Playbooks");
    default:
      return tr("ワークスペース", "Workspace");
  }
}

/** 前のページへ戻る・進む（⌘[・⌘]、マウスの戻る・進むボタンも同じ）。サイドメニューの上端に出す */
function BackForward({ rail }: { rail?: boolean }) {
  const history = useUi((s) => s.history);
  const future = useUi((s) => s.future);
  const back = useUi((s) => s.back);
  const forward = useUi((s) => s.forward);
  const prev = history[history.length - 1];
  const next = future[0];
  const backTip = prev ? tr(`戻る：${screenName(prev)} (⌘[)`, `Back: ${screenName(prev)} (⌘[)`) : tr("戻る (⌘[)", "Back (⌘[)");
  const fwdTip = next ? tr(`進む：${screenName(next)} (⌘])`, `Forward: ${screenName(next)} (⌘])`) : tr("進む (⌘])", "Forward (⌘])");
  const tip = (t: string) => (rail ? { "data-tip": t } : { title: t });
  return (
    <span className={`backfwd ${rail ? "backfwd-rail" : ""}`}>
      <button className="iconbtn" onClick={back} disabled={!prev} aria-label={tr("戻る", "Back")} {...tip(backTip)}>
        <Icon name="back" size={14} />
      </button>
      <button className="iconbtn" onClick={forward} disabled={!next} aria-label={tr("進む", "Forward")} {...tip(fwdTip)}>
        <Icon name="forward" size={14} />
      </button>
    </span>
  );
}

/** サイドメニューの表示切替。開いていても隠していても左上の同じ位置に出す */
function SidebarToggle({ rail }: { rail?: boolean }) {
  const { sidebarOpen, toggleSidebar } = useUi();
  const label = sidebarOpen ? tr("サイドメニューを隠す", "Hide side menu") : tr("サイドメニューを表示", "Show side menu");
  const tip = `${label} (⌘B)`;
  return (
    <button className="iconbtn sidebar-toggle" onClick={toggleSidebar} aria-pressed={sidebarOpen} aria-label={label} {...(rail ? { "data-tip": tip } : { title: tip })}>
      <NavIcon name="sidebar" filledSide={sidebarOpen} />
    </button>
  );
}

/**
 * 画面の一覧。rail は名前を出さないアイコンだけの表示（名前・キーはツールチップ、未保存はアイコンの角に出す）。
 * 対応待ちの件数はここに出さない（ステータスラインとサイドメニューの「対応待ち」の節にある。DEC-20261223-group-sidebar-sessions）
 */
function NavScreens({ rail }: { rail?: boolean }) {
  const { route, navigate } = useUi();
  // ⌘クリック・中クリック：ワークスペースの新しいタブでページを開く（DEC-20261203-pages-in-tabs）
  const go = (screen: Route["screen"]) => (e: React.MouseEvent) => {
    if ((e.metaKey || e.button === 1) && WL.isPageScreen(screen)) {
      e.preventDefault();
      openViewInWorkspace(WL.pageView(screen), "tab");
      return;
    }
    navigate({ screen });
  };
  // ワークスペースのタブバーへドラッグして、新しいタブ・そのタブに開く（DEC-20261204-drag-pages-to-tabs）
  const drag = (screen: Route["screen"]) =>
    WL.isPageScreen(screen)
      ? {
          draggable: true,
          onDragStart: (e: React.DragEvent) => startWsDrag(e.dataTransfer, { kind: "view", view: WL.pageView(screen) }),
          onDragEnd: endWsDrag,
        }
      : {};
  // 未保存の下書きがある画面（文字列にして、同じ内容なら再描画しない）
  const draftScreens = useDrafts((s) => Object.values(s.drafts).map((d) => d.screen).sort().join(","));
  return (
    <div className="nav-items nav-main">
      {nav().map((n, i) => {
        const on = inNav(n.screen, route.screen);
        const unsaved = draftScreens.split(",").some((d) => inNav(n.screen, d));
        const tip = tr(`${n.label} (⌃⌘${i + 1} ／ g ${GO_KEY_OF[n.screen]})${WL.isPageScreen(n.screen) ? "\n⌘クリック・タブバーへドラッグで新しいタブに開く" : ""}`, `${n.label} (⌃⌘${i + 1} / g ${GO_KEY_OF[n.screen]})${WL.isPageScreen(n.screen) ? "\n⌘-click or drag to the tab bar to open in a new tab" : ""}`);
        if (rail) {
          const notes = unsaved ? tr("未保存の編集", "Unsaved changes") : "";
          const name = notes ? tr(`${n.label}（${notes}）`, `${n.label} (${notes})`) : n.label;
          return (
            <button key={n.screen} className={`nav-item ${on ? "on" : ""}`} onClick={go(n.screen)} onAuxClick={(e) => e.button === 1 && go(n.screen)(e)} {...drag(n.screen)} aria-label={name} aria-current={on ? "page" : undefined} data-tip={notes ? `${tip}  ${notes}` : tip}>
              <NavIcon name={n.icon} />
              {unsaved && <span className="rail-dot" />}
            </button>
          );
        }
        return (
          <button key={n.screen} className={`nav-item ${on ? "on" : ""}`} onClick={go(n.screen)} onAuxClick={(e) => e.button === 1 && go(n.screen)(e)} {...drag(n.screen)} aria-current={on ? "page" : undefined} title={tip}>
            <NavIcon name={n.icon} />
            {n.label}
            {unsaved && (
              <span className="badge" title={tr("未保存の編集があります（画面を移動しても残っています）", "You have unsaved changes (kept when you switch screens)")}>
                <Pill tone="amber">{tr("未保存", "Unsaved")}</Pill>
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}

const COLLAPSE_KEY = "yoke.ui.explorer.collapsed";

/** エクスプローラーの折りたたみ（この端末に保存） */
function useCollapsed(): [Set<string>, (id: string) => void] {
  const [set, setSet] = useState<Set<string>>(() => {
    try {
      return new Set(JSON.parse(localStorage.getItem(COLLAPSE_KEY) ?? "[]"));
    } catch {
      return new Set();
    }
  });
  const toggle = (id: string) => {
    const next = new Set(set);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setSet(next);
    try {
      localStorage.setItem(COLLAPSE_KEY, JSON.stringify([...next]));
    } catch {
      /* 保存できなくても表示は切り替える */
    }
  };
  return [set, toggle];
}

/**
 * サイドメニューのセッションの1行（タスクごとに最新のrun）。★でお気に入り（DEC-20261205-favorite-tasks）。
 * 任せたタスク（work。DEC-20261226-hand-off）は、会話の状態の代わりに進み具合を出し、返事を待っている間は押すと決める画面へ移る
 */
function WorkItem({ s, work, allMode, on, shown, step, br, entry, warnTokens }: { s: any; work?: ActiveWork; allMode: boolean; on: boolean; shown: boolean; step: any; br: { branch?: string | null; branchRecorded?: string | null }; entry?: NowEntry | null; warnTokens: number }) {
  const navigate = useUi((x) => x.navigate);
  const a = effectiveActivity(s.processState, s.activityState);
  const tone = s.openApprovals > 0 ? "amber" : a.tone;
  // 動いているサブエージェント・バックグラウンドの作業（DEC-20261210-show-subagents-and-background）と、今の会話の量（DEC-20261210-context-size-breakdown）。
  // 狭いので文字ではなくアイコンと数で出し、意味はホバーで出す（DEC-20261212-background-work-wording）
  const asking = !!work?.waitingFor && s.openApprovals === 0;
  const counts = runningCounts(entry);
  const busy = counts.agents + counts.background > 0 && (
    <span className="busy-counts">
      {counts.agents > 0 && (
        <span className="busy-count" title={tr(`サブエージェント ${counts.agents}件が実行中`, `${plural(counts.agents, "subagent")} running`)}>
          <Icon name="subagent" size={12} />
          {counts.agents}
        </span>
      )}
      {counts.background > 0 && (
        <span className="busy-count" title={tr(`バックグラウンドで ${counts.background}件が実行中`, `${plural(counts.background, "background task")} running`)}>
          <Icon name="background" size={12} />
          {counts.background}
        </span>
      )}
    </span>
  );
  const ratio = ["starting", "running", "stopping"].includes(s.processState) ? ctxRatio(s.context, warnTokens) : null;
  const ctxTone = ctxLevel(s.context, warnTokens);
  return (
    <div
      className={`work-item ${on ? "on" : ""} ${shown ? "shown" : ""}`}
      onClick={(e) => {
        if (asking && work && !e.metaKey) {
          openWork(work);
          return;
        }
        // ⌘クリック：フォーカス中のペインの右に分割して開く
        if (e.metaKey) openRunInWorkspace(s.runId, "row");
        navigate({ screen: "session", id: s.runId });
      }}
      title={asking ? tr("クリック・Enterで、決める画面を開く（⌘クリックで会話を右に開く）", "Click or press Enter to open what needs deciding (⌘-click for the conversation)") : shown ? tr("ワークスペースに表示中（左の線）。クリック・Enterでそこへ移動（⌘クリックで右に分割）", "Shown in the workspace (line on the left). Click or press Enter to go there (⌘-click to split right)") : tr("クリック・Enterでワークスペースに開く（⌘クリックで右に分割）", "Click or press Enter to open in the workspace (⌘-click to split right)")}
    >
      <div className="work-item-head">
        <div className="work-item-title ellipsis">
          {/* ワークスペースに表示中は、行の左の線で示す（記号「*」はやめた。DEC-20261210-dashboard-visual-hierarchy）。読み上げには文で伝える */}
          {shown && <span className="sr-only">{tr("ワークスペースに表示中：", "Shown in the workspace: ")}</span>}
          {work ? work.taskTitle : sessionLabel(s)}
        </div>
        <FavoriteToggle taskId={s.taskId} on={!!s.taskFavoriteAt} />
      </div>
      {s.sessionTitle && !work && <div className="work-item-line ellipsis dim">{s.taskTitle}</div>}
      {/* 動いている間は、状態の代わりにいまの動きを出す（DEC-20261202-live-activity-in-overview） */}
      {work && s.openApprovals === 0 ? (
        <div className="work-item-line">
          <StatusDot tone={asking ? "amber" : work.state === "paused" ? "muted" : "teal"} live={!asking && work.state !== "paused"} />
          <span className={asking ? "amber" : "ellipsis"}>{shortText(work)}</span>
        </div>
      ) : step && s.openApprovals === 0 ? (
        <div className="work-item-line">
          <StatusDot tone={tone} live /> <NowLine step={step} />
          {busy}
        </div>
      ) : (
        <div className="work-item-line">
          <StatusDot tone={tone} /> <span style={{ color: tone === "amber" ? "var(--amber)" : undefined }}>{s.openApprovals > 0 ? tr("承認待ち", "Needs approval") : a.label}</span>
          {busy}
          <span className="spacer" />
          <span className="dim">{ADAPTER[s.adapter]}</span>
        </div>
      )}
      {ratio != null && (
        <div className={`work-ctx ctx-${ctxTone}`} title={tr(`今の会話の量 ${ctxText(s.context, false)}`, `Current conversation size ${ctxText(s.context, false)}`)} aria-hidden="true">
          <i style={{ width: `${Math.round(ratio * 100)}%` }} />
        </div>
      )}
      {(allMode || br.branch) && (
        <div className="work-item-line dim" title={[allMode ? s.projectName : null, s.unitSlug ? tr(`作業フォルダ ${s.unitSlug}`, `Working folder ${s.unitSlug}`) : null, br.branch, br.branchRecorded ? recordedTip(br.branchRecorded) : null].filter(Boolean).join(" · ")}>
          {allMode && (
            <>
              <span className="proj-chip" style={{ background: projectColor(s.projectId) }} aria-hidden="true" />
              <span className="ellipsis">{s.projectName}</span>
            </>
          )}
          {br.branch && (
            <span className="ellipsis">
              <Branch>{br.branch}</Branch>
            </span>
          )}
        </div>
      )}
    </div>
  );
}

function Section({ id, title, count, attention, collapsed, onToggle, children }: { id: string; title: string; count?: number; attention?: boolean; collapsed: Set<string>; onToggle: (id: string) => void; children: React.ReactNode }) {
  const open = !collapsed.has(id);
  return (
    <>
      <button className={`nav-section ${attention ? "nav-section-attn" : ""}`} aria-expanded={open} onClick={() => onToggle(id)} title={open ? tr("折りたたむ", "Collapse") : tr("展開する", "Expand")}>
        <span className="nav-caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
        <span className="grow">{title}</span>
        {count !== undefined && <span className="nav-count">{count}</span>}
      </button>
      {open && children}
    </>
  );
}

/** サイドメニューの右端：ドラッグで幅を変える（ダブルクリックで元の幅、フォーカス中は ←→）。DEC-20261127-side-menu-icons */
function SidebarResizer() {
  const width = useUi((s) => s.sidebarWidth);
  const setWidth = useUi((s) => s.setSidebarWidth);
  const ref = useRef<HTMLDivElement>(null);
  const onPointerDown = (e: React.PointerEvent) => {
    const el = ref.current;
    const nav = el?.parentElement;
    const app = nav?.parentElement;
    if (!el || !nav || !app || e.button !== 0) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    const startCss = useUi.getState().sidebarWidth;
    const startRect = nav.getBoundingClientRect().width;
    const startX = e.clientX;
    let last = startCss;
    document.body.classList.add("resizing-col");
    // ドラッグ中は再描画せずCSS変数だけ変え、離したときに保存する
    const move = (ev: PointerEvent) => {
      last = draggedWidth(startCss, startRect, startX, ev.clientX);
      app.style.setProperty("--nav-w", `${last}px`);
    };
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      document.body.classList.remove("resizing-col");
      setWidth(last);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  };
  return (
    <div
      ref={ref}
      className="nav-resizer"
      role="separator"
      aria-orientation="vertical"
      aria-label={tr("サイドメニューの幅", "Side menu width")}
      aria-valuemin={SIDEBAR_MIN}
      aria-valuemax={SIDEBAR_MAX}
      aria-valuenow={width}
      tabIndex={0}
      title={tr("ドラッグで幅を変更（ダブルクリックで元の幅）", "Drag to resize (double-click to reset)")}
      onPointerDown={onPointerDown}
      onDoubleClick={() => setWidth(SIDEBAR_DEFAULT)}
      onKeyDown={(e) => {
        const next = e.key === "ArrowLeft" ? width - SIDEBAR_STEP : e.key === "ArrowRight" ? width + SIDEBAR_STEP : e.key === "Home" ? SIDEBAR_DEFAULT : null;
        if (next === null) return;
        e.preventDefault();
        e.stopPropagation();
        setWidth(next);
      }}
    />
  );
}

/**
 * サイドメニュー（エクスプローラー）。画面の一覧（見出しなし）と、折りたためる節を並べ、j/k で移動できる。
 * セッションは状態で分ける（対応待ち・お気に入り・稼働中・終了。DEC-20261223-group-sidebar-sessions）。
 */
export function Nav() {
  const { navigate, selectedProjectId, selectProject } = useUi();
  const [collapsed, toggleSection] = useCollapsed();
  const ws = useWorkspace((s) => s.ws);
  const shown = new Set(WL.allRunIds(ws));
  // ワークスペースで表示中のセッションは、ワークスペースが読んだ今のブランチを出す（DEC-20261205-show-branch-and-folder。見出しと食い違わないように）
  const shownBranch = usePlace((s) => s.branches);
  const now = useNowAll();
  const focusedRun = WL.focusedPane(ws)?.runId ?? null;
  const settingsQ = useQuery(["settings"], () => call<any>("settings_get"), []);
  const warnTokens = Number(settingsQ.data?.contextWarnTokens ?? 200_000);
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  // 起動時は「すべてのプロジェクト」。選択が空になったときだけ、稼働中のrunが多いプロジェクト（なければ一覧の先頭）を出す（DEC-20261212-new-work-dialog）
  const defaultPid = useMemo(() => defaultProjectId(projects.data), [projects.data]);
  // "__all__"：すべてのプロジェクトのセッションを横断して表示する
  const allMode = selectedProjectId === ALL;
  const pid = allMode ? null : (selectedProjectId ?? defaultPid);
  const sessions = useQuery(
    ["runs", "sessions", "tasks"],
    // アーカイブしたタスクのセッションは出さない（DEC-20261127-archive-instead-of-status）
    () => (allMode ? call<any[]>("session_list", { filter: { limit: 60, hideArchived: true } }) : pid ? call<any[]>("session_list", { filter: { projectId: pid, hideArchived: true } }) : Promise.resolve([])),
    [pid, allMode],
  );
  const tasks = useQuery(["tasks"], () => (pid ? call<any[]>("task_list", { filter: { projectId: pid } }) : Promise.resolve([])), [pid]);
  // お気に入り（DEC-20261205-favorite-tasks）：すべてのプロジェクトから、タスクごとに最新のセッション。アーカイブしたものは出さない
  const favorites = useQuery(["runs", "sessions", "tasks"], () => call<any[]>("session_list", { filter: { favoriteOnly: true, hideArchived: true, limit: 120 } }), []);
  // 1タスクにつき1行を、状態の節に分ける（DEC-20261223-group-sidebar-sessions）
  // 任せたタスクは、返事を待っていれば「対応待ち」、進んでいれば「稼働中」（DEC-20261226-hand-off）
  const activeWork = useActiveWork();
  const work = useMemo(() => new Map((activeWork.data ?? []).map((w) => [w.taskId, w])), [activeWork.data]);
  const sections = useMemo(() => navSections<any>(sessions.data ?? [], favorites.data ?? [], work), [sessions.data, favorites.data, work]);
  const started = useMemo(() => new Set((sessions.data ?? []).map((s) => s.taskId)), [sessions.data]);
  const noSessions = sections.attention.length + sections.favorites.length + sections.live.length + sections.ended.length === 0;
  const idleTasks = allMode ? [] : (tasks.data ?? []).filter((t) => !started.has(t.id)).slice(0, 6);
  const drag = useDragRegion();
  // お気に入りはプロジェクトの選択に関わらず出すので、いつもプロジェクトの名前を添える
  const workItem = (s: any) => (
    <WorkItem key={s.runId} s={s} work={work.get(s.taskId)} allMode={allMode || !!s.taskFavoriteAt} on={focusedRun === s.runId} shown={shown.has(s.runId)} step={now[s.runId]?.step ?? null} entry={now[s.runId]} warnTokens={warnTokens} br={shownBranch[s.runId] ?? s} />
  );
  return (
    <nav className="nav" aria-label={tr("エクスプローラー", "Explorer")} data-nav-scope="explorer">
      <SidebarResizer />
      <div className="brand" {...drag}>
        <SidebarToggle />
        <Penguin />
        <BackForward />
      </div>
      <div className="nav-sub">
        <NavScreens />
        {(projects.data ?? []).length > 0 ? (
          <>
            <div className="nav-project">
              <select value={allMode ? ALL : (pid ?? "")} onChange={(e) => selectProject(e.target.value)} aria-label={tr("プロジェクト", "Project")}>
                <option value={ALL}>{tr("すべてのプロジェクト", "All projects")}</option>
                {(projects.data ?? []).map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.displayName}
                  </option>
                ))}
              </select>
            </div>
            {sections.attention.length > 0 && (
              <Section id="sessions-attention" title={tr("対応待ち", "Needs attention")} count={sections.attention.length} attention collapsed={collapsed} onToggle={toggleSection}>
                {sections.attention.map(workItem)}
              </Section>
            )}
            {sections.favorites.length > 0 && (
              <Section id="favorites" title={tr("お気に入り", "Favorites")} count={sections.favorites.length} collapsed={collapsed} onToggle={toggleSection}>
                {sections.favorites.map(workItem)}
              </Section>
            )}
            {sections.live.length > 0 && (
              <Section id="sessions-live" title={tr("稼働中", "Running")} count={sections.live.length} collapsed={collapsed} onToggle={toggleSection}>
                {sections.live.map(workItem)}
              </Section>
            )}
            {sections.ended.length > 0 && (
              <Section id="sessions-ended" title={tr("終了", "Ended")} count={sections.ended.length} collapsed={collapsed} onToggle={toggleSection}>
                {sections.ended.map(workItem)}
              </Section>
            )}
            {noSessions && <div className="nav-empty dim small">{tr("セッションなし", "No sessions")}</div>}
            {idleTasks.length > 0 && (
              <Section id="tasks" title={tr("未着手のタスク", "Tasks not started")} count={idleTasks.length} collapsed={collapsed} onToggle={toggleSection}>
                {idleTasks.map((t) => (
                  <div key={t.id} className="work-item" onClick={() => navigate({ screen: "task", id: t.id })}>
                    <div className="work-item-title ellipsis">{t.title}</div>
                  </div>
                ))}
              </Section>
            )}
          </>
        ) : (
          <div className="nav-empty dim small">{tr("セッションなし", "No sessions")}</div>
        )}
      </div>
      <div className="nav-foot">
        <Button onClick={openNewWorkForSelected} title={tr("エージェントに頼むことを書いて始める (⌘N)", "Describe what you want an agent to do (⌘N)")}>
          {tr(<>新しい作業 <kbd>⌘N</kbd></>, <>New work <kbd>⌘N</kbd></>)}
        </Button>
      </div>
    </nav>
  );
}
