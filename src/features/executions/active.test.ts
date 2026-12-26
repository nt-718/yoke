import { describe, expect, it } from "vitest";
import { afterText, initialPicks, nextText, nowText, replyLines, shortText, stepName, turns, unanswered, workRunIds, type ActiveWork } from "./active";

const work = (o: Partial<ActiveWork> = {}): ActiveWork => ({
  id: "e1", taskId: "t1", taskTitle: "見直し", projectId: "p", projectName: "P", adapter: "claude_code", state: "running", parentRunId: "r-lead", parentSessionId: "s-lead",
  updatedAt: "2026-12-26T10:00:00Z", workerRunIds: ["r-w1"], finalApproval: false, stepsTotal: 6, stepsDone: 2,
  step: { id: "S3", title: "案を確かめる", index: 3, state: "running", agent: { id: "a", name: "レビュアー" } }, nextAsk: null, waitingFor: null, ...o,
});
const at = (state: string) => work({ step: { ...work().step!, state } });

describe("任せていることの文", () => {
  it("だれが何をしているかを、内部の ID を出さずに言う", () => {
    expect(nowText(work())).toBe("レビュアーが「案を確かめる」を進めています");
    expect(shortText(work())).toBe("3/6 レビュアーが作業中");
    expect(stepName({ index: 4, agent: null })).toBe("工程4 担当");
    expect(nowText(at("checking"))).toBe("「案を確かめる」の結果を確かめています");
    expect(nowText(at("rework"))).toBe("「案を確かめる」を直しています");
    expect(nowText(at("pending"))).toBe("「案を確かめる」に取りかかります");
    expect(nowText(work({ step: null }))).toBe("仕上げています");
    expect(nowText(work({ step: null, stepsTotal: undefined }))).toBe("進め方を考えています");
  });

  it("返事を待つ間と、自分で止めた間は、進んでいるとは言わない", () => {
    expect(shortText(work({ waitingFor: "gate" }))).toBe("あなたの返事を待っています");
    expect(nextText(work({ waitingFor: "gate" }))).toBe("");
    expect(shortText(work({ waitingFor: "lead" }))).toBe("止まっています。ご確認ください");
    expect(shortText(work({ state: "paused" }))).toBe("一時停止しています");
    expect(shortText(at("checking"))).toBe("3/6 結果を確認中");
    expect(shortText(at("pending"))).toBe("3/6 次の準備中");
  });

  it("次に声をかけるときを言う", () => {
    expect(nextText(work({ nextAsk: { id: "S4", title: "案を選ぶ", index: 4, state: "pending" } }))).toBe("次に声をかけるのは、「案を選ぶ」ができたときです");
    expect(nextText(work({ finalApproval: true }))).toBe("次に声をかけるのは、できあがりを見ていただくときです");
    expect(nextText(work())).toBe("できあがりまで、決めていただく予定はありません");
    expect(nextText(work({ stepsTotal: undefined }))).toBe("聞くことがあればお知らせします");
  });

  it("返事のあとに始まることを言う", () => {
    const steps = [{ id: "S4", title: "選ぶ", state: "awaiting_approval" }, { id: "S5", title: "図", state: "skipped" }, { id: "S6", title: "直す", state: "pending", agent: { name: "エンジニア" } }];
    expect(afterText(steps, "S4")).toBe("このあと、エンジニアが「直す」を始めます");
    expect(afterText(steps.slice(0, 2), "S4")).toBe("このあと、仕上げに入ります");
  });
});

describe("質問への返事", () => {
  const ask = { title: "?", questions: [{ text: "進める案", options: ["A", "B"], recommended: "B" }, { text: "説明文", options: ["いつも", "ときどき"], recommended: "知らない選択肢" }] };

  it("おすすめを選んでおき、選択肢にないおすすめは選ばない", () => {
    expect(initialPicks(ask)).toEqual([1, null]);
    expect(unanswered(ask, [1, null])).toBe("説明文");
    expect(unanswered(ask, [1, 0])).toBeNull();
    expect(initialPicks(undefined)).toEqual([]);
  });

  it("伝わる言葉を、送る前に見せる", () => {
    expect(replyLines(ask, [1, 0], " 余白を広く ")).toEqual(["進める案 → B", "説明文 → いつも", "余白を広く"]);
    expect(replyLines(ask, [null, 9], "")).toEqual([]);
  });
});

describe("あなたの番への移動", () => {
  it("返事を待つものを古い順に、次にエラー、最後に応答を終えた会話。任せた作業の会話は、応答を終えていても数えない", () => {
    const list = [work({ waitingFor: "gate", updatedAt: "2026-12-26T10:00:00Z" }), work({ id: "e2", taskId: "t2", parentRunId: "r2", workerRunIds: [] })];
    const attention = [
      { kind: "approval", runId: "a2", createdAt: "2026-12-26T11:00:00Z" },
      { kind: "input", runId: "a1", createdAt: "2026-12-26T09:00:00Z" },
      { kind: "error", runId: "x", createdAt: "2026-12-26T08:00:00Z" },
      { kind: "managed", taskId: "t1" },
    ];
    const live = ["r-lead", "r2", "a1", "free"].map((runId) => ({ runId, activityState: "response_finished", activityUpdatedAt: "1" }));
    expect(turns(list, attention, live).map((t) => `${t.kind}:${t.id}`)).toEqual(["run:a1", "task:t1", "run:a2", "run:x", "run:free"]);
    expect([...workRunIds(list)]).toEqual(["r-lead", "r-w1", "r2"]);
  });
});
