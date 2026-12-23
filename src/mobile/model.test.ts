import { describe, expect, it } from "vitest";
import { asksLabel, codeReady, deviceNameGuess, formatCode, needsAnswer, pairCode, parseRoute, routeHash, runName, splitRuns, type PhoneRun } from "./model";
import { backoff } from "./http";

const run = (o: Partial<PhoneRun>): PhoneRun => ({ runId: "r", processState: "running", activityState: "working", attached: true, openApprovals: 0, openAttention: 0, features: { sendPrompt: true }, ...o }) as PhoneRun;

describe("スマホの画面", () => {
  it("対応待ちを先頭に、動いているもの・終わったものに分ける", () => {
    const rows = [run({ runId: "a" }), run({ runId: "b", openApprovals: 1 }), run({ runId: "c", processState: "exited", attached: false }), run({ runId: "d", activityState: "awaiting_input" })];
    const s = splitRuns(rows);
    expect([s.waiting, s.live, s.ended].map((l) => l.map((r) => r.runId))).toEqual([["b", "d"], ["a"], ["c"]]);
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
