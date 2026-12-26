import { beforeEach, describe, expect, it, vi } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { ChangesPanel, runsAt } from "./ChangesPanel";
import * as L from "../../workspace/layout";

const fixture = vi.hoisted(() => ({ data: {} as any, ws: null as any, diff: undefined as any, refreshing: false, live: [] as any[] }));
vi.mock("../../../app/navigation/store", () => ({ useUi: (select: (state: any) => unknown) => select({ toast: vi.fn() }) }));
vi.mock("../../../shared/api/useQuery", () => ({
  useQuery: (entities: string[], _fetcher: unknown, deps: unknown[]) => ({
    data: entities.includes("sessions") ? fixture.live : entities.length ? [] : deps.length > 1 ? fixture.diff : fixture.data,
    loading: fixture.refreshing,
    reload: vi.fn(),
  }),
}));
vi.mock("../../workspace/store", () => ({
  useWorkspace: (select: (state: any) => unknown) => select({ ws: fixture.ws }),
  wsApply: vi.fn(),
}));
vi.mock("../../workspace/PaneTools", () => ({ OpenInMenu: () => null }));
vi.mock("../../workspace/actions", () => ({ openFileInEditor: vi.fn(), openFileView: vi.fn() }));
vi.mock("./GitBar", () => ({ GitBar: () => createElement("div", { "data-git-bar": true }), ConfirmModal: () => null }));
vi.mock("../../tasks/TaskArchive", () => ({ TaskArchiveActions: () => null }));

const file = (path: string) => ({ path, staged: ".", unstaged: "M" });
const repo = (files = [file("current.ts")], committed = ["old.svg"]) => ({
  files,
  committedSinceBase: committed.map((path) => ({ path })),
  base: { label: "作業フォルダ作成時の基準 6ea27b6", existingCwd: false },
  checkedAt: "2026-12-12T08:25:00Z",
});
const render = (paneId?: string, workspaceId = "run:r") => renderToStaticMarkup(createElement(ChangesPanel, { workspaceId, paneId }));

beforeEach(() => {
  fixture.data = repo();
  fixture.ws = L.emptyWorkspace();
  fixture.diff = undefined;
  fixture.refreshing = false;
  fixture.live = [];
});

function select(selection: L.ChangeSelection) {
  fixture.ws = L.openChangeBeside(L.openRun(fixture.ws, "r"), "r", { type: "changes", target: "run:r", label: "作業", projectId: "p", projectName: "P" }, selection);
  return L.panesOf(L.activeTab(fixture.ws)!.root).find((p) => p.view?.type === "changes")!.id;
}

function loadedDiff(selection: L.ChangeSelection, text = "first diff") {
  return {
    key: JSON.stringify(["run:r", selection.repo ?? null, selection.path, selection.kind]),
    data: { diff: { text: `@@ -1 +1 @@\n-old\n+${text}\n` }, hunks: [{ id: "h1", newStart: 1 }] },
    error: null,
  };
}

