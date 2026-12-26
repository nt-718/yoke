// ワークスペースの操作（メニュー・ショートカット・コマンドパレット共通）。
import { call, errorMessage } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import * as L from "./layout";
import { openFilePicker } from "../viewer/filePickerStore";
import { baseName } from "../viewer/model";
import { useDrafts } from "../../shared/drafts";
import * as reg from "../terminal/registry";
import { editorAt, isProjectEditor, type EditorInfo } from "../projects/editorPlaces";
import { closePanes, newEmptyPane, openRunInWorkspace, reopenClosed, useWorkspace, wsApply } from "./store";
import { tr } from "../../shared/i18n";
import { openFind } from "../find/store";
import { cyclePageTabs, focusScreenSearch } from "../../shared/listnav";
import { toggleHints } from "../hints/Hints";
import { currentWindowId } from "./windows";
import { sameTurn, turns, type ActiveWork, type Turn } from "../executions/active";
import { closeSheet, openWork, useWorkSheets } from "../executions/sheet";

export type WsCommand =
  | "new-tab"
  | "split-row"
  | "split-col"
  | "zoom"
  | "next-tab"
  | "prev-tab"
  | "move-tab-left"
  | "move-tab-right"
  | "next-page-tab"
  | "prev-page-tab"
  | "hints"
  | "next-attention"
  | "close"
  | "close-ended"
  | "reopen-closed"
  | "shell"
  | "editor"
  | "view-file"
  | "find";

function modalOpen(): boolean {
  return !!document.querySelector('.modal, [role="dialog"]');
}

export function openViewInWorkspace(view: L.ViewRef, where: L.OpenWhere = "auto", from?: { tabId: string; paneId: string }) {
  wsApply((ws) => L.openView(from ? L.focusPane(ws, from.tabId, from.paneId) : ws, view, where));
}

