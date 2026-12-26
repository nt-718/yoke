import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { UnifiedDiff } from "./ui";

const render = (text: string, lineNumbers?: boolean) => renderToStaticMarkup(createElement(UnifiedDiff, { text, lineNumbers }));
const text = "@@ -4,3 +4,3 @@\n same\n-old\n\\ No newline at end of file\n+new\n";

describe("差分の行の番号（DEC-20261223-diff-line-comments）", () => {
  it("指定しなければ属性を付けない", () => {
    expect(render(text)).not.toContain("data-l0");
  });
  it("今の行は新しい番号、消した行は変更前の番号。塊の見出しには付けない", () => {
    const out = render(text, true);
    expect(out).toContain('<div class="dl dl-hunk"><');
    expect(out).toContain('<div class="dl dl-ctx" data-l0="4" data-l1="4"><');
    expect(out).toContain('<div class="dl dl-del" data-l0="5" data-l1="5" data-side="old"><');
  });
  it("「\\ No newline」の行を数えず、続く行の番号をずらさない", () => {
    expect(render(text, true)).toContain('<div class="dl dl-add" data-l0="5" data-l1="5"><');
  });
  it("位置を読めない塊（マージの差分）の行には付けない", () => {
    expect(render("@@@ -1,2 -1,2 +1,3 @@@\n  a\n++b\n", true)).not.toContain("data-l0");
  });
});
