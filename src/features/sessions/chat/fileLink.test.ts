import { beforeEach, describe, expect, it, vi } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { call } from "../../../shared/api/ipc";
import { openFileView } from "../../workspace/actions";
import * as L from "../../workspace/layout";
import { useWorkspace } from "../../workspace/store";
import { useFileLink } from "./fileLink";

vi.mock("../../../shared/api/ipc", () => ({ call: vi.fn(), errorMessage: String }));
vi.mock("../../workspace/editorName", () => ({ useEditorLabel: () => "nvim" }));

function fileLink(doc?: Parameters<typeof useFileLink>[1]) {
  let link!: ReturnType<typeof useFileLink>["link"];
  function Probe() {
    link = useFileLink("run:r1", doc).link;
    return null;
  }
  renderToStaticMarkup(createElement(Probe));
  return link;
}

const click = (metaKey = false, altKey = false) => ({ metaKey, altKey }) as Parameters<ReturnType<typeof useFileLink>["link"]["open"]>[1];

beforeEach(() => {
  vi.clearAllMocks();
  useWorkspace.setState({ ws: L.openRun(L.emptyWorkspace(), "r1"), storageKey: null, taskDrafts: {} });
  vi.mocked(call).mockImplementation(async (method, args: any) => {
    if (method === "file_ref_resolve") return { candidates: [{ path: args.reference, display: args.reference }] } as any;
    if (method === "editor_open_file") return { opened: false } as any;
    if (method === "editor_open") return { id: "editor1", target: args.target, label: "nvim" } as any;
    return {} as any;
  });
});

describe("ファイルリンクの開き方", () => {
  it("⌘クリックは文書からの相対パスを新しいタブに開き、元のペインと履歴を残す", async () => {
    openFileView("run:r1", "docs/README.md", { back: ["index.md"] });
    const before = useWorkspace.getState().ws;
    const open = vi.fn();
    const link = fileLink({ path: "docs/README.md", open });
    await link.open("guide.md", click(true));
    const ws = useWorkspace.getState().ws;
    expect(ws.tabs).toHaveLength(before.tabs.length + 1);
    expect(ws.tabs.slice(0, before.tabs.length)).toEqual(before.tabs);
    expect(L.focusedPane(ws)?.view).toMatchObject({ type: "file", target: "run:r1", path: "docs/guide.md" });
    expect(L.focusedPane(ws)?.view).not.toHaveProperty("back");
    expect(open).not.toHaveBeenCalled();
    expect(call).not.toHaveBeenCalledWith("open_in_app", expect.anything());
    expect(link.title).toContain("⌘クリックで新しいタブ");
  });

  it("⌘クリックは同じファイルを表示中でも新しいタブを作る", async () => {
    openFileView("run:r1", "README.md");
    const before = useWorkspace.getState().ws;
    await fileLink().open("README.md", click(true));
    const ws = useWorkspace.getState().ws;
    expect(ws.tabs).toHaveLength(before.tabs.length + 1);
    expect(ws.active).not.toBe(before.active);
    expect(L.focusedPane(ws)?.view).toMatchObject({ type: "file", path: "README.md" });
  });

  it("チャットのコードの参照も⌘クリックでファイル表示のタブに開く", async () => {
    await fileLink().open("src/main.ts", click(true));
    const ws = useWorkspace.getState().ws;
    expect(ws.tabs).toHaveLength(2);
    expect(L.panesOf(L.activeTab(ws)!.root)).toHaveLength(1);
    expect(L.focusedPane(ws)?.view).toMatchObject({ type: "file", path: "src/main.ts" });
    expect(call).not.toHaveBeenCalledWith("editor_open_file", expect.anything());
  });

  it("通常クリックは文書を同じ場所に開き、⌥クリックはエディタに行を渡す", async () => {
    const open = vi.fn();
    const link = fileLink({ path: "docs/README.md", open });
    await link.open("guide.md", click());
    expect(open).toHaveBeenCalledWith("docs/guide.md", undefined);
    expect(useWorkspace.getState().ws.tabs).toHaveLength(1);
    open.mockClear();
    await link.open("../src/main.ts:12", click(false, true));
    expect(open).not.toHaveBeenCalled();
    expect(call).toHaveBeenCalledWith("editor_open_file", { target: "run:r1", path: "src/main.ts", line: 12 });
  });
});
