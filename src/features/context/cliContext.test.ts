import { describe, expect, it } from "vitest";
import { AGENTLESS_CLI_CONTEXT_DEFAULT, cliContexts, parseCliContext, skipsProjectContext } from "./cliContext";

describe("cliContext", () => {
  it("エージェントなしの既定はリポジトリの設定まで（DEC-20261212-agentless-repo-settings）", () => {
    expect(AGENTLESS_CLI_CONTEXT_DEFAULT).toBe("project");
    expect(parseCliContext(undefined)).toBe("project");
    expect(parseCliContext(null)).toBe("project");
  });

  it("知っている値はそのまま、知らない値は既定", () => {
    expect(parseCliContext("selected")).toBe("selected");
    expect(parseCliContext("all")).toBe("all");
    expect(parseCliContext("none")).toBe("project");
    expect(parseCliContext(1, "selected")).toBe("selected");
  });

  it("選択肢は3つで、どれにも説明がある", () => {
    expect(cliContexts().map((c) => c.value)).toEqual(["selected", "project", "all"]);
    expect(cliContexts().every((c) => c.label && c.hint)).toBe(true);
  });

  it("プロジェクトの決まりを読まないエージェントだけを知らせる（DEC-20261219-agents-behavior-knowledge-project）", () => {
    expect(skipsProjectContext({ adapter: "claude_code", cliContext: "selected" })).toBe(true);
    expect(skipsProjectContext({ adapter: "claude_code" })).toBe(true);
    expect(skipsProjectContext({ adapter: "claude_code", cliContext: "project" })).toBe(false);
    expect(skipsProjectContext({ adapter: "claude_code", cliContext: "all" })).toBe(false);
    expect(skipsProjectContext({ adapter: "codex", cliContext: "selected" })).toBe(false);
    expect(skipsProjectContext(null)).toBe(false);
  });
});