export function runWsCommand(cmd: WsCommand) {
  const ui = useUi.getState();
  switch (cmd) {
    case "new-tab":
      newEmptyPane("tab");
      break;
    case "split-row":
    case "split-col":
      newEmptyPane(cmd === "split-row" ? "row" : "col");
      break;
    case "zoom":
      wsApply(L.toggleZoom);
      break;
    case "next-tab":
    case "prev-tab":
      wsApply((ws) => L.cycleTab(ws, cmd === "next-tab" ? 1 : -1));
      break;
    case "move-tab-left":
    case "move-tab-right":
      // タブの並べ替え（ドラッグと同じ。DEC-20261206-keyboard-only-operation）
      wsApply((ws) => L.moveTab(ws, ws.active ?? "", ws.tabs.findIndex((t) => t.id === ws.active) + (cmd === "move-tab-right" ? 1 : -1)));
      break;
    case "next-page-tab":
    case "prev-page-tab": {
      // ページの中のタブ（ライブラリ・設定など。DEC-20261206-keyboard-only-operation）。ダイアログ → フォーカスのあるタブの並び → フォーカス中のペイン
      const delta = cmd === "next-page-tab" ? 1 : -1;
      const modals = document.querySelectorAll<HTMLElement>('.modal, [role="dialog"]');
      const active = document.activeElement?.closest('.tabs[role="tablist"]')?.parentElement ?? null;
      const id = L.focusedPane(useWorkspace.getState().ws)?.id;
      const pane = id ? document.querySelector<HTMLElement>(`[data-pane-id="${CSS.escape(id)}"]`) : null;
      const scope = modals.length ? modals[modals.length - 1] : active ?? pane;
      if (scope) cyclePageTabs(scope, delta);
      break;
    }
    case "hints":
      toggleHints();
      break;
    case "next-attention":
      void jumpToNextAttention();
      break;
    case "find":
      // チャット・端末の検索（DEC-20261201-chat-terminal-search）。ほかの画面では、その画面の検索欄へ
      if (document.querySelector(".modal")) break;
      if (!openFind(L.focusedPane(useWorkspace.getState().ws)?.id ?? null)) focusScreenSearch();
      break;
    case "close-ended":
      void closeEndedPanes();
      break;
    case "reopen-closed":
      // 最後に閉じたタブ・ペイン（DEC-20261223-reopen-closed-tabs）。シェル・エディタは閉じたときに終了しているので戻さない
      if (!reopenClosed()) ui.toast("info", tr("開き直せるタブはありません（シェルとエディタは、閉じると終了するため戻せません）", "No closed tab to reopen (shells and editors exit when closed, so they can't be restored)"));
      break;
    case "close": {
      // ワークスペース表示中はペイン（最後の1つならタブ）を閉じる。CLIは停止しない（シェルは終了する）。
      const ws = useWorkspace.getState().ws;
      const t = L.activeTab(ws);
      if (t && !modalOpen()) void requestClosePanes(t.id, [t.focus]);
      else if (!modalOpen()) {
        // 別ウィンドウ（DEC-20261218-tab-windows）は閉じる（タブがあればメインへ戻る）。メインは隠す
        const win = currentWindowId();
        call(win ? "tab_window_close" : "window_hide", win ? { id: win } : undefined).catch(() => {});
      }
      break;
    }
    case "view-file": {
      // フォーカス中のペインの作業フォルダ。なければサイドメニューで選んでいるプロジェクト
      const target = paneTarget(L.focusedPane(useWorkspace.getState().ws)) ?? (ui.selectedProjectId && ui.selectedProjectId !== "__all__" ? `project:${ui.selectedProjectId}` : null);
      if (target) openFilePicker(target);
      else ui.toast("info", tr("先にプロジェクトを選ぶか、セッションを開いてください", "Select a project or open a session first"));
      break;
    }
    case "shell":
    case "editor": {
      // フォーカス中のペインの作業フォルダでシェル・エディタを右に開く。シェルは同じタブにあればそこへ移る（DEC-20261212-shell-beside-chat）
      const target = paneTarget(L.focusedPane(useWorkspace.getState().ws));
      if (target) void (cmd === "shell" ? openShellBeside(target) : openEditorFor(target, "row"));
      else {
        newEmptyPane("tab");
        ui.toast("info", tr(`${cmd === "shell" ? "シェル" : "エディタ"}を開く作業フォルダを選んでください`, `Choose a folder to open the ${cmd === "shell" ? "shell" : "editor"} in`));
      }
      break;
    }
  }
}

/** フォーカス中のペインが、会話か、決める画面（会話に重ねたものか、タスクの画面）か */
export function focusedTurn(): Turn | null {
  const pane = L.focusedPane(useWorkspace.getState().ws);
  const sheet = pane?.runId ? useWorkSheets.getState().open[pane.runId] : null;
  if (sheet) return { kind: "task", id: sheet.taskId };
  if (pane?.runId) return { kind: "run", id: pane.runId };
  const v = pane?.view;
  const task = v?.type === "task" ? v.taskId : v?.type === "page" && v.screen === "task" ? v.id : null;
  return task ? { kind: "task", id: task } : null;
}

/** 会話ならその会話へ、任せたことの問いなら、決める画面へ */
export function openTurn(t: Turn) {
  if (t.kind === "run") {
    // 承認・入力は会話の側で答える。進み具合を重ねていれば閉じて見せる
    closeSheet(t.id);
    openRunInWorkspace(t.id);
  } else openWork({ taskId: t.id, parentRunId: t.parentRunId });
}

/**
 * あなたの番のものへ順に移動する。
 * 優先順：承認待ち・入力待ち・任せたことの問い（古い順）→ エラー → 応答終了（次の指示待ち、古い順）。
 */
