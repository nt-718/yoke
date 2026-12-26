import { describe, expect, it } from "vitest";
import { makeExistsChecker, opensInViewer, parseFileRef } from "./fileRef";

describe("parseFileRef", () => {
  it("パスと行の指定を読む", () => {
    expect(parseFileRef("careercloud/public/assets/js/src/lib/util/analysisAgentClient.ts:93")).toEqual({ path: "careercloud/public/assets/js/src/lib/util/analysisAgentClient.ts", line: 93, endLine: null });
    expect(parseFileRef("useDashboard.ts:190-215")).toEqual({ path: "useDashboard.ts", line: 190, endLine: 215 });
    expect(parseFileRef("analysisAgentClient.ts:105-110")).toMatchObject({ line: 105, endLine: 110 });
    expect(parseFileRef("src/a.rs:12:5")).toEqual({ path: "src/a.rs", line: 12, endLine: null });
    expect(parseFileRef("src/a.ts#L5-L9")).toEqual({ path: "src/a.ts", line: 5, endLine: 9 });
    expect(parseFileRef("dashboard/dashboard-smoke.spec.ts:93")).toMatchObject({ path: "dashboard/dashboard-smoke.spec.ts", line: 93 });
    expect(parseFileRef("config/TASK.md")).toEqual({ path: "config/TASK.md", line: null, endLine: null });
    expect(parseFileRef("~/dev/x/a.py")).toMatchObject({ path: "~/dev/x/a.py" });
    expect(parseFileRef("./a.go")).toMatchObject({ path: "./a.go" });
  });
  it("ファイルでないコードは対象外", () => {
    for (const s of ["setIsLoading(false)", "status: 'streaming'", "readStream", "done", "README", "vim.fn.getcwd", "https://example.com/a.ts", "a.ts b.ts", "v0.12.4", "1.00M", ".", "a.", "src/"]) {
      expect(parseFileRef(s), s).toBeNull();
    }
  });
  it("ディレクトリ付きなら未知の短い拡張子も参照とみなす", () => {
    expect(parseFileRef("app/views/a.erb")).toMatchObject({ path: "app/views/a.erb" });
    expect(parseFileRef("a.erb")).toBeNull();
  });
});

describe("ファイル表示で開くか（DEC-20261129-file-viewers）", () => {
  it("Markdown・CSV・PDF・画像。行の指定があるMarkdownはエディタ", () => {
    expect(opensInViewer("docs/a.md", null)).toBe(true);
    expect(opensInViewer("docs/a.md", 12)).toBe(false);
    expect(opensInViewer("a.pdf", 3)).toBe(true);
    expect(opensInViewer("a.ts", null)).toBe(false);
  });
  it("日本語の名前・文書からの相対も参照とみなす", () => {
    expect(parseFileRef("docs/設計書.md")).toMatchObject({ path: "docs/設計書.md" });
    expect(parseFileRef("../adr/DEC-20261125-app-name-identifier.md")).toMatchObject({ path: "../adr/DEC-20261125-app-name-identifier.md" });
    expect(parseFileRef("report.pdf")).toMatchObject({ path: "report.pdf" });
    expect(parseFileRef("承認待ち")).toBeNull();
  });
});

describe("makeExistsChecker", () => {
  it("同じ描画で出た参照を1回で問い合わせ、見つかったものは覚える", async () => {
    const calls: string[][] = [];
    const check = makeExistsChecker(async (paths) => {
      calls.push(paths);
      return paths.map((p) => p !== "docs/adr/TEMPLATE.md");
    }, { delayMs: 0 });
    const r = await Promise.all([check("src/a.ts"), check("docs/adr/TEMPLATE.md"), check("src/a.ts")]);
    expect(r).toEqual([true, false, true]);
    expect(calls).toEqual([["src/a.ts", "docs/adr/TEMPLATE.md"]]);
    expect(await check("src/a.ts")).toBe(true);
    expect(calls.length).toBe(1);
  });

  it("見つからなかったものは時間をおいて聞き直す（後から作られることがある）", async () => {
    let t = 0;
    let exists = false;
    const calls: string[][] = [];
    const check = makeExistsChecker(async (paths) => {
      calls.push(paths);
      return paths.map(() => exists);
    }, { delayMs: 0, ttlMs: 1000, now: () => t });
    expect(await check("docs/new.md")).toBe(false);
    expect(await check("docs/new.md")).toBe(false);
    expect(calls.length).toBe(1);
    t = 2000;
    exists = true;
    expect(await check("docs/new.md")).toBe(true);
    expect(calls.length).toBe(2);
  });

  it("問い合わせに失敗したらリンクにしておく（開くときに確かめる）", async () => {
    const check = makeExistsChecker(async () => {
      throw new Error("x");
    }, { delayMs: 0 });
    expect(await check("src/a.ts")).toBe(true);
  });
});
