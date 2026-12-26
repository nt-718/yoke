import { describe, expect, it } from "vitest";
import * as L from "./layout";

const tab0 = (ws: L.Workspace) => L.activeTab(ws)!;
const runsIn = (ws: L.Workspace) => L.panesOf(tab0(ws).root).map((p) => p.runId);

describe("ワークスペース：タブと分割ペイン", () => {
  it("同じrunは1か所にだけ表示し、2回目はそのペインへ移動する", () => {
    let ws = L.openRun(L.emptyWorkspace(), "r1");
    ws = L.openRun(ws, "r2");
    expect(ws.tabs).toHaveLength(2);
    expect(L.focusedPane(ws)?.runId).toBe("r2");
    ws = L.openRun(ws, "r1");
    expect(ws.tabs).toHaveLength(2);
    expect(L.focusedPane(ws)?.runId).toBe("r1");
    expect(L.allRunIds(ws)).toEqual(["r1", "r2"]);
  });

  it("再開したrunに差し替えても、選んでいるタブとペインは変えない（DEC-20261201-resume-interrupted-sessions）", () => {
    let ws = L.openRun(L.emptyWorkspace(), "r1");
    ws = L.openRun(ws, "r2");
    const { active } = ws;
    ws = L.replaceRuns(ws, { r1: "n1", r2: "n2", missing: "n3" });
    expect(L.allRunIds(ws)).toEqual(["n1", "n2"]);
    expect(ws.active).toBe(active);
    expect(L.focusedPane(ws)?.runId).toBe("n2");
    // 差し替え先を既に表示しているときは、同じrunを2か所に置かない
    expect(L.allRunIds(L.replaceRuns(ws, { n1: "n2" }))).toEqual(["n1", "n2"]);
  });

  it("フォーカス中の空ペインにはそのまま割り当てる", () => {
    let ws = L.openRun(L.emptyWorkspace(), "r1");
    ws = L.splitPane(ws, ws.active!, tab0(ws).focus, "row", null);
    expect(runsIn(ws)).toEqual(["r1", null]);
    ws = L.openRun(ws, "r2");
    expect(ws.tabs).toHaveLength(1);
    expect(runsIn(ws)).toEqual(["r1", "r2"]);
  });

  it("同じ向きに分割すると、フォーカス中のペインを半分にする", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a");
    ws = L.openRun(ws, "b", "row");
    ws = L.openRun(ws, "c", "row");
    const root = tab0(ws).root as L.SplitNode;
    expect(root.kind).toBe("split");
    expect(root.dir).toBe("row");
    expect(root.sizes.map((s) => +s.toFixed(3))).toEqual([0.5, 0.25, 0.25]);
    expect(runsIn(ws)).toEqual(["a", "b", "c"]);
    expect(L.focusedPane(ws)?.runId).toBe("c");
  });

  it("ペインを閉じると分割を畳み、最後のペインを閉じるとタブを閉じる（プロセスは扱わない）", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a");
    ws = L.openRun(ws, "b", "col");
    ws = L.openRun(ws, "x", "tab");
    ws = L.activateIndex(ws, 0);
    ws = L.closeFocused(ws); // bを閉じる
    expect(tab0(ws).root.kind).toBe("pane");
    expect(L.focusedPane(ws)?.runId).toBe("a");
    ws = L.closeFocused(ws); // aを閉じる→タブごと
    expect(ws.tabs).toHaveLength(1);
    expect(L.focusedPane(ws)?.runId).toBe("x");
    ws = L.closeFocused(ws);
    expect(ws.tabs).toHaveLength(0);
    expect(ws.active).toBeNull();
  });

  it("閉じたペインの幅は隣へ返し、ほかのペインの大きさは保つ", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a");
    ws = L.openRun(ws, "b", "row");
    ws = L.splitPane(ws, ws.active!, tab0(ws).focus, "row", null); // [a .5, b .25, 空 .25]
    ws = L.closeFocused(ws);
    expect((tab0(ws).root as L.SplitNode).sizes).toEqual([0.5, 0.5]);
    ws = L.openRun(ws, "c", "row"); // [a .5, b .25, c .25]
    ws = L.openRun(ws, "a");
    ws = L.closeFocused(ws); // 先頭を閉じたら直後へ
    expect((tab0(ws).root as L.SplitNode).sizes.map((x) => +x.toFixed(3))).toEqual([0.75, 0.25]);
  });

  it("別のペインで表示中のrunを割り当てると、元のペインを閉じて移す", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a");
    ws = L.openRun(ws, "b", "tab");
    const target = L.splitPane(ws, ws.active!, tab0(ws).focus, "row", null);
    const t = tab0(target);
    const moved = L.setPaneRun(target, t.id, t.focus, "a");
    expect(moved.tabs).toHaveLength(1);
    expect(runsIn(moved)).toEqual(["b", "a"]);
  });

  it("上限を超える分割は新しいタブにする", () => {
    let ws = L.openRun(L.emptyWorkspace(), "r0");
    for (let i = 1; i < L.MAX_PANES_PER_TAB; i++) ws = L.openRun(ws, `r${i}`, i % 2 ? "row" : "col");
    expect(L.panesOf(tab0(ws).root)).toHaveLength(L.MAX_PANES_PER_TAB);
    ws = L.openRun(ws, "over", "row");
    expect(ws.tabs).toHaveLength(2);
    expect(L.focusedPane(ws)?.runId).toBe("over");
  });

  it("矢印方向で隣のペインへフォーカスを移す", () => {
    // [A | (B / C)]
    let ws = L.openRun(L.emptyWorkspace(), "A");
    ws = L.openRun(ws, "B", "row");
    ws = L.openRun(ws, "C", "col");
    const id = (run: string) => L.panesOf(tab0(ws).root).find((p) => p.runId === run)!.id;
    const at = (run: string) => L.focusPane(ws, ws.active!, id(run));
    const go = (from: string, d: L.FocusDir) => L.focusedPane(L.focusDirection(at(from), d))?.runId;
    expect(go("C", "up")).toBe("B");
    expect(go("B", "down")).toBe("C");
    expect(go("C", "left")).toBe("A");
    expect(go("A", "right")).toBe("B");
    expect(go("A", "left")).toBe("A");
    expect(go("B", "up")).toBe("B");
  });

  it("境界のドラッグは合計を保ち、最小幅で止める", () => {
    expect(L.resizeSizes([0.5, 0.5], 0, 0.2)).toEqual([0.7, 0.30000000000000004]);
    const r = L.resizeSizes([0.5, 0.25, 0.25], 1, -0.5);
    expect(r[0]).toBe(0.5);
    expect(r[1]).toBeCloseTo(L.MIN_FRACTION);
    expect(r[1] + r[2]).toBeCloseTo(0.5);
    expect(L.resizeSizes([1], 0, 0.1)).toEqual([1]);
  });

  it("最大化は複数ペインのときだけ。別のペインへ移動すると解除する", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a");
    expect(L.toggleZoom(ws)).toBe(ws);
    ws = L.openRun(ws, "b", "row");
    ws = L.toggleZoom(ws);
    expect(tab0(ws).zoom).toBe(tab0(ws).focus);
    ws = L.openRun(ws, "a");
    expect(tab0(ws).zoom).toBeNull();
  });

  it("タブの巡回・番号指定・並べ替え", () => {
    let ws = L.emptyWorkspace();
    for (const r of ["a", "b", "c"]) ws = L.openRun(ws, r, "tab");
    expect(L.focusedPane(L.cycleTab(ws, 1))?.runId).toBe("a");
    expect(L.focusedPane(L.cycleTab(ws, -1))?.runId).toBe("b");
    expect(L.focusedPane(L.activateIndex(ws, 8))?.runId).toBe("c");
    expect(L.activateIndex(ws, 5)).toBe(ws);
    const moved = L.moveTab(ws, ws.tabs[2].id, 0);
    expect(moved.tabs.map((t) => L.panesOf(t.root)[0].runId)).toEqual(["c", "a", "b"]);
  });

  it("新しいタブは現在のタブの右に開く", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a", "tab");
    ws = L.openRun(ws, "b", "tab");
    ws = L.activateIndex(ws, 0);
    ws = L.openRun(ws, "c", "tab");
    expect(ws.tabs.map((t) => L.panesOf(t.root)[0].runId)).toEqual(["a", "c", "b"]);
  });

  it("条件に合うrunのペインをまとめて閉じる", () => {
    let ws = L.openRun(L.emptyWorkspace(), "live");
    ws = L.openRun(ws, "done1", "row");
    ws = L.openRun(ws, "done2", "tab");
    ws = L.removeRuns(ws, (r) => r.startsWith("done"));
    expect(ws.tabs).toHaveLength(1);
    expect(L.allRunIds(ws)).toEqual(["live"]);
  });

  it("シェルはフォーカス中のペインの下に開き、空きペインがあればそこに入る", () => {
    const sh = (id: string): L.ShellRef => ({ id, target: "project:p1", label: "repo · main" });
    let ws = L.openRun(L.emptyWorkspace(), "a");
    ws = L.openShell(ws, sh("sh_1"));
    const root = tab0(ws).root as L.SplitNode;
    expect(root.dir).toBe("col");
    expect(L.focusedPane(ws)?.shell?.id).toBe("sh_1");
    expect(L.isEmptyPane(L.focusedPane(ws)!)).toBe(false);
    expect(L.terminalIdOf(L.focusedPane(ws)!)).toBe("sh_1");
    // 2回目は同じペインへ移動するだけ
    expect(L.openShell(L.openRun(ws, "a"), sh("sh_1")).tabs).toHaveLength(1);
    expect(L.allShellIds(ws)).toEqual(["sh_1"]);
    expect(L.allRunIds(ws)).toEqual(["a"]);
    // 空きペインに入る
    ws = L.splitPane(ws, ws.active!, tab0(ws).focus, "row", null);
    ws = L.openShell(ws, sh("sh_2"));
    expect(L.panesOf(tab0(ws).root).map((p) => p.shell?.id ?? p.runId)).toEqual(["a", "sh_1", "sh_2"]);
    // 空きペインへのrunの自動割当はシェルペインを上書きしない
    ws = L.openRun(ws, "b");
    expect(ws.tabs).toHaveLength(2);
    expect(L.locateShell(ws, "sh_2")).not.toBeNull();
    // ペインの検索と条件付きの除去
    expect(L.findPane(ws, L.locateShell(ws, "sh_1")!.paneId)?.pane.shell?.id).toBe("sh_1");
    ws = L.removePanes(ws, (p) => !!p.shell);
    expect(L.allShellIds(ws)).toEqual([]);
  });

  it("チャットの横のシェルを探す順：開いているタブだけ、フォーカスの次から、エディタは除く（DEC-20261212-shell-beside-chat）", () => {
    const sh = (id: string, tool?: "editor"): L.ShellRef => ({ id, target: "run:a", label: "x", ...(tool ? { tool } : {}) });
    let ws = L.openRun(L.emptyWorkspace(), "a");
    expect(L.tabShellIds(ws)).toEqual([]);
    ws = L.openShell(ws, sh("sh_1"), "row");
    expect((tab0(ws).root as L.SplitNode).dir).toBe("row");
    ws = L.openShell(ws, sh("ed_1", "editor"), "row");
    ws = L.openShell(ws, sh("sh_2"), "row");
    // フォーカスは sh_2。次から一周する
    expect(L.tabShellIds(ws)).toEqual(["sh_1", "sh_2"]);
    const a = L.panesOf(tab0(ws).root).find((p) => p.runId === "a")!;
    ws = L.focusPane(ws, tab0(ws).id, a.id);
    expect(L.tabShellIds(ws)).toEqual(["sh_1", "sh_2"]);
    // 別のタブのシェルは探さない
    ws = L.openRun(ws, "b", "tab");
    expect(L.tabShellIds(ws)).toEqual([]);
  });

  it("保存データのシェル参照を検証する", () => {
    const back = L.deserialize({
      version: 1,
      tabs: [
        {
          id: "t",
          root: {
            kind: "split",
            id: "s",
            dir: "col",
            sizes: [1, 1],
            children: [
              { kind: "pane", id: "p1", runId: null, shell: { id: "sh_ok", target: "worktree:w1", label: "x" } },
              { kind: "pane", id: "p2", runId: null, shell: { id: "evil", target: "/etc", label: "y" } },
            ],
          },
        },
      ],
    });
    const ps = L.panesOf(back.tabs[0].root);
    expect(ps[0].shell).toEqual({ id: "sh_ok", target: "worktree:w1", label: "x" });
    expect(L.isEmptyPane(ps[1])).toBe(true);
  });

  it("エディタのペイン（DEC-20261127-editor-pane）は種類を保って復元し、作業フォルダ（unit）も受け付ける。未知の種類はシェルとして読む", () => {
    const back = L.deserialize({
      version: 1,
      tabs: [
        {
          id: "t",
          root: {
            kind: "split",
            id: "s",
            dir: "row",
            sizes: [1, 1, 1],
            children: [
              { kind: "pane", id: "p1", runId: null, shell: { id: "sh_ed", target: "unit:u1", label: "x", tool: "editor" } },
              { kind: "pane", id: "p2", runId: null, shell: { id: "sh_sh", target: "run:r1", label: "y", tool: "rm -rf" } },
              { kind: "pane", id: "p3", runId: null, shell: { id: "sh_ed", target: "unit:u1", label: "dup", tool: "editor" } },
            ],
          },
        },
      ],
    });
    const ps = L.panesOf(back.tabs[0].root);
    expect(ps[0].shell).toEqual({ id: "sh_ed", target: "unit:u1", label: "x", tool: "editor" });
    expect(ps[1].shell).toEqual({ id: "sh_sh", target: "run:r1", label: "y" });
    // 同じエディタを2つのペインに置かない（2つ目は空のペイン）
    expect(L.isEmptyPane(ps[2])).toBe(true);
  });

  it("端末・タスク・変更レビューを同じタブに配置し、端末の一覧には混ぜない", () => {
    let ws = L.openRun(L.emptyWorkspace(), "run1");
    ws = L.openView(ws, { type: "task", taskId: "task1", label: "要件", projectId: "p1", projectName: "repo" }, "row");
    ws = L.openView(ws, { type: "changes", target: "run:run1", label: "変更", projectId: "p1", projectName: "repo" }, "col");
    expect(L.panesOf(tab0(ws).root)).toHaveLength(3);
    expect(L.isEmptyPane(L.focusedPane(ws)!)).toBe(false);
    expect(L.terminalIdOf(L.focusedPane(ws)!)).toBeNull();
    expect(L.allRunIds(ws)).toEqual(["run1"]);
    expect(L.allShellIds(ws)).toEqual([]);
    const withoutRun = L.removeRuns(ws, () => true);
    expect(L.panesOf(tab0(withoutRun).root).map((p) => p.view?.type)).toEqual(["task", "changes"]);
  });

  it("画面のautoは既存へ移動し、明示したタブ/分割では同じ対象も独立して開く", () => {
    const view: L.ViewRef = { type: "task", taskId: "task1", label: "要件", projectId: "p1", projectName: "repo" };
    let ws = L.openView(L.emptyWorkspace(), view);
    const original = L.focusedPane(ws)!.id;
    ws = L.openRun(ws, "r1", "tab");
    ws = L.openView(ws, view);
    expect(L.focusedPane(ws)!.id).toBe(original);
    expect(ws.tabs).toHaveLength(2);
    ws = L.openView(ws, view, "row");
    expect(L.focusedPane(ws)!.id).not.toBe(original);
    expect(L.panesOf(tab0(ws).root)).toHaveLength(2);
    ws = L.openView(ws, view, "tab");
    expect(ws.tabs).toHaveLength(3);
  });

  it("空きペインに画面を割り当てても、次のセッションで上書きされない", () => {
    let ws = L.addTab(L.emptyWorkspace(), null);
    const emptyId = L.focusedPane(ws)!.id;
    ws = L.openView(ws, { type: "task", taskId: "t1", label: "x", projectId: "p1", projectName: "repo" }, "row");
    expect(ws.tabs).toHaveLength(1);
    expect(L.focusedPane(ws)!.id).toBe(emptyId);
    ws = L.openRun(ws, "r1");
    expect(ws.tabs).toHaveLength(2);
    expect(L.findPane(ws, emptyId)!.pane.view?.type).toBe("task");
  });

  it("画面の分割も上限を超えたら新しいタブを作る", () => {
    let ws = L.openRun(L.emptyWorkspace(), "r0");
    for (let i = 1; i < L.MAX_PANES_PER_TAB; i++) ws = L.openRun(ws, `r${i}`, "row");
    ws = L.openView(ws, { type: "task", taskId: "t1", label: "x", projectId: "p1", projectName: "repo" }, "col");
    expect(ws.tabs).toHaveLength(2);
    expect(L.focusedPane(ws)?.view?.type).toBe("task");
  });

  it("保存したタスク名は全タブの見出しへ反映し、配置・フォーカス・別タスクは変えない", () => {
    const view: L.ViewRef = { type: "task", taskId: "t1", label: "旧タイトル", projectId: "p1", projectName: "repo" };
    let ws = L.openView(L.emptyWorkspace(), view);
    ws = L.openView(ws, view, "row");
    ws = L.toggleZoom(ws);
    ws = L.openView(ws, view, "tab");
    ws = L.openView(ws, { ...view, taskId: "t2", label: "別タスク" }, "tab");
    const nextView = { ...view, label: "新タイトル", projectName: "新プロジェクト名" };
    const next = L.updateTaskViews(ws, nextView);
    expect(next.active).toBe(ws.active);
    expect(next.tabs.map((t) => ({ focus: t.focus, zoom: t.zoom }))).toEqual(ws.tabs.map((t) => ({ focus: t.focus, zoom: t.zoom })));
    const views = next.tabs.flatMap((t) => L.panesOf(t.root)).map((p) => p.view);
    expect(views.slice(0, 3)).toEqual([nextView, nextView, nextView]);
    expect(views[3]?.label).toBe("別タスク");
    expect(L.updateTaskViews(next, nextView)).toBe(next);
  });

  it("差分の選択はペインごとに独立し、フォーカスや最大化を変えずに更新できる", () => {
    const view: L.ViewRef = { type: "changes", target: "project:p1", label: "変更", projectId: "p1", projectName: "repo" };
    let ws = L.openView(L.emptyWorkspace(), view);
    const first = L.focusedPane(ws)!.id;
    ws = L.openView(ws, view, "row");
    const second = L.focusedPane(ws)!.id;
    ws = L.toggleZoom(ws);
    ws = L.setChangeSelection(ws, first, { path: "one.ts", kind: "staged" });
    ws = L.setChangeSelection(ws, second, { path: "two.ts", kind: "unstaged" });
    expect(tab0(ws).focus).toBe(second);
    expect(tab0(ws).zoom).toBe(second);
    const a = L.findPane(ws, first)!.pane.view;
    const b = L.findPane(ws, second)!.pane.view;
    expect(a?.type === "changes" && a.selection?.path).toBe("one.ts");
    expect(b?.type === "changes" && b.selection?.path).toBe("two.ts");
    expect(L.deserialize(JSON.parse(JSON.stringify(ws)))).toEqual(ws);
  });

  it("保存した画面参照を検証し、不正な対象や差分の種別は復元しない", () => {
    const view = { type: "changes", target: "project:p1", label: "変更", projectId: "p1", projectName: "repo" };
    const back = L.deserialize({ version: 1, tabs: [{ id: "t", root: { kind: "split", dir: "row", children: [
      { kind: "pane", id: "p1", view: { ...view, target: "/etc" } },
      { kind: "pane", id: "p2", view: { ...view, selection: { path: "a.ts", kind: "execute" } } },
      { kind: "pane", id: "p3", view: { ...view, type: "unknown" } },
    ] } }] });
    const ps = L.panesOf(back.tabs[0].root);
    expect(L.isEmptyPane(ps[0])).toBe(true);
    expect(ps[1].view).toEqual(view);
    expect(L.isEmptyPane(ps[2])).toBe(true);
  });

  it("テーマの変更レビューと、リポジトリ付きの選択を復元する", () => {
    const view = { type: "changes", target: "unit:u1", label: "テーマ x", projectId: "p1", projectName: "main" };
    const back = L.deserialize({ version: 1, tabs: [{ id: "t", root: { kind: "split", dir: "row", children: [
      { kind: "pane", id: "p1", view: { ...view, selection: { path: "a.ts", kind: "untracked", repo: "careercloud-unittest" } } },
      { kind: "pane", id: "p2", view: { ...view, selection: { path: "b.ts", kind: "base", repo: 3 } } },
    ] } }] });
    const ps = L.panesOf(back.tabs[0].root);
    expect(ps[0].view).toEqual({ ...view, selection: { path: "a.ts", kind: "untracked", repo: "careercloud-unittest" } });
    expect(ps[1].view).toEqual({ ...view, selection: { path: "b.ts", kind: "base" } });
  });

  it("保存データを検証して読み込む（壊れた値・重複は捨てる）", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a");
    ws = L.openRun(ws, "b", "row");
    ws = L.openRun(ws, "c", "tab");
    const back = L.deserialize(JSON.parse(JSON.stringify(ws)));
    expect(back).toEqual(ws);

    expect(L.deserialize(null)).toEqual(L.emptyWorkspace());
    expect(L.deserialize({ version: 2, tabs: [] })).toEqual(L.emptyWorkspace());
    const broken = L.deserialize({
      version: 1,
      active: "nope",
      tabs: [
        { id: "t1", focus: "zz", root: { kind: "split", id: "s", dir: "row", sizes: [-1, "x"], children: [{ kind: "pane", id: "p1", runId: "a" }, { kind: "pane", id: "p1", runId: "a" }, { kind: "weird" }] } },
        { id: "t1", root: { kind: "pane", id: "p3", runId: 42 } },
        { root: null },
      ],
    });
    expect(broken.tabs).toHaveLength(2);
    expect(broken.active).toBe(broken.tabs[0].id);
    const ps = L.panesOf(broken.tabs[0].root);
    expect(ps.map((p) => p.runId)).toEqual(["a", null]);
    expect(new Set(ps.map((p) => p.id)).size).toBe(2);
    expect(broken.tabs[0].focus).toBe(ps[0].id);
    expect((broken.tabs[0].root as L.SplitNode).sizes).toEqual([0.5, 0.5]);
    expect(broken.tabs[1].id).not.toBe(broken.tabs[0].id);
  });
});

