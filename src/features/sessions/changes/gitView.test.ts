import { describe, expect, it } from "vitest";
import { branchChoices, commitBlocker, isProtectedBranch, operationNotice, outputSummary, syncLabel } from "./gitView";

describe("Git操作の表示（DEC-20261127-git-in-app）", () => {
  it("upstreamとの差", () => {
    expect(syncLabel({ branch: "main", upstream: "origin/main", ahead: 0, behind: 0 })).toBe("同期済み");
    expect(syncLabel({ branch: "x", upstream: "origin/x", ahead: 2, behind: 1 })).toBe("↑2 ↓1");
    expect(syncLabel({ branch: "x", upstream: "origin/x", ahead: 0, behind: 3 })).toBe("↓3");
    expect(syncLabel({ branch: "x", upstream: null, ahead: 3, behind: null })).toBe("upstreamなし・未push 3");
    expect(syncLabel({ branch: "x", upstream: null, ahead: 0, behind: null })).toBe("upstreamなし");
    expect(syncLabel({ branch: null, upstream: null, ahead: null, behind: null })).toBe("detached");
  });
  it("既定のブランチへのpushは確認する", () => {
    for (const b of ["main", "master", "develop", "release/1.2"]) expect(isProtectedBranch(b)).toBe(true);
    for (const b of ["fix/main", "feature/x", "", null]) expect(isProtectedBranch(b)).toBe(false);
  });
  it("進行中の操作とコミットできない理由", () => {
    expect(operationNotice({ operation: null, conflicted: 0 })).toBeNull();
    expect(operationNotice({ operation: "merge", conflicted: 2 })).toContain("競合 2 件");
    expect(operationNotice({ operation: "rebase", conflicted: 0 })).toContain("「続ける」");
    expect(commitBlocker("m", 0, false, 0)).toBe("ステージした変更がありません");
    expect(commitBlocker(" ", 1, false, 0)).toBe("コミットメッセージを入力してください");
    expect(commitBlocker("", 0, true, 0)).toBeNull();
    expect(commitBlocker("m", 1, false, 1)).toContain("競合");
    expect(commitBlocker("m", 1, false, 0)).toBeNull();
  });
  it("出力の要約とブランチの候補", () => {
    expect(outputSummary("hint: x\nTo origin\n   abc..def  main -> main\n")).toBe("abc..def  main -> main");
    expect(outputSummary("")).toBe("");
    expect(branchChoices(["main", "fix/a"], ["origin/main", "origin/feat/b"], "")).toEqual([
      { name: "main", remoteOnly: false },
      { name: "fix/a", remoteOnly: false },
      { name: "feat/b", remoteOnly: true },
    ]);
    expect(branchChoices(["main", "fix/a"], ["origin/feat/b"], "B")).toEqual([{ name: "feat/b", remoteOnly: true }]);
  });
});
