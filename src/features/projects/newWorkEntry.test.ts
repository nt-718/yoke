import { beforeEach, describe, expect, it, vi } from "vitest";
import { ALL_PROJECTS, openNewWorkForSelected, useUi } from "../../app/navigation/store";
import { defaultProjectId } from "./newWorkDraft";

vi.mock("../../shared/api/ipc", () => ({ call: vi.fn(), errorMessage: String }));
vi.mock("../terminal/registry", () => ({ dispose: vi.fn() }));

describe("新しい作業の入口（DEC-20261212-new-work-dialog）", () => {
  beforeEach(() => useUi.setState({ newWork: null, selectedProjectId: null, paletteOpen: false }));

  it("選んでいるプロジェクトを渡す", () => {
    useUi.setState({ selectedProjectId: "p2" });
    openNewWorkForSelected();
    expect(useUi.getState().newWork).toMatchObject({ projectId: "p2" });
  });
  it("選んでいない・「すべて」のときは渡さない（ダイアログが決める）", () => {
    openNewWorkForSelected();
    expect(useUi.getState().newWork).toMatchObject({ projectId: null });
    useUi.setState({ newWork: null, selectedProjectId: ALL_PROJECTS });
    openNewWorkForSelected();
    expect(useUi.getState().newWork).toMatchObject({ projectId: null });
  });
  it("既定は稼働中のセッションが多いもの、同じなら一覧の先頭", () => {
    expect(defaultProjectId([{ id: "a", liveRuns: 0 }, { id: "b", liveRuns: 2 }, { id: "c", liveRuns: 2 }])).toBe("b");
    expect(defaultProjectId([{ id: "a" }, { id: "b", liveRuns: 0 }])).toBe("a");
    expect(defaultProjectId([])).toBeNull();
    expect(defaultProjectId(undefined)).toBeNull();
  });
});
