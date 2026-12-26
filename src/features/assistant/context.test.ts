import { describe, expect, it } from "vitest";
import { applyLabel, contextLine, contextTargets, insertAsk, issueAsk, launchPlace, memoryAsk, newNotes, splitProposals, stripContextLine, validModel, workAsk, type CtxNames } from "./context";
import * as L from "../workspace/layout";
import { withPrefix } from "../sessions/chat/composer/attachments";

describe("contextLine", () => {
  it("画面と対象のIDを1行にする", () => {
    expect(contextLine("タスク", [{ kind: "タスク", label: "ログイン修正", id: "tsk_1" }, { kind: "プロジェクト", label: "web", id: "prj_1" }])).toBe(
      "[yokeの画面: タスク／タスク「ログイン修正」(tsk_1)・プロジェクト「web」(prj_1)]",
    );
  });
  it("改行・角括弧を落とし、IDのない対象は出さない", () => {
    expect(contextLine("スキル", [{ kind: "タスク", label: "a\n[b]", id: "" }])).toBe("[yokeの画面: スキル]");
    expect(contextLine("x", [{ kind: "タスク", label: "a\n[急ぎ]", id: "t" }])).toBe("[yokeの画面: x／タスク「a急ぎ」(t)]");
  });
});

describe("stripContextLine", () => {
  it("contextLine が添えた行だけを外す", () => {
    const line = contextLine("ファイル", [{ kind: "ファイル", label: "", id: "app/[id]/page.tsx" }]);
    expect(stripContextLine(withPrefix(line, "直して\n[a]"))).toBe("直して\n[a]");
    expect(stripContextLine("[yoke screen: Task]\nfix it")).toBe("fix it");
    expect(stripContextLine("[メモ]\n直して")).toBe("[メモ]\n直して");
  });
});

describe("withPrefix", () => {
  it("本文の先頭に添える。スラッシュコマンドと空の本文には添えない", () => {
    expect(withPrefix("[ctx]", "これを直して")).toBe("[ctx]\nこれを直して");
    expect(withPrefix("[ctx]", " /help")).toBe(" /help");
    expect(withPrefix("[ctx]", "  ")).toBe("  ");
    expect(withPrefix(null, "x")).toBe("x");
  });
});

describe("validModel", () => {
  it("Rust側と同じ文字だけを通す", () => {
    expect(validModel("")).toBe(true);
    expect(validModel("opus")).toBe(true);
    expect(validModel("claude-opus-5-5[1m]")).toBe(true);
    expect(validModel("bad model")).toBe(false);
    expect(validModel("a;b")).toBe(false);
  });
});

describe("proposals", () => {
  it("反映ボタンの文言", () => {
    // 起動するものは、新しい作業・開始ダイアログと同じ「開始」（DEC-20261213-consistent-terms）
    expect(applyLabel({ kind: "work", preview: { launch: true } })).toBe("開始");
    expect(applyLabel({ kind: "work", preview: { launch: false } })).toBe("作成");
    expect(applyLabel({ kind: "launch" })).toBe("開始");
  });
  it("確認待ちと最近の決まったものに分ける", () => {
    const l = [{ status: "applied" }, { status: "pending" }, { status: "rejected" }, { status: "expired" }];
    const r = splitProposals(l, 2);
    expect(r.pending).toEqual([{ status: "pending" }]);
    expect(r.recent).toEqual([{ status: "applied" }, { status: "rejected" }]);
  });
});

describe("アシスタントへの依頼（DEC-20261129-ai-entry-and-library）", () => {
  it("課題はキーとURLだけを渡し、題名などの本文は入れない", () => {
    const a = issueAsk({ key: "acme/web#12", url: "https://github.com/acme/web/issues/12" }, "prj_1");
    expect(a).toContain("課題: acme/web#12\nhttps://github.com/acme/web/issues/12");
    expect(a).toContain("プロジェクト: prj_1");
    expect(issueAsk({ key: "CC-1", url: "" }, "prj_1")).not.toContain("http");
  });
  it("新しい作業の内容を渡す。空なら何も入れない", () => {
    expect(workAsk("  ", "prj_1")).toBe("");
    expect(workAsk("READMEを直す", "prj_1")).toBe("次の内容で、作業の変更案を出してください。\nプロジェクト: prj_1\n\nREADMEを直す");
  });
  it("入力欄の書きかけは消さずに後ろへ足す", () => {
    expect(insertAsk("", "依頼")).toBe("依頼");
    expect(insertAsk("書きかけ\n", "依頼")).toBe("書きかけ\n\n依頼");
  });
});

describe("覚えることの依頼（DEC-20261129-memory-proposals）", () => {
  it("IDだけを渡し、セッションがなければ省く", () => {
    const a = memoryAsk({ projectId: "prj_1", taskId: "tsk_1", runId: "run_1" });
    expect(a).toContain("プロジェクト: prj_1\nタスク: tsk_1\nセッション: run_1");
    expect(a).toContain("propose memory");
    expect(memoryAsk({ projectId: "prj_1", taskId: "tsk_1" })).not.toContain("セッション:");
  });
  it("反映ボタンの文言", () => {
    expect(applyLabel({ kind: "memory" })).toBe("覚える");
  });
});

