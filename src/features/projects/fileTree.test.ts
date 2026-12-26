import { describe, expect, it } from "vitest";
import { keysToReveal, nodeKey, rootTitle, toggleKey } from "./fileTree";

describe("ファイルタブのツリー（DEC-20261129-project-files-tab）", () => {
  it("途中のフォルダをすべて開く", () => {
    const root = { target: "project:p", start: "" };
    expect(keysToReveal(root, ".claude/skills")).toEqual(["", ".claude", ".claude/skills"].map((p) => nodeKey("project:p", p)));
    expect(keysToReveal(root, "")).toEqual([nodeKey("project:p", "")]);
  });
  it("基準フォルダがリポジトリの途中なら、その下だけ", () => {
    const root = { target: "project:p", start: "apps/web" };
    expect(keysToReveal(root, "apps/web/docs")).toEqual(["", "apps/web/docs"].map((p) => nodeKey("project:p", p)));
    expect(keysToReveal(root, "apps/web2")).toEqual([]);
  });
  it("場所の名前と開閉", () => {
    expect(rootTitle({ base: true, repo: "yoke" })).toBe("yoke（基準フォルダ・リポジトリ）");
    expect(rootTitle({ base: true, repo: null })).toBe("基準フォルダ");
    expect(rootTitle({ base: false, repo: "a/b" })).toBe("a/b");
    expect(toggleKey(toggleKey([], "a"), "a")).toEqual([]);
  });
});
