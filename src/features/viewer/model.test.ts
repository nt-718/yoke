import { describe, expect, it } from "vitest";
import * as M from "./model";

const enc = (s: string) => new TextEncoder().encode(s);

describe("種類とパス", () => {
  it("拡張子で種類を決める", () => {
    expect(M.viewKindOf("docs/設計.MD")).toBe("markdown");
    expect(M.viewKindOf("a.tsv")).toBe("csv");
    expect(M.viewKindOf("a/b.pdf")).toBe("pdf");
    expect(M.viewKindOf("x.svg")).toBe("image");
    expect(M.viewKindOf("out/Report.HTML")).toBe("html");
    expect(M.viewKindOf("index.htm")).toBe("html");
    for (const p of ["a.rs", ".md", "md", ".html", "a.xhtml", "dir.md/x"]) expect(M.viewKindOf(p), p).toBeNull();
    expect(["markdown", "csv", "html", "text", "pdf", "image", null].map((k) => M.isTextKind(k as M.FileKind | null))).toEqual([true, true, true, true, false, false, false]);
    expect(["a.md", "a.rs", "Dockerfile", ".env", "a.bin"].map(M.fileKindOf)).toEqual(["markdown", "text", "text", "text", "text"]);
  });
  it("文字のファイルを行に分ける", () => {
    expect(M.textLines("a\r\nb\n\nc\n")).toEqual(["a", "b", "", "c"]);
    expect(M.textLines("a")).toEqual(["a"]);
    expect(M.textLines("\n")).toEqual([""]);
    expect(M.textLines("")).toEqual([""]);
  });
  it("HTMLの中の参照を分類する（作業フォルダの外・URLは外部）", () => {
    expect(M.classifyHtmlRef("out/r.html", "img/a.png?v=1")).toEqual({ kind: "file", path: "out/img/a.png" });
    expect(M.classifyHtmlRef("out/r.html", "../logo.svg")).toEqual({ kind: "file", path: "logo.svg" });
    expect(M.classifyHtmlRef("r.html", "#sec")).toEqual({ kind: "anchor" });
    expect(M.classifyHtmlRef("r.html", "data:image/png;base64,AA")).toEqual({ kind: "data" });
    for (const h of ["https://e.com/a.png", "//cdn.e.com/x.css", "/abs.png", "../../x.png", "file:///etc/hosts", "javascript:alert(1)"]) expect(M.classifyHtmlRef("out/r.html", h), h).toEqual({ kind: "external" });
  });
  it("HTMLの表示はスクリプトと外部への接続を許さない", () => {
    expect(M.HTML_PREVIEW_CSP).toMatch(/^default-src 'none';/);
    expect(M.HTML_PREVIEW_CSP).not.toMatch(/script-src|connect-src|https?:|\*/);
  });
  it("文書からの相対リンクを解決し、外へ出るもの・URLは対象にしない", () => {
    expect(M.resolveRelative("docs/a.md", "b.md#x")).toBe("docs/b.md");
    expect(M.resolveRelative("docs/a.md", "../img/p.png")).toBe("img/p.png");
    expect(M.resolveRelative("a.md", "./adr/DEC-20261125-app-name-identifier.md")).toBe("adr/DEC-20261125-app-name-identifier.md");
    for (const h of ["../x.md", "/etc/hosts", "~/x.md", "https://e.com/a.md", "data:image/png;base64,x", "#top", ""]) expect(M.resolveRelative("a.md", h), h).toBeNull();
  });
  it("見出しのアンカー", () => {
    expect(M.headingSlug("3.1 方法（案）")).toBe("31-方法案");
    expect(M.headingSlug("Hello World")).toBe("hello-world");
  });
});

