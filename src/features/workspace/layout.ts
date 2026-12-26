// ワークスペース（タブ＋分割ペイン）の純粋な状態遷移。IPC・保存・DOMには触れない。
// 1つのrunの端末（xtermのDOM）は同時に1か所にしか表示できないため、同じrunを複数のペインに置かない。
// ペインを閉じる・タブを閉じる操作はCLIプロセスを停止しない（停止は明示的な「停止」操作だけ）。
import { labels, tr } from "../../shared/i18n";

export type Dir = "row" | "col"; // row = 左右に並べる / col = 上下に並べる
export type FocusDir = "left" | "right" | "up" | "down";
/** auto: 表示中ならそこへ移動、空ペインにフォーカスがあればそこへ、なければ新しいタブ */
export type OpenWhere = "auto" | "tab" | Dir;

/** シェルペインの参照。target は作業フォルダ（"run:<id>" / "project:<id>" / "worktree:<id>" / "unit:<id>"）で、開き直しに使う。 */
export interface ShellRef {
  id: string;
  target: string;
  label: string;
  /** "editor"：ユーザーのnvim/vim（DEC-20261127-editor-pane）。省略はシェル */
  tool?: "editor";
}
/** 端末以外の画面。対象はペインごとに固定し、左ナビの選択には追従しない。 */
export type ViewRef =
  | { type: "task"; taskId: string; label: string; projectId: string; projectName: string }
  | { type: "changes"; target: string; label: string; projectId: string; projectName: string; selection?: ChangeSelection | null }
  /** ファイル表示（DEC-20261129-file-viewers）。path は作業フォルダからの相対。back は文書のリンクをたどる前のファイル */
  | { type: "file"; target: string; path: string; label: string; projectId: string; projectName: string; back?: string[] }
  /** ページ（DEC-20261203-pages-in-tabs）。ワークスペース以外の画面をペインで表示する。id はプロジェクト・タスクの画面のもの */
  | { type: "page"; screen: PageScreen; id?: string; label: string; projectId: string; projectName: string };
/** ペインで開けるページ（ワークスペースの画面そのものは入れない） */
export const PAGE_SCREENS = ["dashboard", "projects", "project", "task", "usage", "knowledge", "skills", "tools", "playbooks", "profiles", "automations", "settings"] as const;
export type PageScreen = (typeof PAGE_SCREENS)[number];
export function isPageScreen(s: string): s is PageScreen {
  return (PAGE_SCREENS as readonly string[]).includes(s);
}
/** ページの名前（タブ・ペインの見出しで、名前が分からないときに使う） */
export const PAGE_LABEL: Record<PageScreen, string> = labels(() => ({
  dashboard: tr("ダッシュボード", "Dashboard"),
  projects: tr("プロジェクト", "Projects"),
  project: tr("プロジェクト", "Project"),
  task: tr("タスク", "Task"),
  usage: tr("使用量", "Usage"),
  knowledge: tr("ライブラリ", "Library"),
  skills: tr("スキル", "Skills"),
  tools: tr("ツール", "Tools"),
  playbooks: tr("プレイブック", "Playbooks"),
  profiles: tr("エージェント", "Agents"),
  automations: tr("自動化", "Automations"),
  settings: tr("設定", "Settings"),
}));
/** ページのビュー。label が空なら見出しはページの名前 */
export function pageView(screen: PageScreen, id?: string | null, label = "", projectId = "", projectName = ""): ViewRef {
  return { type: "page", screen, ...(id ? { id } : {}), label, projectId, projectName };
}
export function pageTitle(v: Extract<ViewRef, { type: "page" }>): string {
  // ライブラリの中の画面は、見出しを「ライブラリ」にそろえる。終了確認などで区別する PAGE_LABEL の値は変えない
  const inLibrary = v.screen === "skills" || v.screen === "tools" || v.screen === "playbooks";
  return v.label || PAGE_LABEL[inLibrary ? "knowledge" : v.screen];
}
/** 画面の種類の名前 */
export const VIEW_LABEL: Record<ViewRef["type"], string> = labels(() => ({ task: tr("タスク", "Task"), changes: tr("変更", "Changes"), file: tr("ファイル", "File"), page: tr("ページ", "Page") }));
export const VIEW_ICON: Record<ViewRef["type"], string> = { task: "file", changes: "branch", file: "eye", page: "workspace" };
export const MAX_FILE_BACK = 20;
export interface ChangeSelection {
  path: string;
  kind: "staged" | "unstaged" | "untracked" | "base";
  /** 複数リポジトリ（テーマ・リポジトリ置き場）のときのリポジトリ */
  repo?: string;
}
export interface PaneNode {
  kind: "pane";
  id: string;
  /** エージェントのrun。シェル・画面・空のペインでは null */
  runId: string | null;
  shell?: ShellRef | null;
  view?: ViewRef;
}
export interface SplitNode {
  kind: "split";
  id: string;
  dir: Dir;
  children: LayoutNode[];
  sizes: number[];
}
export type LayoutNode = PaneNode | SplitNode;
export interface Tab {
  id: string;
  root: LayoutNode;
  focus: string;
  zoom: string | null;
}
/**
 * ワークスペースの表示（全体の設定。DEC-20261127-workspace-overview-layouts）。
 * tab：アクティブなタブだけを表示（従来） / auto・row・col：開いているタブを同時に並べる一覧表示
 * （auto＝ペイン領域の縦横比に合わせて横・縦・格子、row＝横一列、col＝縦一列）。
 * 一覧表示でも、各タブの中の分割はそのまま。タブは結合しない（tabに戻せば元どおり）。
 */
export type Arrange = "tab" | "auto" | "row" | "col";
export const ARRANGES: Arrange[] = ["tab", "auto", "row", "col"];
/** 一覧表示で同時に並べるタブの上限（xtermが小さくなりすぎないように） */
export const MAX_OVERVIEW_TABS = 6;
export interface Workspace {
  version: 1;
  tabs: Tab[];
  active: string | null;
  /** 省略は tab（保存形式の互換のため任意） */
  arrange?: Arrange;
  /** 一覧表示の列・行の大きさ（割合）。並びの数が変わったら均等に戻す（DEC-20261218-resize-overview-tabs） */
  overview?: OverviewSizes;
  /** 別ウィンドウに出したタブ（DEC-20261218-tab-windows）。ウィンドウを閉じるとメインのタブへ戻る。アプリを開き直したら同じ位置に出し直す */
  windows?: TabWindow[];
}
/** 別ウィンドウ（DEC-20261218-tab-windows）。中のタブ・選んでいるタブ・ウィンドウの位置と大きさ（論理座標） */
export interface TabWindow {
  id: string;
  tabs: Tab[];
  active: string | null;
  bounds?: Rect | null;
}
export interface OverviewSizes {
  cols: number[];
  rows: number[];
}
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export const MAX_PANES_PER_TAB = 6;
export const MIN_FRACTION = 0.12;
const MAX_DEPTH = 8;

let seq = 0;
export function newId(prefix: string): string {
  seq += 1;
  return `${prefix}_${Date.now().toString(36)}${seq.toString(36)}${Math.random().toString(36).slice(2, 6)}`;
}

export function emptyWorkspace(): Workspace {
  return { version: 1, tabs: [], active: null, arrange: "tab" };
}

export function arrangeOf(ws: Workspace): Arrange {
  return ws.arrange && ARRANGES.includes(ws.arrange) ? ws.arrange : "tab";
}

export function setArrange(ws: Workspace, arrange: Arrange): Workspace {
  return arrangeOf(ws) === arrange && ws.arrange === arrange ? ws : { ...ws, arrange };
}

/** 1区画の縦横比（幅/高さ・px）の目安。端末・チャットは横長のほうが読みやすい。 */
export const TARGET_CELL_ASPECT = 1.2;

/**
 * auto の列数。各区画の縦横比が目安に近く、空きの少ない列数を選ぶ。
 * aspect は表示領域の 幅/高さ（px）。
 */
