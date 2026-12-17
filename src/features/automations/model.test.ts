import { describe, expect, it } from "vitest";
import { actionSummary, actionsFor, emptyForm, formFromAutomation, needsTask, nextHourLocal, requestFromForm, triggerSummary } from "./model";
import { EMPTY_LAUNCH } from "../projects/taskLaunch";

describe("自動化のフォーム", () => {
  it("既定は平日9時にタスクを起動", () => {
    const f = emptyForm("task_1");
    const r = requestFromForm({ ...f, name: " 朝のレビュー " });
    expect(r.name).toBe("朝のレビュー");
    expect(r.trigger).toEqual({ kind: "schedule", schedule: { type: "daily", time: "09:00", weekdays: [1, 2, 3, 4, 5] } });
    expect(r.action).toEqual({ kind: "launch_task", taskId: "task_1", prompt: null, ifRunning: "skip" });
    expect(r.options).toEqual({ maxPerRun: 3, maxPerHour: 6, catchUp: false });
  });

  it("イベントでは選んだ種類の絞り込みだけを送る", () => {
    const f = { ...emptyForm(), triggerKind: "event" as const, event: "response_finished" as const, fExit: "failure" as const, fWaiting: 5, fProjectId: "prj_1", actionKind: "notify" as const };
    const r = requestFromForm(f);
    expect(r.trigger).toEqual({ kind: "event", event: "response_finished", filter: { projectId: "prj_1", taskId: null, exit: null, waitingMinutes: null } });
    expect(r.action).toEqual({ kind: "notify", message: null });
  });

  it("承認待ち・CLI終了では依頼を送れない（選んでいても通知に落とす）", () => {
    expect(actionsFor("event", "approval_waiting")).not.toContain("send_prompt");
    expect(actionsFor("event", "response_finished")).toContain("send_prompt");
    const f = { ...emptyForm(), triggerKind: "event" as const, event: "approval_waiting" as const, actionKind: "send_prompt" as const, prompt: "y" };
    expect(requestFromForm(f).action.kind).toBe("notify");
  });

  it("保存したものを読み込んで同じ要求に戻せる", () => {
    const saved = {
      name: "続き",
      enabled: false,
      trigger: { kind: "event", event: "approval_waiting", filter: { projectId: null, taskId: "t1", exit: null, waitingMinutes: 15 } },
      action: { kind: "notify", message: "承認してください" },
      options: { maxPerRun: 1, maxPerHour: 4, catchUp: false },
    };
    const r = requestFromForm(formFromAutomation(saved));
    expect(r).toEqual(saved);
    const sch = { name: "x", enabled: true, trigger: { kind: "schedule", schedule: { type: "interval", minutes: 90 } }, action: { kind: "launch_task", taskId: "t", prompt: "p", ifRunning: "send" }, options: { maxPerRun: 3, maxPerHour: 6, catchUp: true } };
    expect(requestFromForm(formFromAutomation(sch))).toEqual(sch);
  });

  it("タスクを指定せずに作るときは、プロジェクトにタスクを作って起動が既定", () => {
    const f = emptyForm();
    expect(f.actionKind).toBe("create_task");
    const r = requestFromForm({ ...f, name: "朝", aProjectId: "prj_1", prompt: "依存関係を確認", launch: { profileId: "", model: "opus", permissionMode: "plan", effort: "" } });
    expect(r.action).toEqual({ kind: "create_task", projectId: "prj_1", prompt: "依存関係を確認", launch: { profileId: null, model: "opus", permissionMode: "plan", effort: null } });
    // Codex のエージェントならモデル・モードは送らない。すべて既定なら空
    const codex = requestFromForm({ ...f, aProjectId: "prj_1", launch: { profileId: "prf_x", model: "opus", permissionMode: "plan", effort: "" } }, true);
    expect(codex.action).toMatchObject({ launch: { profileId: "prf_x", model: null, permissionMode: null } });
    expect(requestFromForm({ ...f, aProjectId: "p", launch: EMPTY_LAUNCH }).action).toMatchObject({ launch: {} });
  });

  it("スケジュールで GitHub を見に行くときは、タスクを作るか通知だけ。イベントではタスクを作れない", () => {
    expect(actionsFor("schedule", "response_finished", "github_review")).toEqual(["create_task", "notify"]);
    expect(actionsFor("schedule", "response_finished")).toContain("create_task");
    expect(actionsFor("event", "response_finished")).not.toContain("create_task");
    const f = { ...emptyForm(), watch: "github_review" as const, scheduleType: "interval" as const, minutes: 30, ghScope: "all" as const, actionKind: "launch_task" as const, catchUp: true };
    const r = requestFromForm(f);
    expect(r.trigger).toEqual({ kind: "github", watch: "review_requested", minutes: 30, scope: "all" });
    expect(r.action.kind).toBe("notify");
    expect(r.options.catchUp).toBe(false);
    // イベントに切り替えたら、見に行くものは使わない
    expect(requestFromForm({ ...f, triggerKind: "event" }).trigger.kind).toBe("event");
  });

  it("GitHub の自動化を読み込んで同じ要求に戻せる", () => {
    const saved = {
      name: "レビュー",
      enabled: true,
      trigger: { kind: "github", watch: "review_requested", minutes: 15, scope: "project" },
      action: { kind: "create_task", projectId: "p1", prompt: "見て", launch: { profileId: null, model: "opus", permissionMode: null, effort: null } },
      options: { maxPerRun: 3, maxPerHour: 6, catchUp: false },
    };
    const f = formFromAutomation(saved);
    expect([f.triggerKind, f.watch, f.scheduleType, f.minutes]).toEqual(["schedule", "github_review", "interval", 15]);
    expect(requestFromForm(f)).toEqual(saved);
  });

  it("スケジュールではタスクの指定が要る（作るとき・見に行くときは要らない）", () => {
    expect(needsTask({ triggerKind: "schedule", actionKind: "launch_task", watch: "github_review" })).toBe(false);
    expect(needsTask({ triggerKind: "schedule", actionKind: "launch_task" })).toBe(true);
    expect(needsTask({ triggerKind: "schedule", actionKind: "create_task" })).toBe(false);
    expect(needsTask({ triggerKind: "schedule", actionKind: "notify" })).toBe(false);
    expect(needsTask({ triggerKind: "event", actionKind: "launch_task" })).toBe(false);
  });

  it("1回だけの既定は次の正時", () => {
    expect(nextHourLocal(new Date(2026, 10, 27, 9, 41))).toBe("2026-11-27T10:00");
  });
});

