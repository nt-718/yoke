// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { call } from "../../shared/api/ipc";
import { Waiting } from "./Waiting";

vi.mock("../../shared/api/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/api/ipc")>()),
  call: vi.fn(),
  newRequestId: () => "request",
}));

const host = document.createElement("div");
let root: ReturnType<typeof createRoot>;

function render(digest: string) {
  const e = {
    id: "exec", revision: 8, waiting: [{ kind: "final", digest }],
    steps: [
      { id: "S1", title: "表", state: "passed" },
      { id: "S2", title: "図", state: "skipped" },
      { id: "S3", title: "報告", state: "passed" },
    ],
  };
  act(() => root.render(createElement(Waiting, { e, onChanged: vi.fn(), onOpen: vi.fn(), onArtifact: vi.fn() })));
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  root = createRoot(host);
  render("first");
});

afterEach(() => {
  act(() => root.unmount());
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

it("requires a passed step and a reason to reject the exact set of deliverables", async () => {
  const select = host.querySelector("select")!;
  const reason = host.querySelector("input")!;
  const reject = host.querySelector("button")!;
  expect(Array.from(select.options, (o) => o.value)).toEqual(["", "S1", "S3"]);
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(reason, " 表を直す ");
    reason.dispatchEvent(new Event("input", { bubbles: true }));
  });
  expect(reject.disabled).toBe(true);
  act(() => {
    select.value = "S1";
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
  expect(reject.disabled).toBe(false);
  await act(async () => reject.click());
  expect(call).toHaveBeenCalledWith("execution_decide", { request: {
    executionId: "exec", expectedRevision: 8, requestId: "request",
    target: "final", decision: "reject", digest: "first", stepId: "S1", reason: "表を直す",
  } });
  render("second");
  expect(host.querySelector("select")!.value).toBe("");
});

it("approves without selecting a return step", async () => {
  await act(async () => host.querySelectorAll("button")[1].click());
  expect(call).toHaveBeenCalledWith("execution_decide", { request: {
    executionId: "exec", expectedRevision: 8, requestId: "request",
    target: "final", decision: "approve", digest: "first", reason: "",
  } });
});
