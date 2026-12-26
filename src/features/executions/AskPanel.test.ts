// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { call } from "../../shared/api/ipc";
import { useDrafts } from "../../shared/drafts";
import { setLang } from "../../shared/i18n";
import { AskPanel } from "./AskPanel";

vi.mock("../../shared/api/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/api/ipc")>()),
  call: vi.fn(() => Promise.resolve({})),
  newRequestId: () => "request",
}));

const host = document.createElement("div");
let root: ReturnType<typeof createRoot>;
const props = { onChanged: vi.fn(), onOpen: vi.fn(), onArtifact: vi.fn(), onResume: vi.fn() };
const show = (e: any) => act(async () => root.render(createElement(AskPanel, { e, ...props })));
const button = (text: string) => [...host.querySelectorAll("button")].find((b) => b.textContent === text)!;
const type = (el: Element, value: string) =>
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
const sent = (cmd: string) => vi.mocked(call).mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  setLang("ja");
  useDrafts.setState({ view: {} });
  root = createRoot(host);
});

afterEach(() => {
  act(() => root.unmount());
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

it("初回の範囲確認で外す工程・条件・理由を見せ、表示中の版だけを承認する", async () => {
  await show({
    id: "exec", revision: 4, steps: [], waiting: [{ kind: "plan", planVersion: 2, specVersion: 1 }],
    base: { steps: [{ id: "fix", title: "修正する" }], criteria: [{ id: "PB-fix", text: "全件修正した" }] },
    proposal: { spec: { goal: "レビュー", criteria: [] }, plan: { steps: [{ id: "review", title: "差分を確認" }], omitted: { fix: "点検のみ" } } },
  });
  for (const text of ["修正する", "全件修正した", "点検のみ", "差分を確認"]) expect(host.textContent).toContain(text);
  await act(async () => button("この範囲で始めて").click());
  expect(sent("execution_decide")).toEqual([{ request: { executionId: "exec", expectedRevision: 4, requestId: "request", target: "plan", planVersion: 2, specVersion: 1, decision: "approve", reason: "" } }]);
});

describe("できあがりの確認", () => {
  const final = (digest: string) => ({
    id: "exec", revision: 8, waiting: [{ kind: "final", digest }],
    steps: [
      { id: "S1", title: "表", state: "passed" },
      { id: "S2", title: "図", state: "skipped" },
      { id: "S3", title: "報告", state: "passed" },
    ],
  });
  const base = { executionId: "exec", expectedRevision: 8, requestId: "request", target: "final" };

  it("やり直しには、直す所とやり直す工程が要る。別のできあがりには引き継がない", async () => {
    await show(final("first"));
    const select = host.querySelector("select")!;
    expect(Array.from(select.options, (o) => o.value)).toEqual(["", "S1", "S3"]);
    type(host.querySelector("textarea")!, " 表を直す ");
    expect(button("直してもらう").disabled).toBe(true);
    act(() => {
      select.value = "S1";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(button("直してもらう").disabled).toBe(false);
    await act(async () => button("直してもらう").click());
    expect(sent("execution_decide")).toEqual([{ request: { ...base, decision: "reject", digest: "first", stepId: "S1", reason: "表を直す" } }]);
    await show(final("second"));
    expect(host.querySelector("select")!.value).toBe("");
  });

  it("工程を選ばずに完了にできる", async () => {
    await show(final("first"));
    await act(async () => button("完了にする").click());
    expect(sent("execution_decide")).toEqual([{ request: { ...base, decision: "approve", digest: "first", reason: "" } }]);
  });

  it("直す所を書いたままでは、完了にできない（書いたことが届かずに終わらないように）", async () => {
    await show(final("first"));
    type(host.querySelector("textarea")!, "表を直す");
    expect(button("完了にする").disabled).toBe(true);
    type(host.querySelector("textarea")!, "");
    expect(button("完了にする").disabled).toBe(false);
  });
});

describe("工程の判断", () => {
  const gate = {
    id: "exec", revision: 3, criteria: [], steps: [{ id: "S4", title: "選ぶ", state: "awaiting_approval" }, { id: "S5", title: "直す", state: "pending", agent: { name: "エンジニア" } }],
    waiting: [
      {
        kind: "gate", stepId: "S4", gateId: "g", planVersion: 1, artifactId: "a", artifactVersion: 2, artifactHash: "h", readable: true, criteria: [],
        ask: { title: "案Aで作り直してよいですか", recommend: "案A", why: "並びがそろう", questions: [{ text: "2クリックでもよいですか", options: ["1クリックのまま", "よい"], recommended: "よい" }, { text: "説明文は", options: ["いつも", "選んでいないとき"] }], open: [] },
      },
    ],
  };
  const base = { executionId: "exec", expectedRevision: 3, requestId: "request", target: "gate", stepId: "S4", gateId: "g", planVersion: 1, artifactVersion: 2, artifactHash: "h" };

  it("おすすめを選んでおき、残りを答えるまで進められない。返事は選んだ番号で送る", async () => {
    await show(gate);
    expect(host.querySelector("h2")!.textContent).toBe("案Aで作り直してよいですか");
    expect(button("これで進めて").disabled).toBe(true);
    expect(host.textContent).toContain("「説明文は」の答えを選んでください");
    act(() => host.querySelectorAll<HTMLInputElement>("fieldset:nth-of-type(2) input")[0].click());
    expect(host.textContent).toContain("2クリックでもよいですか → よい");
    expect(host.textContent).toContain("エンジニアが「直す」を始めます");
    type(host.querySelector("textarea")!, "余白を広く");
    await act(async () => button("これで進めて").click());
    expect(sent("execution_decide")).toEqual([{ request: { ...base, decision: "approve", answers: [1, 0], reason: "余白を広く" } }]);
  });

  it("直してもらうには、伝えることが要る。書きかけは画面を離れても残る", async () => {
    await show(gate);
    expect(button("直してもらう").disabled).toBe(true);
    type(host.querySelector("textarea")!, "案Cも見たい");
    act(() => root.unmount());
    root = createRoot(host);
    await show(gate);
    expect(host.querySelector("textarea")!.value).toBe("案Cも見たい");
    await act(async () => button("直してもらう").click());
    expect(sent("execution_decide")).toEqual([{ request: { ...base, decision: "reject", answers: [1, null], reason: "案Cも見たい" } }]);
  });
});

it("質問の答えは、まとめ役の会話へ質問と並べて送る", async () => {
  await show({ id: "exec", revision: 1, parentRunId: "r1", steps: [], proposal: { specVersion: 1 }, waiting: [{ kind: "questions", questions: ["だれが使いますか", "いつまでですか"] }] });
  expect(button("この答えを送る").disabled).toBe(true);
  type(host.querySelectorAll("textarea")[0], "自分だけ");
  await act(async () => button("この答えを送る").click());
  expect(sent("session_send_prompt")).toEqual([{ runId: "r1", attachments: [], text: "質問への返事です。これで進めてください。\n1. だれが使いますか\n→ 自分だけ\n2. いつまでですか\n→ （任せます）" }]);
  expect(host.textContent).toContain("お返事を送りました");
});

it("自分で止めたものには、返事を求めない", async () => {
  const e = { id: "exec", revision: 1, state: "paused", steps: [], waiting: [] };
  await show({ ...e, stopReason: { code: "PAUSED_BY_USER", text: "止めています" } });
  expect(host.textContent).toBe("");
  await show({ ...e, stopReason: { code: "WORKER_STOPPED", text: "担当が終了しました" } });
  await act(async () => button("続ける").click());
  expect(props.onResume).toHaveBeenCalled();
});
