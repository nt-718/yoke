import { describe, expect, it } from "vitest";
import { insertAt, refText } from "./skillRef";

describe("skill references", () => {
  it("writes the ID, not the body", () => {
    expect(refText({ id: "kn_1", title: "表記ルール" })).toBe("「表記ルール」（yoke-ref:kn_1）を読む");
  });

  it("inserts at the caret or replaces the selection", () => {
    expect(insertAt("表を出す前に。", 6, 6, "X")).toEqual({ text: "表を出す前にX。", caret: 7 });
    expect(insertAt("abcd", 1, 3, "X")).toEqual({ text: "aXd", caret: 2 });
    expect(insertAt("ab", 9, 9, "X")).toEqual({ text: "abX", caret: 3 });
  });
});
