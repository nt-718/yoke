import { describe, expect, it } from "vitest";
import { currentPlace, editorAt, editorPlaces, endedCleanly, isProjectEditor, type EditorInfo } from "./editorPlaces";

const root = (target: string, exists = true) => ({ target, base: target.startsWith("project:"), repo: target.split("/")[1] ?? null, exists, displayPath: `~/${target}`, start: "", files: [], missing: [] });
const ed = (id: string, target: string, x: Partial<EditorInfo> = {}): EditorInfo => ({ id, target, label: target, projectId: "p", tool: "editor", editor: "nvim", live: true, busy: false, foreground: null, unsaved: 0, exit: null, ...x });

describe("プロジェクトのエディタ（DEC-20261129-project-page-editor）", () => {
  const roots = [root("project:p"), root("repo:p/api"), root("repo:p/gone", false)];
  it("基準フォルダとリポジトリで開いたエディタだけを扱う", () => {
    expect(isProjectEditor(ed("1", "project:p"), "p")).toBe(true);
    expect(isProjectEditor(ed("1", "repo:p/api"), "p")).toBe(true);
    for (const t of ["run:r1", "unit:u", "worktree:w", "project:p2", "repo:p2/api"]) expect(isProjectEditor(ed("1", t), "p"), t).toBe(false);
    expect(isProjectEditor(ed("1", "project:p", { tool: null }), "p")).toBe(false);
    expect(isProjectEditor(ed("1", "project:p", { projectId: "p2" }), "p")).toBe(false);
  });
  it("ないフォルダは出さず、外した場所で動いているエディタは残す", () => {
    expect(editorPlaces(roots, [], "p").map((p) => p.target)).toEqual(["project:p", "repo:p/api"]);
    expect(editorPlaces(roots, [ed("1", "repo:p/old"), ed("2", "repo:p/api"), ed("3", "repo:p/dead", { live: false })], "p").map((p) => p.target)).toEqual(["project:p", "repo:p/api", "repo:p/old"]);
  });
  it("選んだ場所、動いている場所、先頭の順に選ぶ", () => {
    const places = editorPlaces(roots, [], "p");
    expect(currentPlace(places, [], "p", null)?.target).toBe("project:p");
    expect(currentPlace(places, [ed("1", "repo:p/api")], "p", null)?.target).toBe("repo:p/api");
    expect(currentPlace(places, [ed("1", "repo:p/api")], "p", "project:p")?.target).toBe("project:p");
    expect(currentPlace(places, [], "p", "repo:p/removed")?.target).toBe("project:p");
    expect(currentPlace([], [], "p", null)).toBeNull();
  });
  it("動いている新しいものを優先する", () => {
    const list = [ed("1", "project:p"), ed("2", "project:p"), ed("3", "project:p", { live: false }), ed("4", "run:r")];
    expect(editorAt(list, "p", "project:p")?.id).toBe("2");
    expect(editorAt([list[2]], "p", "project:p")?.id).toBe("3");
    expect(editorAt(list, "p", "repo:p/api")).toBeNull();
  });
  it("自分で終えたものだけ片付ける", () => {
    const exit = (exitCode: number | null, leftover = 0) => ed("1", "project:p", { live: false, exit: { exitCode, signal: null, leftover } });
    expect(endedCleanly(exit(0))).toBe(true);
    expect([exit(1), exit(0, 2), exit(null), ed("1", "project:p")].map(endedCleanly)).toEqual([false, false, false, false]);
  });
});
