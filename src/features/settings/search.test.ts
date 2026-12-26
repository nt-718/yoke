import { describe, expect, it } from "vitest";
import { matchesQuery, normalizeForSearch, searchTextOf } from "./search";

describe("設定の検索（DEC-20261206-settings-search）", () => {
  it("全角・大文字・空白の違いを吸収する", () => {
    expect(normalizeForSearch("  ＰＡＴＨ　の\n追加 ")).toBe("path の 追加");
    expect(matchesQuery("追加のフォルダ PATH", "path")).toBe(true);
    expect(matchesQuery("Claude Code の既定", "ｃｌａｕｄｅ")).toBe(true);
  });

  it("空白で区切った語はすべて含むときだけ当たる", () => {
    expect(matchesQuery("macOS通知 承認待ち", "通知 承認")).toBe(true);
    expect(matchesQuery("macOS通知 承認待ち", "通知 配色")).toBe(false);
  });

  it("空の検索語は何にでも当たる", () => {
    expect(matchesQuery("なんでも", "   ")).toBe(true);
  });

  it("ホバーの説明（title）とアイコンの名前（aria-label）も対象にする", () => {
    // テストは DOM のない環境で動くので、使う分だけの要素を作る
    const node = (attrs: Record<string, string>, text = "", children: any[] = []): any => ({
      textContent: text,
      getAttribute: (k: string) => attrs[k] ?? null,
      querySelectorAll: () => children,
    });
    const el = node({}, "文脈", [node({ title: "会話の量の目安" }), node({ "aria-label": "置き場を追加" })]);
    const text = searchTextOf(el);
    expect(matchesQuery(text, "目安")).toBe(true);
    expect(matchesQuery(text, "置き場")).toBe(true);
    expect(matchesQuery(text, "配色")).toBe(false);
  });
});