export async function jumpToNextAttention() {
  const ui = useUi.getState();
  try {
    const [att, live, work] = await Promise.all([
      call<any[]>("attention_list", { includeClosed: false }),
      call<any[]>("session_list", { filter: { liveOnly: true } }),
      call<ActiveWork[]>("executions_active"),
    ]);
    const order = turns(work, att, live);
    if (order.length === 0) {
      ui.toast("info", tr("あなたの対応を待っているものはありません", "Nothing needs your attention"));
      return;
    }
    const cur = focusedTurn();
    openTurn(order[(order.findIndex((t) => sameTurn(t, cur)) + 1) % order.length]);
  } catch (e) {
    ui.toast("error", errorMessage(e));
  }
}

/** 稼働していないrun（終了・起動失敗・再起動前）と終了したシェルのペインをまとめて閉じる。 */
export async function closeEndedPanes() {
  const ws0 = useWorkspace.getState().ws;
  const ids = L.allRunIds(ws0);
  const shellIds = L.allShellIds(ws0);
  if (ids.length === 0 && shellIds.length === 0) return;
  try {
    const [rows, shells] = await Promise.all([
      ids.length ? call<any[]>("session_list", { filter: { runIds: ids } }) : Promise.resolve([]),
      shellIds.length ? call<any[]>("shell_list", { ids: shellIds }) : Promise.resolve([]),
    ]);
    const live = new Set(rows.filter((r) => ["starting", "running", "stopping"].includes(r.processState)).map((r) => r.runId));
    const liveShells = new Set(shells.filter((s) => s.live).map((s) => s.id));
    const ended = (p: L.PaneNode) => (!!p.runId && ids.includes(p.runId) && !live.has(p.runId)) || (!!p.shell && shellIds.includes(p.shell.id) && !liveShells.has(p.shell.id));
    // タブごとに閉じる（⇧⌘T でタブ単位に開き直せるように。DEC-20261223-reopen-closed-tabs）
    for (const t of useWorkspace.getState().ws.tabs) {
      const gone = L.panesOf(t.root).filter(ended).map((p) => p.id);
      if (gone.length) closePanes(t.id, gone);
    }
  } catch (e) {
    useUi.getState().toast("error", errorMessage(e));
  }
}

/**
 * 右パネルで選んだ変更ファイルを、セッションの右の「変更」ペインで見せる（DEC-20261205-right-panel-and-changes-pane）。
 * 会話と同じタブの「変更」ペインを優先して使う。別タブにしかなければそこへ移る。
 */
export function showChangeBeside(runId: string, c: { target: string; label: string; projectId: string; projectName: string }, selection: L.ChangeSelection) {
  wsApply((ws) => L.openChangeBeside(ws, runId, { type: "changes", ...c }, selection));
}

/** 起動したセッションと差分を並べて見せる（DEC-20261129-prepare-diff-review） */
export function showRunWithChanges(runId: string, c: { target: string; label: string; projectId: string; projectName: string }) {
  wsApply((ws) => L.openBeside(ws, runId, { type: "changes", ...c }));
}

/**
 * アーカイブしたタスクの表示を片付ける（DEC-20261129-prepare-diff-review）。閉じるのは、終了したセッション・その差分やファイル・タスク詳細だけ。
 * 稼働中のセッション、シェル・エディタ、未保存のタスクは残す。閉じた数を返す。
 */
export async function closeTaskPanes(taskId: string, removedUnitId: string | null): Promise<number> {
  const rows = await call<any[]>("session_list", { filter: { taskId } });
  const runIds = rows.filter((r) => !["starting", "running", "stopping"].includes(r.processState)).map((r) => r.runId);
  const st = useWorkspace.getState();
  const gone = (p: L.PaneNode) => L.paneOfTask(p, { taskId, runIds, unitId: removedUnitId }) && !st.taskDrafts[p.id]?.dirty;
  const n = st.ws.tabs.flatMap((t) => L.panesOf(t.root)).filter(gone).length;
  if (n) wsApply((ws) => L.removePanes(ws, gone));
  return n;
}