export function autoColumns(n: number, aspect: number): number {
  if (n <= 1) return 1;
  const a = Number.isFinite(aspect) && aspect > 0 ? aspect : 16 / 10;
  let best = 1;
  let bestScore = Infinity;
  for (let c = 1; c <= n; c++) {
    const r = Math.ceil(n / c);
    const cell = a / c / (1 / r);
    const empty = c * r - n;
    const score = Math.abs(Math.log(cell / TARGET_CELL_ASPECT)) + 0.15 * empty;
    // 同点なら列の少ないほう（横幅を広く使う）
    if (score < bestScore - 1e-9) {
      best = c;
      bestScore = score;
    }
  }
  return best;
}

/** 一覧表示で並べるタブ（タブの順。多いときはアクティブなタブを含む連続した上限件）。tab表示ではアクティブなタブだけ。 */
export function visibleTabs(ws: Workspace): Tab[] {
  const active = activeTab(ws);
  if (arrangeOf(ws) === "tab") return active ? [active] : [];
  if (ws.tabs.length <= MAX_OVERVIEW_TABS) return ws.tabs;
  const idx = Math.max(0, ws.tabs.findIndex((t) => t.id === ws.active));
  const from = Math.max(0, Math.min(ws.tabs.length - MAX_OVERVIEW_TABS, idx - Math.floor(MAX_OVERVIEW_TABS / 2)));
  return ws.tabs.slice(from, from + MAX_OVERVIEW_TABS);
}

/** 一覧表示の列・行の大きさ（合計1の割合）。保存した数と並びの数が違えば均等にする（DEC-20261218-resize-overview-tabs） */
export function overviewSizes(ws: Workspace, cols: number, rows: number): OverviewSizes {
  return { cols: normSizes(ws.overview?.cols ?? [], cols), rows: normSizes(ws.overview?.rows ?? [], rows) };
}

/** 一覧表示の列（cols）か行（rows）の大きさを変える。もう一方は今の並びの数で保つ */
export function setOverviewSizes(ws: Workspace, axis: keyof OverviewSizes, sizes: number[], other: number): Workspace {
  const cur = ws.overview ?? { cols: [], rows: [] };
  const next = axis === "cols" ? { cols: normSizes(sizes, sizes.length), rows: normSizes(cur.rows, other) } : { cols: normSizes(cur.cols, other), rows: normSizes(sizes, sizes.length) };
  return { ...ws, overview: next };
}

/** 一覧表示の行（各行に並べるタブ）。row＝1行、col＝1タブずつの行、auto＝縦横比から列数を決めた格子。 */
export function overviewRows<T>(items: T[], arrange: Arrange, aspect: number): T[][] {
  if (items.length === 0) return [];
  if (arrange === "tab" || arrange === "row") return [items];
  if (arrange === "col") return items.map((x) => [x]);
  const c = autoColumns(items.length, aspect);
  const rows: T[][] = [];
  for (let i = 0; i < items.length; i += c) rows.push(items.slice(i, i + c));
  return rows;
}

function pane(runId: string | null, shell: ShellRef | null = null): PaneNode {
  return shell ? { kind: "pane", id: newId("p"), runId: null, shell } : { kind: "pane", id: newId("p"), runId };
}

/** 何も表示していない（セッションを選ぶ）ペイン。 */
export function isEmptyPane(p: PaneNode): boolean {
  return !p.runId && !p.shell && !p.view;
}

export function viewKey(v: ViewRef): string {
  if (v.type === "file") return `file:${v.target}:${v.path}`;
  if (v.type === "page") return `page:${v.screen}:${v.id ?? ""}`;
  return v.type === "task" ? `task:${v.taskId}` : `changes:${v.target}`;
}

/** 保存済みのタスク名・プロジェクト名を、同じ対象のすべての見出しへ反映する。 */
export function updateTaskViews(ws: Workspace, view: Extract<ViewRef, { type: "task" }>): Workspace {
  let changed = false;
  const tabs = ws.tabs.map((t) => {
    let root = t.root;
    for (const p of panesOf(t.root)) {
      const v = p.view;
      if (v?.type !== "task" || v.taskId !== view.taskId || (v.label === view.label && v.projectId === view.projectId && v.projectName === view.projectName)) continue;
      root = replacePane(root, p.id, (p) => ({ ...p, view }));
    }
    if (root === t.root) return t;
    changed = true;
    return { ...t, root };
  });
  return changed ? { ...ws, tabs } : ws;
}

/** autoは既存の画面へ移動。明示したタブ/分割では独立した画面を開ける。 */
export function openView(ws: Workspace, view: ViewRef, where: OpenWhere = "auto"): Workspace {
  if (where === "auto") {
    for (const t of ws.tabs) {
      const p = panesOf(t.root).find((p) => p.view && viewKey(p.view) === viewKey(view));
      if (p) return focusPane(ws, t.id, p.id);
    }
  }
  const t = activeTab(ws);
  const fp = focusedPane(ws);
  if (t && fp && isEmptyPane(fp) && where !== "tab") return setPaneView(ws, t.id, fp.id, view);
  const next = where === "tab" || where === "auto" || !t ? addTab(ws, null) : splitPane(ws, t.id, t.focus, where, null);
  const opened = activeTab(next)!;
  return setPaneView(next, opened.id, opened.focus, view);
}

/**
 * ファイル表示を開く。ペインを増やし続けないよう、次の順で場所を決める：
 * 指定のペイン → 表示中の同じファイル → 今のタブのファイル表示（差し替え） → 空きペイン／右に分割。
 */
export function openFile(ws: Workspace, view: Extract<ViewRef, { type: "file" }>, paneId?: string): Workspace {
  const at = paneId ? findPane(ws, paneId) : null;
  if (at) return setPaneView(ws, at.tab.id, at.pane.id, view);
  for (const t of ws.tabs) {
    const p = panesOf(t.root).find((p) => p.view && viewKey(p.view) === viewKey(view));
    if (p) return focusPane(ws, t.id, p.id);
  }
  const t = activeTab(ws);
  const reuse = t && panesOf(t.root).find((p) => p.view?.type === "file");
  // 差し替えるときは最大化を解かずに、そのペインへ移る（setPaneView だけでは最大化中の別ペインに隠れる）
  if (t && reuse) return focusPane(setPaneView(ws, t.id, reuse.id, view), t.id, reuse.id);
  return openView(ws, view, "row");
}

/**
 * 右パネルから開いたあと、元のペインへフォーカスを戻す（DEC-20261221-workspace-files-tab）。右パネルはフォーカス中のセッション・シェルのものなので、
 * 開いたファイルへ移ると右パネルが消える。開いた先が別のタブ（そのファイルを表示中）なら、そちらを見せたままにする。
 */
export function refocusAfterOpen(ws: Workspace, from: { tabId: string; paneId: string }): Workspace {
  if (ws.active !== from.tabId) return ws;
  const tab = ws.tabs.find((t) => t.id === from.tabId);
  if (!tab || tab.focus === from.paneId || !panesOf(tab.root).some((p) => p.id === from.paneId)) return ws;
  return focusPane(ws, from.tabId, from.paneId);
}

export function setPaneView(ws: Workspace, tabId: string, paneId: string, view: ViewRef): Workspace {
  const tab = ws.tabs.find((t) => t.id === tabId);
  if (!tab || !panesOf(tab.root).some((p) => p.id === paneId)) return openView(ws, view, "tab");
  const root = replacePane(tab.root, paneId, (p) => ({ kind: "pane", id: p.id, runId: null, view }));
  return { ...updateTab(ws, tabId, (t) => ({ ...t, root, focus: paneId })), active: tabId };
}

/**
 * ページを開く（DEC-20261203-everything-in-tabs：全画面をタブで扱う）。where が auto のとき：
 * 同じページが開いていればそこへ移る → into（ページのペインの中で押した操作）→ 空だけのタブにいれば、ほかのタブのページのペイン（DEC-20261204-keep-empty-tabs）→
 * フォーカス中のペインがページか空ならそこ →
 * 表示中のタブにページのペインがあればそこ → 新しいタブ。エージェント・シェルのペインはページで置き換えない。
 */
