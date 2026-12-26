import { describe, expect, it } from "vitest";
import { acceptsSuggestion, visibleSuggestion } from "./suggest";

const k = (over: Partial<Parameters<typeof acceptsSuggestion>[0]> = {}) => ({ key: "Tab", shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...over });

describe("visibleSuggestion", () => {
  it("shows only when the input is empty, nothing is attached, and nothing is pending", () => {
    expect(visibleSuggestion({ text: "テストを実行して" }, "", 0, false)).toBe("テストを実行して");
    expect(visibleSuggestion({ text: "x" }, "a", 0, false)).toBeNull();
    expect(visibleSuggestion({ text: "x" }, "", 1, false)).toBeNull();
    expect(visibleSuggestion({ text: "x" }, "", 0, true)).toBeNull();
  });
  it("hides null, empty, and missing suggestions", () => {
    expect(visibleSuggestion(null, "", 0, false)).toBeNull();
    expect(visibleSuggestion({ text: null }, "", 0, false)).toBeNull();
    expect(visibleSuggestion({ text: "  " }, "", 0, false)).toBeNull();
  });
});

describe("acceptsSuggestion", () => {
  it("accepts a plain Tab only while a suggestion is shown", () => {
    expect(acceptsSuggestion(k(), "x")).toBe(true);
    expect(acceptsSuggestion(k(), null)).toBe(false);
    expect(acceptsSuggestion(k({ shiftKey: true }), "x")).toBe(false);
    expect(acceptsSuggestion(k({ metaKey: true }), "x")).toBe(false);
    expect(acceptsSuggestion(k({ key: "Enter" }), "x")).toBe(false);
  });
});
