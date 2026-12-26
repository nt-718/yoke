import { afterEach, describe, expect, it } from "vitest";
import { answerConfirm, askConfirm, askStop, stopNeedsConfirm, useConfirm } from "./confirm";

afterEach(() => answerConfirm(false));
const req = { title: "t", message: "m", label: "削除" };
const claude = { features: { resume: true }, activityState: "response_finished" };

describe("取り消せない操作の確認（DEC-20261130-confirm-destructive-actions）", () => {
  it("実行を選んだときだけ true を返し、答えたら閉じる", async () => {
    const yes = askConfirm(req);
    expect(useConfirm.getState().pending?.title).toBe("t");
    answerConfirm(true);
    expect(await yes).toBe(true);
    expect(useConfirm.getState().pending).toBeNull();
    const no = askConfirm(req);
    answerConfirm(false);
    expect(await no).toBe(false);
  });
  it("次の確認を出すと、前の確認は取り消しになる", async () => {
    const first = askConfirm(req);
    const second = askConfirm({ ...req, title: "t2" });
    expect(await first).toBe(false);
    answerConfirm(true);
    expect(await second).toBe(true);
  });
  it("停止は、応答を終えて再開できる会話のときだけ尋ねない", async () => {
    expect(stopNeedsConfirm(claude)).toBe(false);
    for (const activityState of ["working", "awaiting_approval", "awaiting_input", "unknown", null]) expect(stopNeedsConfirm({ ...claude, activityState })).toBe(true);
    // 再開できない（会話の ID がない・CLI が対応しない）なら尋ねる。CLI の名前では決めない（DEC-20261212-feature-based-ui）
    expect(stopNeedsConfirm({ ...claude, features: { resume: false } })).toBe(true);
    expect(stopNeedsConfirm({ ...claude, features: null })).toBe(true);
    expect(await askStop(claude)).toBe(true);
    expect(useConfirm.getState().pending).toBeNull();
  });
});
