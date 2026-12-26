import { describe, expect, it } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { Markdown, MarkdownFile } from "./ui";

const html = (text: string) => renderToStaticMarkup(createElement(Markdown, { text }));

describe("Markdown（GFM）", () => {
  it("表をtableとして描画し、横スクロールの枠で囲む", () => {
    const out = html("| 項目 | 値 |\n| --- | ---: |\n| a | `1` |\n| b | 2 |\n");
    expect(out).toContain('<div class="md-table"><table>');
    expect(out).toContain("<th>項目</th>");
    expect(out).toContain('<td style="text-align:right"><code>1</code></td>');
    expect(out).not.toContain("<p>| 項目");
  });

  it("取り消し線・タスクリスト（表示のみ）", () => {
    const out = html("~~古い~~\n\n- [x] 済み\n- [ ] 未\n");
    expect(out).toContain("<del>古い</del>");
    expect(out).toContain('<li class="task-list-item"><input type="checkbox" disabled="" readOnly="" checked=""/> 済み</li>');
    expect(out).toContain('<li class="task-list-item"><input type="checkbox" disabled="" readOnly=""/> 未</li>');
  });

  it("HTMLは解釈せず、リンクは外部ブラウザで開く形にする", () => {
    const out = html('<script>alert(1)</script>\n\nhttps://example.com と <b>x</b>');
    expect(out).not.toContain("<script>");
    expect(out).not.toContain("<b>");
    expect(out).toContain('<a href="#" title="https://example.com">https://example.com</a>');
  });
});

describe("Markdown（ファイル参照のリンク。DEC-20261127-open-chat-file-refs）", () => {
  const link = { test: (t: string) => /\.ts(:\d+)?$/.test(t), open: () => {}, title: "開く" };
  const out = (text: string) => renderToStaticMarkup(createElement(Markdown, { text, codeLink: link }));
  it("1行のインラインコードのうち test が真のものだけクリックできる", () => {
    const o = out("`a/b.ts:93` と `setIsLoading(false)`\n\n```ts\nconst x = 1;\n```\n");
    expect(o).toContain('<code class="code-link" role="link" tabindex="0" title="開く">a/b.ts:93</code>');
    expect(o).toContain("<code>setIsLoading(false)</code>");
    expect(o).toContain('<code class="language-ts">const x = 1;');
  });
  it("http(s)以外のリンク先がファイルならアプリ内で開き、URLは従来どおり", () => {
    expect(out("[b.ts](src/b.ts:3)")).toContain('<a href="#" class="code-link-a" role="link" tabindex="0" title="開く">b.ts</a>');
    expect(out("[x](https://example.com/a.ts)")).toContain('<a href="#" title="https://example.com/a.ts">x</a>');
  });
  it("指定がなければ従来の表示", () => {
    expect(html("`a/b.ts:93`")).toContain("<code>a/b.ts:93</code>");
  });
});

describe("Markdown（原文の行。DEC-20261204-markdown-comments）", () => {
  const doc = "# 見出し\n\n本文の\n2行目\n\n- 項目\n\n| a |\n| - |\n| 1 |\n\n```\nx\n```\n";
  it("指定するとブロックに原文の行を付ける（前にある行の数だけずらす）", () => {
    const o = renderToStaticMarkup(createElement(Markdown, { text: doc, sourceLines: 0 }));
    expect(o).toContain('<h1 data-l0="1" data-l1="1">見出し</h1>');
    expect(o).toContain('<p data-l0="3" data-l1="4">本文の\n2行目</p>');
    expect(o).toContain('<li data-l0="6" data-l1="6">項目</li>');
    expect(o).toContain('<div class="md-table" data-l0="8" data-l1="10"><table>');
    expect(o).toContain('<pre data-l0="12" data-l1="14">');
    expect(renderToStaticMarkup(createElement(Markdown, { text: "a", sourceLines: 5 }))).toContain('<p data-l0="6" data-l1="6">a</p>');
  });
  it("ファイルでは frontmatter の行の分もずらす", () => {
    const o = renderToStaticMarkup(createElement(MarkdownFile, { text: "---\ntitle: x\n---\n\n本文\n", sourceLines: 0 }));
    expect(o).toContain('<p data-l0="5" data-l1="5">本文</p>');
  });
  it("指定がなければ行を付けない（従来の表示と同じ）", () => {
    const plain = renderToStaticMarkup(createElement(Markdown, { text: doc }));
    expect(plain).not.toContain("data-l0");
    expect(plain).toContain("<h1>見出し</h1>");
  });
});
