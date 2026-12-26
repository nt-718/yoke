import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../shared/api/ipc", () => ({ call: vi.fn(async () => null), errorMessage: String, newRequestId: () => "r" }));
vi.mock("../../features/terminal/registry", () => ({ dispose: vi.fn(), focus: vi.fn() }));
vi.stubGlobal("localStorage", { getItem: vi.fn(() => null), setItem: vi.fn(), removeItem: vi.fn() });

const { useUi } = await import("./store");
const L = await import("../../features/workspace/layout");
const W = await import("../../features/workspace/store");

const ui = () => useUi.getState();
const views = () => W.useWorkspace.getState().ws.tabs.map((t) => L.panesOf(t.root).map((p) => (p.view ? L.viewKey(p.view) : p.runId ? `run:${p.runId}` : "empty")));

beforeEach(() => {
  W.clearPaneNav();
  W.useWorkspace.setState({ ws: L.emptyWorkspace() });
  useUi.setState({ route: { screen: "workspace" }, history: [], future: [] });
  W.wsApply((w) => L.placePage(w, L.pageView("dashboard")));
  useUi.setState({ history: [], future: [] });
});

describe("全画面をタブで扱う（DEC-20261203-everything-in-tabs）", () => {
  it("ページは今のタブに開き、今の画面はフォーカス中のペインから決まる", () => {
    expect(ui().route).toEqual({ screen: "dashboard" });
    ui().navigate({ screen: "projects" });
    expect(views()).toEqual([["page:projects:"]]);
    expect(ui().route).toEqual({ screen: "projects" });
    ui().navigate({ screen: "project", id: "p1" });
    expect(views()).toEqual([["page:project:p1"]]);
    expect(ui().route).toEqual({ screen: "project", id: "p1" });
  });

  it("戻ると進むで行き来でき、新しく移ると進む先は消える", () => {
    ui().navigate({ screen: "projects" });
    ui().navigate({ screen: "project", id: "p1" });
    ui().back();
    expect(ui().route).toEqual({ screen: "projects" });
    ui().back();
    expect(ui().route).toEqual({ screen: "dashboard" });
    ui().back();
    expect(ui().route).toEqual({ screen: "dashboard" });
    ui().forward();
    ui().forward();
    expect(ui().route).toEqual({ screen: "project", id: "p1" });
    ui().back();
    ui().navigate({ screen: "usage" });
    expect(ui().future).toEqual([]);
    ui().back();
    expect(ui().route).toEqual({ screen: "projects" });
  });

  it("エージェントのペインはページで置き換えない。同じタブのページのペイン、なければ新しいタブに開く", () => {
    W.openRunInWorkspace("run1", "tab");
    expect(views()).toEqual([["page:dashboard:"], ["run:run1"]]);
    expect(ui().route).toEqual({ screen: "workspace" });
    ui().navigate({ screen: "usage" });
    expect(views()).toEqual([["page:dashboard:"], ["run:run1"], ["page:usage:"]]);
    // 同じページが開いていればそこへ移る
    ui().navigate({ screen: "dashboard" });
    expect(views()).toHaveLength(3);
    expect(ui().route).toEqual({ screen: "dashboard" });
    // エージェントの横に分割したページ
    W.wsApply((w) => L.openRun(w, "run1"));
    W.wsApply((w) => L.openView(w, L.pageView("settings"), "row"));
    W.wsApply((w) => L.openRun(w, "run1"));
    ui().navigate({ screen: "profiles" });
    expect(views()[1]).toEqual(["run:run1", "page:profiles:"]);
  });

  it("ページのペインの中で始まった操作は、そのペインのページを変える", () => {
    W.wsApply((w) => L.openView(w, L.pageView("projects"), "row"));
    const t = W.useWorkspace.getState().ws.tabs[0];
    const left = L.panesOf(t.root)[0];
    W.markPaneNav(t.id, left.id);
    ui().navigate({ screen: "project", id: "p9" });
    expect(views()).toEqual([["page:project:p9", "page:projects:"]]);
  });

  it("プロジェクトから会話を開くと、押したペインで開いてタブを増やさない", () => {
    ui().navigate({ screen: "project", id: "p1" });
    W.wsApply((w) => L.openView(w, L.pageView("usage"), "row"));
    const t = W.useWorkspace.getState().ws.tabs[0];
    const project = L.panesOf(t.root)[0];
    W.markPaneNav(t.id, project.id);
    ui().navigate({ screen: "session", id: "run1" });
    expect(views()).toEqual([["run:run1", "page:usage:"]]);
    expect(L.focusedPane(W.useWorkspace.getState().ws)?.id).toBe(project.id);
  });

  it("サイドメニューから会話を開く場合も、フォーカス中のプロジェクトのペインを使う", () => {
    ui().navigate({ screen: "project", id: "p1" });
    const paneId = L.focusedPane(W.useWorkspace.getState().ws)!.id;
    W.clearPaneNav();
    ui().navigate({ screen: "session", id: "run1" });
    expect(views()).toEqual([["run:run1"]]);
    expect(L.focusedPane(W.useWorkspace.getState().ws)?.id).toBe(paneId);
  });

  it("再開を待つ間にフォーカスや操作の印が変わっても、開始元のページに会話を開く", () => {
    ui().navigate({ screen: "task", id: "task1" });
    const t = W.useWorkspace.getState().ws.tabs[0];
    W.markPaneNav(t.id, t.focus);
    const source = W.paneNavTarget();
    W.clearPaneNav();
    W.wsApply((w) => L.openView(w, L.pageView("usage"), "row"));
    ui().navigate({ screen: "session", id: "resumed" }, source);
    expect(views()).toEqual([["run:resumed", "page:usage:"]]);
    expect(L.focusedPane(W.useWorkspace.getState().ws)?.id).toBe(source?.paneId);
  });

  it("会話をすでに表示していれば、そのペインへ移り、プロジェクトは残す", () => {
    ui().navigate({ screen: "project", id: "p1" });
    W.openRunInWorkspace("run1", "tab");
    ui().navigate({ screen: "project", id: "p1" });
    const ws = W.useWorkspace.getState().ws;
    W.markPaneNav(ws.active!, L.focusedPane(ws)!.id);
    ui().navigate({ screen: "session", id: "run1" });
    expect(views()).toEqual([["page:project:p1"], ["run:run1"]]);
    expect(L.focusedPane(W.useWorkspace.getState().ws)?.runId).toBe("run1");
  });

  it("再開元のページが会話に替わっていたら、その会話を上書きしない", () => {
    const ws = W.useWorkspace.getState().ws;
    const source = { tabId: ws.active!, paneId: L.focusedPane(ws)!.id };
    W.wsApply((w) => L.setPaneRun(w, source.tabId, source.paneId, "other"));
    ui().navigate({ screen: "session", id: "resumed" }, source);
    expect(views()).toEqual([["run:other"], ["run:resumed"]]);
  });

  it("再開元のペインを閉じていたら、ほかの会話を残して新しいタブで開く", () => {
    const ws = W.useWorkspace.getState().ws;
    const source = { tabId: ws.active!, paneId: L.focusedPane(ws)!.id };
    W.openRunInWorkspace("other", "tab");
    W.wsApply((w) => L.closePane(w, source.tabId, source.paneId));
    ui().navigate({ screen: "session", id: "resumed" }, source);
    expect(views()).toEqual([["run:other"], ["run:resumed"]]);
  });

  it("再開した会話の前のrunを表示中なら、そのペインで続け、同じ会話を2つ並べない（DEC-20261205-resume-in-previous-view）", () => {
    ui().navigate({ screen: "task", id: "task1" });
    W.openRunInWorkspace("old", "tab");
    ui().navigate({ screen: "task", id: "task1" });
    const ws = W.useWorkspace.getState().ws;
    const source = { tabId: ws.active!, paneId: L.focusedPane(ws)!.id };
    const oldPane = L.locateRun(ws, "old")!.paneId;
    ui().navigate({ screen: "session", id: "resumed" }, source, ["older", "old"]);
    expect(views()).toEqual([["page:task:task1"], ["run:resumed"]]);
    expect(L.focusedPane(W.useWorkspace.getState().ws)?.id).toBe(oldPane);
    // タスクのページから移ったので、戻るでタスクのページへ
    expect(ui().history.at(-1)).toEqual({ screen: "task", id: "task1" });
  });

  it("前のrunを表示していなければ、従来どおり開始元のページに開く", () => {
    ui().navigate({ screen: "task", id: "task1" });
    const ws = W.useWorkspace.getState().ws;
    const source = { tabId: ws.active!, paneId: L.focusedPane(ws)!.id };
    ui().navigate({ screen: "session", id: "resumed" }, source, ["old"]);
    expect(views()).toEqual([["run:resumed"]]);
  });

  it("分割したタスクのペインから開いた会話は、そのペインに開く（DEC-20261205-resume-in-previous-view）", () => {
    W.openRunInWorkspace("run1", "tab");
    W.wsApply((w) => L.openView(w, { type: "task", taskId: "task1", label: "T", projectId: "p1", projectName: "P" }, "row"));
    const taskPane = L.focusedPane(W.useWorkspace.getState().ws)!;
    expect(taskPane.view?.type).toBe("task");
    ui().navigate({ screen: "session", id: "run2" });
    expect(views()).toEqual([["page:dashboard:"], ["run:run1", "run:run2"]]);
    expect(L.focusedPane(W.useWorkspace.getState().ws)?.id).toBe(taskPane.id);
  });

  it("未保存の編集があるタスクのペインは会話で置き換えない", () => {
    W.openRunInWorkspace("run1", "tab");
    W.wsApply((w) => L.openView(w, { type: "task", taskId: "task1", label: "T", projectId: "p1", projectName: "P" }, "row"));
    const taskPane = L.focusedPane(W.useWorkspace.getState().ws)!;
    W.useWorkspace.getState().setTaskDraft(taskPane.id, { dirty: true } as any);
    ui().navigate({ screen: "session", id: "run2" });
    expect(views()).toEqual([["page:dashboard:"], ["run:run1", "task:task1"], ["run:run2"]]);
  });

  it("明示的に分割して開く場合は、プロジェクトを残して会話を並べる", () => {
    ui().navigate({ screen: "project", id: "p1" });
    const ws = W.useWorkspace.getState().ws;
    W.markPaneNav(ws.active!, L.focusedPane(ws)!.id);
    W.openRunInWorkspace("run1", "row", W.sessionNavTarget());
    expect(views()).toEqual([["page:project:p1", "run:run1"]]);
  });

  it("「ワークスペース」へはセッションのあるタブへ移る。なければ空のタブ", () => {
    ui().navigate({ screen: "workspace" });
    expect(views()).toEqual([["page:dashboard:"], ["empty"]]);
    ui().navigate({ screen: "session", id: "run1" });
    ui().navigate({ screen: "dashboard" });
    ui().navigate({ screen: "workspace" });
    expect(L.focusedPane(W.useWorkspace.getState().ws)?.runId).toBe("run1");
  });

  it("タブが1つもなければ、「ワークスペース」を押しても空のタブを作らない（DEC-20261224-penguin-playground）", () => {
    W.useWorkspace.setState({ ws: L.emptyWorkspace() });
    ui().navigate({ screen: "workspace" });
    expect(views()).toEqual([]);
    expect(ui().route).toEqual({ screen: "workspace" });
    ui().navigate({ screen: "usage" });
    expect(views()).toEqual([["page:usage:"]]);
  });

  it("「ワークスペース」とページを行き来しても、タブは増えない", () => {
    for (const screen of ["projects", "usage", "settings", "profiles"] as const) {
      ui().navigate({ screen: "workspace" });
      expect(views()).toHaveLength(2);
      expect(ui().route).toEqual({ screen: "workspace" });
      ui().navigate({ screen });
      expect(ui().route).toEqual({ screen });
      expect(views()).toEqual([[`page:${screen}:`], ["empty"]]);
    }
  });

  it("ページのタブがなければ、空のタブにページを開く", () => {
    W.useWorkspace.setState({ ws: L.emptyWorkspace() });
    ui().navigate({ screen: "workspace" });
    ui().navigate({ screen: "usage" });
    expect(views()).toEqual([["page:usage:"]]);
  });
});
