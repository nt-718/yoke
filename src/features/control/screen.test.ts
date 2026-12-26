import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as L from "../workspace/layout";
import { useWorkspace, wsApply } from "../workspace/store";
import { useDrafts } from "../../shared/drafts";
import { useUi } from "../../app/navigation/store";
import { call } from "../../shared/api/ipc";
import { applyOpen, applyScreen } from "./screen";
import { closeProblem, IDLE_EDITING_MS, IDLE_MS, MAX_WAIT_MS, openTarget, screenState, waitMs } from "./screenModel";

vi.mock("../../shared/api/ipc", () => ({ call: vi.fn(), errorMessage: String }));
vi.mock("../terminal/registry", () => ({ dispose: vi.fn() }));

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  vi.stubGlobal("localStorage", { getItem: vi.fn(() => null), setItem: vi.fn() });
  useWorkspace.setState({ ws: L.emptyWorkspace(), storageKey: null, taskDrafts: {}, confirm: null });
  useUi.setState({ route: { screen: "dashboard" }, history: [], newWork: null, pendingLaunchTaskId: null, pendingLaunchUnitId: null, pendingLaunchInitial: null });
  useDrafts.setState({ view: {}, drafts: {} });
});
afterEach(() => {
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("人の操作を待つ時間", () => {
  it("最後の操作から空いていればすぐ動かし、操作中は待つ", () => {
    expect(waitMs(10_000, 10_000, 0, false)).toBe(0);
    expect(waitMs(10_000, 10_000, 9_900, false)).toBe(IDLE_MS - 100);
    expect(waitMs(10_000, 10_000, 8_000, false)).toBe(0);
    expect(waitMs(10_000, 10_000, 8_000, false, true)).toBe(IDLE_EDITING_MS - 2_000);
  });
  it("操作・変換が続くときは上限であきらめる", () => {
    const start = 10_000;
    const now = start + MAX_WAIT_MS - 100;
    expect(waitMs(now, start, now, false)).toBeNull();
    expect(waitMs(now, start, 0, true)).toBeNull();
  });
});

describe("画面の操作", () => {
  it("画面名から、選択する項目とルートを決める", () => {
    expect(openTarget({ type: "open", screen: "project", id: "p1", tab: "issues", where: "auto" })).toEqual({ route: { screen: "project", id: "p1" }, select: ["project.p1.tab", "issues"] });
    expect(openTarget({ type: "open", screen: "tools", id: "tool1", where: "auto" })).toEqual({ route: { screen: "tools" }, select: ["tools.sel", "tool1"] });
    expect(openTarget({ type: "open", screen: "memory", id: "kn1", where: "auto" })).toEqual({ route: { screen: "knowledge", id: "memory" }, select: ["knowledge.memory.sel", "kn1"] });
    expect(openTarget({ type: "open", screen: "agents", where: "auto" })).toEqual({ route: { screen: "profiles" }, select: undefined });
    expect(() => openTarget({ type: "open", screen: "x", where: "auto" })).toThrow();
  });

  it("移動と選択。戻れるように履歴に残る", () => {
    applyScreen({ type: "open", screen: "skills", id: "s1", where: "auto" }, "アシスタント");
    expect(useUi.getState().route).toEqual({ screen: "skills" });
    expect(useDrafts.getState().view["skills.sel"]).toBe("s1");
    expect(useUi.getState().history).toEqual([{ screen: "dashboard" }]);
  });

  it("新しい作業・起動ダイアログは値を入れて開くだけで、作成も起動もしない", () => {
    applyScreen({ type: "new_work", projectId: "p1", label: "web", title: "t", objective: "o", repos: [], branch: "fix/x", base: "", issues: ["A-1"] }, "アシスタント");
    expect(useUi.getState().newWork).toMatchObject({ projectId: "p1", initial: { title: "t", objective: "o", branch: "fix/x", issues: ["A-1"], by: "アシスタント" } });
    applyScreen({ type: "launch", taskId: "t1", label: "x", profileId: "prf", workspace: "unit:u1" }, "アシスタント");
    expect(useUi.getState().route).toEqual({ screen: "task", id: "t1" });
    expect(useUi.getState().takePendingLaunch("t1")).toEqual({ unitId: null, initial: { profileId: "prf", workspace: "unit:u1", by: "アシスタント" } });
    // 次に人が開いたときへ持ち越さない
    useUi.getState().requestLaunch("t1");
    expect(useUi.getState().takePendingLaunch("t1")).toEqual({ unitId: null, initial: null });
    expect(call).not.toHaveBeenCalled();
  });

  it("ペインへ移る・最大化・戻す・閉じる", () => {
    applyScreen({ type: "open", screen: "session", id: "r1", where: "auto" }, "x");
    applyScreen({ type: "open", screen: "session", id: "r2", where: "row" }, "x");
    const [p1, p2] = L.panesOf(useWorkspace.getState().ws.tabs[0].root);
    applyScreen({ type: "pane", op: "zoom", paneId: p1.id }, "x");
    expect(L.activeTab(useWorkspace.getState().ws)?.zoom).toBe(p1.id);
    applyScreen({ type: "pane", op: "zoom", paneId: p1.id }, "x");
    expect(L.activeTab(useWorkspace.getState().ws)?.zoom).toBe(p1.id);
    applyScreen({ type: "pane", op: "unzoom", paneId: p1.id }, "x");
    expect(L.activeTab(useWorkspace.getState().ws)?.zoom).toBeNull();
    applyScreen({ type: "pane", op: "close", paneId: p2.id }, "x");
    expect(L.allRunIds(useWorkspace.getState().ws)).toEqual(["r1"]);
    expect(() => applyScreen({ type: "pane", op: "focus", paneId: "none" }, "x")).toThrow();
  });

  it("シェル・エディタ・未保存のペインは閉じない", () => {
    wsApply((ws) => L.openShell(ws, { id: "sh_1", target: "project:p1", label: "web" }));
    const p = L.focusedPane(useWorkspace.getState().ws)!;
    expect(() => applyScreen({ type: "pane", op: "close", paneId: p.id }, "x")).toThrow("シェル");
    expect(L.allShellIds(useWorkspace.getState().ws)).toEqual(["sh_1"]);
    expect(closeProblem({ kind: "pane", id: "a", runId: null }, true)).toContain("未保存");
    expect(closeProblem({ kind: "pane", id: "a", runId: "r1" }, false)).toBeNull();
  });

  it("シェル・エディタを開くだけで、入力はしない。失敗は頼んだ側へ返す", async () => {
    const mock = vi.mocked(call);
    mock.mockImplementation(async (m: string) => (m === "editor_open_file" ? { opened: false } : { id: `${m}_1`, target: "project:p1", label: "web" }) as any);
    const r = await applyOpen({ type: "shell", target: "project:p1", where: "auto", label: "web" });
    expect(r).toEqual({ done: "「web」でシェルを開きました", shellId: "shell_open_1" });
    expect(useUi.getState().route).toEqual({ screen: "workspace" });
    const e = await applyOpen({ type: "editor", target: "project:p1", where: "auto", label: "web", path: "a.md", line: 3 });
    expect(e.shellId).toBe("editor_open_1");
    expect(mock.mock.calls.map((c) => c[0])).toEqual(["shell_open", "editor_open_file", "editor_open"]);
    expect(L.allShellIds(useWorkspace.getState().ws)).toEqual(["shell_open_1", "editor_open_1"]);
    mock.mockRejectedValueOnce(new Error("上限"));
    await expect(applyOpen({ type: "shell", target: "project:p1", where: "auto", label: "web" })).rejects.toThrow("上限");
  });

  it("今の画面のまとめに、ペインの種類とフォーカスを出す", () => {
    applyScreen({ type: "open", screen: "session", id: "r1", where: "auto" }, "x");
    applyScreen({ type: "file", target: "run:r1", path: "docs/a.md" }, "x");
    const s = screenState({ screen: "workspace" }, useWorkspace.getState().ws, null, true);
    expect(s.tabs[0].panes.map((p) => [p.kind, p.focused])).toEqual([["session", false], ["file", true]]);
    expect(screenState({ screen: "knowledge", id: "memory" }, L.emptyWorkspace(), "新しい作業", false)).toMatchObject({ screen: "memory", id: null, dialog: "新しい作業", visible: false, tabs: [] });
  });
});
