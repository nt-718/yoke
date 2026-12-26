import { describe, expect, it } from "vitest";
import { bookmarkLabel, byItem, useBookmarkJump, type Bookmark } from "./bookmarks";

const b = (itemId: string, x: Partial<Bookmark> = {}): Bookmark => ({ id: `bkm_${itemId}`, sessionId: "s", itemId, role: "assistant", excerpt: "", itemTs: null, createdAt: "", taskId: "t", sessionTitle: null, taskTitle: "", projectId: "p", runId: "r", ...x });

describe("チャットのブックマーク（DEC-20261218-chat-bookmarks）", () => {
  it("要約がなければ発言の種類を見出しにする", () => {
    expect(bookmarkLabel(b("a", { excerpt: "設計の方針" }))).toBe("設計の方針");
    expect(bookmarkLabel(b("a", { role: "user" }))).toBe("（自分の発言）");
    expect(bookmarkLabel(b("a"))).toBe("（返答）");
  });
  it("項目 ID で引ける", () => {
    expect(byItem([b("u1"), b("a1")]).get("a1")?.id).toBe("bkm_a1");
  });
  it("飛ぶ合図は1回だけ使い、古い合図で新しい合図を消さない", () => {
    const s = useBookmarkJump.getState();
    s.request("r1", "u1");
    const first = useBookmarkJump.getState().jump!;
    s.request("r1", "a1");
    useBookmarkJump.getState().done(first.seq);
    expect(useBookmarkJump.getState().jump?.itemId).toBe("a1");
    useBookmarkJump.getState().done(useBookmarkJump.getState().jump!.seq);
    expect(useBookmarkJump.getState().jump).toBeNull();
  });
});