export function placePage(ws: Workspace, view: ViewRef, where: OpenWhere = "auto", into?: { tabId: string; paneId: string } | null): Workspace {
  if (where !== "auto") return openView(ws, view, where);
  const key = viewKey(view);
  for (const t of ws.tabs) {
    const p = panesOf(t.root).find((p) => p.view && viewKey(p.view) === key);
    if (p) return focusPane(ws, t.id, p.id);
  }
  if (into && findPane(ws, into.paneId)) return setPaneView(ws, into.tabId, into.paneId, view);
  const t = activeTab(ws);
  const fp = focusedPane(ws);
  // 空だけのタブ（「ワークスペース」の行き先）はページで埋めずに残す。埋めると、次に「ワークスペース」へ移るたびにタブが増える（DEC-20261204-keep-empty-tabs）
  if (t && t.root.kind === "pane" && isEmptyPane(t.root)) {
    const i = ws.tabs.indexOf(t);
    // 左隣から探す（空のタブは元いたタブの右にできる）
    for (const other of [...ws.tabs.slice(0, i).reverse(), ...ws.tabs.slice(i + 1)]) {
      const p = panesOf(other.root).find((p) => p.view?.type === "page");
      if (p) return focusPane(setPaneView(ws, other.id, p.id, view), other.id, p.id);
    }
  }
  if (t && fp && (isEmptyPane(fp) || fp.view?.type === "page")) return setPaneView(ws, t.id, fp.id, view);
  const pg = t ? panesOf(t.root).find((p) => p.view?.type === "page") : undefined;
  if (t && pg) return setPaneView(ws, t.id, pg.id, view);
  return addViewTab(ws, view);
}

function addViewTab(ws: Workspace, view: ViewRef): Workspace {
  const added = addTab(ws, null);
  const t = activeTab(added);
  return t ? setPaneView(added, t.id, t.focus, view) : added;
}

/** フォーカス中のペインのページ（左メニューの選択・戻る進む・最後の画面に使う）。ページ以外は workspace */
export function routeOf(ws: Workspace): { screen: PageScreen | "workspace"; id?: string } {
  const v = focusedPane(ws)?.view;
  if (v?.type === "page") return v.id ? { screen: v.screen, id: v.id } : { screen: v.screen };
  return { screen: "workspace" };
}

/** 「ワークスペース」へ（左メニュー・稼働数）：セッション・シェルのあるタブへ移る。なければ空のタブ。タブが1つもなければ、そのまま（ペンギンの遊び場。DEC-20261224-penguin-playground） */
export function focusSessions(ws: Workspace): Workspace {
  if (ws.tabs.length === 0) return ws;
  const cur = activeTab(ws);
  const has = (t: Tab) => panesOf(t.root).some((p) => p.runId || p.shell);
  const t = cur && has(cur) ? cur : ws.tabs.find(has);
  if (t) {
    const p = panesOf(t.root).find((p) => p.id === t.focus && (p.runId || p.shell)) ?? panesOf(t.root).find((p) => p.runId || p.shell)!;
    return focusPane(activateTab(ws, t.id), t.id, p.id);
  }
  const empty = ws.tabs.find((t) => panesOf(t.root).some(isEmptyPane));
  if (empty) return focusPane(activateTab(ws, empty.id), empty.id, panesOf(empty.root).find(isEmptyPane)!.id);
  return addTab(ws, null);
}

/** ペインのビューを差し替える（見出しの名前の更新など。フォーカス・表示中のタブは変えない） */
export function replacePaneView(ws: Workspace, paneId: string, view: ViewRef): Workspace {
  const found = findPane(ws, paneId);
  if (!found?.pane.view) return ws;
  return updateTab(ws, found.tab.id, (t) => ({ ...t, root: replacePane(t.root, paneId, (p) => ({ ...p, view })) }));
}

export function setChangeSelection(ws: Workspace, paneId: string, selection: ChangeSelection | null): Workspace {
  const found = findPane(ws, paneId);
  if (found?.pane.view?.type !== "changes") return ws;
  const view = { ...found.pane.view, selection };
  // 再取得による更新でフォーカスや最大化状態を変えない。
  return updateTab(ws, found.tab.id, (t) => ({ ...t, root: replacePane(t.root, paneId, (p) => ({ ...p, view })) }));
}

/** 端末（xterm）のID。runかシェル。 */
export function terminalIdOf(p: PaneNode): string | null {
  return p.runId ?? p.shell?.id ?? null;
}

export function allShellIds(ws: Workspace): string[] {
  const out: string[] = [];
  for (const t of ws.tabs) for (const p of panesOf(t.root)) if (p.shell && !out.includes(p.shell.id)) out.push(p.shell.id);
  return out;
}

/** 開いているタブのシェル（エディタは除く）。フォーカス中のペインの次から順に並べる（⌥⌘T で移る先を探す。DEC-20261212-shell-beside-chat） */
export function tabShellIds(ws: Workspace): string[] {
  const t = activeTab(ws);
  if (!t) return [];
  const ps = panesOf(t.root);
  const at = Math.max(0, ps.findIndex((p) => p.id === t.focus));
  return [...ps.slice(at + 1), ...ps.slice(0, at + 1)].filter((p) => p.shell && p.shell.tool !== "editor").map((p) => p.shell!.id);
}

export function locateShell(ws: Workspace, shellId: string): { tabId: string; paneId: string } | null {
  for (const t of ws.tabs) {
    const p = panesOf(t.root).find((x) => x.shell?.id === shellId);
    if (p) return { tabId: t.id, paneId: p.id };
  }
  return null;
}

export function panesOf(node: LayoutNode): PaneNode[] {
  return node.kind === "pane" ? [node] : node.children.flatMap(panesOf);
}

export function activeTab(ws: Workspace): Tab | null {
  return ws.tabs.find((t) => t.id === ws.active) ?? null;
}

export function focusedPane(ws: Workspace): PaneNode | null {
  const t = activeTab(ws);
  if (!t) return null;
  return panesOf(t.root).find((p) => p.id === t.focus) ?? null;
}

export function allRunIds(ws: Workspace): string[] {
  const out: string[] = [];
  for (const t of ws.tabs) for (const p of panesOf(t.root)) if (p.runId && !out.includes(p.runId)) out.push(p.runId);
  return out;
}

// ---- 別ウィンドウ（DEC-20261218-tab-windows） ----

export const MAX_TAB_WINDOWS = 8;

function windowsOf(ws: Workspace): TabWindow[] {
  return ws.windows ?? [];
}

/** メインと別ウィンドウのすべてのシェル。メインから外れても別ウィンドウにあるシェルは終了しない */
export function allShellIdsWithWindows(ws: Workspace): string[] {
  const out = allShellIds(ws);
  for (const w of windowsOf(ws)) for (const id of allShellIds({ version: 1, tabs: w.tabs, active: w.active })) if (!out.includes(id)) out.push(id);
  return out;
}

/** その run を表示している別ウィンドウ（なければ null） */
export function windowOfRun(ws: Workspace, runId: string): TabWindow | null {
  return windowsOf(ws).find((w) => w.tabs.some((t) => panesOf(t.root).some((p) => p.runId === runId))) ?? null;
}

/** タブを新しい別ウィンドウへ移す。メインでは次のタブを選ぶ。上限に達していれば何もしない */
export function detachTab(ws: Workspace, tabId: string, windowId: string = newId("w")): { ws: Workspace; windowId: string | null } {
  const tab = ws.tabs.find((t) => t.id === tabId);
  if (!tab || windowsOf(ws).length >= MAX_TAB_WINDOWS) return { ws, windowId: null };
  const idx = ws.tabs.indexOf(tab);
  const tabs = ws.tabs.filter((t) => t.id !== tabId);
  const active = ws.active === tabId ? (tabs[Math.min(idx, tabs.length - 1)]?.id ?? null) : ws.active;
  return { ws: { ...ws, tabs, active, windows: [...windowsOf(ws), { id: windowId, tabs: [tab], active: tab.id, bounds: null }] }, windowId };
}

