import { afterEach, describe, expect, it, vi } from "vitest";
import { asksLabel, codeReady, deviceNameGuess, formatCode, needsAnswer, nextWaiting, pairCode, parseRoute, routeHash, runName, showsState, splitRuns, timeLabel, type PhoneRun } from "./model";
import { backoff } from "./http";
import { isFromList, openedFromList } from "./nav";
import { isIos, keyBytes, pushSupport } from "./push";

const run = (o: Partial<PhoneRun>): PhoneRun => ({ runId: "r", processState: "running", activityState: "working", attached: true, openApprovals: 0, openAttention: 0, features: { sendPrompt: true }, ...o }) as PhoneRun;

describe("スマホの画面", () => {
  afterEach(() => vi.useRealTimers());
  it("対応待ち・次の指示待ち・作業中・終わったものに分ける", () => {
    const rows = [
      run({ runId: "a" }),
      run({ runId: "b", openApprovals: 1 }),
      run({ runId: "c", processState: "exited", attached: false }),
      run({ runId: "d", activityState: "awaiting_input" }),
      run({ runId: "e", activityState: "response_finished" }),
      run({ runId: "f", activityState: "response_finished", openApprovals: 1 }),
      run({ runId: "g", activityState: "unknown" }),
      run({ runId: "h", activityState: "response_finished", processState: "exited", attached: false }),
    ];
    const s = splitRuns(rows);
    expect([s.waiting, s.idle, s.live, s.ended].map((l) => l.map((r) => r.runId))).toEqual([["b", "d", "f"], ["e"], ["a", "g"], ["c", "h"]]);
  });
  it("見出しと違う状態のものだけ、行に状態を出す", () => {
    expect(showsState("waiting", run({}))).toBe(true);
    expect(showsState("idle", run({ activityState: "response_finished" }))).toBe(false);
    expect([showsState("live", run({})), showsState("live", run({ activityState: "unknown" })), showsState("live", run({ processState: "starting" }))]).toEqual([false, true, true]);
    expect([showsState("ended", run({ processState: "exited" })), showsState("ended", run({ processState: "failed" })), showsState("ended", run({ processState: "lost" }))]).toEqual([false, true, true]);
  });
  it("時刻は、何の時刻かを添える。取れていないものを「終了」と書かない", () => {
    vi.useFakeTimers({ now: new Date("2026-12-26T09:00:00Z") });
    const at = (min: number) => new Date(Date.now() - min * 60_000).toISOString();
    const t = (section: "waiting" | "idle" | "live" | "ended", o: Partial<PhoneRun>) => timeLabel(section, run({ activityUpdatedAt: null, startedAt: null, endedAt: null, ...o }));
    expect(t("idle", { activityUpdatedAt: at(25) })).toBe("25分前に応答終了");
    expect(t("idle", { activityUpdatedAt: at(0) })).toBe("たった今、応答終了");
    expect(t("ended", { startedAt: at(240), endedAt: at(180) })).toBe("3時間前に終了");
    expect(t("ended", { startedAt: at(240) })).toBe("4時間前に開始");
    expect([t("idle", {}), t("ended", {}), t("idle", { activityUpdatedAt: "x" }), t("live", { activityUpdatedAt: at(3) })]).toEqual([null, null, null, null]);
  });
  it("次の対応待ちは、今の会話と答えを待っていないものを除いた先頭", () => {
    const rows = [run({ runId: "a", openApprovals: 1 }), run({ runId: "b" }), run({ runId: "c", openApprovals: 1 }), run({ runId: "d", activityState: "awaiting_input" })];
    expect(nextWaiting(rows, "a")).toMatchObject({ run: { runId: "c" }, more: 1 });
    expect(nextWaiting(rows, "c")).toMatchObject({ run: { runId: "a" }, more: 1 });
    expect(nextWaiting([rows[0], rows[1]], "a")).toEqual({ run: null, more: 0 });
  });
  it("一覧から進んだものだけ、「←」で履歴を戻す", () => {
    const [list, one, two] = ["#/", "#/run/a", "#/run/b"].map(parseRoute);
    expect(openedFromList(list, one, null)).toBe(true);
    // 会話から一覧へ・会話から会話へ・端末の「進む」で来たもの
    expect([openedFromList(one, list, null), openedFromList(one, two, null), openedFromList(list, one, { yokeFromList: true })]).toEqual([false, false, false]);
    expect([null, undefined, "x", {}, { yokeFromList: true }].map(isFromList)).toEqual([false, false, false, false, true]);
  });
  it("yoke の管理から外れたセッションは、承認待ちの記録が残っていても対応待ちにしない", () => {
    expect(needsAnswer(run({ attached: false, openApprovals: 1 }))).toBe(false);
  });
  it("見出しは、付けた名前。エージェント名のままならタスク名", () => {
    expect(runName(run({ sessionTitle: "調査の続き", agentName: "実装係", taskTitle: "ログイン修正" }))).toBe("調査の続き");
    expect(runName(run({ sessionTitle: "実装係", agentName: "実装係", taskTitle: "ログイン修正" }))).toBe("ログイン修正");
    expect(runName(run({ sessionTitle: "実装係", agentName: "実装係", taskTitle: null }))).toBe("実装係");
    expect(runName(run({ sessionTitle: null, agentName: null, taskTitle: "ログイン修正" }))).toBe("ログイン修正");
  });
  it("画面の行き来は # で往復できる", () => {
    for (const r of [{ screen: "list" }, { screen: "new" }, { screen: "run", runId: "run_01ab" }] as const) expect(parseRoute(routeHash(r))).toEqual(r);
    expect(parseRoute("#/run/../x")).toEqual({ screen: "list" });
    expect(parseRoute("")).toEqual({ screen: "list" });
  });
  it("端末の名前の候補", () => {
    expect(deviceNameGuess("Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)", 5)).toBe("iPhone");
    expect(deviceNameGuess("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", 5)).toBe("iPad");
    expect(deviceNameGuess("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", 0)).toBe("Mac");
    expect(deviceNameGuess("x", 0)).toBe("");
  });
  it("合言葉は小文字・空白・区切りなしでも同じ形にする", () => {
    expect(formatCode("ab cd2345")).toBe("ABCD-2345");
    expect(formatCode("abcd-")).toBe("ABCD");
    expect(formatCode("ABCD-23456789")).toBe("ABCD-2345");
    expect([codeReady("ABCD-2345"), codeReady("ABCD-234")]).toEqual([true, false]);
  });
  it("QR で開いた場所から合言葉を取り出す（決まった形だけ）", () => {
    expect(pairCode("#/pair/ABCD2345")).toBe("ABCD-2345");
    for (const h of ["", "#/", "#/pair/", "#/pair/ABCD234", "#/pair/ABCD23456", "#/pair/ABCD-345", "#/pair/ABCD2345/x"]) expect(pairCode(h)).toBe("");
    expect(parseRoute("#/pair/ABCD2345")).toEqual({ screen: "list" });
  });
  it("質問・計画の確認は、承認待ちと分けて出す", () => {
    expect([asksLabel({ asks: "question" }), asksLabel({ asks: "plan" }), asksLabel({ asks: null }), asksLabel(undefined)]).toEqual(["質問", "計画の確認", null, null]);
  });
  it("つながらないときは間を空けて試す", () => {
    expect([1, 2, 3, 4, 5, 9].map(backoff)).toEqual([1000, 2000, 4000, 8000, 15000, 15000]);
  });
});

describe("スマホへの通知", () => {
  it("iPhone は、ホーム画面から開くまで受け取れないと分かる", () => {
    expect(pushSupport({ api: true, ios: true, home: true })).toBe("ok");
    expect(pushSupport({ api: true, ios: false, home: false })).toBe("ok");
    expect(pushSupport({ api: false, ios: true, home: false })).toBe("needsHome");
    expect([pushSupport({ api: false, ios: true, home: true }), pushSupport({ api: false, ios: false, home: false })]).toEqual(["unsupported", "unsupported"]);
  });
  it("iPad は Mac と名乗るので、触れる点の数で見分ける", () => {
    expect([isIos("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0)", 5), isIos("Mozilla/5.0 (Macintosh)", 5), isIos("Mozilla/5.0 (Macintosh)", 0), isIos("Mozilla/5.0 (Linux; Android 15)", 5)]).toEqual([true, true, false, false]);
  });
  it("本体の鍵を、ブラウザに渡す形にする", () => {
    expect([...keyBytes("-_8B")]).toEqual([251, 255, 1]);
  });
});