describe("自動化の要約", () => {
  const names = { t1: "ログイン修正", p1: "Web" };
  it("スケジュール", () => {
    expect(triggerSummary({ kind: "schedule", schedule: { type: "daily", time: "09:00", weekdays: [1, 2, 3, 4, 5] } })).toBe("平日 09:00");
    expect(triggerSummary({ kind: "schedule", schedule: { type: "daily", time: "18:30", weekdays: [] } })).toBe("毎日 18:30");
    expect(triggerSummary({ kind: "schedule", schedule: { type: "daily", time: "08:00", weekdays: [1, 3] } })).toBe("月・水 08:00");
    expect(triggerSummary({ kind: "schedule", schedule: { type: "interval", minutes: 120 } })).toBe("2時間ごと");
    expect(triggerSummary({ kind: "schedule", schedule: { type: "once", at: "2026-12-01T09:30" } })).toBe("2026-12-01 09:30 に1回");
  });
  it("イベント", () => {
    expect(triggerSummary({ kind: "event", event: "response_finished", filter: { taskId: "t1" } }, names)).toBe("「ログイン修正」で応答終了");
    expect(triggerSummary({ kind: "event", event: "approval_waiting", filter: { projectId: "p1", waitingMinutes: 10 } }, names)).toBe("Webのタスクで承認待ちが10分続いた");
    expect(triggerSummary({ kind: "event", event: "process_exited", filter: { exit: "failure" } })).toBe("すべてのタスクでCLIが異常終了");
  });
  it("アクション", () => {
    expect(actionSummary({ kind: "launch_task", taskId: "t1", prompt: null }, names)).toBe("「ログイン修正」を起動");
    expect(actionSummary({ kind: "send_prompt", taskId: null, prompt: "続けて" })).toBe("そのセッションへ送信");
    expect(actionSummary({ kind: "notify", message: null })).toBe("通知");
    expect(actionSummary({ kind: "create_task", projectId: "p1", prompt: "x" }, names)).toBe("Webにタスクを作って起動");
  });
  it("GitHub", () => {
    expect(triggerSummary({ kind: "github", minutes: 15, scope: "project" })).toBe("15分ごとにGitHubのレビュー依頼を確認（プロジェクトのリポジトリ）");
    expect(triggerSummary({ kind: "github", minutes: 60, scope: "all" })).toBe("1時間ごとにGitHubのレビュー依頼を確認（すべてのリポジトリ）");
  });
});
