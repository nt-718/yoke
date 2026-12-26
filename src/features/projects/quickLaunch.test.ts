import { describe, expect, it } from "vitest";
import { onMainClone, previousRuns, quickLaunchBlockers, quickLaunchRequest } from "./quickLaunch";

const ok = { integration: { warnings: [] }, profileIssues: [], initialPrompt: { requested: true, send: true, chars: 10, reason: null } };

describe("作成して開始", () => {
  it("作ったテーマで、依頼文を最初のメッセージとして送る。CLIはプロジェクトの既定に任せる", () => {
    const r = quickLaunchRequest("task_1", "unit_1", { defaultProfileId: "prof_1" });
    expect(r).toMatchObject({ taskId: "task_1", profileId: "prof_1", workspace: { kind: "unit", id: "unit_1" }, initialPrompt: true, setTaskInProgress: true });
    expect("adapter" in r).toBe(false);
    expect(quickLaunchRequest("t", "u", null).profileId).toBeNull();
  });
  it("確認が要る点がなければダイアログを省く（infoの注意では止めない）", () => {
    expect(quickLaunchBlockers(ok, true)).toEqual([]);
    expect(quickLaunchBlockers({ ...ok, profileIssues: [{ severity: "info", message: "Codexの連携は未対応" }] }, true)).toEqual([]);
  });
  it("連携の警告・プロファイルの警告があれば止める", () => {
    expect(quickLaunchBlockers({ ...ok, integration: { warnings: ["既存のOTel設定"] } }, true)).toEqual(["既存のOTel設定"]);
    expect(quickLaunchBlockers({ ...ok, profileIssues: [{ severity: "warning", message: "不明なフラグ" }] }, true)).toEqual(["不明なフラグ"]);
    // タスクで選んだ権限モードの注意は止めない。エージェントの引数から来たものは止める（DEC-20261218-auto-mode-without-confirm）
    expect(quickLaunchBlockers({ ...ok, profileIssues: [{ severity: "warning", category: "permission", origin: "task", message: "auto" }] }, true)).toEqual([]);
    expect(quickLaunchBlockers({ ...ok, profileIssues: [{ severity: "warning", category: "permission", message: "auto" }] }, true)).toEqual(["auto"]);
  });
  it("依頼文があるのに送れないときは理由を出して止める。依頼文が空なら止めない", () => {
    const skip = { ...ok, initialPrompt: { requested: true, send: false, chars: 0, reason: "ヘルプのUsageに[prompt]がありません" } };
    expect(quickLaunchBlockers(skip, true)).toEqual(["頼むことを送れません（ヘルプのUsageに[prompt]がありません）"]);
    expect(quickLaunchBlockers({ ...skip, initialPrompt: { ...skip.initialPrompt, reason: "依頼文が空です" } }, false)).toEqual([]);
  });
});

describe("onMainClone", () => {
  it("プロジェクトのフォルダ・基準フォルダは本線、作業フォルダ・旧worktreeは本線ではない", () => {
    expect(onMainClone("project", 1)).toBe(true);
    expect(onMainClone("repo:app", 3)).toBe(true);
    expect(onMainClone("unit:u1", 1)).toBe(false);
    expect(onMainClone("wt-1", 1)).toBe(false);
    // Gitのリポジトリがないプロジェクト
    expect(onMainClone("project", 0)).toBe(false);
  });
});

describe("再開する会話の前のrun（DEC-20261205-resume-in-previous-view）", () => {
  it("同じ会話のrunだけを新しい順に返す", () => {
    const task = {
      sessions: [
        { sessionId: "s1", runId: "r1", startedAt: "2026-12-05T01:00:00Z" },
        { sessionId: "s2", runId: "r2", startedAt: "2026-12-05T03:00:00Z" },
        { sessionId: "s1", runId: "r3", startedAt: "2026-12-05T02:00:00Z" },
      ],
    };
    expect(previousRuns(task, "s1")).toEqual(["r3", "r1"]);
    expect(previousRuns(task, "nope")).toEqual([]);
    expect(previousRuns({}, "s1")).toEqual([]);
  });
});