describe("ワークスペースの表示：タブ／一覧（自動・横・縦）", () => {
  // 1タブ1セッションのタブを n 個
  const tabs = (n: number) => {
    let ws = L.emptyWorkspace();
    for (let i = 0; i < n; i++) ws = L.openRun(ws, `r${i}`, "tab");
    return ws;
  };

  it("自動の列数：横長の画面は横に、縦長の画面は縦に並べる", () => {
    expect(L.autoColumns(1, 1.6)).toBe(1);
    expect(L.autoColumns(2, 1.6)).toBe(2); // 16:10 → 左右
    expect(L.autoColumns(2, 0.8)).toBe(1); // 縦長 → 上下
    expect(L.autoColumns(3, 3.2)).toBe(3); // 横に長い → 3列
    expect(L.autoColumns(4, 1.6)).toBe(2); // 2×2
    expect(L.autoColumns(4, 0.5)).toBe(1); // 縦に長い → 縦一列
    expect(L.autoColumns(3, Number.NaN)).toBeGreaterThanOrEqual(1); // 不正値は既定の比率
  });

  it("タブ表示はアクティブなタブだけ。一覧表示は開いているタブをすべて並べる（タブ自体は変えない）", () => {
    const ws = tabs(2);
    expect(L.arrangeOf(ws)).toBe("tab");
    expect(L.visibleTabs(ws).map((t) => t.id)).toEqual([ws.active]);
    const ov = L.setArrange(ws, "auto");
    expect(ov.tabs).toBe(ws.tabs);
    expect(L.visibleTabs(ov).map((t) => t.id)).toEqual(ws.tabs.map((t) => t.id));
    expect(L.setArrange(ov, "auto")).toBe(ov);
    expect(L.visibleTabs(L.setArrange(ov, "tab"))).toHaveLength(1);
  });

  it("一覧の行：横は1行、縦は1つずつ、自動は縦横比から格子", () => {
    const xs = ["a", "b", "c", "d"];
    expect(L.overviewRows(xs, "row", 1)).toEqual([xs]);
    expect(L.overviewRows(xs, "col", 3)).toEqual([["a"], ["b"], ["c"], ["d"]]);
    expect(L.overviewRows(xs, "auto", 1.6)).toEqual([["a", "b"], ["c", "d"]]);
    expect(L.overviewRows(["a", "b"], "auto", 1.6)).toEqual([["a", "b"]]);
    expect(L.overviewRows(["a", "b"], "auto", 0.7)).toEqual([["a"], ["b"]]);
    expect(L.overviewRows([], "auto", 1.6)).toEqual([]);
  });

  it("一覧はタブが多いとき、アクティブなタブを含む上限件だけ並べる", () => {
    let ws = L.setArrange(tabs(9), "auto");
    ws = L.activateIndex(ws, 8); // 最後
    const shown = L.visibleTabs(ws);
    expect(shown).toHaveLength(L.MAX_OVERVIEW_TABS);
    expect(shown.map((t) => t.id)).toContain(ws.active);
    expect(shown[shown.length - 1].id).toBe(ws.tabs[8].id);
    ws = L.activateIndex(ws, 0);
    expect(L.visibleTabs(ws)[0].id).toBe(ws.tabs[0].id);
  });

  it("表示の設定は保存・復元する（未知の値・旧データ・旧\"manual\"はタブ表示）", () => {
    const ws = L.setArrange(tabs(2), "col");
    expect(L.deserialize(JSON.parse(JSON.stringify(ws))).arrange).toBe("col");
    expect(L.deserialize({ version: 1, tabs: [] }).arrange).toBe("tab");
    expect(L.deserialize({ version: 1, tabs: [], arrange: "manual" }).arrange).toBe("tab");
    expect(L.emptyWorkspace().arrange).toBe("tab");
  });
});