describe("変更の一覧と選んだ差分", () => {
  it("未コミットの件数を明記し、過去のコミット済みファイルは基準を示して折りたたむ", () => {
    const out = render();
    expect(out).toContain("未コミット 1 ファイル");
    expect(out).toMatch(/<details[^>]*class="committed-changes"[^>]*>/);
    const history = out.slice(out.indexOf('<details class="committed-changes"'));
    expect(history.split(">")[0]).not.toContain("open");
    expect(history).toContain("コミット済み 1 ファイル");
    expect(history).toContain("作業フォルダ作成時の基準 6ea27b6");
    expect(history).toContain("old.svg");
  });

  it("コミット済みの変更だけなら、未コミットの変更がないと分かる", () => {
    fixture.data = repo([]);
    const out = render();
    expect(out).toContain("未コミットの変更なし");
    expect(out).toContain("コミット済み 1 ファイル");
  });

  it("複数リポジトリでも、履歴の件数を未コミットの合計に足さない", () => {
    fixture.data = { multi: true, repos: [{ ...repo(), repo: "app" }, { ...repo([], ["old-a.svg", "old-b.svg"]), repo: "assets" }] };
    const out = render();
    expect(out).toContain("未コミット 1 ファイル");
    expect(out).toContain("コミット済み 2 ファイル");
  });

  it("リポジトリの取得に失敗したら、変更なしと断定しない", () => {
    const failed = { repo: "missing", error: "取得失敗", files: [], committedSinceBase: [] };
    fixture.data = { multi: true, repos: [failed] };
    expect(render()).toContain("未コミットの変更を確認できません");
    expect(render()).not.toContain("未コミットの変更なし");
    fixture.data.repos.push({ ...repo(), repo: "app" });
    expect(render()).toContain("未コミット 1 ファイル（一部未取得）");
  });

  it("選択したファイルのペインには差分を出し、同じ一覧・Git操作を重ねない", () => {
    fixture.ws = L.openChangeBeside(L.openRun(L.emptyWorkspace(), "r"), "r", { type: "changes", target: "run:r", label: "作業", projectId: "p", projectName: "P" }, { path: "current.ts", kind: "staged" });
    const pane = L.panesOf(L.activeTab(fixture.ws)!.root).find((p) => p.view?.type === "changes")!;
    const out = render(pane.id);
    expect(out).toContain("current.ts");
    expect(out).toContain("ステージ済み");
    expect(out).toContain("一覧に戻る");
    expect(out).not.toContain('class="filelist"');
    expect(out).not.toContain("data-git-bar");
    expect(out).not.toContain("old.svg");
  });

  it("同じファイルの再取得中は差分と操作を残し、読み込み表示に置き換えない", () => {
    const selection = { path: "current.ts", kind: "unstaged" as const };
    const paneId = select(selection);
    fixture.diff = loadedDiff(selection);
    fixture.refreshing = true;
    const out = render(paneId);
    expect(out).toContain("first diff");
    expect(out).toContain("この部分だけステージ");
    expect(out).not.toContain("読み込み中");
    fixture.diff = loadedDiff(selection, "updated diff");
    expect(render(paneId)).toContain("updated diff");
    expect(render(paneId)).not.toContain("first diff");
  });

  it.each([
    { path: "other.ts", kind: "unstaged" as const },
    { path: "current.ts", kind: "staged" as const },
    { path: "current.ts", kind: "unstaged" as const, repo: "other" },
  ])("選択先が変わったら、取得中に前の差分やハンクの操作を混ぜない: %j", (selection) => {
    fixture.diff = loadedDiff({ path: "current.ts", kind: "unstaged" });
    fixture.refreshing = true;
    const out = render(select(selection));
    expect(out).toContain("読み込み中");
    expect(out).not.toContain("first diff");
    expect(out).not.toContain("この部分だけステージ");
  });

  it("別の作業場所では、同じパスでも前の差分を表示しない", () => {
    const selection = { path: "current.ts", kind: "unstaged" as const };
    fixture.diff = loadedDiff(selection);
    const out = render(select(selection), "run:other");
    expect(out).toContain("読み込み中");
    expect(out).not.toContain("first diff");
  });

  it("再取得に失敗したらエラーを表示し、前のハンクを操作させない", () => {
    const selection = { path: "current.ts", kind: "unstaged" as const };
    fixture.diff = { ...loadedDiff(selection), data: null, error: new Error("差分の取得に失敗") };
    const out = render(select(selection));
    expect(out).toContain("差分の取得に失敗");
    expect(out).not.toContain("first diff");
    expect(out).not.toContain("この部分だけステージ");
  });
});

describe("差分の行へのコメント（DEC-20261223-diff-line-comments）", () => {
  const sel: L.ChangeSelection = { path: "current.ts", kind: "unstaged" };
  it("差分を文書の範囲として囲み、行に番号（消した行は変更前の側）を付ける", () => {
    const pane = select(sel);
    fixture.live = [{ runId: "r", taskTitle: "作業" }];
    fixture.diff = loadedDiff(sel);
    const out = render(pane);
    expect(out).toContain('data-cmt-kind="diff"');
    expect(out).toContain('data-cmt-key="diff:run:r:current.ts:unstaged"');
    expect(out).toContain('class="dl dl-del" data-l0="1" data-l1="1" data-side="old"');
    expect(out).toContain('class="dl dl-add" data-l0="1" data-l1="1"><');
  });
  it("相対パスで伝えるのは、セッションの作業フォルダが変更を読んだ場所と同じときだけ", () => {
    expect(runsAt("/Users/me/dev/app", "~/dev/app")).toBe(true);
    expect(runsAt("/srv/app", "/srv/app")).toBe(true);
    expect(runsAt("/Users/me/dev/app/web", "~/dev/app")).toBe(false);
    expect(runsAt("/Users/me/other/dev/app", "~/dev/app")).toBe(false);
    expect(runsAt(null, "~/dev/app")).toBe(false);
    expect(runsAt("/Users/me/dev/app", undefined)).toBe(false);
  });
});
