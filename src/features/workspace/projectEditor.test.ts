// プロジェクトの「エディタ」タブ（DEC-20261129-project-page-editor）の操作：開く先・終了・ワークスペースとの行き来。
import { beforeEach, describe, expect, it, vi } from "vitest";
import { call } from "../../shared/api/ipc";
import { useDrafts } from "../../shared/drafts";
import { useUi } from "../../app/navigation/store";
import { dispose } from "../terminal/registry";
import { editInProject, openFileInEditorPane, requestCloseShell } from "./actions";
import * as L from "./layout";
import { useWorkspace, wsApply } from "./store";

vi.mock("../../shared/api/ipc", () => ({ call: vi.fn(), errorMessage: String }));
vi.mock("../terminal/registry", () => ({ dispose: vi.fn() }));

const ed = (x: object = {}) => ({ id: "sh_1", target: "project:p", label: "web", projectId: "p", tool: "editor", live: true, busy: false, foreground: null, ...x });
let shells: any[] = [];
let opened: any = { opened: false };
const methods = () => vi.mocked(call).mock.calls.map((c) => c[0]);
const placed = () => L.allShellIds(useWorkspace.getState().ws);

beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal("localStorage", { getItem: vi.fn(() => null), setItem: vi.fn() });
  useWorkspace.setState({ ws: L.emptyWorkspace(), storageKey: null, taskDrafts: {}, confirm: null });
  useUi.setState({ route: { screen: "dashboard" }, history: [] });
  useDrafts.setState({ view: {}, drafts: {} });
  shells = [];
  opened = { opened: false };
  vi.mocked(call).mockImplementation(async (m: string, a?: any) => {
    if (m === "shell_list") return (a.ids ? shells.filter((s) => a.ids.includes(s.id)) : shells) as any;
    if (m === "editor_open_file") return opened;
    if (m === "editor_open") return { id: "sh_new", target: a.target, label: "web" } as any;
    return {} as any;
  });
});

describe("ファイルから編集する", () => {
  it("動いていなければ起動して、エディタのタブを見せる（ワークスペースには置かない）", async () => {
    await editInProject("p", "project:p", "a.ts");
    expect(call).toHaveBeenCalledWith("editor_open", expect.objectContaining({ target: "project:p", path: "a.ts" }));
    expect(placed()).toEqual([]);
    expect(useUi.getState().route).toEqual({ screen: "project", id: "p" });
    expect(useDrafts.getState().view).toMatchObject({ "project.p.tab": "editor", "project.p.editor.target": "project:p" });
  });
  it("動いているnvimで開けたら、その場所のタブを見せる", async () => {
    shells = [ed({ target: "repo:p/api" })];
    opened = { opened: true, shellId: "sh_1" };
    await editInProject("p", "project:p", "api/a.ts");
    expect(methods()).not.toContain("editor_open");
    expect(useDrafts.getState().view["project.p.editor.target"]).toBe("repo:p/api");
  });
  it("動いているvimには渡せないので、ワークスペースの新しいペインで開く", async () => {
    shells = [ed()];
    await editInProject("p", "project:p", "a.ts");
    expect(placed()).toEqual(["sh_new"]);
    expect(useUi.getState().route).toEqual({ screen: "workspace" });
  });
});

it("ワークスペースから開いたファイルがタブのエディタで開けたら、ペインへ移して見せる", async () => {
  shells = [ed()];
  opened = { opened: true, shellId: "sh_1" };
  expect(await openFileInEditorPane("run:r", "a.ts")).toBe("sh_1");
  expect(placed()).toEqual(["sh_1"]);
  expect(methods()).not.toContain("shell_close");
});

describe("終了する", () => {
  it("未保存がなければそのまま、あれば確認してから", async () => {
    shells = [ed()];
    await requestCloseShell("sh_1");
    expect(call).toHaveBeenCalledWith("shell_close", { id: "sh_1", force: true });
    expect(dispose).toHaveBeenCalledWith("sh_1");
    vi.mocked(call).mockClear();
    shells = [ed({ busy: true, foreground: "未保存のファイル 1件" })];
    await requestCloseShell("sh_1");
    expect(methods()).not.toContain("shell_close");
    const c = useWorkspace.getState().confirm!;
    expect(c.items).toEqual(["エディタ web：未保存のファイル 1件"]);
    c.onConfirm();
    expect(methods()).toContain("shell_close");
  });
  it("ワークスペースにあれば、ペインごと閉じる", async () => {
    wsApply((ws) => L.openShell(ws, { id: "sh_1", target: "project:p", label: "web", tool: "editor" }));
    shells = [ed()];
    await requestCloseShell("sh_1");
    expect(placed()).toEqual([]);
    expect(methods().filter((m) => m === "shell_close")).toHaveLength(1);
  });
  it("状態を確かめられなければ閉じない", async () => {
    vi.mocked(call).mockRejectedValue(new Error("x"));
    await expect(requestCloseShell("sh_1")).rejects.toThrow();
    expect(methods()).not.toContain("shell_close");
  });
});
