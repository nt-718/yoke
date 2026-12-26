import { describe, expect, it } from "vitest";
import { fmtSeconds, outcomeLabel, stepTarget, toolMeta, toolStatusLabel, turnSummary, type ToolStep, type Turn } from "./activityView";

const tool = (p: Partial<ToolStep>): ToolStep => ({ type: "tool", ts: null, name: "Bash", title: "npm test", status: "ok", durationSec: null, additions: 0, deletions: 0, approval: null, ...p });
const turn = (p: Partial<Turn>): Turn => ({ index: 1, startedAt: "", prompt: "", endedAt: null, outcome: "finished", durationSec: null, toolCount: 0, failedCount: 0, editedFiles: 0, additions: 0, deletions: 0, reply: null, steps: [], stepsOmitted: 0, ...p });

describe("活動履歴の表示", () => {
  it("所要時間", () => {
    expect([null, 0.2, 8, 72, 120, 3900, 7200].map(fmtSeconds)).toEqual(["", "1秒未満", "8秒", "1分12秒", "2分", "1時間5分", "2時間"]);
  });
  it("依頼の見出しの1行", () => {
    expect(turnSummary(turn({ toolCount: 5, failedCount: 1, editedFiles: 2, additions: 12, deletions: 3, durationSec: 72 }))).toBe("ツール5回（失敗・拒否1）・2ファイル編集 +12 −3・1分12秒");
    expect(turnSummary(turn({ outcome: "working" }))).toBe("ツールなし");
  });
  it("成功したツールと終わり方が不明な依頼には札を付けない", () => {
    expect(toolStatusLabel("ok")).toBeNull();
    expect(toolStatusLabel("rejected")?.label).toBe("拒否");
    expect(outcomeLabel("unknown")).toBeNull();
    expect(outcomeLabel("failed")?.label).toBe("エラーで終了");
  });
  it("ツール行の補足：承認を待った時間・変更行数・1秒以上の所要時間", () => {
    expect(toolMeta(tool({ approval: { waitedSec: 8, state: "resolved" }, durationSec: 15 }))).toEqual(["承認まで8秒", "15秒"]);
    expect(toolMeta(tool({ additions: 12, deletions: 3, durationSec: 0 }))).toEqual(["+12 −3"]);
    expect(toolMeta(tool({ approval: { waitedSec: null, state: "stale" } }))).toEqual(["承認は未解決"]);
    expect(toolMeta(tool({ status: "waiting", approval: { waitedSec: null, state: "open" } }))).toEqual([]);
  });
  it("ファイルのパスは末尾を残す。コマンド・URL・検索語はそのまま", () => {
    expect(stepTarget("Read", "/Users/me/dev/app/Http/Controllers/Api/AnalysisChartController.php")).toBe("…/AnalysisChartController.php");
    expect(stepTarget("Read", "/Users/me/dev/src/api/chart.ts")).toBe("…/api/chart.ts");
    expect(stepTarget("Edit", "docs/api.md")).toBe("docs/api.md");
    expect(stepTarget("Bash", "vendor/bin/phpunit tests/Feature/A.php")).toBe("vendor/bin/phpunit tests/Feature/A.php");
    expect(stepTarget("WebFetch", "https://example.com/a/b/c")).toBe("https://example.com/a/b/c");
    expect(stepTarget("Read", "/path with space/x/y.ts")).toBe("/path with space/x/y.ts");
  });
});