describe("ファイル表示（DEC-20261129-file-viewers）", () => {
  const file = (path: string, back?: string[]): Extract<L.ViewRef, { type: "file" }> => ({ type: "file", target: "run:r1", path, label: path, projectId: "", projectName: "", ...(back ? { back } : {}) });
  const paths = (ws: L.Workspace) => ws.tabs.map((t) => L.panesOf(t.root).map((p) => (p.view?.type === "file" ? p.view.path : p.runId)));

  it("チャットの右に開き、次のファイルは同じペインに差し替える", () => {
    let ws = L.openRun(L.emptyWorkspace(), "r1");
    ws = L.openFile(ws, file("a.md"));
    expect(paths(ws)).toEqual([["r1", "a.md"]]);
    ws = L.openRun(ws, "r1");
    ws = L.openFile(ws, file("b.pdf"));
    expect(paths(ws)).toEqual([["r1", "b.pdf"]]);
    expect(L.focusedPane(ws)?.view).toMatchObject({ path: "b.pdf" });
  });
  it("別のタブで表示中のファイルはそこへ移る。ペインを指定したらそこで開く", () => {
    let ws = L.openFile(L.openRun(L.emptyWorkspace(), "r1"), file("a.md"));
    const first = L.focusedPane(ws)!.id;
    ws = L.addTab(ws, "r2");
    ws = L.openFile(ws, file("a.md"));
    expect(L.focusedPane(ws)?.id).toBe(first);
    ws = L.openFile(ws, file("c.md", ["a.md"]), first);
    expect(paths(ws)).toEqual([["r1", "c.md"], ["r2"]]);
    expect(L.focusedPane(ws)?.view).toMatchObject({ path: "c.md", back: ["a.md"] });
  });
  it("右パネルから開いたら、元のペインにフォーカスを戻す。別のタブで表示中ならそのまま（DEC-20261221-workspace-files-tab）", () => {
    let ws = L.openRun(L.emptyWorkspace(), "r1");
    const from = { tabId: ws.active!, paneId: L.focusedPane(ws)!.id };
    ws = L.refocusAfterOpen(L.openFile(ws, file("a.md")), from);
    expect(paths(ws)).toEqual([["r1", "a.md"]]);
    expect(L.focusedPane(ws)?.runId).toBe("r1");
    ws = L.addTab(ws, "r2");
    const from2 = { tabId: ws.active!, paneId: L.focusedPane(ws)!.id };
    ws = L.refocusAfterOpen(L.openFile(ws, file("a.md")), from2);
    expect(L.focusedPane(ws)?.view).toMatchObject({ path: "a.md" });
    expect(L.refocusAfterOpen(ws, { tabId: "nope", paneId: "x" })).toBe(ws);
  });
  it("最大化中でも、開いたファイルが見える", () => {
    let ws = L.openFile(L.openRun(L.emptyWorkspace(), "r1"), file("a.md"));
    ws = L.toggleZoom(L.openRun(ws, "r1"));
    ws = L.openFile(ws, file("b.md"));
    const t = L.activeTab(ws)!;
    expect(t.zoom === null || t.zoom === t.focus).toBe(true);
    expect(L.focusedPane(ws)?.view).toMatchObject({ path: "b.md" });
  });
  it("保存したレイアウトから復元し、不正なものは捨てる", () => {
    const ws = L.openFile(L.emptyWorkspace(), file("docs/a.md", ["x.md"]));
    const back = L.deserialize(JSON.parse(JSON.stringify(ws)));
    expect(L.focusedPane(back)?.view).toEqual(file("docs/a.md", ["x.md"]));
    const repo = L.openFile(L.emptyWorkspace(), { ...file("a.md"), target: "repo:prj_1/x/リポ (x)" });
    expect(L.focusedPane(L.deserialize(JSON.parse(JSON.stringify(repo))))?.view).toMatchObject({ target: "repo:prj_1/x/リポ (x)" });
    const bad = JSON.parse(JSON.stringify(ws));
    bad.tabs[0].root.view.target = "/etc";
    expect(L.focusedPane(L.deserialize(bad))?.view).toBeUndefined();
  });
});

