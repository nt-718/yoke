import { describe, expect, it } from "vitest";
import { availSummary } from "./availability";

const v = (state: string, label: string) => ({ state, label, detail: "", next: null });

describe("スキルの利用状態の一覧表示", () => {
  it("両方のCLIで未配置なら「未配置」", () => {
    expect(availSummary({ claudeCode: v("not_deployed", "未配置"), codex: v("not_deployed", "未配置") })?.label).toBe("未配置");
  });
  it("CLIごとに違うときは最も進んだ状態とそのCLIを示す", () => {
    const s = availSummary({ claudeCode: v("read_confirmed", "読み込み確認済み"), codex: v("not_deployed", "未配置") });
    expect(s?.state).toBe("read_confirmed");
    expect(s?.label).toBe("読み込み確認済み（Claude Code）");
    expect(s?.title).toContain("Codex: 未配置");
  });
  it("未取得ならnull（架空の状態を出さない）", () => {
    expect(availSummary(undefined)).toBeNull();
    expect(availSummary({})).toBeNull();
  });
});