/** 別ウィンドウの中身を、そのウィンドウから届いた状態に置き換える。タブがなくなったら別ウィンドウごと消す */
export function setWindowTabs(ws: Workspace, windowId: string, tabs: Tab[], active: string | null): Workspace {
  const list = windowsOf(ws);
  const w = list.find((x) => x.id === windowId);
  if (!w) return ws;
  if (tabs.length === 0) return { ...ws, windows: list.filter((x) => x.id !== windowId) };
  const act = tabs.some((t) => t.id === active) ? active : tabs[0].id;
  return { ...ws, windows: list.map((x) => (x.id === windowId ? { ...x, tabs, active: act } : x)) };
}

export function setWindowBounds(ws: Workspace, windowId: string, bounds: Rect): Workspace {
  const list = windowsOf(ws);
  const ok = [bounds.x, bounds.y, bounds.w, bounds.h].every(Number.isFinite) && bounds.w > 0 && bounds.h > 0;
  if (!ok || !list.some((x) => x.id === windowId)) return ws;
  return { ...ws, windows: list.map((x) => (x.id === windowId ? { ...x, bounds } : x)) };
}

/**
 * 別ウィンドウのタブをメインへ戻す（ウィンドウを閉じた・「メインに戻す」）。tabId を省くとそのウィンドウのすべて。
 * メインで同じ run・シェルを開いていれば、そのペインは戻さない（1つの端末は1か所にだけ表示する）。戻したタブを選ぶ
 */
export function returnTabs(ws: Workspace, windowId: string, tabId?: string): Workspace {
  const list = windowsOf(ws);
  const w = list.find((x) => x.id === windowId);
  if (!w) return ws;
  const moving = tabId ? w.tabs.filter((t) => t.id === tabId) : w.tabs;
  const rest = tabId ? w.tabs.filter((t) => t.id !== tabId) : [];
  const shownRuns = new Set(allRunIds(ws));
  const shownShells = new Set(allShellIds(ws));
  const back: Tab[] = [];
  for (const t of moving) {
    const dup = panesOf(t.root).filter((p) => (p.runId && shownRuns.has(p.runId)) || (p.shell && shownShells.has(p.shell.id)));
    let root: LayoutNode | null = t.root;
    for (const p of dup) root = root ? removePane(root, p.id) : null;
    if (!root) continue;
    const ps = panesOf(root);
    back.push({ ...t, root, focus: ps.some((p) => p.id === t.focus) ? t.focus : ps[0].id, zoom: ps.some((p) => p.id === t.zoom) ? t.zoom : null });
  }
  const windows = rest.length ? list.map((x) => (x.id === windowId ? { ...x, tabs: rest, active: rest.some((t) => t.id === x.active) ? x.active : rest[0].id } : x)) : list.filter((x) => x.id !== windowId);
  const next: Workspace = { ...ws, tabs: [...ws.tabs, ...back], windows };
  return back.length ? { ...next, active: back[back.length - 1].id } : next;
}

/** 別ウィンドウから中身ごと届いたタブをメインへ戻す（その別ウィンドウの写しにあれば外す） */
export function returnTab(ws: Workspace, windowId: string, tab: Tab): Workspace {
  if (!tab || typeof tab.id !== "string" || !tab.root || panesOf(tab.root).length === 0) return ws;
  const list = windowsOf(ws);
  const w = list.find((x) => x.id === windowId);
  const withTab: TabWindow = w ? { ...w, tabs: [...w.tabs.filter((t) => t.id !== tab.id), tab] } : { id: windowId, tabs: [tab], active: tab.id };
  const ws2: Workspace = { ...ws, windows: w ? list.map((x) => (x.id === windowId ? withTab : x)) : [...list, withTab] };
  return returnTabs(ws2, windowId, tab.id);
}

/** 別ウィンドウの中身を、そのウィンドウだけのワークスペースとして扱う（別ウィンドウの画面が使う） */
export function windowWorkspace(w: Pick<TabWindow, "tabs" | "active">): Workspace {
  return { version: 1, tabs: w.tabs, active: w.active ?? w.tabs[0]?.id ?? null, arrange: "tab" };
}

export function locateRun(ws: Workspace, runId: string): { tabId: string; paneId: string } | null {
  for (const t of ws.tabs) {
    const p = panesOf(t.root).find((x) => x.runId === runId);
    if (p) return { tabId: t.id, paneId: p.id };
  }
  return null;
}

/** 合計1に正規化する。不正値は均等割り。 */
function normSizes(sizes: number[], n: number): number[] {
  const v = sizes.length === n && sizes.every((x) => Number.isFinite(x) && x > 0) ? sizes : Array(n).fill(1);
  const sum = v.reduce((a, b) => a + b, 0);
  return v.map((x) => x / sum);
}

/** 1子のsplitを畳み、同じ向きの入れ子を平坦化し、sizesを正規化する。 */
function normalize(node: LayoutNode): LayoutNode {
  if (node.kind === "pane") return node;
  const children: LayoutNode[] = [];
  const sizes: number[] = [];
  const base = normSizes(node.sizes, node.children.length);
  node.children.forEach((c, i) => {
    if (c.kind === "split" && c.dir === node.dir) {
      const inner = normSizes(c.sizes, c.children.length);
      c.children.forEach((cc, j) => {
        children.push(cc);
        sizes.push(base[i] * inner[j]);
      });
    } else {
      children.push(c);
      sizes.push(base[i]);
    }
  });
  if (children.length === 1) return children[0];
  return { ...node, children, sizes: normSizes(sizes, children.length) };
}

function replacePane(node: LayoutNode, paneId: string, f: (p: PaneNode) => LayoutNode): LayoutNode {
  if (node.kind === "pane") return node.id === paneId ? f(node) : node;
  let changed = false;
  const children = node.children.map((c) => {
    const n = replacePane(c, paneId, f);
    if (n !== c) changed = true;
    return n;
  });
  return changed ? normalize({ ...node, children }) : node;
}

/** ペインを取り除く。空いた幅は隣のペイン（直前、先頭なら直後）へ返し、ほかの大きさは変えない。 */
function removePane(node: LayoutNode, paneId: string): LayoutNode | null {
  if (node.kind === "pane") return node.id === paneId ? null : node;
  const base = normSizes(node.sizes, node.children.length);
  const children: LayoutNode[] = [];
  const sizes: number[] = [];
  let changed = false;
  let freed = -1;
  node.children.forEach((c, i) => {
    const n = removePane(c, paneId);
    if (n !== c) changed = true;
    if (n) {
      children.push(n);
      sizes.push(base[i]);
    } else freed = i;
  });
  if (!changed) return node;
  if (children.length === 0) return null;
  if (freed >= 0) {
    const to = freed > 0 ? freed - 1 : 0;
    sizes[to] += base[freed];
  }
  return normalize({ ...node, children, sizes });
}

function updateTab(ws: Workspace, tabId: string, f: (t: Tab) => Tab): Workspace {
  let changed = false;
  const tabs = ws.tabs.map((t) => {
    if (t.id !== tabId) return t;
    const n = f(t);
    if (n !== t) changed = true;
    return n;
  });
  return changed ? { ...ws, tabs } : ws;
}

export function addTab(ws: Workspace, runId: string | null): Workspace {
  if (runId) {
    const loc = locateRun(ws, runId);
    if (loc) return focusPane(ws, loc.tabId, loc.paneId);
  }
  const p = pane(runId);
  const tab: Tab = { id: newId("t"), root: p, focus: p.id, zoom: null };
  const idx = ws.tabs.findIndex((t) => t.id === ws.active);
  const tabs = [...ws.tabs];
  tabs.splice(idx < 0 ? tabs.length : idx + 1, 0, tab);
  return { ...ws, tabs, active: tab.id };
}

