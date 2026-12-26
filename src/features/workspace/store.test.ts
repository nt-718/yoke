import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as L from "./layout";
import { closePanes, reopenClosed, useWorkspace, wsApply } from "./store";
import { requestClosePanes } from "./actions";
import { call } from "../../shared/api/ipc";
import { taskDraft } from "../tasks/taskDraft";

vi.mock("../../shared/api/ipc", () => ({ call: vi.fn(), errorMessage: String }));
vi.mock("../terminal/registry", () => ({ dispose: vi.fn() }));

const view: L.ViewRef = { type: "task", taskId: "t1", label: "要件", projectId: "p1", projectName: "repo" };
const draft = () => ({ ...taskDraft({ title: "要件", objective: "", status: "ready", revision: 1 }), dirty: true });

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  vi.stubGlobal("localStorage", { getItem: vi.fn(() => null), setItem: vi.fn() });
  useWorkspace.setState({ ws: L.emptyWorkspace(), storageKey: null, taskDrafts: {}, confirm: null, closed: [] });
});
afterEach(() => {
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("画面ペインの編集と閉じる操作", () => {
  it("分割・タブ切替・最大化でも各ペインの下書きを保持する", () => {
    wsApply((ws) => L.openView(ws, view));
    const first = L.focusedPane(useWorkspace.getState().ws)!.id;
    useWorkspace.getState().setTaskDraft(first, draft());
    wsApply((ws) => L.openView(ws, view, "row"));
    const second = L.focusedPane(useWorkspace.getState().ws)!.id;
    useWorkspace.getState().setTaskDraft(second, { ...draft(), title: "別の編集" });
    wsApply(L.toggleZoom);
    wsApply((ws) => L.openRun(ws, "r1", "tab"));
    wsApply((ws) => L.activateIndex(ws, 0));
    expect(useWorkspace.getState().taskDrafts[first].title).toBe("要件");
    expect(useWorkspace.getState().taskDrafts[second].title).toBe("別の編集");
  });

  it("未保存のペインを閉じる前に確認し、キャンセルでは編集が残る", async () => {
    wsApply((ws) => L.openView(ws, view));
    const ws = useWorkspace.getState().ws;
    const pane = L.focusedPane(ws)!;
    useWorkspace.getState().setTaskDraft(pane.id, draft());
    await requestClosePanes(ws.active!, [pane.id]);
    expect(useWorkspace.getState().ws).toBe(ws);
    expect(useWorkspace.getState().confirm?.items).toEqual(["未保存: 要件"]);
    useWorkspace.getState().setConfirm(null);
    expect(useWorkspace.getState().taskDrafts[pane.id]?.dirty).toBe(true);
    await requestClosePanes(ws.active!, [pane.id]);
    useWorkspace.getState().confirm!.onConfirm();
    expect(useWorkspace.getState().ws.tabs).toHaveLength(0);
    expect(useWorkspace.getState().taskDrafts[pane.id]).toBeUndefined();
    expect(call).not.toHaveBeenCalled();
  });

  it("タブ全体を閉じるときは未保存タスクと実行中シェルをまとめて確認する", async () => {
    wsApply((ws) => L.openView(ws, view));
    const first = L.focusedPane(useWorkspace.getState().ws)!.id;
    useWorkspace.getState().setTaskDraft(first, draft());
    wsApply((ws) => L.openShell(ws, { id: "sh_1", target: "project:p1", label: "repo" }));
    vi.mocked(call).mockResolvedValueOnce([{ id: "sh_1", label: "repo", live: true, busy: true, foreground: "npm" }]);
    const ws = useWorkspace.getState().ws;
    await requestClosePanes(ws.active!, L.panesOf(L.activeTab(ws)!.root).map((p) => p.id), true);
    expect(useWorkspace.getState().confirm?.items).toEqual(["未保存: 要件", "repo：npm"]);
    expect(useWorkspace.getState().ws).toBe(ws);
    vi.mocked(call).mockResolvedValueOnce({});
    useWorkspace.getState().confirm!.onConfirm();
    expect(call).toHaveBeenLastCalledWith("shell_close", { id: "sh_1", force: true });
    expect(useWorkspace.getState().ws.tabs).toHaveLength(0);
  });

  it("配置と差分の選択だけを保存し、未保存の本文をlocalStorageに含めない", () => {
    useWorkspace.getState().load("real", "/test");
    wsApply((ws) => L.openView(ws, view));
    useWorkspace.getState().setTaskDraft(L.focusedPane(useWorkspace.getState().ws)!.id, { ...draft(), objective: "保存しない下書き" });
    wsApply((ws) => L.openView(ws, { type: "changes", target: "run:r1", label: "差分", projectId: "p1", projectName: "repo", selection: { path: "file.ts", kind: "base" } }, "row"));
    vi.advanceTimersByTime(300);
    const raw = vi.mocked(localStorage.setItem).mock.calls[0][1];
    expect(raw).not.toContain("保存しない下書き");
    expect(L.deserialize(JSON.parse(raw).ws)).toEqual(useWorkspace.getState().ws);
    expect(JSON.parse(raw).ws.tabs[0].root.children[1].view.selection).toEqual({ path: "file.ts", kind: "base" });
  });
});


describe("閉じたタブを開き直す（DEC-20261223-reopen-closed-tabs）", () => {
  const runs = () => L.allRunIds(useWorkspace.getState().ws);
  const closeRun = (id: string) => {
    const at = L.locateRun(useWorkspace.getState().ws, id)!;
    closePanes(at.tabId, [at.paneId]);
  };

  it("新しく閉じたものから順に戻し、なくなったら false", async () => {
    wsApply((ws) => L.openRun(ws, "a"));
    wsApply((ws) => L.openRun(ws, "b", "tab"));
    const at = L.locateRun(useWorkspace.getState().ws, "b")!;
    await requestClosePanes(at.tabId, [at.paneId], true);
    closeRun("a");
    expect(runs()).toEqual([]);
    expect(reopenClosed()).toBe(true);
    expect(runs()).toEqual(["a"]);
    expect(reopenClosed()).toBe(true);
    expect(runs().sort()).toEqual(["a", "b"]);
    expect(reopenClosed()).toBe(false);
  });

  it("ほかの所で開き直したものは飛ばして、その前に閉じたものを戻す", () => {
    wsApply((ws) => L.openRun(ws, "a"));
    wsApply((ws) => L.openRun(ws, "b", "tab"));
    closeRun("a");
    closeRun("b");
    wsApply((ws) => L.openRun(ws, "b"));
    expect(reopenClosed()).toBe(true);
    expect(runs().sort()).toEqual(["a", "b"]);
  });
});
