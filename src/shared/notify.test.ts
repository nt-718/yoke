import { describe, expect, it, vi } from "vitest";

const toast = vi.fn();
vi.mock("./notifications/store", () => ({ useNotifications: { getState: () => ({ toast }) } }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

const { notifyOnFail, toastError } = await import("./notify");
const { IpcError, errorMessage } = await import("./api/ipc");

describe("失敗を知らせる（DEC-20261212-toast-failed-actions）", () => {
  it("errorMessage は message がなくても空や undefined にしない", () => {
    expect(errorMessage(new IpcError({ code: "IO", message: "書けません", retryable: false }))).toBe("書けません");
    expect(errorMessage(new Error("x"))).toBe("x");
    expect(errorMessage({ message: "plain" })).toBe("plain");
    expect(errorMessage("文字列")).toBe("文字列");
    for (const e of [undefined, null, {}, new Error(""), { message: 3 }]) {
      const m = errorMessage(e);
      expect(m).not.toBe("");
      expect(m).not.toContain("undefined");
    }
  });
  it("toastError はエラーのトーストを出す", () => {
    toast.mockClear();
    toastError(new Error("だめ"));
    expect(toast).toHaveBeenCalledWith("error", "だめ");
  });
  it("notifyOnFail は失敗をトーストに出し、例外を投げずに undefined を返す", async () => {
    toast.mockClear();
    await expect(notifyOnFail(Promise.reject(new Error("失敗")))).resolves.toBeUndefined();
    expect(toast).toHaveBeenCalledWith("error", "失敗");
    toast.mockClear();
    await expect(notifyOnFail(Promise.resolve(5))).resolves.toBe(5);
    expect(toast).not.toHaveBeenCalled();
  });
});