/** ペインを分割し、新しいペインへフォーカスする。上限を超えるときは新しいタブにする。 */
export function splitPane(ws: Workspace, tabId: string, paneId: string, dir: Dir, runId: string | null): Workspace {
  const tab = ws.tabs.find((t) => t.id === tabId);
  if (!tab || !panesOf(tab.root).some((p) => p.id === paneId)) return ws;
  if (runId) {
    const loc = locateRun(ws, runId);
    if (loc) return focusPane(ws, loc.tabId, loc.paneId);
  }
  if (panesOf(tab.root).length >= MAX_PANES_PER_TAB) return addTab({ ...ws, active: tabId }, runId);
  const n = pane(runId);
  const root = replacePane(tab.root, paneId, (p) => ({ kind: "split", id: newId("s"), dir, children: [p, n], sizes: [0.5, 0.5] }));
  return { ...updateTab(ws, tabId, (t) => ({ ...t, root, focus: n.id, zoom: null })), active: tabId };
}

export function closeTab(ws: Workspace, tabId: string): Workspace {
  const idx = ws.tabs.findIndex((t) => t.id === tabId);
  if (idx < 0) return ws;
  const tabs = ws.tabs.filter((t) => t.id !== tabId);
  const active = ws.active === tabId ? (tabs[idx] ?? tabs[idx - 1] ?? null)?.id ?? null : ws.active;
  return { ...ws, tabs, active };
}

export function closePane(ws: Workspace, tabId: string, paneId: string): Workspace {
  const tab = ws.tabs.find((t) => t.id === tabId);
  if (!tab) return ws;
  const order = panesOf(tab.root);
  const idx = order.findIndex((p) => p.id === paneId);
  if (idx < 0) return ws;
  const root = removePane(tab.root, paneId);
  if (!root) return closeTab(ws, tabId);
  const rest = panesOf(root);
  let focus = tab.focus;
  if (focus === paneId || !rest.some((p) => p.id === focus)) {
    const near = order[idx - 1] ?? order[idx + 1];
    focus = rest.some((p) => p.id === near?.id) ? near.id : rest[0].id;
  }
  const zoom = tab.zoom && tab.zoom !== paneId && rest.some((p) => p.id === tab.zoom) ? tab.zoom : null;
  return updateTab(ws, tabId, (t) => ({ ...t, root, focus, zoom }));
}

// ---- 閉じたタブ・ペインを開き直す（DEC-20261223-reopen-closed-tabs） ----

/** 閉じたタブ・ペインの控え。閉じる前のタブの形をそのまま持つ */
export interface ClosedPanes {
  tab: Tab;
  /** タブの並びの中の位置 */
  index: number;
  /** 閉じたペイン（閉じる操作の対象。残したペインは含まない） */
  paneIds: string[];
}

/** 開き直せるペインか。シェル・エディタは閉じたときに終了しているので戻せない。空のペインは戻す意味がない */
function reopenable(p: PaneNode): boolean {
  return !!p.runId || !!p.view;
}

/** 閉じる前に控えを作る。開き直せるペインが1つもなければ null */
export function closedPanes(ws: Workspace, tabId: string, paneIds: string[]): ClosedPanes | null {
  const index = ws.tabs.findIndex((t) => t.id === tabId);
  if (index < 0) return null;
  const tab = ws.tabs[index];
  if (!panesOf(tab.root).some((p) => paneIds.includes(p.id) && reopenable(p))) return null;
  return { tab, index, paneIds };
}

/** ペインを除いた形。残るものがなければ null */
function pruned(root: LayoutNode, drop: (p: PaneNode) => boolean): LayoutNode | null {
  let next: LayoutNode | null = root;
  for (const p of panesOf(root)) if (next && drop(p)) next = removePane(next, p.id);
  return next;
}

/**
 * 控えから開き直す。元のタブが残っていて閉じたあとに形が変わっていなければ、元の分割の位置へ戻す。
 * そうでなければ、閉じたペインだけのタブを元の並びの位置に作る。
 * すでに表示しているセッション（別ウィンドウを含む）は戻さない（1つの端末は1か所にだけ表示する）。戻すものがなければ null
 */
export function reopenPanes(ws: Workspace, c: ClosedPanes): Workspace | null {
  const shownRuns = new Set([...allRunIds(ws), ...windowsOf(ws).flatMap((w) => allRunIds(windowWorkspace(w)))]);
  const closed = (p: PaneNode) => c.paneIds.includes(p.id);
  const lost = (p: PaneNode) => closed(p) && (!reopenable(p) || (!!p.runId && shownRuns.has(p.runId)));
  const back = panesOf(c.tab.root).filter((p) => closed(p) && !lost(p));
  if (back.length === 0) return null;
  const focus = (back.find((p) => p.id === c.tab.focus) ?? back[0]).id;
  const cur = ws.tabs.find((t) => t.id === c.tab.id);
  if (cur) {
    const kept = panesOf(c.tab.root).filter((p) => !closed(p));
    const now = panesOf(cur.root);
    const root = pruned(c.tab.root, lost);
    if (root && now.length === kept.length && now.every((p, i) => p.id === kept[i].id)) {
      // 残っていたペインは今の中身を使う（閉じたあとにページを移っていても巻き戻さない）
      const merged = now.reduce<LayoutNode>((n, p) => replacePane(n, p.id, () => p), root);
      return { ...updateTab(ws, cur.id, (t) => ({ ...t, root: merged, focus, zoom: null })), active: cur.id };
    }
  }
  const root = pruned(c.tab.root, (p) => !back.includes(p));
  if (!root) return null;
  const tab: Tab = { id: cur ? newId("t") : c.tab.id, root, focus, zoom: null };
  const tabs = [...ws.tabs];
  tabs.splice(Math.min(cur ? ws.tabs.indexOf(cur) + 1 : c.index, tabs.length), 0, tab);
  return { ...ws, tabs, active: tab.id };
}

export function closeFocused(ws: Workspace): Workspace {
  const t = activeTab(ws);
  return t ? closePane(ws, t.id, t.focus) : ws;
}

export function focusPane(ws: Workspace, tabId: string, paneId: string): Workspace {
  const tab = ws.tabs.find((t) => t.id === tabId);
  if (!tab || !panesOf(tab.root).some((p) => p.id === paneId)) return ws;
  if (ws.active === tabId && tab.focus === paneId && (!tab.zoom || tab.zoom === paneId)) return ws;
  const zoom = tab.zoom && tab.zoom !== paneId ? null : tab.zoom;
  return { ...updateTab(ws, tabId, (t) => ({ ...t, focus: paneId, zoom })), active: tabId };
}

/** 表示中のrunを別のrunに差し替える（再開したとき。DEC-20261201-resume-interrupted-sessions）。選んでいるタブ・ペインは変えない。差し替え先が既に表示中なら何もしない */
export function replaceRuns(ws: Workspace, to: Record<string, string>): Workspace {
  let next = ws;
  for (const [from, run] of Object.entries(to)) {
    const at = locateRun(next, from);
    if (!at || locateRun(next, run)) continue;
    next = updateTab(next, at.tabId, (t) => ({ ...t, root: replacePane(t.root, at.paneId, (p) => ({ ...p, runId: run })) }));
  }
  return next;
}

/** ペインにrunを割り当てる。別のペインに表示中なら、そのペインを閉じて移す。 */
export function setPaneRun(ws: Workspace, tabId: string, paneId: string, runId: string | null): Workspace {
  let next = ws;
  if (runId) {
    const loc = locateRun(next, runId);
    if (loc && loc.paneId === paneId) return focusPane(next, tabId, paneId);
    if (loc) next = closePane(next, loc.tabId, loc.paneId);
  }
  const tab = next.tabs.find((t) => t.id === tabId);
  if (!tab || !panesOf(tab.root).some((p) => p.id === paneId)) return addTab(next, runId);
  const root = replacePane(tab.root, paneId, (p) => ({ kind: "pane", id: p.id, runId }));
  return { ...updateTab(next, tabId, (t) => ({ ...t, root, focus: paneId })), active: tabId };
}