describe("文字コード", () => {
  it("UTF-8・BOM・Shift_JIS・UTF-16", () => {
    expect(M.decodeText(enc("日本"))).toEqual({ text: "日本", encoding: "UTF-8" });
    expect(M.decodeText(new Uint8Array([0xef, 0xbb, 0xbf, 0x61])).text).toBe("a");
    expect(M.decodeText(new Uint8Array([0x93, 0xfa, 0x96, 0x7b]))).toEqual({ text: "日本", encoding: "Shift_JIS" });
    expect(M.decodeText(new Uint8Array([0xff, 0xfe, 0x61, 0x00])).text).toBe("a");
  });
  it("base64をバイト列に戻す", () => {
    expect([...M.bytesOf("AP8=")]).toEqual([0, 255]);
  });
});

describe("CSV", () => {
  const p = (s: string, d = ",") => M.parseTable(s, d);
  it("引用符の中の改行・区切り・二重の引用符", () => {
    expect(p('a,b\r\n"x,1","改\n行"\n"say ""hi""",\n').rows).toEqual([
      ["a", "b"],
      ["x,1", "改\n行"],
      ['say "hi"', ""],
    ]);
  });
  it("末尾に改行がない・空行・BOM・空のファイル", () => {
    expect(p("﻿a,b\n\n1,2").rows).toEqual([["a", "b"], ["1", "2"]]);
    expect(p("").rows).toEqual([]);
    expect(p('a\n""').rows).toEqual([["a"]]);
    expect(p("a,b\n1,").rows[1]).toEqual(["1", ""]);
  });
  it("値の途中の引用符はそのまま。閉じていない引用符を知らせる", () => {
    expect(p('5" x,b').rows).toEqual([['5" x', "b"]]);
    expect(p('a\n"b').unclosed).toBe(true);
  });
  it("列数がそろわない行も読む。上限を超えたら知らせる", () => {
    expect(p("a\n1,2,3").cols).toBe(3);
    expect(M.parseTable("1\n2\n3\n", ",", 2)).toMatchObject({ rows: [["1"], ["2"]], truncated: true });
    expect(M.parseTable("1\n2\n", ",", 2).truncated).toBe(false);
    expect(M.parseTable("1,2,3", ",", 10, 2)).toMatchObject({ rows: [["1", "2"]], truncated: true });
  });
  it("区切り文字を判定する", () => {
    expect(M.detectDelimiter("a.tsv", "a,b")).toBe("\t");
    expect(M.detectDelimiter("a.csv", "a;b;c\n1;2;3")).toBe(";");
    expect(M.detectDelimiter("a.csv", '"x;y;z",b')).toBe(",");
    expect(M.detectDelimiter("a.csv", "a\tb\tc")).toBe("\t");
    expect(M.detectDelimiter("a.csv", "only")).toBe(",");
  });
  it("数値の判定・並べ替え（空は最後）・絞り込み", () => {
    expect(["1,234", "-3.5", "12%", "1e3"].map(M.numberOf)).toEqual([1234, -3.5, 12, 1000]);
    expect(["", "a", "1-2", "2026-11-29", ".", "%"].map(M.numberOf)).toEqual([null, null, null, null, null, null]);
    const rows = [["10", "あ"], ["9", "い"], ["", "う"], ["100", "ab"]];
    const num = M.numericColumns(rows, 2);
    expect(num).toEqual([true, false]);
    expect(M.viewRows(rows, "", { col: 0, dir: 1 }, num)).toEqual([1, 0, 3, 2]);
    expect(M.viewRows(rows, "", { col: 0, dir: -1 }, num)).toEqual([3, 0, 1, 2]);
    expect(M.viewRows(rows, "AB", null, num)).toEqual([3]);
  });
  it("列の幅は全角を2と数え、範囲に収める", () => {
    expect(M.columnWidths([["a", "日本語日本語", "x".repeat(99)]], 3)).toEqual([5, 12, 42]);
    // 後ろのほうにある長い値も見る
    expect(M.columnWidths(Array.from({ length: 5000 }, (_, i) => [i > 3000 ? "社員12345" : "a"]), 1)).toEqual([9]);
  });
});
