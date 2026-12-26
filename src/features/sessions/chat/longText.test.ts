import { describe, expect, it } from "vitest";
import { FOLD_ROWS, foldLongText, HEAD_ROWS } from "./longText";
import { hiddenTextOf } from "./chatFindText";

const lines = (n: number) => Array.from({ length: n }, (_, i) => `行${i + 1}`).join("\n");

describe("長い依頼を閉じる（DEC-20261223-collapse-long-requests）", () => {
  it("短い依頼は閉じない（境目の行数まで）", () => {
    expect(foldLongText("")).toBeNull();
    expect(foldLongText("ログインを直して")).toBeNull();
    expect(foldLongText(lines(FOLD_ROWS))).toBeNull();
  });
  it("行の多い依頼は先頭の行だけ出し、残りと合わせると元の文になる", () => {
    const text = lines(FOLD_ROWS + 1);
    const f = foldLongText(text)!;
    expect(f.head).toBe(lines(HEAD_ROWS));
    expect(f.head + f.rest).toBe(text);
  });
  it("改行のない長い文も閉じる。全角は半角の2倍の幅で数える", () => {
    expect(foldLongText("a".repeat(100 * FOLD_ROWS))).toBeNull();
    expect(foldLongText("a".repeat(100 * FOLD_ROWS + 1))!.head).toBe("a".repeat(100 * HEAD_ROWS));
    expect(foldLongText("あ".repeat(50 * FOLD_ROWS + 1))!.head).toBe("あ".repeat(50 * HEAD_ROWS));
  });
  it("絵文字の途中で切らない", () => {
    const f = foldLongText("a" + "😀".repeat(1000))!;
    expect(f.head).toBe("a" + "😀".repeat((f.head.length - 1) / 2));
  });
  it("先頭の終わりの空行は出さない", () => {
    expect(foldLongText(`見出し\n\n\n\n\n${lines(20)}`)!.head).toBe("見出し");
  });
});

describe("閉じた依頼の検索（DEC-20261223-collapse-long-requests）", () => {
  const user = (text: string) => ({ kind: "user", text, tool: null });
  const closed = { toolOpen: false, detailsOpen: false, textOpen: false };
  it("閉じている間は、出していない残りだけを隠れた文にする", () => {
    const hidden = hiddenTextOf(user(lines(30)), closed)!;
    expect(hidden).toContain("行30");
    expect(hidden).toContain(`行${HEAD_ROWS + 1}\n`);
    expect(hidden).not.toContain(`行${HEAD_ROWS}\n`);
  });
  it("開いている・短いときは隠れた文がない", () => {
    expect(hiddenTextOf(user(lines(30)), { ...closed, textOpen: true })).toBeNull();
    expect(hiddenTextOf(user("短い"), closed)).toBeNull();
  });
});
