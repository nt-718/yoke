import { beforeAll, describe, expect, it } from "vitest";
import { setLang } from "../../../../shared/i18n";
import { bytesToBase64, canSend, formatSize, IMAGE_MAX_BYTES, kindLabel, splitAttachmentMentions, splitFiles, type Attachment } from "./attachments";

beforeAll(() => setLang("ja"));

const f = (name: string, type: string, size = 10) => ({ name, type, size });
const att = (pending = false): Attachment => ({ id: "att_x", name: "a.png", bytes: 1, mediaType: "image/png", preview: null, pending });

describe("画像の添付", () => {
  it("Codex は画像だけを受け付け、大きさと数の上限で断る", () => {
    const r = splitFiles([f("a.png", "image/png"), f("b.svg", "image/svg+xml"), f("c.pdf", "application/pdf"), f("d.jpg", "image/jpeg", IMAGE_MAX_BYTES + 1), f("e.webp", "image/webp")], 0);
    expect(r.accept.map((x) => x.name)).toEqual(["a.png", "e.webp"]);
    expect(r.reject.map((x) => x.name)).toEqual(["b.svg", "c.pdf", "d.jpg"]);
    const full = splitFiles([f("a.png", "image/png"), f("b.png", "image/png")], 9);
    expect(full.accept.length).toBe(1);
    expect(full.reject[0].reason).toContain("10個");
  });

  it("Claude Code はファイルも受け付ける（DEC-20261205-chat-file-attachments）。Excel などは断る", () => {
    const r = splitFiles([f("売上.CSV", "text/csv"), f("doc.pdf", "application/pdf"), f("book.xlsx", ""), f("notes.md", ""), f("a.png", "image/png")], 0, true);
    expect(r.accept.map((x) => x.name)).toEqual(["売上.CSV", "doc.pdf", "notes.md", "a.png"]);
    expect(r.reject.map((x) => x.name)).toEqual(["book.xlsx"]);
    expect(kindLabel({ name: "売上.csv", kind: "file" })).toBe("CSV");
    expect(kindLabel({ name: "a.png", kind: "image" })).toBe("画像");
  });

  it("送った依頼の先頭の添付の指名を、ファイル名に分ける（ほかの @ は残す）", () => {
    const id = "att_" + "0".repeat(32);
    const p = (n: string) => `@"/Users/a/Library/Application Support/yoke/real/attachments/run_1/${id}/${n}"`;
    expect(splitAttachmentMentions(`${p("売上 2026.csv")} ${p("doc.pdf")} 集計して`)).toEqual({ files: ["売上 2026.csv", "doc.pdf"], rest: "集計して" });
    expect(splitAttachmentMentions(`${p("a.csv")}`)).toEqual({ files: ["a.csv"], rest: "" });
    expect(splitAttachmentMentions('@"/tmp/x.csv" 見て')).toEqual({ files: [], rest: '@"/tmp/x.csv" 見て' });
    expect(splitAttachmentMentions(`見て ${p("a.csv")}`).files).toEqual([]);
  });

  it("base64への変換は大きなデータでも正しい", () => {
    expect(bytesToBase64(new Uint8Array([0x89, 0x50, 0x4e, 0x47]))).toBe("iVBORw==");
    const big = new Uint8Array(100_000).map((_, i) => i % 256);
    expect(atob(bytesToBase64(big)).length).toBe(100_000);
  });

  it("送信の可否とサイズの表示", () => {
    expect(canSend("", [])).toBe(false);
    expect(canSend("  ", [att()])).toBe(true);
    expect(canSend("本文", [att(true)])).toBe(false);
    // コメントだけでも送れる（DEC-20261204-markdown-comments）。添付の保存中は送らない
    expect(canSend("", [], 1)).toBe(true);
    expect(canSend("", [att(true)], 1)).toBe(false);
    expect(formatSize(512)).toBe("512B");
    expect(formatSize(2048)).toBe("2KB");
    expect(formatSize(3 * 1024 * 1024)).toBe("3.0MB");
  });
});