describe("会話と差分を並べる・タスクの表示を片付ける（DEC-20261129-prepare-diff-review）", () => {
  const diff = { type: "changes" as const, target: "run:impl", label: "実装", projectId: "p", projectName: "web" };
  const kinds = (ws: L.Workspace) => L.panesOf(tab0(ws).root).map((p) => p.runId ?? p.view?.type ?? null);

  it("何も開いていなければ、新しいタブに会話と差分を並べ、受け先は会話", () => {
    const ws = L.openBeside(L.openRun(L.emptyWorkspace(), "other"), "rev", diff);
    expect(ws.tabs).toHaveLength(2);
    expect(kinds(ws)).toEqual(["rev", "changes"]);
    expect(L.focusedPane(ws)?.runId).toBe("rev");
  });
  it("同じ差分を表示中なら、そのペインの隣に開いて差分を増やさない", () => {
    let ws = L.openView(L.openRun(L.emptyWorkspace(), "impl"), diff, "row");
    ws = L.openBeside(ws, "rev", diff);
    expect(ws.tabs).toHaveLength(1);
    expect(kinds(ws)).toEqual(["impl", "changes", "rev"]);
    expect(L.openBeside(ws, "rev", diff)).toBe(ws);
  });
  it("右パネルで選んだファイルは、会話の隣の「変更」ペインで選んだ状態にする。表示中なら選択だけ変える（DEC-20261205-right-panel-and-changes-pane）", () => {
    const d = { ...diff, target: "run:rev" };
    const sel = (ws: L.Workspace) => L.panesOf(tab0(ws).root).find((p) => p.view?.type === "changes")?.view as any;
    let ws = L.openChangeBeside(L.openRun(L.emptyWorkspace(), "rev"), "rev", d, { path: "a.ts", kind: "unstaged" });
    expect(kinds(ws)).toEqual(["rev", "changes"]);
    expect(sel(ws).selection).toEqual({ path: "a.ts", kind: "unstaged" });
    expect(L.focusedPane(ws)?.runId).toBe("rev");
    ws = L.openChangeBeside(ws, "rev", d, { path: "b.ts", kind: "staged" });
    expect(kinds(ws)).toEqual(["rev", "changes"]);
    expect(sel(ws).selection).toEqual({ path: "b.ts", kind: "staged" });
  });
  it("同じ対象を複数表示していても、会話と同じタブの差分を更新する", () => {
    const d = { ...diff, target: "run:rev" };
    let ws = L.openView(L.emptyWorkspace(), d);
    const other = L.focusedPane(ws)!.id;
    ws = L.openChangeBeside(L.openRun(ws, "rev", "tab"), "rev", d, { path: "a.ts", kind: "unstaged" });
    // 明示的に会話と同じタブにも開く。
    ws = L.openRun(ws, "rev");
    ws = L.openView(ws, d, "row");
    const beside = L.focusedPane(ws)!.id;
    ws = L.openChangeBeside(ws, "rev", d, { path: "b.ts", kind: "staged" });
    expect(L.findPane(ws, beside)?.pane.view).toMatchObject({ selection: { path: "b.ts", kind: "staged" } });
    expect(L.findPane(ws, other)?.pane.view).not.toMatchObject({ selection: { path: "b.ts" } });
    expect(L.focusedPane(ws)?.runId).toBe("rev");
  });
  it("差分が別タブにある場合はそこへ移り、押すたびにタブを増やさない", () => {
    const d = { ...diff, target: "run:rev" };
    let ws = L.openView(L.emptyWorkspace(), d);
    const shown = L.focusedPane(ws)!.id;
    ws = L.openRun(ws, "rev", "tab");
    ws = L.openChangeBeside(ws, "rev", d, { path: "a.ts", kind: "unstaged" });
    expect(ws.tabs).toHaveLength(2);
    expect(L.focusedPane(ws)?.id).toBe(shown);
    ws = L.openChangeBeside(ws, "rev", d, { path: "a.ts", kind: "staged" });
    expect(ws.tabs).toHaveLength(2);
    expect(L.focusedPane(ws)?.view).toMatchObject({ selection: { path: "a.ts", kind: "staged" } });
  });
  it("会話が最大化されていても、選んだ差分が見える", () => {
    const d = { ...diff, target: "run:rev" };
    let ws = L.openChangeBeside(L.openRun(L.emptyWorkspace(), "rev"), "rev", d, { path: "a.ts", kind: "unstaged" });
    ws = L.toggleZoom(ws);
    ws = L.openChangeBeside(ws, "rev", d, { path: "b.ts", kind: "unstaged" });
    expect(L.activeTab(ws)?.zoom).toBeNull();
    expect(kinds(ws)).toEqual(["rev", "changes"]);
  });
  it("ペインの上限で別タブを使う場合も、選んだ差分を表示して再利用する", () => {
    const d = { ...diff, target: "run:rev" };
    let ws = L.openRun(L.emptyWorkspace(), "rev");
    for (let i = 1; i < L.MAX_PANES_PER_TAB; i++) ws = L.splitPane(ws, ws.active!, tab0(ws).focus, "row", `full${i}`);
    ws = L.openChangeBeside(ws, "rev", d, { path: "a.ts", kind: "unstaged" });
    const pane = L.focusedPane(ws)!;
    expect(ws.tabs).toHaveLength(2);
    expect(pane.view).toMatchObject({ selection: { path: "a.ts", kind: "unstaged" } });
    ws = L.openChangeBeside(ws, "rev", d, { path: "a.ts", kind: "staged" });
    expect(ws.tabs).toHaveLength(2);
    expect(L.focusedPane(ws)?.id).toBe(pane.id);
    expect(L.focusedPane(ws)?.view).toMatchObject({ selection: { path: "a.ts", kind: "staged" } });
  });
  it("差分のタブがいっぱいなら、会話は新しいタブに開く", () => {
    let ws = L.openView(L.emptyWorkspace(), diff);
    for (let i = 1; i < L.MAX_PANES_PER_TAB; i++) ws = L.splitPane(ws, ws.active!, tab0(ws).focus, "row", `x${i}`);
    ws = L.openBeside(ws, "rev", diff);
    expect(ws.tabs).toHaveLength(2);
    expect(kinds(ws)).toEqual(["rev"]);
  });
  it("終了したセッション・その差分・タスク詳細だけを閉じ、稼働中とシェルは残す", () => {
    const t = { taskId: "t1", runIds: ["done"], unitId: "u1" };
    const view = (v: L.ViewRef): L.PaneNode => ({ kind: "pane", id: "p", runId: null, view: v });
    expect(L.paneOfTask({ kind: "pane", id: "p", runId: "done" }, t)).toBe(true);
    expect(L.paneOfTask({ kind: "pane", id: "p", runId: "live" }, t)).toBe(false);
    expect(L.paneOfTask({ kind: "pane", id: "p", runId: null, shell: { id: "s", target: "run:done", label: "" } }, t)).toBe(false);
    expect(L.paneOfTask(view({ ...diff, target: "run:done" }), t)).toBe(true);
    expect(L.paneOfTask(view({ ...diff, target: "run:live" }), t)).toBe(false);
    expect(L.paneOfTask(view({ ...diff, target: "unit:u1" }), t)).toBe(true);
    expect(L.paneOfTask(view({ ...diff, target: "unit:u1" }), { ...t, unitId: null })).toBe(false);
    expect(L.paneOfTask(view({ type: "task", taskId: "t1", label: "", projectId: "", projectName: "" }), t)).toBe(true);
    expect(L.paneOfTask(view({ type: "task", taskId: "t2", label: "", projectId: "", projectName: "" }), t)).toBe(false);
  });
});

