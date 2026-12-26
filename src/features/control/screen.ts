// yoke-cli（アシスタントなど）からの画面の操作（DEC-20261129-assistant-screen-control）。
// - 人の操作を邪魔しない：入力中は待ち、ダイアログが開いていれば断る。キー入力の受け先を奪わない
// - 移動・表示・ダイアログへの入力まで。作成・起動・保存・確認への回答は人が押す
// - シェル・エディタのペインは開くだけ（DEC-20261129-assistant-open-and-read。セッションからは確認の後に届く）
import { call, errorMessage } from "../../shared/api/ipc";
import { useDrafts } from "../../shared/drafts";
import { useNotifications } from "../../shared/notifications/store";
import { useUi } from "../../app/navigation/store";
import { openEditorPane, openFileInEditorPane, openFileView, openShellPane, openViewInWorkspace } from "../workspace/actions";
import * as L from "../workspace/layout";
import { closePanes, openRunInWorkspace, useWorkspace, wsApply } from "../workspace/store";
import { closeProblem, openTarget, screenState, waitMs, type ScreenAction, type ScreenRequest } from "./screenModel";
import { tr } from "../../shared/i18n";

let lastInput = 0;
let composing = false;

/** 人の最後の操作を覚える（App で1回だけ呼ぶ） */
export function watchInput(): () => void {
  const touch = () => {
    lastInput = Date.now();
  };
  const start = () => {
    composing = true;
    touch();
  };
  const end = () => {
    composing = false;
    touch();
  };
  const kinds = ["keydown", "pointerdown", "wheel"] as const;
  kinds.forEach((k) => window.addEventListener(k, touch, { capture: true, passive: true }));
  window.addEventListener("compositionstart", start, true);
  window.addEventListener("compositionend", end, true);
  return () => {
    kinds.forEach((k) => window.removeEventListener(k, touch, true));
    window.removeEventListener("compositionstart", start, true);
    window.removeEventListener("compositionend", end, true);
  };
}

/** 開いているダイアログの名前（なければnull） */
function openDialog(): string | null {
  const el = document.querySelector('.modal, .palette, [role="dialog"]');
  return el ? (el.getAttribute("aria-label") ?? tr("ダイアログ", "dialog")) : null;
}

/** アシスタントのパネル以外の入力欄・端末に受け先がある */
function editingElsewhere(): boolean {
  const el = document.activeElement as HTMLElement | null;
  return !!el && !el.closest(".ast") && (el.isContentEditable || /^(INPUT|TEXTAREA)$/.test(el.tagName));
}

function refuseIfDialog() {
  const d = openDialog();
  if (d) throw new Error(tr(`「${d}」が開いているため、画面を変えませんでした`, `The screen wasn't changed because “${d}” is open`));
}

/**
 * 画面を変えた後、キー入力の受け先を人の操作なしに移さない。
 * 端末は表示されるとフォーカスを取るため、人が触るまで元へ戻す（アシスタントの入力欄に書いていた文字が端末へ入らないように）。
 */
function guardFocus() {
  const prev = document.activeElement as HTMLElement | null;
  const keep = prev?.closest(".ast") ? prev : null;
  if (!keep) prev?.blur();
  const enforce = () => {
    const cur = document.activeElement as HTMLElement | null;
    if (cur === keep || !cur || cur === document.body) return;
    if (keep?.isConnected) keep.focus();
    else cur.blur();
  };
  const stop = () => {
    document.removeEventListener("focusin", enforce, true);
    window.removeEventListener("keydown", stop, true);
    window.removeEventListener("pointerdown", stop, true);
    clearInterval(poll);
    clearTimeout(timer);
  };
  // ウィンドウが前面にないときは focusin が届かないことがあるため、短い間隔でも確かめる
  const poll = setInterval(enforce, 100);
  const timer = setTimeout(stop, 4000);
  document.addEventListener("focusin", enforce, true);
  window.addEventListener("keydown", stop, true);
  window.addEventListener("pointerdown", stop, true);
}

type OpenAction = Extract<ScreenAction, { type: "shell" | "editor" }>;

/** シェル・エディタのペインを開く（入力はしない）。何をしたかと、開いたペインのIDを返す */
export async function applyOpen(a: OpenAction): Promise<{ done: string; shellId: string | null }> {
  if (a.type === "shell") {
    const shellId = await openShellPane(a.target, a.where);
    return { done: tr(`「${a.label}」でシェルを開きました`, `Opened a shell in “${a.label}”`), shellId };
  }
  const where = a.where === "auto" ? "row" : a.where;
  if (!a.path) return { done: tr(`「${a.label}」をエディタで開きました`, `Opened “${a.label}” in the editor`), shellId: await openEditorPane(a.target, where) };
  return { done: tr(`「${a.path}」をエディタで開きました`, `Opened “${a.path}” in the editor`), shellId: await openFileInEditorPane(a.target, a.path, a.line ?? undefined, where) };
}