/** ペインの作業フォルダ（シェル・エディタを開く対象）。 */
export function paneTarget(fp: L.PaneNode | null | undefined): string | null {
  if (!fp) return null;
  if (fp.runId) return `run:${fp.runId}`;
  if (fp.shell) return fp.shell.target;
  if (fp.view?.type === "changes" || fp.view?.type === "file") return fp.view.target;
  if (fp.view) return `project:${fp.view.projectId}`;
  return null;
}

/** 作業フォルダでユーザーのエディタ（nvim/vim）を開き、ワークスペースに置く（DEC-20261127-editor-pane）。path は作業フォルダからの相対パス。 */
export async function openEditorFor(target: string, where: L.OpenWhere = "row", into?: { tabId: string; paneId: string }, path?: string, line?: number) {
  try {
    await openEditorPane(target, where, into, path, line);
  } catch (e) {
    useUi.getState().toast("error", errorMessage(e));
  }
}

/** openEditorFor の本体（失敗を呼び出し側で扱う）。ペインのIDを返す */
export async function openEditorPane(target: string, where: L.OpenWhere, into?: { tabId: string; paneId: string }, path?: string, line?: number): Promise<string> {
  const v = await call<any>("editor_open", { target, rows: 30, cols: 100, path: path ?? null, line: line ?? null });
  const ref: L.ShellRef = { id: v.id, target: v.target, label: v.label, tool: "editor" };
  wsApply((ws) => (into ? L.setPaneShell(ws, into.tabId, into.paneId, ref) : L.openShell(ws, ref, where)));
  return v.id;
}

/**
 * 作業フォルダのファイルをyokeのエディタで開く。同じ作業フォルダでnvimが開いていればそこで開いてペインへ移り、
 * なければ新しいエディタのペインを右に開く。
 */
export async function openFileInEditor(target: string, path: string, line?: number) {
  try {
    await openFileInEditorPane(target, path, line);
  } catch (e) {
    useUi.getState().toast("error", errorMessage(e));
  }
}

/** openFileInEditor の本体（失敗を呼び出し側で扱う）。開いたペインのIDを返す */
export async function openFileInEditorPane(target: string, path: string, line?: number, where: L.OpenWhere = "row"): Promise<string | null> {
  const r = await call<any>("editor_open_file", { target, path, line: line ?? null });
  if (!r.opened) return openEditorPane(target, where, undefined, path, line);
  if (!r.shellId) return null;
  const loc = L.locateShell(useWorkspace.getState().ws, r.shellId);
  if (loc) wsApply((ws) => L.focusPane(ws, loc.tabId, loc.paneId));
  else {
    // プロジェクトの「エディタ」タブで開いているもの（DEC-20261129-project-page-editor）：ワークスペースのペインへ移す
    const [s] = await call<any[]>("shell_list", { ids: [r.shellId] });
    if (!s) return r.shellId;
    wsApply((ws) => L.openShell(ws, { id: s.id, target: s.target, label: s.label, tool: "editor" }, where));
  }
  return r.shellId;
}

/** プロジェクトの「エディタ」タブを見せる（DEC-20261129-project-page-editor）。target はその場所（基準フォルダ・リポジトリ） */
export function showProjectEditor(projectId: string, target: string) {
  const d = useDrafts.getState();
  d.setView(`project.${projectId}.editor.target`, target);
  d.setView(`project.${projectId}.tab`, "editor");
  useUi.getState().navigate({ screen: "project", id: projectId });
}

/** プロジェクトの場所でエディタを起動する（ワークスペースには置かない） */
export async function startProjectEditor(target: string, path?: string): Promise<void> {
  await call("editor_open", { target, rows: 30, cols: 100, path: path ?? null, line: null });
}

/**
 * プロジェクトの「ファイル」タブから編集する：そのファイルをプロジェクトの「エディタ」タブで開く。
 * 動いているnvimがあればそこで開く。vimは後からファイルを渡せないので、動いていればワークスペースの新しいペインで開く。
 */
