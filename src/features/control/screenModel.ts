// 画面の操作（DEC-20261129-assistant-screen-control）の純粋な部分：今の画面のまとめ、待つ時間、ペインを閉じてよいか。
import type { Route } from "../../app/navigation/store";
import * as L from "../workspace/layout";
import { tr } from "../../shared/i18n";

export type ScreenAction =
  | { type: "state" }
  | { type: "open"; screen: string; id?: string; tab?: string; where: L.OpenWhere; label?: string; projectId?: string; projectName?: string }
  | { type: "file"; target: string; path: string }
  | { type: "changes"; target: string; where: L.OpenWhere; label: string; projectId: string; projectName: string }
  | { type: "issue"; projectId: string; key: string; title: string; url: string }
  | { type: "new_work"; projectId: string; label: string; title: string; objective: string; repos: string[]; branch: string; base: string; issues: string[] }
  | { type: "launch"; taskId: string; label: string; profileId: string | null; workspace: string | null }
  | { type: "pane"; op: "focus" | "zoom" | "unzoom" | "close"; paneId: string }
  | { type: "shell"; target: string; where: L.OpenWhere; label: string }
  | { type: "editor"; target: string; where: L.OpenWhere; label: string; path: string | null; line: number | null }
  | { type: "arrange"; arrange: L.Arrange };

export interface ScreenRequest {
  id: string;
  /** 頼んだ側の名前（セッション名。人が端末から頼んだときは yoke-cli） */
  by: string;
  expiresInMs: number;
  /** 人が確認で許可した直後（確認の画面が閉じるのを待つ） */
  afterConfirm?: boolean;
  action: ScreenAction;
}

/** 人の最後の操作からこれだけ空いたら動かす */
export const IDLE_MS = 1500;
/** アシスタント以外の入力欄・端末に書いている途中は、長めに待つ（受け先を外すため） */
export const IDLE_EDITING_MS = 4000;
/** 人の操作が終わるのを待つ上限 */
export const MAX_WAIT_MS = 8000;

/** あと何ms待てばよいか（0＝動かしてよい、null＝待つのをやめる） */
export function waitMs(now: number, startedAt: number, lastInput: number, composing: boolean, editing = false): number | null {
  const idle = editing ? IDLE_EDITING_MS : IDLE_MS;
  const rest = composing ? idle : Math.max(0, lastInput + idle - now);
  if (rest === 0) return 0;
  return now + rest - startedAt > MAX_WAIT_MS ? null : rest;
}

/** 画面名 → ルート。選択する項目は select（画面ごとの選択状態のキー） */
export function openTarget(a: Extract<ScreenAction, { type: "open" }>): { route: Route; select?: [string, string] } {
  const sel = (key: string): [string, string] | undefined => (a.id ? [key, a.id] : undefined);
  switch (a.screen) {
    case "project":
      return { route: { screen: "project", id: a.id }, select: a.tab ? [`project.${a.id}.tab`, a.tab] : undefined };
    case "task":
      return { route: { screen: "task", id: a.id } };
    case "session":
      return { route: { screen: "session", id: a.id } };
    case "rules":
      return { route: { screen: "knowledge" }, select: sel("knowledge.rule.sel") };
    case "memory":
      return { route: { screen: "knowledge", id: "memory" }, select: sel("knowledge.memory.sel") };
    case "skills":
      return { route: { screen: "skills" }, select: sel("skills.sel") };
    case "tools":
      return { route: { screen: "tools" }, select: sel("tools.sel") };
    case "playbooks":
      return { route: { screen: "playbooks" }, select: sel("playbooks.sel") };
    case "agents":
      return { route: { screen: "profiles" }, select: sel("profiles.sel") };
    case "automations":
      return { route: { screen: "automations" }, select: sel("automations.sel") };
    case "dashboard":
    case "workspace":
    case "projects":
    case "usage":
    case "settings":
      return { route: { screen: a.screen } };
    default:
      throw new Error(tr(`この版の画面では開けません: ${a.screen}`, `Can't be opened in this version: ${a.screen}`));
  }
}

function paneInfo(p: L.PaneNode, focused: boolean) {
  const base = { id: p.id, focused };
  if (p.runId) return { ...base, kind: "session", runId: p.runId, label: "" };
  if (p.shell) return { ...base, kind: p.shell.tool === "editor" ? "editor" : "shell", target: p.shell.target, label: p.shell.label };
  const v = p.view;
  if (!v) return { ...base, kind: "empty", label: "" };
  if (v.type === "task") return { ...base, kind: "task", taskId: v.taskId, label: v.label };
  if (v.type === "file") return { ...base, kind: "file", target: v.target, path: v.path, label: v.label };
  if (v.type === "page") return { ...base, kind: "page", screen: v.screen, id: v.id ?? null, label: v.label };
  return { ...base, kind: "changes", target: v.target, label: v.label };
}

/** 今の画面。本文・入力中の文字は入れない */
export function screenState(route: Route, ws: L.Workspace, dialog: string | null, visible: boolean) {
  const names: Partial<Record<Route["screen"], string>> = { knowledge: route.id === "memory" ? "memory" : "rules", profiles: "agents" };
  return {
    screen: names[route.screen] ?? route.screen,
    id: route.screen === "project" || route.screen === "task" ? (route.id ?? null) : null,
    dialog,
    visible,
    arrange: L.arrangeOf(ws),
    tabs: ws.tabs.map((t, i) => ({
      index: i + 1,
      id: t.id,
      active: t.id === ws.active,
      zoomed: t.zoom,
      panes: L.panesOf(t.root).map((p) => paneInfo(p, t.id === ws.active && t.focus === p.id)),
    })),
  };
}

/** 閉じられない理由（なければnull）。シェル・エディタは閉じると終了するので人に任せる */
export function closeProblem(p: L.PaneNode, dirty: boolean): string | null {
  if (p.shell) return tr(`${p.shell.tool === "editor" ? "エディタ" : "シェル"}のペインは閉じられません（閉じると終了するため、人が閉じてください）`, `Can't close ${p.shell.tool === "editor" ? "an editor" : "a shell"} pane (closing ends it, so a person must close it)`);
  if (dirty) return tr("未保存の編集があるペインは閉じられません", "Can't close a pane with unsaved changes");
  return null;
}
