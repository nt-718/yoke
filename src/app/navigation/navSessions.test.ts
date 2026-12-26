import { describe, expect, it } from "vitest";
import type { ActiveWork } from "../../features/executions/active";
import { navSections, onePerTask } from "./navSessions";

const row = (runId: string, taskId: string, state: "wait" | "live" | "ended") => ({
  runId,
  taskId,
  processState: state === "ended" ? "exited" : "running",
  activityState: state === "wait" ? "awaiting_input" : "working",
  openApprovals: 0,
});
const ids = (rows: { runId: string }[]) => rows.map((r) => r.runId);

describe("サイドメニューのセッション（DEC-20261223-group-sidebar-sessions）", () => {
  it("1タスクにつき最新の1行。ただし対応待ちのセッションがあればそちらを出す", () => {
    expect(ids(onePerTask([row("new", "t1", "live"), row("old", "t1", "ended")]))).toEqual(["new"]);
    expect(ids(onePerTask([row("new", "t1", "live"), row("old", "t1", "wait"), row("x", "t2", "live")]))).toEqual(["old", "x"]);
    expect(ids(onePerTask([row("new", "t1", "wait"), row("old", "t1", "wait")]))).toEqual(["new"]);
  });

  it("任せたタスクは、返事を待てば対応待ち、進んでいれば会話が終わっていても稼働中に出す（DEC-20261226-hand-off）", () => {
    const work = (state: string, waitingFor: string | null) => ({ state, waitingFor }) as ActiveWork;
    const rows = [row("a", "t1", "live"), row("b", "t2", "ended"), row("c", "t3", "ended"), row("d", "t4", "ended")];
    const map = new Map([["t1", work("running", "gate")], ["t2", work("running", null)], ["t3", work("paused", null)]]);
    const s = navSections(rows, [], map);
    expect(ids(s.attention)).toEqual(["a"]);
    expect(ids(s.live)).toEqual(["b"]);
    expect(ids(s.ended)).toEqual(["c", "d"]);
    expect(ids(navSections([], [row("f", "t1", "live")], map).attention)).toEqual(["f"]);
  });

  it("任せた作業の担当が動いていても、動いているまとめ役を出す。担当が対応待ちなら担当を出す", () => {
    const worker = (state: "wait" | "live") => ({ ...row("worker", "t1", state), managedWorker: 1 });
    expect(ids(onePerTask([worker("live"), row("parent", "t1", "live")]))).toEqual(["parent"]);
    expect(ids(onePerTask([worker("wait"), row("parent", "t1", "live")]))).toEqual(["worker"]);
    expect(ids(onePerTask([worker("live"), row("parent", "t1", "ended")]))).toEqual(["worker"]);
  });

  it("対応待ち・稼働中・終了に分け、節の中の並びは保つ", () => {
    const s = navSections([row("a", "t1", "ended"), row("b", "t2", "live"), row("c", "t3", "wait"), row("d", "t4", "live")], []);
    expect(ids(s.attention)).toEqual(["c"]);
    expect(ids(s.live)).toEqual(["b", "d"]);
    expect(ids(s.ended)).toEqual(["a"]);
    expect(s.favorites).toEqual([]);
  });

  it("お気に入りは状態で分けない。対応待ちの間だけ対応待ちへ移し、同じタスクを2回出さない", () => {
    const fav = [row("f1", "t1", "ended"), row("f2", "t2", "wait")];
    const s = navSections([row("f1", "t1", "ended"), row("f2", "t2", "wait"), row("b", "t3", "live")], fav);
    expect(ids(s.attention)).toEqual(["f2"]);
    expect(ids(s.favorites)).toEqual(["f1"]);
    expect(ids(s.live)).toEqual(["b"]);
    expect(s.ended).toEqual([]);
  });
});