/** ペインにシェルを割り当てる（runの表示は外れる。runのCLIは止めない）。 */
export function setPaneShell(ws: Workspace, tabId: string, paneId: string, shell: ShellRef): Workspace {
  const loc = locateShell(ws, shell.id);
  if (loc) return focusPane(ws, loc.tabId, loc.paneId);
  const tab = ws.tabs.find((t) => t.id === tabId);
  if (!tab || !panesOf(tab.root).some((p) => p.id === paneId)) return openShell(ws, shell, "tab");
  const root = replacePane(tab.root, paneId, (p) => ({ kind: "pane", id: p.id, runId: null, shell }));
  return { ...updateTab(ws, tabId, (t) => ({ ...t, root, focus: paneId })), active: tabId };
}

/**
 * シェルを開く。auto：フォーカス中の空きペインがあればそこ、なければフォーカス中のペインの下に分割
 * （上限やタブがないときは新しいタブ）。
 */
export function openShell(ws: Workspace, shell: ShellRef, where: OpenWhere = "auto"): Workspace {
  const loc = locateShell(ws, shell.id);
  if (loc) return focusPane(ws, loc.tabId, loc.paneId);
  const t = activeTab(ws);
  const fp = focusedPane(ws);
  if (t && fp && isEmptyPane(fp) && (where === "auto" || where === "col" || where === "row")) return setPaneShell(ws, t.id, fp.id, shell);
  if (where === "tab" || !t) {
    const p = pane(null, shell);
    const tab: Tab = { id: newId("t"), root: p, focus: p.id, zoom: null };
    const idx = ws.tabs.findIndex((x) => x.id === ws.active);
    const tabs = [...ws.tabs];
    tabs.splice(idx < 0 ? tabs.length : idx + 1, 0, tab);
    return { ...ws, tabs, active: tab.id };
  }
  if (panesOf(t.root).length >= MAX_PANES_PER_TAB) return openShell(ws, shell, "tab");
  const dir: Dir = where === "row" ? "row" : "col";
  const n = pane(null, shell);
  const root = replacePane(t.root, t.focus, (p) => ({ kind: "split", id: newId("s"), dir, children: [p, n], sizes: [0.5, 0.5] }));
  return { ...updateTab(ws, t.id, (x) => ({ ...x, root, focus: n.id, zoom: null })), active: t.id };
}

/** 会話を開く場所に使えるペイン：ページ、またはタスクの表示（DEC-20261205-reopen-in-origin-pane・DEC-20261205-resume-in-previous-view） */
export function isSessionSource(p: PaneNode | null | undefined): boolean {
  return p?.view?.type === "page" || p?.view?.type === "task";
}

/**
 * ページ内の操作はそのペインに開く。すでに表示中の会話は移動だけにし、明示したタブ・分割は優先する。
 * continues：再開した会話の前のrun（新しい順）。表示中ならそのペインで続ける（同じ会話を2つ並べない。DEC-20261205-resume-in-previous-view）
 */
export function openRun(ws: Workspace, runId: string, where: OpenWhere = "auto", into?: { tabId: string; paneId: string } | null, continues: string[] = []): Workspace {
  const loc = locateRun(ws, runId);
  if (loc) return focusPane(ws, loc.tabId, loc.paneId);
  const t = activeTab(ws);
  if (where === "auto") {
    for (const prev of continues) {
      const at = locateRun(ws, prev);
      if (at) return setPaneRun(ws, at.tabId, at.paneId, runId);
    }
    const source = into ? findPane(ws, into.paneId) : null;
    // 起動を待つ間に閉じたり、会話・シェルへ替えたりしたペインは置き換えない。
    if (source && source.tab.id === into?.tabId && isSessionSource(source.pane)) {
      return focusPane(setPaneRun(ws, source.tab.id, source.pane.id, runId), source.tab.id, source.pane.id);
    }
    const fp = focusedPane(ws);
    if (t && fp && isEmptyPane(fp)) return setPaneRun(ws, t.id, fp.id, runId);
    return addTab(ws, runId);
  }
  if (where === "tab" || !t) return addTab(ws, runId);
  return splitPane(ws, t.id, t.focus, where, runId);
}

export function activateTab(ws: Workspace, tabId: string): Workspace {
  return ws.tabs.some((t) => t.id === tabId) && ws.active !== tabId ? { ...ws, active: tabId } : ws;
}

export function cycleTab(ws: Workspace, delta: number): Workspace {
  if (ws.tabs.length === 0) return ws;
  const idx = Math.max(0, ws.tabs.findIndex((t) => t.id === ws.active));
  const n = ws.tabs.length;
  return activateTab(ws, ws.tabs[(((idx + delta) % n) + n) % n].id);
}

/** 0始まり。8（⌘9）は最後のタブ。 */
export function activateIndex(ws: Workspace, i: number): Workspace {
  if (ws.tabs.length === 0) return ws;
  const t = i >= 8 ? ws.tabs[ws.tabs.length - 1] : ws.tabs[i];
  return t ? activateTab(ws, t.id) : ws;
}

export function moveTab(ws: Workspace, tabId: string, toIndex: number): Workspace {
  const from = ws.tabs.findIndex((t) => t.id === tabId);
  if (from < 0) return ws;
  const tabs = [...ws.tabs];
  const [t] = tabs.splice(from, 1);
  const to = Math.max(0, Math.min(tabs.length, toIndex));
  if (to === from) return ws;
  tabs.splice(to, 0, t);
  return { ...ws, tabs };
}

/** タブをすき間へ動かす。gap は gap 番目のタブの前（tabs.length は末尾）。DEC-20261204-drag-pages-to-tabs */
export function moveTabToGap(ws: Workspace, tabId: string, gap: number): Workspace {
  const from = ws.tabs.findIndex((t) => t.id === tabId);
  if (from < 0) return ws;
  return moveTab(ws, tabId, gap > from ? gap - 1 : gap);
}

/** 新しいタブで開き、そのタブをすき間へ置く（タブバーのすき間へのドロップ。DEC-20261204-drag-pages-to-tabs） */
export function openViewAtGap(ws: Workspace, view: ViewRef, gap: number): Workspace {
  const next = openView(ws, view, "tab");
  const added = next.tabs.find((t) => t.id === next.active);
  if (!added || ws.tabs.some((t) => t.id === added.id)) return next;
  const tabs = next.tabs.filter((t) => t !== added);
  tabs.splice(Math.max(0, Math.min(tabs.length, gap)), 0, added);
  return { ...next, tabs };
}

/**
 * タブに足す（タブの上へのドロップ。DEC-20261204-drag-pages-to-tabs）。同じものがそのタブにあればそこへ移る →
 * 空のペイン（フォーカス中を先に）に入れる → タブの右端に分割。ペインが上限なら、そのタブのすぐ右に新しいタブで開く。
 */
export function addViewToTab(ws: Workspace, view: ViewRef, tabId: string): Workspace {
  const i = ws.tabs.findIndex((t) => t.id === tabId);
  if (i < 0) return ws;
  const tab = ws.tabs[i];
  const ps = panesOf(tab.root);
  const same = ps.find((p) => p.view && viewKey(p.view) === viewKey(view));
  if (same) return focusPane(ws, tab.id, same.id);
  const empty = ps.find((p) => p.id === tab.focus && isEmptyPane(p)) ?? ps.find(isEmptyPane);
  if (empty) return focusPane(setPaneView(ws, tab.id, empty.id, view), tab.id, empty.id);
  if (ps.length >= MAX_PANES_PER_TAB) return openViewAtGap(ws, view, i + 1);
  const n: PaneNode = { kind: "pane", id: newId("p"), runId: null, view };
  const root = appendRight(tab.root, n);
  return { ...updateTab(ws, tab.id, (t) => ({ ...t, root, focus: n.id, zoom: null })), active: tab.id };
}

