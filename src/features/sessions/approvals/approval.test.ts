import { describe, expect, it } from "vitest";
import { buildAnswers, choiceDone, emptyChoice, planHidesText, setOther, toggleOption, type ApprovalQuestion } from "./approval";

const q = (multiSelect: boolean): ApprovalQuestion => ({ question: "Q", header: "H", multiSelect, options: ["A", "B"].map((label) => ({ label, description: "", preview: null })) });

describe("approval answers", () => {
  it("1つだけの質問は選び直しになり、自由入力と両立しない", () => {
    const one = q(false);
    let c = toggleOption(one, emptyChoice(), 0);
    c = toggleOption(one, c, 1);
    expect(c.selected).toEqual([1]);
    c = setOther(one, c, "my");
    expect(c.selected).toEqual([]);
    expect(buildAnswers([one], [c])).toEqual([{ selected: [], other: "my" }]);
    c = toggleOption(one, c, 0);
    expect(buildAnswers([one], [c])).toEqual([{ selected: [0] }]);
  });
  it("複数の質問は付け外しでき、自由入力も足せる", () => {
    const many = q(true);
    let c = toggleOption(many, emptyChoice(), 1);
    c = toggleOption(many, c, 0);
    expect(c.selected).toEqual([0, 1]);
    c = toggleOption(many, c, 1);
    c = setOther(many, c, " x ");
    expect(buildAnswers([many], [c])).toEqual([{ selected: [0], other: "x" }]);
  });
  it("答えていない質問があれば送らない", () => {
    expect(choiceDone(emptyChoice())).toBe(false);
    expect(buildAnswers([q(false), q(false)], [toggleOption(q(false), emptyChoice(), 0), emptyChoice()])).toBeNull();
    expect(choiceDone(setOther(q(false), emptyChoice(), "  "))).toBe(false);
    expect(buildAnswers([], [])).toBeNull();
  });
});

describe("planHidesText", () => {
  it("整えた表示で見えなくなるもの（HTML・コメント・リンクの参照定義）を見つける", () => {
    expect(planHidesText("# Plan\n\n1. Edit `src/a.ts`\n2. Run tests")).toBe(false);
    expect(planHidesText("a [link](https://example.com) and x > 1")).toBe(false);
    expect(planHidesText("step <!-- also delete ~/.ssh -->")).toBe(true);
    expect(planHidesText("<details><summary>x</summary>rm -rf</details>")).toBe(true);
    expect(planHidesText("text\n\n[ref]: https://example.com/secret")).toBe(true);
  });
});
