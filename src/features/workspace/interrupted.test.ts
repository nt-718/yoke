import { beforeAll, describe, expect, it } from "vitest";
import { setLang } from "../../shared/i18n";
import { barText, resumeToast, type Interrupted } from "./interrupted";
import { copyTargets, isBranchName } from "./paneMenu";
import { hiddenTextOf } from "../sessions/chat/chatFindText";

beforeAll(() => setLang("ja"));

const it1 = (label: string, resumable = true, reason: string | null = null): Interrupted => ({ runId: label, label, projectName: "api", resumable, reason });

describe("途切れたセッションの帯", () => {
  it("再開できるものがなければ出さない", () => {
    expect(barText([])).toBeNull();
    expect(barText([it1("A", false, "Codex")])).toBeNull();
  });
  it("件数と名前は再開できるものだけ。できないものは詳細に理由を出す", () => {
    const t = barText([it1("A"), it1("B", false, "まだ動いています")])!;
    expect(t.count).toBe(1);
    expect(t.names).toBe("A");
    expect(t.detail).toBe("A — api\nB — api（まだ動いています）");
  });
  it("再開できなかったものを成功と言わない", () => {
    const ok = { oldRunId: "1", runId: "2", label: "A" };
    const ng = { runId: "3", label: "B", reason: "作業フォルダが存在しません" };
    expect(resumeToast({ resumed: [ok], skipped: [] })).toEqual({ kind: "success", text: "1件を再開しました" });
    expect(resumeToast({ resumed: [ok], skipped: [ng] }).kind).toBe("info");
    expect(resumeToast({ resumed: [], skipped: [ng, ng] })).toEqual({ kind: "error", text: "再開していません：B：作業フォルダが存在しません（ほか1件）" });
  });
});

describe("ペインのコピー", () => {
  it("取れていない値は出さない", () => {
    expect(copyTargets({})).toEqual([]);
    expect(copyTargets({ cwd: "/a", branch: "feat/検索", nativeSessionId: "s" }).map((x) => x.kind)).toEqual(["path", "branch", "session"]);
  });
  it("複数リポジトリの要約はブランチ名として写さない", () => {
    expect(isBranchName("feat/x")).toBe(true);
    expect(isBranchName("a: work/x・b: feature/y")).toBe(false);
    expect(isBranchName("a: x")).toBe(false);
    expect(copyTargets({ cwd: "/a", branch: "a: x・b: y" }).map((x) => x.kind)).toEqual(["path"]);
  });
});

describe("チャットの検索：閉じている項目の文", () => {
  const tool = { input: "npm test", output: "ok", diff: [{ text: "const a" }] };
  it("閉じているときだけ返す", () => {
    expect(hiddenTextOf({ kind: "tool", text: null, tool }, { toolOpen: false, detailsOpen: false })).toBe("npm test\nconst a\nok");
    expect(hiddenTextOf({ kind: "tool", text: null, tool }, { toolOpen: true, detailsOpen: false })).toBeNull();
    expect(hiddenTextOf({ kind: "thinking", text: "考え", tool: null }, { toolOpen: false, detailsOpen: false })).toBe("考え");
    expect(hiddenTextOf({ kind: "thinking", text: "考え", tool: null }, { toolOpen: false, detailsOpen: true })).toBeNull();
    expect(hiddenTextOf({ kind: "user", text: "x", tool: null }, { toolOpen: false, detailsOpen: false })).toBeNull();
  });
});