describe("ページのペイン（DEC-20261203-pages-in-tabs）", () => {
  it("ページを開いて保存から戻せる。プロジェクト・タスクの画面は id がなければ戻さない", () => {
    let ws = L.openView(L.emptyWorkspace(), L.pageView("dashboard"), "tab");
    ws = L.openView(ws, L.pageView("project", "p1", "分析チャートAI", "p1", "分析チャートAI"), "row");
    const back = L.deserialize(JSON.parse(JSON.stringify(ws)));
    const views = L.panesOf(back.tabs[0].root).map((p) => p.view);
    expect(views.map((v) => v && L.viewKey(v))).toEqual(["page:dashboard:", "page:project:p1"]);
    const broken = JSON.parse(JSON.stringify(ws));
    broken.tabs[0].root.children[1].view = { type: "page", screen: "project", label: "x" };
    broken.tabs[0].root.children[0].view = { type: "page", screen: "workspace", label: "x" };
    expect(L.panesOf(L.deserialize(broken).tabs[0]?.root ?? { kind: "pane", id: "x", runId: null }).every((p) => !p.view)).toBe(true);
  });

  it("同じページは同じペインへ移る。名前が空ならページの名前を見出しにする", () => {
    let ws = L.openView(L.emptyWorkspace(), L.pageView("usage"), "tab");
    ws = L.openView(ws, L.pageView("usage"), "auto");
    expect(ws.tabs).toHaveLength(1);
    const v = L.pageView("settings");
    expect(v.type === "page" && L.pageTitle(v)).toBe("設定");
    expect(L.isPageScreen("workspace")).toBe(false);
    // ライブラリの5タブは同じ見出し。区別に使う PAGE_LABEL は画面ごとのまま
    for (const screen of ["knowledge", "skills", "tools", "playbooks"] as const) {
      const page = L.pageView(screen);
      expect(page.type === "page" && L.pageTitle(page)).toBe("ライブラリ");
    }
    expect([L.PAGE_LABEL.skills, L.PAGE_LABEL.tools, L.PAGE_LABEL.playbooks]).toEqual(["スキル", "ツール", "プレイブック"]);
    expect(L.isPageScreen("project")).toBe(true);
  });
});