export async function editInProject(projectId: string, target: string, path: string) {
  try {
    const r = await call<any>("editor_open_file", { target, path, line: null });
    if (r.opened && r.shellId) {
      const [s] = await call<EditorInfo[]>("shell_list", { ids: [r.shellId] });
      if (s && isProjectEditor(s, projectId)) return showProjectEditor(projectId, s.target);
      await openFileInEditorPane(target, path);
      return;
    }
    const all = await call<EditorInfo[]>("shell_list", { ids: null });
    if (editorAt(all, projectId, target)?.live) {
      await openEditorPane(target, "row", undefined, path);
      return;
    }
    await startProjectEditor(target, path);
    showProjectEditor(projectId, target);
  } catch (e) {
    useUi.getState().toast("error", errorMessage(e));
  }
}

/** 終了したシェル・エディタを片付ける。ワークスペースにあればペインごと（ペインを外すと終了・破棄される） */
export function discardShell(id: string) {
  if (L.locateShell(useWorkspace.getState().ws, id)) {
    wsApply((ws) => L.removePanes(ws, (p) => p.shell?.id === id));
    return;
  }
  call("shell_close", { id, force: true }).catch(() => {});
  reg.dispose(id);
}

/** エディタを終了する。未保存などがあれば確認してから。ワークスペースにあればペインを閉じる操作と同じ */
export async function requestCloseShell(id: string) {
  const loc = L.locateShell(useWorkspace.getState().ws, id);
  if (loc) return requestClosePanes(loc.tabId, [loc.paneId]);
  // 状態を確かめられなければ、そのまま閉じない
  const [s] = await call<any[]>("shell_list", { ids: [id] });
  if (!s?.live || !s.busy) return discardShell(id);
  useWorkspace.getState().setConfirm({
    title: tr("未保存の編集を破棄して閉じますか？", "Discard unsaved changes and close?"),
    confirmLabel: tr("破棄して閉じる", "Discard and Close"),
    message: tr("エディタに未保存のファイルがあるか、確認できませんでした。保存するにはキャンセルしてエディタで保存してください（:w）。", "Couldn't tell whether the editor has unsaved files. To save them, cancel and save in the editor (:w)."),
    items: [tr(`エディタ ${s.label}：${s.foreground ?? "不明なプロセス"}`, `Editor ${s.label}: ${s.foreground ?? "unknown process"}`)],
    onConfirm: () => discardShell(id),
  });
}

/** 作業フォルダのファイルを読みやすく表示する（DEC-20261129-file-viewers）。newTab なら必ず新しいタブ、paneId を渡すとそのペインで開く。 */
export function openFileView(target: string, path: string, into?: { paneId?: string; back?: string[]; newTab?: boolean }) {
  const back = into?.back?.slice(-L.MAX_FILE_BACK) ?? [];
  const view: Extract<L.ViewRef, { type: "file" }> = { type: "file", target, path, label: baseName(path), projectId: "", projectName: "", ...(back.length ? { back } : {}) };
  wsApply((ws) => into?.newTab ? L.openView(ws, view, "tab") : L.openFile(ws, view, into?.paneId));
}

/** 作業フォルダでシェルを開き、ワークスペースに置く。 */
export async function openShellFor(target: string, where: L.OpenWhere = "auto", into?: { tabId: string; paneId: string }) {
  try {
    await openShellPane(target, where, into);
  } catch (e) {
    useUi.getState().toast("error", errorMessage(e));
  }
}

/**
 * 作業フォルダのシェルを右に開く（DEC-20261212-shell-beside-chat：チャットの横でテストなどを動かす）。
 * 開いているタブに同じフォルダで動いているシェルがあれば、新しく開かずそこへ移る。fresh なら必ず新しく開く。
 */
