import { describe, expect, it } from "vitest";
import { addPick, autoBasePick, buildProjectRequest, canCreate, chosenCount, draftFromSources, emptyProjectDraft, removePick, slugFromName, toggleChosen, type FolderPick, type SourceRoot, quickProjectDraft } from "./projectDraft";

const main: FolderPick = {
  pickId: "pick_main",
  displayPath: "~/dev/main",
  name: "main",
  isRepo: false,
  repos: [
    { repo: "careercloud/careercloud-unittest", folder: "careercloud-unittest", displayPath: "" },
    { repo: "careercloud/careercloudproductionmaster", folder: "careercloudproductionmaster", displayPath: "" },
    { repo: "rnd/kanrikun-ai", folder: "kanrikun-ai", displayPath: "" },
  ],
  sameBase: [],
};
const solo: FolderPick = { pickId: "pick_solo", displayPath: "~/dev/x", name: "x", isRepo: true, repos: [{ repo: "x", folder: "x", displayPath: "" }], sameBase: [] };

describe("プロジェクト作成の入力", () => {
  it("最初のフォルダを名前・基準フォルダの初期値にし、見つかったリポジトリを全部選ぶ", () => {
    let d = addPick(emptyProjectDraft(), main);
    expect(d.name).toBe("main");
    expect(d.basePickId).toBe("pick_main");
    expect(chosenCount(d)).toBe(3);
    d = addPick(d, solo);
    expect(d.name).toBe("main");
    expect(d.basePickId).toBe("pick_main");
    expect(addPick(d, solo)).toBe(d);
  });

  it("選択を外したリポジトリは要求に入れず、候補の順序を保つ", () => {
    let d = addPick(emptyProjectDraft(), main);
    d = toggleChosen(d, "pick_main", "rnd/kanrikun-ai", false);
    d = toggleChosen(d, "pick_main", "careercloud/careercloud-unittest", false);
    d = toggleChosen(d, "pick_main", "careercloud/careercloud-unittest", true);
    d = toggleChosen(d, "pick_main", "not-in-pick", true);
    d = addPick({ ...d, name: " プロジェクト名 ", nameTouched: true }, solo);
    d = toggleChosen(d, "pick_solo", "x", false);
    expect(buildProjectRequest(d)).toEqual({
      name: "プロジェクト名",
      picks: [{ pickId: "pick_main", repos: ["careercloud/careercloud-unittest", "careercloud/careercloudproductionmaster"] }],
      basePickId: "pick_main",
    });
  });

  it("基準フォルダのフォルダを外すと次のフォルダが基準になる。リポジトリも基準フォルダも無ければ作れない", () => {
    let d = addPick(addPick(emptyProjectDraft(), main), solo);
    d = removePick(d, "pick_main");
    expect(d.basePickId).toBe("pick_solo");
    expect(canCreate(d)).toBe(true);
    d = toggleChosen({ ...d, basePickId: null }, "pick_solo", "x", false);
    expect(canCreate(d)).toBe(false);
    expect(canCreate({ ...d, basePickId: "pick_solo" })).toBe(true);
    expect(canCreate({ ...d, name: " ", basePickId: "pick_solo" })).toBe(false);
  });
});

describe("quickProjectDraft", () => {
  const pick = (over: Partial<FolderPick>): FolderPick => ({ pickId: "p1", displayPath: "~/dev/web", name: "web", isRepo: true, repos: [{ repo: "web", folder: "web", displayPath: "~/dev/web" }], sameBase: [], ...over });
  it("1つのリポジトリのフォルダなら、フォルダ名でそのまま作れる", () => {
    const d = quickProjectDraft(pick({}))!;
    expect(d.name).toBe("web");
    expect(chosenCount(d)).toBe(1);
    expect(d.basePickId).toBe("p1");
  });
  it("複数のリポジトリを含むフォルダ・リポジトリでないフォルダ・名前がないものは作成ダイアログへ", () => {
    expect(quickProjectDraft(pick({ isRepo: false, repos: [{ repo: "a", folder: "a", displayPath: "a" }, { repo: "b", folder: "b", displayPath: "b" }] }))).toBeNull();
    expect(quickProjectDraft(pick({ isRepo: false, repos: [] }))).toBeNull();
    expect(quickProjectDraft(pick({ name: null }))).toBeNull();
  });
});

describe("本線の置き場から作る（DEC-20261203-read-only-main-clone）", () => {
  const roots: SourceRoot[] = [
    { ...main, root: "~/dev/main", baseCandidate: true, hasClaude: true },
    { root: "~/dev/missing", problem: "フォルダが見つかりません" },
    { ...solo, root: "~/dev/x", baseCandidate: false, hasClaude: false },
  ];

  it("読めた置き場だけを、何も選んでいない状態で並べる", () => {
    const d = draftFromSources(roots);
    expect(d.picks.map((p) => p.pickId)).toEqual(["pick_main", "pick_solo"]);
    expect(chosenCount(d)).toBe(0);
    expect(canCreate(d)).toBe(false);
  });

  it("基準フォルダは、選んだリポジトリのリポジトリ置き場で CLAUDE.md か .claude/ があるもの", () => {
    let d = draftFromSources(roots);
    expect(autoBasePick(d, roots)).toBeNull();
    d = toggleChosen(d, "pick_solo", "x", true);
    expect(autoBasePick(d, roots)).toBeNull();
    d = toggleChosen(d, "pick_main", "rnd/kanrikun-ai", true);
    expect(autoBasePick(d, roots)).toBe("pick_main");
    const noClaude = roots.map((r) => ({ ...r, hasClaude: false }));
    expect(autoBasePick(d, noClaude)).toBeNull();
  });

  it("作業フォルダ名はプロジェクト名の英数字から作る", () => {
    expect(slugFromName("Careercloud Production")).toBe("careercloud-production");
    expect(slugFromName("分析チャートAI")).toBe("");
    expect(slugFromName("Yoke")).toBe("yoke");
    expect(slugFromName("CC-21904 チャットの修正")).toBe("cc-21904");
    expect(slugFromName("候補者向けチャットボット")).toBe("");
    expect(slugFromName("  --abc__ ")).toBe("abc");
    expect(slugFromName("x")).toBe("");
  });
});
