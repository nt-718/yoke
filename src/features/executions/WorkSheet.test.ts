// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useUi } from "../../app/navigation/store";
import { call } from "../../shared/api/ipc";
import { setLang } from "../../shared/i18n";
import { focusedTurn, openTurn } from "../workspace/actions";
import * as L from "../workspace/layout";
import { useWorkspace, wsApply } from "../workspace/store";
import { ExecutionLink, WorkAskBar } from "./ExecutionPanel";
import { openWork, openWorkOfTask, showSheet, useWorkSheets } from "./sheet";
import { WorkSheet } from "./WorkSheet";

const step = { id: "S1", title: "表を作る", state: "running", agent: { name: "QA" }, gates: [], attempts: [{ runId: "old" }, { runId: "worker" }], attemptsUsed: 2, attemptsMax: 3 };
const exec = { id: "e1", taskId: "t1", revision: 3, state: "running", parentRunId: "lead", steps: [step], criteria: [], waiting: [] };
const work = { id: "e1", taskId: "t1", taskTitle: "表", parentRunId: "lead", workerRunIds: ["worker"], state: "running", stepsTotal: 1, stepsDone: 0, step: { ...step, index: 1 }, waitingFor: "gate", ask: { title: "この表でよいですか" } };
const answers: Record<string, any> = {
  execution_list: [exec],
  execution_get: exec,
  executions_active: [work],
  execution_for_run: { id: "e1", taskId: "t1", state: "running", parentRunId: "lead", stepId: null },
  session_list: [{ runId: "worker", taskId: "t1", adapter: "claude_code", processState: "exited", activityState: "ended" }],
  attention_list: [],
  bookmark_list: [],
  conversation_read: { available: true, rev: 1, items: [{ id: "m1", kind: "assistant", text: "表ができました" }] },
};
vi.mock("../../shared/api/ipc", async (importOriginal) => ({ ...(await importOriginal<typeof import("../../shared/api/ipc")>()), call: vi.fn(), onDomainChanged: () => () => {} }));
// 端末（xterm）は jsdom で描けない。ここでは使わない
vi.mock("@xterm/xterm", () => ({ Terminal: class {} }));

const host = document.createElement("div");
let root: ReturnType<typeof createRoot>;
const button = (text: string) => [...host.querySelectorAll("button")].find((b) => b.textContent === text);
const press = (b: Element | undefined) => act(async () => b!.dispatchEvent(new MouseEvent("click", { bubbles: true })));
const esc = (el: Element) => act(async () => void el.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })));
const open = () => useWorkSheets.getState().open;
const show = (runId = "lead") =>
  act(async () =>
    root.render(
      createElement("div", { className: "run-stage" }, createElement("div", { className: "run-body" }, createElement("textarea")), createElement(WorkSheet, { runId, title: "表", focused: true, asking: false })),
    ),
  );

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  vi.mocked(call).mockImplementation(((cmd: string) => Promise.resolve(answers[cmd] ?? null)) as any);
  setLang("ja");
  useWorkspace.setState({ ws: L.emptyWorkspace() });
  useWorkSheets.setState({ open: {} });
  document.body.append(host);
  root = createRoot(host);
});

