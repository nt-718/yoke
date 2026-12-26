import { describe, expect, it } from "vitest";
import { addDays, dateInZone, effectiveActivity, sessionLabel, sessionName, fmtPct, fmtTokens, fmtUsd, plainOneLine, signalLabel, sourceLabel, tokenTotal } from "./format";

describe("未取得と0の区別", () => {
  it("null/undefinedは「—」、0は0として表示する", () => {
    expect(fmtTokens(null)).toBe("—");
    expect(fmtTokens(undefined)).toBe("—");
    expect(fmtTokens(0)).toBe("0");
    expect(fmtUsd(null)).toBe("—");
    expect(fmtUsd(0)).toBe("$0.000");
    expect(fmtPct(null)).toBe("—");
  });
  it("総数を出せない部分計測はnull", () => {
    expect(tokenTotal({ derived: { total: null } })).toBeNull();
    expect(tokenTotal({ derived: { total: 1200 } })).toBe(1200);
    expect(tokenTotal(undefined)).toBeNull();
  });
});

describe("実効の活動状態", () => {
  it("プロセス終了後は古い活動状態を表示しない", () => {
    expect(effectiveActivity("exited", "awaiting_approval").label).toBe("終了");
    expect(effectiveActivity("lost", "working").label).toBe("切断");
  });
  it("稼働中で状態不明なら「稼働中・詳細状態不明」", () => {
    expect(effectiveActivity("running", "unknown").label).toBe("稼働中・詳細状態不明");
    expect(effectiveActivity("running", "response_finished").label).toBe("応答終了");
  });
  it("稼働中で状態不明は、終了と違う色（中抜き）にする", () => {
    expect(effectiveActivity("running", "unknown").tone).toBe("live-unknown");
    expect(effectiveActivity("exited", "unknown").tone).toBe("muted");
  });
});

describe("日付", () => {
  it("月をまたぐ加算", () => {
    expect(addDays("2026-11-30", 1)).toBe("2026-12-01");
    expect(addDays("2026-03-01", -1)).toBe("2026-02-28");
  });
  it("設定のタイムゾーンで今日を決める（DEC-20261212-today-by-timezone）", () => {
    // 2026-12-12 15:30 UTC：東京は 13日 0:30、ロサンゼルスは 12日 7:30
    const t = new Date("2026-12-12T15:30:00Z");
    expect(dateInZone("Asia/Tokyo", t)).toBe("2026-12-13");
    expect(dateInZone("America/Los_Angeles", t)).toBe("2026-12-12");
    expect(dateInZone("UTC", new Date("2026-12-31T23:59:59Z"))).toBe("2026-12-31");
  });
  it("タイムゾーンが未指定・不正なら Mac の日付", () => {
    const t = new Date(2026, 0, 2, 12);
    expect(dateInZone(undefined, t)).toBe("2026-01-02");
    expect(dateInZone("Not/AZone", t)).toBe("2026-01-02");
  });
});

describe("表示用の整形（DEC-20261127-screen-wording）", () => {
  it("依頼文のMarkdownを1行にする", () => {
    const md = "## 目的\nログインを直す\n\n## 完了の条件\n| 項目 | 確認方法 |\n| --- | :---: |\n| テスト | `npm test` が通る |\n- [x] **再現** しない\n[手順](https://x)";
    expect(plainOneLine(md)).toBe("目的 ／ ログインを直す ／ 完了の条件 ／ 項目・確認方法 ／ テスト・npm test が通る ／ 再現 しない ／ 手順");
    expect(plainOneLine("")).toBe("");
  });
  it("シグナルと取得元", () => {
    expect(signalLabel("Terminated: 15")).toBe("シグナル15・SIGTERM");
    expect(signalLabel("9")).toBe("シグナル9・SIGKILL");
    expect(signalLabel("odd")).toBe("シグナル odd");
    expect(sourceLabel("claude_code:statusline")).toBe("Claude Codeのstatus line");
    expect(sourceLabel("codex:app_server")).toBe("Codexのapp-server");
    expect(sourceLabel("hook")).toBe("hooks");
  });
});

describe("エージェント（セッション）の表示名", () => {
  it("付けた名前を優先し、空白だけ・未設定ならタスク名", () => {
    expect(sessionName({ sessionTitle: "レビュー担当", taskTitle: "ログイン修正" })).toBe("レビュー担当");
    expect(sessionName({ sessionTitle: "  ", taskTitle: "ログイン修正" })).toBe("ログイン修正");
    expect(sessionName({ sessionTitle: null, taskTitle: "ログイン修正" })).toBe("ログイン修正");
    expect(sessionName(null)).toBe("");
  });
  it("エージェントのアイコンを添える（なければ名前だけ）", () => {
    expect(sessionLabel({ agentIcon: "🔍", sessionTitle: "レビュー専用", taskTitle: "t" })).toBe("🔍 レビュー専用");
    expect(sessionLabel({ agentIcon: " ", sessionTitle: null, taskTitle: "t" })).toBe("t");
    expect(sessionLabel({ taskTitle: "t" })).toBe("t");
  });
});