describe("タブバーへのドラッグ（DEC-20261204-drag-pages-to-tabs）", () => {
  const firsts = (ws: L.Workspace) => ws.tabs.map((t) => L.panesOf(t.root)[0].runId ?? (L.panesOf(t.root)[0].view?.type === "page" ? (L.panesOf(t.root)[0].view as { screen: string }).screen : null));
  const three = () => {
    let ws = L.emptyWorkspace();
    for (const r of ["a", "b", "c"]) ws = L.openRun(ws, r, "tab");
    return ws;
  };

  it("タブをすき間へ動かす（左へ・右へ・末尾へ。自分の前後は何もしない）", () => {
    const ws = three();
    const [a, b, c] = ws.tabs.map((t) => t.id);
    expect(firsts(L.moveTabToGap(ws, c, 0))).toEqual(["c", "a", "b"]);
    expect(firsts(L.moveTabToGap(ws, a, 2))).toEqual(["b", "a", "c"]);
    expect(firsts(L.moveTabToGap(ws, a, 3))).toEqual(["b", "c", "a"]);
    expect(L.moveTabToGap(ws, b, 1)).toBe(ws);
    expect(L.moveTabToGap(ws, b, 2)).toBe(ws);
    expect(L.moveTabToGap(ws, "missing", 0)).toBe(ws);
  });

  it("すき間に落としたページは、そこに新しいタブで開く（表示中でも別に開く）", () => {
    const ws = three();
    const lib = L.pageView("knowledge");
    let next = L.openViewAtGap(ws, lib, 1);
    expect(firsts(next)).toEqual(["a", "knowledge", "b", "c"]);
    expect(L.focusedPane(next)?.view).toEqual(lib);
    next = L.openViewAtGap(next, lib, 4);
    expect(firsts(next)).toEqual(["a", "knowledge", "b", "c", "knowledge"]);
    expect(next.active).toBe(next.tabs[4].id);
    expect(firsts(L.openViewAtGap(L.emptyWorkspace(), lib, 0))).toEqual(["knowledge"]);
  });

  it("タブに落としたページは、右端に分割して足す", () => {
    let ws = three();
    const b = ws.tabs[1].id;
    ws = L.splitPane(ws, b, ws.tabs[1].focus, "row", "d");
    const next = L.addViewToTab(ws, L.pageView("profiles"), b);
    const t = next.tabs[1];
    expect(next.active).toBe(b);
    expect(t.root.kind === "split" && t.root.dir).toBe("row");
    expect(L.panesOf(t.root).map((p) => p.runId ?? (p.view?.type === "page" ? p.view.screen : null))).toEqual(["b", "d", "profiles"]);
    // 横の分割では、いまの比率のまま1つ分を空ける
    if (t.root.kind === "split") expect(t.root.sizes.map((x) => Math.round(x * 300) / 300)).toEqual([1 / 3, 1 / 3, 1 / 3].map((x) => Math.round(x * 300) / 300));
    expect(L.focusedPane(next)?.view).toEqual(L.pageView("profiles"));
    // 同じページがそのタブにあれば、増やさずそこへ移る
    expect(L.panesOf(L.addViewToTab(next, L.pageView("profiles"), b).tabs[1].root)).toHaveLength(3);
  });

  it("縦に分割したタブには、全体の右に足す", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a", "tab");
    ws = L.splitPane(ws, ws.active!, tab0(ws).focus, "col", "b");
    const next = L.addViewToTab(ws, L.pageView("usage"), ws.active!);
    const root = tab0(next).root;
    expect(root.kind === "split" && root.dir).toBe("row");
    expect(root.kind === "split" && root.children[0].kind === "split" && root.children[0].dir).toBe("col");
  });

  it("タブの空のペインがあれば、分割せずそこに入れる", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a", "tab");
    ws = L.splitPane(ws, ws.active!, tab0(ws).focus, "row", null);
    ws = L.focusPane(ws, ws.active!, L.panesOf(tab0(ws).root)[0].id);
    const next = L.addViewToTab(ws, L.pageView("settings"), ws.active!);
    expect(L.panesOf(tab0(next).root)).toHaveLength(2);
    expect(L.focusedPane(next)?.view).toEqual(L.pageView("settings"));
    // 空のタブ（DEC-20261204-keep-empty-tabs）にも、そのまま入れる
    const empty = L.addTab(L.emptyWorkspace(), null);
    expect(firsts(L.addViewToTab(empty, L.pageView("settings"), empty.active!))).toEqual(["settings"]);
  });

  it("ペインが上限のタブに落としたら、そのタブのすぐ右に新しいタブで開く", () => {
    let ws = three();
    const a = ws.tabs[0].id;
    ws = L.activateTab(ws, a);
    for (let i = 1; i < L.MAX_PANES_PER_TAB; i++) ws = L.splitPane(ws, a, tab0(ws).focus, "row", `x${i}`);
    expect(L.panesOf(ws.tabs[0].root)).toHaveLength(L.MAX_PANES_PER_TAB);
    const next = L.addViewToTab(ws, L.pageView("dashboard"), a);
    expect(firsts(next)).toEqual(["a", "dashboard", "b", "c"]);
  });
});