export async function openShellBeside(target: string, opts: { fresh?: boolean } = {}): Promise<void> {
  try {
    const ids = opts.fresh ? [] : L.tabShellIds(useWorkspace.getState().ws);
    const found = ids.length ? await call<string | null>("shell_find", { target, ids }) : null;
    const loc = found ? L.locateShell(useWorkspace.getState().ws, found) : null;
    if (loc) {
      wsApply((ws) => L.focusPane(ws, loc.tabId, loc.paneId));
      return;
    }
    await openShellPane(target, "row");
  } catch (e) {
    useUi.getState().toast("error", errorMessage(e));
  }
}

/** openShellFor の本体（失敗を呼び出し側で扱う）。ペインのIDを返す */
export async function openShellPane(target: string, where: L.OpenWhere, into?: { tabId: string; paneId: string }): Promise<string> {
  const v = await call<any>("shell_open", { target, rows: 24, cols: 80 });
  const ref: L.ShellRef = { id: v.id, target: v.target, label: v.label };
  wsApply((ws) => (into ? L.setPaneShell(ws, into.tabId, into.paneId, ref) : L.openShell(ws, ref, where)));
  return v.id;
}

/**
 * ペインを閉じる。シェルのペインは終了するので、前面でプロセスが動いているシェルがあれば確認してから閉じる。
 * エージェントのrunのペインは表示を外すだけ（CLIは停止しない）。
 */
export async function requestClosePanes(tabId: string, paneIds: string[], wholeTab = false) {
  const st = useWorkspace.getState();
  const tab = st.ws.tabs.find((t) => t.id === tabId);
  if (!tab) return;
  const panes = L.panesOf(tab.root).filter((p) => paneIds.includes(p.id));
  const shellIds = panes.map((p) => p.shell?.id).filter((x): x is string => !!x);
  const dirty = panes.filter((p) => st.taskDrafts[p.id]?.dirty);
  const doClose = () => closePanes(tabId, paneIds, wholeTab);
  let busy: any[] = [];
  try {
    if (shellIds.length) busy = (await call<any[]>("shell_list", { ids: shellIds })).filter((s) => s.live && s.busy);
  } catch {
    busy = [];
  }
  if (busy.length === 0 && dirty.length === 0) return doClose();
  const busyEditors = busy.filter((s) => s.tool === "editor");
  const busyShells = busy.filter((s) => s.tool !== "editor");
  st.setConfirm({
    title: dirty.length || busyEditors.length ? tr("未保存の編集を破棄して閉じますか？", "Discard unsaved changes and close?") : tr("シェルを終了しますか？", "Quit the shell?"),
    confirmLabel: dirty.length || busyEditors.length ? tr("破棄して閉じる", "Discard and Close") : tr("終了して閉じる", "Quit and Close"),
    message: [
      dirty.length ? tr("閉じるペインに未保存のタスクがあります。編集内容は失われます。", "A pane you are closing has an unsaved task. Its edits will be lost.") : "",
      busyEditors.length ? tr("エディタに未保存のファイルがあるか、確認できませんでした。保存するにはキャンセルしてエディタで保存してください（:w）。", "Couldn't tell whether the editor has unsaved files. To save them, cancel and save in the editor (:w).") : "",
      busyShells.length ? tr("シェルで実行中のプロセスがあります。閉じるとシェルと一緒に終了します。", "A process is running in the shell. Closing ends it along with the shell.") : "",
    ]
      .filter(Boolean)
      .join("\n"),
    items: [...dirty.map((p) => tr(`未保存: ${st.taskDrafts[p.id].title}`, `Unsaved: ${st.taskDrafts[p.id].title}`)), ...busy.map((s) => tr(`${s.tool === "editor" ? "エディタ " : ""}${s.label}：${s.foreground ?? "不明なプロセス"}`, `${s.tool === "editor" ? "Editor " : ""}${s.label}: ${s.foreground ?? "unknown process"}`))],
    onConfirm: doClose,
  });
}
