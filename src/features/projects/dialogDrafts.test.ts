import { beforeEach, describe, expect, it } from "vitest";
import { chosenByRoot, hasLaunchDraftContent, hasProjectCreateContent, pickIdOfRoot, restoreProjectDraft, rootOfPickId, useDialogDrafts, type ProjectCreateDraft } from "./dialogDrafts";
import { draftFromSources, toggleChosen, type SourceRoot } from "./projectDraft";

const repo = (name: string) => ({ repo: name, folder: name, displayPath: `~/dev/main/${name}` });
const roots = (suffix: string): SourceRoot[] => [
  { root: "~/dev/main", pickId: `pick-a${suffix}`, displayPath: "~/dev/main", isRepo: false, repos: [repo("api"), repo("web")], sameBase: [], baseCandidate: true, hasClaude: true },
  { root: "~/oss", pickId: `pick-b${suffix}`, displayPath: "~/oss", isRepo: false, repos: [repo("lib")], sameBase: [] },
  { root: "~/broken", problem: "読めません" },
];
const saved = (over: Partial<ProjectCreateDraft> = {}): ProjectCreateDraft => ({ name: "", nameTouched: false, chosenByRoot: {}, withUnit: true, slug: "", branch: "", base: "", fetch: true, baseRoot: undefined, ...over });

describe("プロジェクトの作成の書きかけ（DEC-20261206-keep-dialog-drafts）", () => {
  it("選択は置き場のパスで覚え、pickId が変わっても戻す", () => {
    const first = roots("1");
    let d = draftFromSources(first);
    d = toggleChosen(d, "pick-a1", "web", true);
    const kept = saved({ name: "分析", nameTouched: true, chosenByRoot: chosenByRoot(d, first) });
    expect(kept.chosenByRoot).toEqual({ "~/dev/main": ["web"] });
    const again = restoreProjectDraft(roots("2"), kept);
    expect(again.chosen).toEqual({ "pick-a2": ["web"], "pick-b2": [] });
    expect(again.name).toBe("分析");
    expect(again.nameTouched).toBe(true);
  });

  it("今はないリポジトリ・置き場の選択は捨てる", () => {
    const again = restoreProjectDraft(roots("2"), saved({ chosenByRoot: { "~/dev/main": ["gone", "api"], "~/old": ["x"] } }));
    expect(again.chosen).toEqual({ "pick-a2": ["api"], "pick-b2": [] });
  });

  it("書きかけがなければ、置き場をそのまま並べる", () => {
    expect(restoreProjectDraft(roots("1"), null)).toEqual(draftFromSources(roots("1")));
  });

  it("基準フォルダの選択もパスで往復する（自動・なしはそのまま）", () => {
    expect(rootOfPickId("pick-a1", roots("1"))).toBe("~/dev/main");
    expect(pickIdOfRoot("~/dev/main", roots("2"))).toBe("pick-a2");
    expect(pickIdOfRoot("~/gone", roots("2"))).toBeUndefined();
    expect(pickIdOfRoot(null, roots("2"))).toBeNull();
    expect(rootOfPickId(undefined, roots("2"))).toBeUndefined();
  });

  it("名前を自分で書いたか、何かを選んだときだけ残す", () => {
    expect(hasProjectCreateContent(null)).toBe(false);
    expect(hasProjectCreateContent(saved())).toBe(false);
    expect(hasProjectCreateContent(saved({ name: "api", nameTouched: false }))).toBe(false);
    expect(hasProjectCreateContent(saved({ name: "api", nameTouched: true }))).toBe(true);
    expect(hasProjectCreateContent(saved({ chosenByRoot: { "~/dev/main": ["api"] } }))).toBe(true);
    expect(hasProjectCreateContent(saved({ branch: "feat/x" }))).toBe(true);
  });
});

describe("起動ダイアログの書きかけ（DEC-20261206-keep-dialog-drafts）", () => {
  beforeEach(() => useDialogDrafts.setState({ launch: {}, project: null }));

  it("頼むこと・自分で書いた名前があるときだけ残す", () => {
    expect(hasLaunchDraftContent(undefined)).toBe(false);
    expect(hasLaunchDraftContent({ objective: " ", sessionName: null, taskTitle: "t" })).toBe(false);
    expect(hasLaunchDraftContent({ objective: "直して", sessionName: null, taskTitle: "t" })).toBe(true);
    expect(hasLaunchDraftContent({ objective: "", sessionName: "レビュー係", taskTitle: "t" })).toBe(true);
  });

  it("タスクごとに持ち、空になったら消す", () => {
    const s = useDialogDrafts.getState();
    s.saveLaunch("t1", { objective: "直して", sessionName: null, taskTitle: "A" });
    s.saveLaunch("t2", { objective: "書いて", sessionName: null, taskTitle: "B" });
    expect(Object.keys(useDialogDrafts.getState().launch).sort()).toEqual(["t1", "t2"]);
    s.saveLaunch("t1", { objective: "", sessionName: null, taskTitle: "A" });
    expect(Object.keys(useDialogDrafts.getState().launch)).toEqual(["t2"]);
    s.clearLaunch("t2");
    expect(useDialogDrafts.getState().launch).toEqual({});
  });

  it("プロジェクトの作成は、中身がなければ持たない", () => {
    const s = useDialogDrafts.getState();
    s.saveProject(saved());
    expect(useDialogDrafts.getState().project).toBeNull();
    s.saveProject(saved({ name: "x", nameTouched: true }));
    expect(useDialogDrafts.getState().project?.name).toBe("x");
    s.clearProject();
    expect(useDialogDrafts.getState().project).toBeNull();
  });
});