describe("一覧表示の列・行の大きさ（DEC-20261218-resize-overview-tabs）", () => {
  it("保存がないとき・並びの数が違うときは均等", () => {
    const ws = L.emptyWorkspace();
    expect(L.overviewSizes(ws, 2, 1)).toEqual({ cols: [0.5, 0.5], rows: [1] });
    const moved = L.setOverviewSizes(ws, "cols", [0.7, 0.3], 1);
    expect(L.overviewSizes(moved, 2, 1).cols).toEqual([0.7, 0.3]);
    // タブが増えて3列になったら均等に戻す
    expect(L.overviewSizes(moved, 3, 1).cols.map((x) => x.toFixed(3))).toEqual(["0.333", "0.333", "0.333"]);
  });
  it("行を変えても列は保つ", () => {
    let ws = L.setOverviewSizes(L.emptyWorkspace(), "cols", [3, 1], 2);
    ws = L.setOverviewSizes(ws, "rows", [1, 3], 2);
    expect(ws.overview).toEqual({ cols: [0.75, 0.25], rows: [0.25, 0.75] });
  });
  it("読み込みで壊れた値は捨てる", () => {
    const base = { version: 1, tabs: [], active: null };
    expect(L.deserialize({ ...base, overview: { cols: [0.6, 0.4], rows: [1] } }).overview).toEqual({ cols: [0.6, 0.4], rows: [1] });
    expect(L.deserialize({ ...base, overview: { cols: [-1, 2], rows: [1] } }).overview).toBeUndefined();
    expect(L.deserialize({ ...base, overview: "x" }).overview).toBeUndefined();
  });
});