/** 右端にペインを足す。横の分割なら、いまの比率のまま1つ分の幅を空ける */
function appendRight(root: LayoutNode, n: PaneNode): LayoutNode {
  if (root.kind === "split" && root.dir === "row") {
    const k = root.children.length;
    const sizes = normSizes(root.sizes, k).map((s) => (s * k) / (k + 1));
    return { ...root, children: [...root.children, n], sizes: [...sizes, 1 / (k + 1)] };
  }
  return { kind: "split", id: newId("s"), dir: "row", children: [root, n], sizes: [0.5, 0.5] };
}

export function toggleZoom(ws: Workspace): Workspace {
  const t = activeTab(ws);
  if (!t || panesOf(t.root).length < 2) return ws;
  return updateTab(ws, t.id, (x) => ({ ...x, zoom: x.zoom ? null : x.focus }));
}

/** 隣り合う2つの区画の境界を動かす（合計は保つ。最小幅で止める）。 */
export function resizeSizes(sizes: number[], index: number, delta: number, min = MIN_FRACTION): number[] {
  if (index < 0 || index + 1 >= sizes.length) return sizes;
  const a = sizes[index];
  const b = sizes[index + 1];
  const total = a + b;
  const lo = Math.min(min, total / 2);
  const na = Math.max(lo, Math.min(total - lo, a + delta));
  const out = [...sizes];
  out[index] = na;
  out[index + 1] = total - na;
  return out;
}

export function setSplitSizes(ws: Workspace, tabId: string, splitId: string, sizes: number[]): Workspace {
  const walk = (n: LayoutNode): LayoutNode => {
    if (n.kind === "pane") return n;
    if (n.id === splitId) return { ...n, sizes: normSizes(sizes, n.children.length) };
    let changed = false;
    const children = n.children.map((c) => {
      const x = walk(c);
      if (x !== c) changed = true;
      return x;
    });
    return changed ? { ...n, children } : n;
  };
  return updateTab(ws, tabId, (t) => {
    const root = walk(t.root);
    return root === t.root ? t : { ...t, root };
  });
}

/** 各ペインの位置（0..1の正規化座標）。 */
export function rects(node: LayoutNode, r: Rect = { x: 0, y: 0, w: 1, h: 1 }, out: Record<string, Rect> = {}): Record<string, Rect> {
  if (node.kind === "pane") {
    out[node.id] = r;
    return out;
  }
  const sizes = normSizes(node.sizes, node.children.length);
  let off = 0;
  node.children.forEach((c, i) => {
    const s = sizes[i];
    const cr = node.dir === "row" ? { x: r.x + r.w * off, y: r.y, w: r.w * s, h: r.h } : { x: r.x, y: r.y + r.h * off, w: r.w, h: r.h * s };
    rects(c, cr, out);
    off += s;
  });
  return out;
}

/** フォーカス中のペインから見て、指定方向で最も近いペイン。 */
export function neighbor(ws: Workspace, dir: FocusDir): string | null {
  const t = activeTab(ws);
  if (!t || t.zoom) return null;
  const all = rects(t.root);
  const cur = all[t.focus];
  if (!cur) return null;
  const eps = 1e-6;
  let best: { id: string; dist: number; overlap: number } | null = null;
  for (const [id, c] of Object.entries(all)) {
    if (id === t.focus) continue;
    let dist: number;
    let overlap: number;
    if (dir === "left" || dir === "right") {
      dist = dir === "right" ? c.x - (cur.x + cur.w) : cur.x - (c.x + c.w);
      overlap = Math.min(cur.y + cur.h, c.y + c.h) - Math.max(cur.y, c.y);
    } else {
      dist = dir === "down" ? c.y - (cur.y + cur.h) : cur.y - (c.y + c.h);
      overlap = Math.min(cur.x + cur.w, c.x + c.w) - Math.max(cur.x, c.x);
    }
    if (dist < -eps || overlap <= eps) continue;
    if (!best || dist < best.dist - eps || (Math.abs(dist - best.dist) <= eps && overlap > best.overlap + eps)) best = { id, dist, overlap };
  }
  return best?.id ?? null;
}

export function focusDirection(ws: Workspace, dir: FocusDir): Workspace {
  const t = activeTab(ws);
  const id = neighbor(ws, dir);
  return t && id ? focusPane(ws, t.id, id) : ws;
}

/** 条件に合うペインを閉じる。 */
export function removePanes(ws: Workspace, shouldRemove: (p: PaneNode) => boolean): Workspace {
  let next = ws;
  for (const t of ws.tabs) {
    for (const p of panesOf(t.root)) {
      if (shouldRemove(p)) next = closePane(next, t.id, p.id);
    }
  }
  return next;
}

/**
 * 会話と差分を並べる（DEC-20261129-prepare-diff-review）。同じ対象の差分を表示中ならそのペインを使い、その隣に会話を開く。
 * 会話を表示中なら、その隣に差分を開く。どちらもなければ新しいタブに並べる。受け先は会話。
 */
export function openBeside(ws: Workspace, runId: string, view: Extract<ViewRef, { type: "changes" }>): Workspace {
  const run = locateRun(ws, runId);
  let shown: { tabId: string; paneId: string } | null = null;
  for (const t of ws.tabs) {
    const p = panesOf(t.root).find((p) => p.view && viewKey(p.view) === viewKey(view));
    if (p) shown = { tabId: t.id, paneId: p.id };
    if (p && t.id === ws.active) break;
  }
  if (run && shown) return focusPane(ws, run.tabId, run.paneId);
  if (shown) return splitPane(ws, shown.tabId, shown.paneId, "row", runId);
  const next = run ? focusPane(ws, run.tabId, run.paneId) : addTab(ws, runId);
  const at = locateRun(next, runId)!;
  const opened = openView(next, view, "row");
  return focusPane(opened, at.tabId, at.paneId);
}

/** 会話と同じタブの差分を優先して使う。別タブにしかなければそこへ移り、選んだ差分を必ず見せる。 */
export function openChangeBeside(ws: Workspace, runId: string, view: Extract<ViewRef, { type: "changes" }>, selection: ChangeSelection): Workspace {
  const matches = (w: Workspace) => w.tabs.flatMap((t) => panesOf(t.root)
    .filter((p) => p.view?.type === "changes" && p.view.target === view.target)
    .map((p) => ({ tabId: t.id, paneId: p.id })));
  const run = locateRun(ws, runId);
  const shown = matches(ws);
  const at = shown.find((p) => p.tabId === run?.tabId) ?? shown.find((p) => p.tabId === ws.active) ?? shown[0];
  const next = at ? setChangeSelection(ws, at.paneId, selection) : openBeside(ws, runId, { ...view, selection });
  const diff = at ?? matches(next)[0];
  if (!diff) return next;
  const beside = locateRun(next, runId);
  if (beside?.tabId !== diff.tabId) return focusPane(next, diff.tabId, diff.paneId);
  // 会話への入力先を保ちつつ、最大化で差分が隠れたままにならないようにする。
  return focusPane(updateTab(next, diff.tabId, (t) => t.zoom ? { ...t, zoom: null } : t), beside.tabId, beside.paneId);
}

/** タスクを片付けたときに閉じるペインか（DEC-20261129-prepare-diff-review）。runIds は終了したrunだけを渡す。シェル・エディタは閉じない */
export function paneOfTask(p: PaneNode, t: { taskId: string; runIds: string[]; unitId?: string | null }): boolean {
  if (p.shell) return false;
  if (p.runId) return t.runIds.includes(p.runId);
  const v = p.view;
  if (!v) return false;
  if (v.type === "task") return v.taskId === t.taskId;
  if (v.type === "page") return v.screen === "task" && v.id === t.taskId;
  return t.runIds.some((id) => v.target === `run:${id}`) || (!!t.unitId && v.target === `unit:${t.unitId}`);
}

/** 条件に合うrunのペインを閉じる（終了済みの片付け、存在しないrunの除去）。 */
export function removeRuns(ws: Workspace, shouldRemove: (runId: string) => boolean): Workspace {
  return removePanes(ws, (p) => !!p.runId && shouldRemove(p.runId));
}