afterEach(() => {
  act(() => root.unmount());
  host.remove();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

describe("進み具合を会話のペインに重ねる", () => {
  it("検証を省いた理由を示し、再利用した版の結果を開く", async () => {
    const reused = { artifactId: "S1", version: 2, hash: "hash" };
    const skipped = { ...step, id: "S2", state: "skipped", attempts: [], reason: { skipped: "同じ版で確認済み", reused } };
    vi.mocked(call).mockImplementation(((cmd: string) => Promise.resolve(cmd === "execution_get" ? { ...exec, steps: [step, skipped] } : answers[cmd] ?? null)) as any);
    wsApply((ws) => L.openRun(ws, "lead"));
    showSheet("lead", { taskId: "t1", execId: "e1" });
    await show();
    expect(host.textContent).toContain("同じ版で確認済み");
    await press(button("再利用した結果"));
    expect(call).toHaveBeenCalledWith("execution_artifact", { id: "e1", artifactId: "S1", version: 2 });
  });

  it("担当の会話を中で見て、Esc で進み具合へ、もう一度で会話へ戻る", async () => {
    wsApply((ws) => L.openRun(ws, "lead"));
    showSheet("lead", { taskId: "t1", execId: "e1" });
    await show();
    const sheet = host.querySelector(".pane-sheet")!;
    expect(document.activeElement).toBe(sheet);
    button("会話")!.focus();
    await press(button("会話"));
    expect(document.activeElement).toBe(sheet);
    expect(sheet.getAttribute("aria-label")).toBe("工程1 QA");
    expect(sheet.textContent).toContain("表ができました");
    // 最新の試行の会話だけを読み、ペインの会話は変えない
    expect(vi.mocked(call).mock.calls.filter((c) => c[0] === "conversation_read").every((c) => (c[1] as any).runId === "worker")).toBe(true);
    expect(L.allRunIds(useWorkspace.getState().ws)).toEqual(["lead"]);
    await esc(sheet);
    expect(open().lead.talk).toBeNull();
    expect(host.querySelector<HTMLElement>(".pane-sheet-body")!.hidden).toBe(false);
    await esc(sheet);
    expect(open()).toEqual({});
    expect(document.activeElement).toBe(host.querySelector(".run-body textarea"));
  });

  it("ダイアログを開いている間の Esc は、重ねたものを閉じない", async () => {
    wsApply((ws) => L.openRun(ws, "lead"));
    showSheet("lead", { taskId: "t1", execId: "e1" });
    await show();
    const modal = document.createElement("div");
    modal.className = "modal";
    document.body.append(modal);
    await esc(host.querySelector(".pane-sheet")!);
    modal.remove();
    expect(open().lead).toBeTruthy();
  });

  it("まとめ役のペインで「まとめ役の会話」を押すと、閉じて後ろの会話を見せる。担当のペインでは中で見せる", async () => {
    for (const [pane, talk] of [["lead", undefined], ["worker", "lead"]] as const) {
      wsApply((ws) => L.openRun(ws, pane));
      showSheet(pane, { taskId: "t1", execId: "e1" });
      await show(pane);
      await press(button("まとめ役の会話"));
      expect(open()[pane]?.talk).toBe(talk);
    }
  });

  it("見出しは重ねて出す・閉じるを切り替え、入力欄の上の帯は決める画面を重ねて出す", async () => {
    wsApply((ws) => L.openRun(ws, "lead"));
    await act(async () => root.render(createElement("div", null, createElement(ExecutionLink, { runId: "lead" }), createElement(WorkAskBar, { runId: "lead" }))));
    await press(host.querySelector(".pane-guide-plan")!);
    expect(open().lead).toEqual({ taskId: "t1", execId: "e1", talk: null });
    await press(host.querySelector(".pane-guide-plan")!);
    expect(open()).toEqual({});
    await press(button("見て決める"));
    expect(open().lead).toEqual({ taskId: "t1", execId: "e1", talk: null });
  });
});

describe("進み具合を開く場所", () => {
  const route = () => useUi.getState().route;

  it("まとめ役の会話へ移って重ねる。次の対応待ちへ移るときも同じ所を開き、開いていれば今の番と数える", () => {
    openTurn({ kind: "task", id: "t1", parentRunId: "lead" });
    expect(L.focusedPane(useWorkspace.getState().ws)?.runId).toBe("lead");
    expect(open().lead.taskId).toBe("t1");
    expect(focusedTurn()).toEqual({ kind: "task", id: "t1" });
    // 同じ会話の承認へ移るときは、覆ったままにしない
    openTurn({ kind: "run", id: "lead" });
    expect(open()).toEqual({});
    expect(focusedTurn()).toEqual({ kind: "run", id: "lead" });
  });

  it("起動し直したまとめ役は、同じペインで続け、古い会話の分は残さない", () => {
    openWork(work);
    openWork({ ...work, parentRunId: "lead2" }, ["lead"]);
    expect(L.allRunIds(useWorkspace.getState().ws)).toEqual(["lead2"]);
    expect(Object.keys(open())).toEqual(["lead2"]);
  });

  it("ペインを閉じたら忘れる", () => {
    openWork(work);
    wsApply((ws) => L.removeRuns(ws, (id) => id === "lead"));
    expect(open()).toEqual({});
  });

  it("まとめ役の会話がない・別のウィンドウにある・終わっているときは、タスクの画面を開く", async () => {
    openWork({ taskId: "t1", parentRunId: null });
    expect(route()).toMatchObject({ screen: "task", id: "t1" });
    wsApply((ws) => L.openRun(ws, "lead", "tab"));
    const tab = useWorkspace.getState().ws.active!;
    wsApply((ws) => L.detachTab(ws, tab).ws);
    openWork({ taskId: "t2", parentRunId: "lead" });
    expect(route()).toMatchObject({ screen: "task", id: "t2" });
    await openWorkOfTask("t3");
    expect(route()).toMatchObject({ screen: "task", id: "t3" });
    expect(open()).toEqual({});
  });
});