describe("タブの別ウィンドウ（DEC-20261218-tab-windows）", () => {
  const two = () => L.openRun(L.openRun(L.emptyWorkspace(), "r1", "tab"), "r2", "tab");
  it("タブを別ウィンドウへ移し、メインでは残りのタブを選ぶ", () => {
    const ws = two();
    const t2 = ws.tabs[1].id;
    const { ws: next, windowId } = L.detachTab(ws, t2, "w1");
    expect(windowId).toBe("w1");
    expect(next.tabs.map((t) => t.id)).toEqual([ws.tabs[0].id]);
    expect(next.active).toBe(ws.tabs[0].id);
    expect(L.windowOfRun(next, "r2")?.id).toBe("w1");
    expect(L.allRunIds(next)).toEqual(["r1"]);
  });
  it("別ウィンドウのシェルは、メインから外れても終了の対象にしない", () => {
    let ws = L.openShell(L.emptyWorkspace(), { id: "sh1", target: "project:p", label: "p" }, "tab");
    ws = L.detachTab(ws, ws.tabs[0].id, "w1").ws;
    expect(L.allShellIds(ws)).toEqual([]);
    expect(L.allShellIdsWithWindows(ws)).toEqual(["sh1"]);
  });
  it("閉じたらメインへ戻す。メインで同じ run を開いていれば、そのペインは戻さない", () => {
    const base = two();
    let ws = L.detachTab(base, base.tabs[1].id, "w1").ws;
    // 別ウィンドウの中で分割して r3 を足した
    const w = ws.windows![0];
    const split = L.splitPane(L.windowWorkspace(w), w.tabs[0].id, w.tabs[0].focus, "row", "r3");
    ws = L.setWindowTabs(ws, "w1", split.tabs, split.active);
    // メインでも r3 を開いた（競合）
    ws = L.openRun(ws, "r3", "tab");
    const back = L.returnTabs(ws, "w1");
    expect(back.windows).toEqual([]);
    expect(L.allRunIds(back).sort()).toEqual(["r1", "r2", "r3"]);
    expect(L.panesOf(back.tabs[back.tabs.length - 1].root).map((p) => p.runId)).toEqual(["r2"]);
  });
  it("タブがなくなった別ウィンドウは消え、壊れた位置は捨てて読む", () => {
    const base = two();
    let ws = L.detachTab(base, base.tabs[0].id, "w1").ws;
    ws = L.setWindowBounds(ws, "w1", { x: 10, y: 20, w: 800, h: 600 });
    const saved = L.deserialize(JSON.parse(JSON.stringify(ws)));
    expect(saved.windows?.[0].bounds).toEqual({ x: 10, y: 20, w: 800, h: 600 });
    expect(L.deserialize({ ...ws, windows: [{ ...ws.windows![0], bounds: { x: 0, y: 0, w: -1, h: 1 } }] }).windows?.[0].bounds).toBeNull();
    expect(L.setWindowTabs(ws, "w1", [], null).windows).toEqual([]);
  });
  it("中身ごと届いたタブは、写しから消えていても戻せる", () => {
    const base = two();
    const t2 = base.tabs[1];
    let ws = L.detachTab(base, t2.id, "w1").ws;
    ws = L.setWindowTabs(ws, "w1", [], null);
    expect(ws.windows).toEqual([]);
    const back = L.returnTab(ws, "w1", t2);
    expect(back.tabs.map((t) => t.id)).toEqual([base.tabs[0].id, t2.id]);
    expect(back.active).toBe(t2.id);
    expect(back.windows).toEqual([]);
  });
});

describe("閉じたタブ・ペインを開き直す（DEC-20261223-reopen-closed-tabs）", () => {
  const split3 = () => {
    let ws = L.openRun(L.emptyWorkspace(), "a");
    ws = L.openRun(ws, "b", "row");
    return L.openRun(ws, "c", "col");
  };
  const close = (ws: L.Workspace, tabId: string, ids: string[]) => ids.reduce((w, id) => L.closePane(w, tabId, id), ws);

  it("分割の中のペインは、元の位置と大きさへ戻す", () => {
    const ws = split3();
    const t = tab0(ws);
    const b = L.locateRun(ws, "b")!.paneId;
    const entry = L.closedPanes(ws, t.id, [b])!;
    const after = L.reopenPanes(close(ws, t.id, [b]), entry)!;
    expect(tab0(after).root).toEqual(t.root);
    expect(L.focusedPane(after)?.runId).toBe("b");
  });

  it("タブごと閉じたら、元の並びの位置に同じ形で戻す", () => {
    let ws = split3();
    const t = tab0(ws);
    ws = L.openRun(ws, "x", "tab");
    const entry = L.closedPanes(ws, t.id, L.panesOf(t.root).map((p) => p.id))!;
    const after = L.reopenPanes(L.closeTab(ws, t.id), entry)!;
    expect(after.tabs.map((x) => x.id)).toEqual(ws.tabs.map((x) => x.id));
    expect(after.active).toBe(t.id);
    expect(tab0(after).root).toEqual(t.root);
  });

  it("閉じたあとに形が変わっていれば、閉じたペインだけのタブを隣に作る", () => {
    const ws = split3();
    const t = tab0(ws);
    const b = L.locateRun(ws, "b")!.paneId;
    const entry = L.closedPanes(ws, t.id, [b])!;
    const changed = L.openRun(close(ws, t.id, [b]), "d", "row");
    const after = L.reopenPanes(changed, entry)!;
    expect(after.tabs).toHaveLength(2);
    expect(after.tabs[1].id).not.toBe(t.id);
    expect(runsIn(after)).toEqual(["b"]);
    expect(L.panesOf(after.tabs[0].root).map((p) => p.runId)).toEqual(L.panesOf(changed.tabs[0].root).map((p) => p.runId));
  });

  it("残っていたペインは、閉じたあとに移った先のページのまま", () => {
    let ws = L.openView(L.emptyWorkspace(), L.pageView("dashboard"));
    ws = L.openRun(ws, "a", "row");
    const t = tab0(ws);
    const page = L.panesOf(t.root).find((p) => p.view)!.id;
    const a = L.locateRun(ws, "a")!.paneId;
    const entry = L.closedPanes(ws, t.id, [a])!;
    const moved = L.setPaneView(close(ws, t.id, [a]), t.id, page, L.pageView("usage"));
    const after = L.reopenPanes(moved, entry)!;
    const v = L.findPane(after, page)!.pane.view;
    expect(v?.type === "page" && v.screen).toBe("usage");
    expect(runsIn(after)).toContain("a");
  });

  it("シェル・エディタと空のペインは戻さない。それだけなら控えを作らない", () => {
    let ws = L.openRun(L.emptyWorkspace(), "a");
    ws = L.openShell(ws, { id: "sh_1", target: "run:a", label: "x" }, "row");
    const t = tab0(ws);
    const shell = L.panesOf(t.root).find((p) => p.shell)!.id;
    expect(L.closedPanes(ws, t.id, [shell])).toBeNull();
    const entry = L.closedPanes(ws, t.id, L.panesOf(t.root).map((p) => p.id))!;
    const after = L.reopenPanes(L.closeTab(ws, t.id), entry)!;
    expect(L.allShellIds(after)).toEqual([]);
    expect(runsIn(after)).toEqual(["a"]);
    const empty = L.addTab(L.emptyWorkspace(), null);
    expect(L.closedPanes(empty, empty.active!, [tab0(empty).focus])).toBeNull();
  });

  it("すでに表示しているセッション（別ウィンドウを含む）は、もう1つ出さない", () => {
    const ws = L.openRun(L.openRun(L.emptyWorkspace(), "a"), "b", "tab");
    const t = tab0(ws);
    const entry = L.closedPanes(ws, t.id, [t.focus])!;
    const closed = L.closeTab(ws, t.id);
    expect(L.reopenPanes(L.openRun(closed, "b", "tab"), entry)).toBeNull();
    const again = L.openRun(closed, "b", "tab");
    const inWindow = L.detachTab(again, again.active!).ws;
    expect(L.reopenPanes(inWindow, entry)).toBeNull();
  });
});
