import { describe, expect, it } from "vitest";
import { issueNewWork, parseBacklogKeys } from "./issueView";

describe("課題（DEC-20261127-issues-in-app）", () => {
  it("新しい作業へは題名・URL・課題キーを渡し、ブランチは自動に任せる（DEC-20261129-ai-entry-and-library）", () => {
    const f = issueNewWork({ key: "acme/web#12", title: "ログインできない", url: "https://github.com/acme/web/issues/12" });
    expect(f.title).toBe("ログインできない");
    expect(f.objective).toBe("ログインできない\nhttps://github.com/acme/web/issues/12");
    expect(f.issues).toEqual(["acme/web#12"]);
    expect(f.branch).toBe("");
    expect(issueNewWork({ key: "CC-1", title: "t", url: "" }).objective).toBe("t\nCC-1");
  });
  it("Backlogのプロジェクトキーの入力", () => {
    expect(parseBacklogKeys(" cc, WEB  web、ai_x ")).toEqual(["CC", "WEB", "AI_X"]);
    expect(parseBacklogKeys("")).toEqual([]);
  });
});