/** 実行して、何をしたかを返す */
export function applyScreen(a: Exclude<ScreenAction, OpenAction>, by: string): string {
  const ui = useUi.getState();
  switch (a.type) {
    case "state":
      return "";
    case "open": {
      const name = a.label ? tr(`「${a.label}」`, `“${a.label}”`) : tr("画面", "the screen");
      if (a.screen === "session" && a.id) {
        openRunInWorkspace(a.id, a.where);
        return tr(`${name}を開きました`, `Opened ${name}`);
      }
      if (a.screen === "task" && a.id && a.where !== "auto") {
        openViewInWorkspace({ type: "task", taskId: a.id, label: a.label ?? "", projectId: a.projectId ?? "", projectName: a.projectName ?? "" }, a.where);
        return tr(`${name}を開きました`, `Opened ${name}`);
      }
      const t = openTarget(a);
      if (t.select) useDrafts.getState().setView(t.select[0], t.select[1]);
      ui.navigate(t.route);
      return tr(`${name}を開きました`, `Opened ${name}`);
    }
    case "file":
      openFileView(a.target, a.path);
      return tr(`「${a.path}」を表示しました`, `Showed “${a.path}”`);
    case "changes":
      openViewInWorkspace({ type: "changes", target: a.target, label: a.label, projectId: a.projectId, projectName: a.projectName }, a.where);
      return tr(`「${a.label}」の変更を開きました`, `Opened changes of “${a.label}”`);
    case "issue":
      useDrafts.getState().setView(`project.${a.projectId}.tab`, "issues");
      useDrafts.getState().setView(`project.${a.projectId}.issues.open`, { key: a.key, title: a.title, url: a.url });
      ui.navigate({ screen: "project", id: a.projectId });
      return tr(`課題「${a.key}」を開きました`, `Opened issue “${a.key}”`);
    case "new_work":
      ui.openNewWork(a.projectId, { repos: a.repos, title: a.title, objective: a.objective, branch: a.branch, base: a.base, issues: a.issues, by });
      return tr("「新しい作業」に入力しました（作成は人が押します）", "Filled in New work (a person presses Create)");
    case "launch":
      ui.requestLaunch(a.taskId, undefined, { profileId: a.profileId, workspace: a.workspace, by });
      ui.navigate({ screen: "task", id: a.taskId });
      return tr("起動ダイアログを開きました（起動は人が押します）", "Opened the launch dialog (a person presses Start)");
    case "pane": {
      const st = useWorkspace.getState();
      const at = L.findPane(st.ws, a.paneId);
      if (!at) throw new Error(tr("ペインが見つかりません（screen show で確かめてください）", "Pane not found (check with screen show)"));
      if (a.op === "close") {
        const why = closeProblem(at.pane, !!st.taskDrafts[a.paneId]?.dirty);
        if (why) throw new Error(why);
        closePanes(at.tab.id, [a.paneId]);
        return tr("ペインを閉じました", "Closed the pane");
      }
      wsApply((ws) => {
        const w = L.focusPane(ws, at.tab.id, a.paneId);
        const zoomed = L.activeTab(w)?.zoom === a.paneId;
        return (a.op === "zoom" && !zoomed) || (a.op === "unzoom" && zoomed) ? L.toggleZoom(w) : w;
      });
      return a.op === "focus" ? tr("ペインへ移りました", "Moved to the pane") : a.op === "zoom" ? tr("ペインを最大化しました", "Maximized the pane") : tr("ペインの最大化を戻しました", "Restored the pane");
    }
    case "arrange":
      useWorkspace.getState().setArrange(a.arrange);
      return tr("並べ方を変えました", "Changed the layout");
  }
}

/**
 * 何をしたかのトースト。続けて動かしたときは最後の1つだけにする。
 * ダイアログを開いたときは出さない（右下の「作成」「起動」を隠さないように。誰が開いたかはダイアログに出る）
 */
let lastNotice: string | null = null;
function notify(text: string | null) {
  const ui = useNotifications.getState();
  ui.toasts.filter((t) => t.text === lastNotice).forEach((t) => ui.dismissToast(t.id));
  lastNotice = text;
  if (text) ui.toast("info", text);
}

const CONFIRM_CLOSE_MS = 3000;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const state = () => screenState(useUi.getState().route, useWorkspace.getState().ws, openDialog(), document.visibilityState === "visible");

async function run(req: ScreenRequest): Promise<unknown> {
  if (req.action.type === "state") return state();
  const started = Date.now();
  // 許可した直後は、確認の画面が閉じるのを少し待つ
  while (req.afterConfirm && openDialog() && Date.now() - started < CONFIRM_CLOSE_MS) await sleep(50);
  refuseIfDialog();
  for (;;) {
    const w = waitMs(Date.now(), started, lastInput, composing, editingElsewhere());
    if (w === null) throw new Error(tr("人が操作中のため、画面を変えませんでした", "The screen wasn't changed because a person is using it"));
    if (w === 0) break;
    await sleep(w);
  }
  // 待っている間にダイアログが開いた・頼んだ側が待つのをやめた
  refuseIfDialog();
  if (Date.now() - started > req.expiresInMs) throw new Error(tr("時間切れのため、画面を変えませんでした", "The screen wasn't changed because the request timed out"));
  const dialog = req.action.type === "new_work" || req.action.type === "launch";
  if (!dialog) guardFocus();
  const a = req.action;
  const r = a.type === "shell" || a.type === "editor" ? await applyOpen(a) : { done: applyScreen(a, req.by) };
  notify(dialog ? null : tr(`${req.by}：${r.done}`, `${req.by}: ${r.done}`));
  await sleep(50);
  return { ...r, ...state() };
}

// 1つずつ動かす（前の指示で開いたダイアログを次の指示が見落とさないように）
let queue: Promise<void> = Promise.resolve();

export function handleScreenRequest(req: ScreenRequest) {
  queue = queue.then(async () => {
    let reply: { ok: boolean; data: unknown; message: string | null };
    try {
      reply = { ok: true, data: await run(req), message: null };
    } catch (e) {
      reply = { ok: false, data: null, message: errorMessage(e) };
    }
    await call("screen_reply", { id: req.id, ...reply }).catch(() => {});
  });
}