describe("依頼の対象（DEC-20261129-prepare-diff-review）", () => {
  const names: CtxNames = { runs: { r1: { label: "実装", taskId: "tsk_1", taskTitle: "ログイン", projectId: "prj_1", projectName: "web" } } };
  const changes = (selection?: L.ChangeSelection): L.ViewRef => ({ type: "changes", target: "run:r1", label: "ログイン", projectId: "prj_1", projectName: "web", ...(selection ? { selection } : {}) });
  const line = (ws: L.Workspace, i = 0) => contextLine("ワークスペース", contextTargets({ screen: "workspace" }, ws, names, "ast")[i]?.parts ?? []);

  it("差分のペインで選んだファイルが対象になり、差分全体・隣のセッションも選べる", () => {
    let ws = L.openRun(L.emptyWorkspace(), "r1");
    ws = L.openView(ws, changes({ path: "app/[id]/page.tsx", kind: "unstaged" }), "row");
    const t = contextTargets({ screen: "workspace" }, ws, names, "ast");
    expect(t.map((x) => x.chip)).toEqual(["page.tsxの差分", "ログインの差分（全体）", "実装"]);
    expect(line(ws)).toBe("[yokeの画面: ワークスペース／変更「ログイン」(run:r1)・ファイル「app/[id]/page.tsx」・プロジェクト「web」(prj_1)]");
  });
  it("複数リポジトリでは、リポジトリの名前も渡す", () => {
    const ws = L.openView(L.emptyWorkspace(), changes({ path: "a.ts", kind: "base", repo: "api" }));
    expect(line(ws)).toContain("ファイル「a.ts」・リポジトリ「api」(api)");
  });
  it("フォーカスを移すと、既定の対象も変わる", () => {
    let ws = L.openRun(L.emptyWorkspace(), "r1");
    const run = L.locateRun(ws, "r1")!;
    ws = L.openView(ws, changes(), "row");
    expect(line(ws)).toContain("変更「ログイン」(run:r1)");
    expect(line(L.focusPane(ws, run.tabId, run.paneId))).toContain("セッション「実装」(r1)・タスク「ログイン」(tsk_1)");
  });
  it("ファイル表示・タスク詳細も対象になり、アシスタント自身と空のペインは含めない", () => {
    expect(line(L.openView(L.emptyWorkspace(), { type: "file", target: "project:prj_1", path: "docs/a.md", label: "a.md", projectId: "prj_1", projectName: "web" }))).toContain("ファイル「docs/a.md」・場所「web」(project:prj_1)");
    expect(line(L.openView(L.emptyWorkspace(), { type: "task", taskId: "tsk_9", label: "調査", projectId: "prj_1", projectName: "web" }))).toContain("タスク「調査」(tsk_9)");
    expect(contextTargets({ screen: "workspace" }, L.openRun(L.emptyWorkspace(), "ast"), names, "ast")).toEqual([]);
    expect(contextTargets({ screen: "workspace" }, L.emptyWorkspace(), names, "ast")).toEqual([]);
  });
  it("ファイル名で1行を壊せない", () => {
    const ws = L.openView(L.emptyWorkspace(), changes({ path: "a\n[偽]「x」.ts", kind: "base" }));
    expect(line(ws).split("\n")).toHaveLength(1);
    expect(line(ws)).toContain("ファイル「a[偽]x.ts」");
  });
  it("ワークスペース以外：選択中のファイル・エージェント", () => {
    const p: CtxNames = { runs: {}, project: { id: "prj_1", name: "web" }, file: { target: "project:prj_1", path: "src/a.ts" } };
    expect(contextTargets({ screen: "project", id: "prj_1" }, L.emptyWorkspace(), p, null).map((x) => x.chip)).toEqual(["a.ts", "web"]);
    expect(contextTargets({ screen: "profiles" }, L.emptyWorkspace(), { runs: {}, agent: { id: "prf_1", name: "レビュー係" } }, null)[0].parts).toEqual([{ kind: "エージェント", label: "レビュー係", id: "prf_1" }]);
  });
});

describe("案をカードで直す（DEC-20261129-prepare-diff-review）", () => {
  it("表示していなかった警告・権限の注意だけを返す", () => {
    const note = { severity: "warning", message: "権限を緩めます" };
    expect(newNotes({ warnings: ["a"] }, { warnings: ["a"], agent: { permissionNotes: [note] } })).toEqual(["権限を緩めます"]);
    expect(newNotes({ launch: false, agent: { permissionNotes: [note] } }, { launch: true, agent: { permissionNotes: [note] } })).toEqual(["権限を緩めます"]);
    expect(newNotes({ warnings: ["a", "b"] }, { warnings: ["b"] })).toEqual([]);
  });
  it("起動ダイアログの作業場所", () => {
    expect([{ kind: "project" }, { kind: "repo", repo: "api" }, { kind: "unit", id: "u" }, { kind: "worktree", id: "w" }, null].map(launchPlace)).toEqual(["project", "repo:api", "unit:u", "w", null]);
  });
});