/** ペインの場所（タブとペインのID）。 */
export function findPane(ws: Workspace, paneId: string): { tab: Tab; pane: PaneNode } | null {
  for (const t of ws.tabs) {
    const p = panesOf(t.root).find((x) => x.id === paneId);
    if (p) return { tab: t, pane: p };
  }
  return null;
}

// ---- 保存形式の検証（壊れた/古いデータは読み飛ばし、空のワークスペースから始める） ----

function readNode(v: any, seenPanes: Set<string>, seenRuns: Set<string>, depth: number): LayoutNode | null {
  if (!v || typeof v !== "object" || depth > MAX_DEPTH) return null;
  if (v.kind === "pane") {
    let id = typeof v.id === "string" && v.id ? v.id : newId("p");
    if (seenPanes.has(id)) id = newId("p");
    seenPanes.add(id);
    let runId = typeof v.runId === "string" && v.runId ? v.runId : null;
    if (runId && seenRuns.has(runId)) runId = null;
    if (runId) seenRuns.add(runId);
    const sh = v.shell;
    if (!runId && sh && typeof sh.id === "string" && /^sh_/.test(sh.id) && typeof sh.target === "string" && /^(run|project|repo|worktree|unit):./.test(sh.target) && !seenRuns.has(sh.id)) {
      seenRuns.add(sh.id);
      const ref: ShellRef = { id: sh.id, target: sh.target, label: typeof sh.label === "string" ? sh.label.slice(0, 200) : "" };
      if (sh.tool === "editor") ref.tool = "editor";
      return { kind: "pane", id, runId: null, shell: ref };
    }
    const view = readView(v.view);
    if (!runId && !sh && view) return { kind: "pane", id, runId: null, view };
    return { kind: "pane", id, runId };
  }
  if (v.kind === "split" && (v.dir === "row" || v.dir === "col") && Array.isArray(v.children)) {
    const children: LayoutNode[] = [];
    const sizes: number[] = [];
    v.children.forEach((c: unknown, i: number) => {
      const n = readNode(c, seenPanes, seenRuns, depth + 1);
      if (n) {
        children.push(n);
        sizes.push(Array.isArray(v.sizes) ? Number(v.sizes[i]) : 1);
      }
    });
    if (children.length === 0) return null;
    return normalize({ kind: "split", id: typeof v.id === "string" && v.id ? v.id : newId("s"), dir: v.dir, children, sizes });
  }
  return null;
}

function readView(v: any): ViewRef | null {
  if (v && typeof v === "object" && v.type === "page") {
    if (typeof v.screen !== "string" || !isPageScreen(v.screen)) return null;
    const str = (x: unknown, n: number) => (typeof x === "string" ? x.slice(0, n) : "");
    const id = str(v.id, 200);
    if ((v.screen === "project" || v.screen === "task") && !id) return null;
    return { type: "page", screen: v.screen, ...(id ? { id } : {}), label: str(v.label, 200), projectId: str(v.projectId, 200), projectName: str(v.projectName, 200) };
  }
  // ファイル表示はどのプロジェクトかを持たないことがある（対象は target だけで決まる）
  if (v && typeof v === "object" && v.type === "file") {
    const str = (x: unknown, n: number) => (typeof x === "string" ? x.slice(0, n) : "");
    if (typeof v.target !== "string" || !/^(run|project|repo|worktree|unit):.+$/.test(v.target) || typeof v.path !== "string" || !v.path || v.path.length > 1000) return null;
    const back = Array.isArray(v.back) ? v.back.filter((x: unknown) => typeof x === "string" && x.length > 0 && x.length <= 1000).slice(-MAX_FILE_BACK) : [];
    return { type: "file", target: v.target, path: v.path, label: str(v.label, 200) || v.path, projectId: str(v.projectId, 200), projectName: str(v.projectName, 200), ...(back.length ? { back } : {}) };
  }
  if (!v || typeof v !== "object" || typeof v.projectId !== "string" || !v.projectId) return null;
  const meta = { label: typeof v.label === "string" ? v.label.slice(0, 200) : "", projectId: v.projectId, projectName: typeof v.projectName === "string" ? v.projectName.slice(0, 200) : "" };
  if (v.type === "task" && typeof v.taskId === "string" && v.taskId) return { type: "task", taskId: v.taskId, ...meta };
  if (v.type === "changes" && typeof v.target === "string" && /^(run|project|repo|worktree|unit):.+$/.test(v.target)) {
    const s = v.selection;
    const selection: ChangeSelection | null =
      s && typeof s.path === "string" && s.path && ["staged", "unstaged", "untracked", "base"].includes(s.kind)
        ? { path: s.path, kind: s.kind, ...(typeof s.repo === "string" && s.repo ? { repo: s.repo } : {}) }
        : null;
    return { type: "changes", target: v.target, ...meta, ...(selection ? { selection } : {}) };
  }
  return null;
}

export function deserialize(v: unknown): Workspace {
  const ws = emptyWorkspace();
  if (!v || typeof v !== "object" || (v as any).version !== 1 || !Array.isArray((v as any).tabs)) return ws;
  const seenPanes = new Set<string>();
  const seenRuns = new Set<string>();
  const seenTabs = new Set<string>();
  for (const t of (v as any).tabs.slice(0, 50)) {
    const root = readNode(t?.root, seenPanes, seenRuns, 0);
    if (!root) continue;
    const ps = panesOf(root);
    let id = typeof t.id === "string" && t.id ? t.id : newId("t");
    if (seenTabs.has(id)) id = newId("t");
    seenTabs.add(id);
    const focus = ps.some((p) => p.id === t.focus) ? t.focus : ps[0].id;
    const zoom = ps.length > 1 && ps.some((p) => p.id === t.zoom) ? t.zoom : null;
    ws.tabs.push({ id, root, focus, zoom });
  }
  const active = (v as any).active;
  ws.active = ws.tabs.some((t) => t.id === active) ? active : (ws.tabs[0]?.id ?? null);
  const arrange = (v as any).arrange;
  // 旧形式の "manual"（タブ内の並べ替え）はタブ表示として読む
  ws.arrange = ARRANGES.includes(arrange) ? arrange : "tab";
  // 別ウィンドウ（DEC-20261218-tab-windows）。メインと同じ run・ペインは二重に持たない（先に読んだメインが優先）
  const wins = Array.isArray((v as any).windows) ? (v as any).windows.slice(0, MAX_TAB_WINDOWS) : [];
  const seenWins = new Set<string>();
  for (const w of wins) {
    if (!w || typeof w.id !== "string" || !w.id || seenWins.has(w.id) || !Array.isArray(w.tabs)) continue;
    const tabs: Tab[] = [];
    for (const t of w.tabs.slice(0, 50)) {
      const root = readNode(t?.root, seenPanes, seenRuns, 0);
      if (!root) continue;
      const ps = panesOf(root);
      let id = typeof t.id === "string" && t.id ? t.id : newId("t");
      if (seenTabs.has(id)) id = newId("t");
      seenTabs.add(id);
      tabs.push({ id, root, focus: ps.some((p) => p.id === t.focus) ? t.focus : ps[0].id, zoom: ps.length > 1 && ps.some((p) => p.id === t.zoom) ? t.zoom : null });
    }
    if (tabs.length === 0) continue;
    seenWins.add(w.id);
    const b = w.bounds;
    const bounds = b && [b.x, b.y, b.w, b.h].every((n: unknown) => typeof n === "number" && Number.isFinite(n)) && b.w > 0 && b.h > 0 ? { x: b.x, y: b.y, w: b.w, h: b.h } : null;
    (ws.windows ??= []).push({ id: w.id, tabs, active: tabs.some((t) => t.id === w.active) ? w.active : tabs[0].id, bounds });
  }
  const ov = (v as any).overview;
  const okSizes = (x: unknown): x is number[] => Array.isArray(x) && x.length > 0 && x.length <= MAX_OVERVIEW_TABS && x.every((n) => typeof n === "number" && Number.isFinite(n) && n > 0);
  if (ov && okSizes(ov.cols) && okSizes(ov.rows)) ws.overview = { cols: [...ov.cols], rows: [...ov.rows] };
  return ws;
}
