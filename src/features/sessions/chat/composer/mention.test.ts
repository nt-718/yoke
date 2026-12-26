import { describe, expect, it } from "vitest";
import { applyMention, mentionQuery, rankSubagents, type Subagent } from "./mention";

const ag = (name: string, description = "", source: Subagent["source"] = "project"): Subagent => ({ name, description, source, sourceLabel: "" });

describe("mentionQuery", () => {
  it("行頭・空白の直後の @ から、カーソルまでを語にする（文の途中・2行目でもよい）", () => {
    expect(mentionQuery("@rev", 4)).toEqual({ start: 0, end: 4, query: "rev" });
    expect(mentionQuery("これを @rev で見て", 8)).toEqual({ start: 4, end: 8, query: "rev" });
    expect(mentionQuery("1行目\n@", 5)).toEqual({ start: 4, end: 5, query: "" });
  });
  it("agent- は外して絞り込む。カーソルの後ろに続く語も置き換えの範囲に入れる", () => {
    expect(mentionQuery("@agent-re", 9)?.query).toBe("re");
    expect(mentionQuery("@review more", 3)).toEqual({ start: 0, end: 7, query: "re" });
  });
  it("メールアドレス・語の途中の @・空白をまたぐものは対象にしない", () => {
    expect(mentionQuery("a@b", 3)).toBeNull();
    expect(mentionQuery("@rev x", 6)).toBeNull();
    expect(mentionQuery("no mention", 5)).toBeNull();
  });
});

describe("rankSubagents", () => {
  const list = [ag("code-reviewer", "Reviews code"), ag("eng:review:security", "", "plugin"), ag("Explore", "Read-only search", "builtin"), ag("Plan", "", "builtin")];
  it("名前の先頭 → 名前空間の後ろ → 名前の途中 → 説明 の順", () => {
    expect(rankSubagents(list, "").map((a) => a.name)).toEqual(list.map((a) => a.name));
    expect(rankSubagents(list, "sec").map((a) => a.name)).toEqual(["eng:review:security"]);
    expect(rankSubagents(list, "rev").map((a) => a.name)).toEqual(["code-reviewer", "eng:review:security"]);
    expect(rankSubagents(list, "code").map((a) => a.name)).toEqual(["code-reviewer"]);
    expect(rankSubagents(list, "ex").map((a) => a.name)).toEqual(["Explore"]);
    expect(rankSubagents(list, "search").map((a) => a.name)).toEqual(["Explore"]);
  });
});

describe("applyMention", () => {
  it("入力中の語を @agent-<名前> に置き換え、後ろの文は残す", () => {
    const t = "これを @rev で見て";
    const m = mentionQuery(t, 8)!;
    expect(applyMention(t, m, "code-reviewer")).toEqual({ text: "これを @agent-code-reviewer で見て", caret: 25 });
    const t2 = "@";
    expect(applyMention(t2, mentionQuery(t2, 1)!, "Plan")).toEqual({ text: "@agent-Plan ", caret: 12 });
  });
});
