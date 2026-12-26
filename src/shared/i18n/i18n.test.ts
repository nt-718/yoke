import { afterEach, describe, expect, it } from "vitest";
import { quitText } from "../../app/quit";
import { fmtSeconds, turnSummary, type Turn } from "../../features/sessions/activity/activityView";
import { KIND_LABEL } from "../../features/viewer/model";
import { applyLabel, contextLine, PROPOSAL_STATUS } from "../../features/assistant/context";
import { actionSummary, EVENT_LABEL, triggerSummary } from "../../features/automations/model";
import { rootTitle } from "../../features/projects/fileTree";
import { effectiveActivity, fmtDuration, fmtNum, PROCESS_STATE, signalLabel, sourceLabel } from "../format";
import { initialLang, labels, lang, langPrefLabel, locale, parseLangPref, plural, setLang, tr } from "./index";

afterEach(() => setLang("ja"));

describe("表示言語", () => {
  it("前回の言語、なければブラウザの言語で始める", () => {
    expect(initialLang("en", "ja-JP")).toBe("en");
    expect(initialLang("ja", "en-US")).toBe("ja");
    expect(initialLang(null, "ja-JP")).toBe("ja");
    expect(initialLang(null, "ja")).toBe("ja");
    expect(initialLang(null, "fr-FR")).toBe("en");
    expect(initialLang("壊れた値", "en-US")).toBe("en");
  });

  it("切り替えると文言とロケールが変わる", () => {
    expect([lang(), tr("設定", "Settings"), locale()]).toEqual(["ja", "設定", "ja-JP"]);
    setLang("en");
    expect([lang(), tr("設定", "Settings"), locale()]).toEqual(["en", "Settings", "en-US"]);
  });

  it("設定値と選択肢", () => {
    expect(["system", "ja", "en", "fr", null].map(parseLangPref)).toEqual(["system", "ja", "en", "system", "system"]);
    setLang("en");
    expect(langPrefLabel("ja")).toBe("日本語");
    expect(langPrefLabel("system")).toBe("Match system");
  });

  it("ラベルの表は、読むたびに今の言語になる", () => {
    const L: Record<string, string> = labels(() => ({ a: tr("あ", "A"), b: "x" }));
    expect([L.a, L.z, "a" in L]).toEqual(["あ", undefined, true]);
    setLang("en");
    expect(L.a).toBe("A");
    expect(Object.entries(L)).toEqual([["a", "A"], ["b", "x"]]);
    expect({ ...L }).toEqual({ a: "A", b: "x" });
  });

  it("英語の複数形", () => {
    expect([plural(0, "item"), plural(1, "item"), plural(2, "branch", "branches"), plural(1200, "line")]).toEqual(["0 items", "1 item", "2 branches", "1,200 lines"]);
  });

  it("状態・整形・終了確認の文言が英語になる", () => {
    const session = { kind: "session" as const, id: "r" };
    expect(quitText([session], 1)).toMatchObject({ quit: "保存せず、停止して終了", careful: true });
    setLang("en");
    expect([PROCESS_STATE.lost.label, effectiveActivity("running", "awaiting_approval").label, effectiveActivity("exited", "working").label]).toEqual(["Lost", "Needs approval", "Exited"]);
    expect([fmtDuration("2026-01-01T00:00:00Z", "2026-01-01T02:05:00Z"), fmtNum(1234), fmtNum(null), signalLabel("Terminated: 15"), sourceLabel("claude_code:statusline")]).toEqual(["2h 5m", "1,234", "—", "signal 15 · SIGTERM", "Claude Code status line"]);
    expect(quitText([session], 1)).toMatchObject({ title: "You have unsaved changes", quit: "Stop and Quit Without Saving", careful: true });
    expect(quitText([session], 0)).toMatchObject({ quit: "Stop Sessions and Quit", careful: false });
  });

  it("作業の画面の文言が英語になる", () => {
    setLang("en");
    const t = { toolCount: 1, failedCount: 1, editedFiles: 2, additions: 12, deletions: 3, durationSec: 72 } as Turn;
    expect(turnSummary(t)).toBe("1 tool call (1 failed or denied) · 2 files edited +12 −3 · 1m 12s");
    expect([fmtSeconds(0.4), fmtSeconds(3900)]).toEqual(["<1s", "1h 5m"]);
    expect([KIND_LABEL.image, rootTitle({ base: true, repo: "web" })]).toEqual(["Image", "web (base folder, repository)"]);
  });

  it("自動化・アシスタントの文言が英語になる（AIへ渡す画面の1行も）", () => {
    setLang("en");
    expect(Object.keys(EVENT_LABEL)).toHaveLength(3);
    expect(triggerSummary({ kind: "schedule", schedule: { type: "daily", time: "09:00", weekdays: [1, 3] } })).toBe("Mon · Wed 09:00");
    expect(triggerSummary({ kind: "schedule", schedule: { type: "interval", minutes: 60 } })).toBe("Every 1 hour");
    expect(triggerSummary({ kind: "event", event: "approval_waiting", filter: { waitingMinutes: 10, projectId: "p" } }, { p: "web" })).toBe("Waiting for approval for 10 minutes (tasks in web)");
    expect([actionSummary({ kind: "launch_task", taskId: "t" }, { t: "Login" }), actionSummary({ kind: "send_prompt" })]).toEqual(["Launch “Login”", "Send to that session"]);
    expect(contextLine("Workspace", [{ kind: "Changes", label: 'a "b" [c]', id: "run:r1" }, { kind: "File", label: "", id: 'app/[id]/"x".tsx' }])).toBe('[yoke screen: Workspace / Changes "a b c" (run:r1) · File "app/[id]/x.tsx"]');
    expect([applyLabel({ kind: "memory" }), PROPOSAL_STATUS.expired.label]).toEqual(["Remember", "Expired"]);
  });
});
