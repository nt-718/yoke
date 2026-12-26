import { describe, expect, it } from "vitest";
import { collapsedText, groupHeadline, groupItems, summarize, toolHeadline, type GroupableItem } from "./toolGroups";

const tool = (id: string, name: string, over: Partial<NonNullable<GroupableItem["tool"]>> = {}): GroupableItem => ({
  id,
  kind: "tool",
  text: null,
  tool: { name, title: `${name} ${id}`, input: null, output: null, isError: false, done: true, diff: null, additions: 0, deletions: 0, ...over },
});
const msg = (id: string, kind = "assistant"): GroupableItem => ({ id, kind, text: id, tool: null });

describe("groupItems", () => {
  it("groups two or more consecutive tools, including thinking in between", () => {
    const items = [msg("a"), tool("t1", "Bash"), msg("th", "thinking"), tool("t2", "Read"), msg("b")];
    const e = groupItems(items);
    expect(e.map((x) => x.kind)).toEqual(["item", "group", "item"]);
    const g = e[1];
    expect(g.kind === "group" && g.id).toBe("grp:t1");
    expect(g.kind === "group" && g.items.map((x) => [x.item.id, x.index])).toEqual([["t1", 1], ["th", 2], ["t2", 3]]);
  });
  it("leaves a single tool, and thinking alone, as they are", () => {
    const e = groupItems([msg("a"), msg("th", "thinking"), tool("t1", "Bash"), msg("b"), msg("th2", "thinking")]);
    expect(e.every((x) => x.kind === "item")).toBe(true);
    expect(e.map((x) => (x.kind === "item" ? x.index : -1))).toEqual([0, 1, 2, 3, 4]);
  });
  it("does not fold subagents or skills, and they split runs", () => {
    const e = groupItems([tool("t1", "Bash"), tool("ag", "Agent", { agent: {} }), tool("t2", "Bash"), tool("sk", "Skill"), tool("t3", "Read"), tool("t4", "Read")]);
    expect(e.map((x) => (x.kind === "group" ? x.id : x.item.id))).toEqual(["t1", "ag", "t2", "sk", "grp:t3"]);
  });
});

describe("summarize", () => {
  it("counts tools by name in order, errors, unfinished calls, and diff totals", () => {
    const s = summarize([tool("1", "Bash"), msg("th", "thinking"), tool("2", "Read"), tool("3", "Bash", { isError: true }), tool("4", "Edit", { additions: 3, deletions: 1, done: false })]);
    expect(s.names).toEqual([{ name: "Bash", count: 2 }, { name: "Read", count: 1 }, { name: "Edit", count: 1 }]);
    expect(s.errors).toBe(1);
    expect(s.unfinished).toBe(true);
    expect([s.additions, s.deletions]).toEqual([3, 1]);
  });
});

describe("toolHeadline", () => {
  it("prefers the description", () => {
    expect(toolHeadline({ title: "cd /r; git status", description: "Show working tree status" })).toBe("Show working tree status");
  });
  it("drops a leading cd into the working folder", () => {
    expect(toolHeadline({ title: "cd /Users/x/yoke; git status --short" })).toBe("git status --short");
    expect(toolHeadline({ title: "cd \"/a b\" && npm test" })).toBe("npm test");
    expect(toolHeadline({ title: "cd '/a b';npm test", description: "  " })).toBe("npm test");
  });
  it("keeps commands that are only a cd or do not start with one", () => {
    expect(toolHeadline({ title: "cd /r" })).toBe("cd /r");
    expect(toolHeadline({ title: "git log; cd /r && ls" })).toBe("git log; cd /r && ls");
    expect(toolHeadline({ title: "cdk deploy; ls" })).toBe("cdk deploy; ls");
  });
});

describe("collapsedText", () => {
  it("includes the name, headline, command and output of a folded tool", () => {
    const t = tool("1", "Bash", { title: "cd /r; npm test", description: "Run tests", input: "cd /r; npm test", output: "PASS" });
    expect(collapsedText(t)).toBe("Bash\nRun tests\ncd /r; npm test\ncd /r; npm test\nPASS");
    expect(collapsedText(msg("思考の文", "thinking"))).toBe("思考の文");
  });
});

describe("Bash 以外の見出しとまとめた行の見出し（DEC-20261218-tool-card-headings）", () => {
  const tool = (name: string, x: { description?: string; action?: string; title?: string } = {}) => ({
    id: `${name}${Math.random()}`,
    kind: "tool",
    text: null,
    tool: { name, title: x.title ?? name, description: x.description ?? null, action: x.action ?? null, input: null, output: null, isError: false, done: true, diff: null, additions: 0, deletions: 0 },
  });
  it("目的がなければ何をしたかの1文を見出しにする", () => {
    expect(toolHeadline({ title: "/r/a.ts", action: "a.ts を読む" })).toBe("a.ts を読む");
    expect(toolHeadline({ title: "cd /r && ls", description: "一覧を見る", action: "x" })).toBe("一覧を見る");
  });
  it("まとめた行は中の目的を重ねずに並べ、なければ最初の呼出の見出し", () => {
    expect(groupHeadline([tool("Bash", { description: "テストを実行" }), tool("Read", { action: "a.ts を読む" }), tool("Bash", { description: "テストを実行" }), tool("Bash", { description: "型を確かめる" })])).toBe("テストを実行 · 型を確かめる");
    expect(groupHeadline([tool("Read", { action: "a.ts を読む" }), tool("Grep", { action: "「x」を探す" })])).toBe("a.ts を読む");
    expect(groupHeadline([{ id: "t", kind: "thinking", text: "…", tool: null }])).toBeNull();
  });
});
