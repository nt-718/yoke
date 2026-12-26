import assert from "node:assert/strict";
import { isDeepStrictEqual } from "node:util";
import { readFileSync, readdirSync, mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { root, leanRoot, runChecked, parseExactJson, parseInputJson } from "../lib/lean-verification.mjs";
import { addApprovalCases, requiredApprovalCoverage } from "../lib/approval-cases.mjs";

const processes = ["starting", "running", "stopping", "exited", "failed", "lost"];
const activities = ["unknown", "working", "awaiting_approval", "awaiting_input", "response_finished"];
const kinds = ["approval", "input", "error", "review"];
const attentionStates = ["open", "resolved", "dismissed", "stale"];
const outcomes = ["answered", "denied", "stopped", "vanished"];
const seed = 0x594f4b45;
const outputDir = join(root, "target/verification");

const state = (overrides = {}) => ({
  process: "running", activity: "unknown", reason: null, source: null,
  lastHookSeq: null, currentTurn: null, permissionRequestSeen: false,
  pendingTools: [], attentions: [], ...overrides,
});
const attention = (overrides = {}) => ({
  requestId: "tool:a", kind: "approval", state: "open", summary: "synthetic approval",
  turnId: "p1", weak: false, ...overrides,
});
const hook = (name, seq = null, promptId = "p1") => ({ kind: "hook", name, seq, promptId });
const close = (requestId = "tool:a", outcome = "answered") => ({ kind: "permissionClosed", requestId, outcome });
const pending = [{ toolUseId: "a", toolName: "Read", inputDigest: "synthetic" }];

function fixtures() {
  const dir = join(root, "verification/fixtures/activity");
  return readdirSync(dir).filter(name => name.endsWith(".json")).sort()
    .flatMap(name => JSON.parse(readFileSync(join(dir, name), "utf8")))
    .map(({ expect, ...input }) => ({ input: { ...input, initial: state(input.initial) }, expect }));
}

function generatedCases() {
  const cases = [], counts = {};
  function add(group, lang, initial, signals) {
    counts[group] = (counts[group] ?? 0) + 1;
    cases.push({ input: { id: `${group}-${counts[group]}`, lang, initial, signals } });
  }
  const singles = [[], ...kinds.flatMap(kind => attentionStates.map(status => [attention({ kind, state: status })]))];
  const combinations = [[], [attention()], [attention({ kind: "input" })],
    [attention(), attention({ requestId: "tool:b", turnId: "p2" }), attention({ kind: "input", weak: true })]];
  const signals = [
    ...["Stop", "UserPromptSubmit", "idle_prompt"].flatMap(name => [null, 4, 5, 6].map(seq => hook(name, seq))),
    ...outcomes.map(outcome => close("tool:a", outcome)),
    { kind: "processRunning" }, { kind: "processLost" }, { kind: "processFailed", message: "synthetic failure" },
    ...[null, 0, 1].map(exitCode => ({ kind: "processExited", expected: false, exitCode })),
    { kind: "processExited", expected: true, exitCode: 1 },
  ];
  for (const lang of ["ja", "en"]) for (const process of processes) for (const activity of activities) {
    for (const attentions of singles) add("projection", lang, state({ process, activity, attentions }), []);
    for (const attentions of combinations) for (const signal of signals) {
      add("transition", lang, state({ process, activity, attentions, lastHookSeq: 5,
        currentTurn: "p1", pendingTools: pending }), [signal]);
    }
  }
  // All length-three words over this five-signal alphabet, on three process states.
  const alphabet = [hook("UserPromptSubmit", 6), hook("Stop", 7), hook("idle_prompt", null),
    close(), { kind: "processLost" }];
  for (const lang of ["ja", "en"]) for (const process of ["starting", "running", "exited"]) {
    for (const a of alphabet) for (const b of alphabet) for (const c of alphabet) {
      add("short-trace", lang, state({ process, attentions: [attention(), attention({ requestId: "tool:b" })] }), [a, b, c]);
    }
  }
  const reasons = [null, "", "プロンプト送信", "Prompt sent", "応答終了（Stop）", "Response finished (Stop)",
    "チャットで回答", "Answered in chat", "入力待ち（idle通知）", "Waiting for input (idle notification)"];
  for (const lang of ["ja", "en"]) for (const reason of reasons) for (const activity of activities) {
    add("reason", lang, state({ activity, reason, attentions: [attention()] }),
      [close(), hook("Stop"), hook("UserPromptSubmit"), hook("idle_prompt")]);
  }
  for (const lang of ["ja", "en"]) for (const length of [63, 64, 65, 66, 70]) {
    for (const status of ["open", "resolved"]) {
      const attentions = Array.from({ length }, (_, i) => attention({ requestId: `r${i}`, state: status,
        kind: i % 2 ? "review" : "approval" }));
      add("retention", lang, state({ attentions, pendingTools: pending }), [
        { kind: "processFailed", message: "日本語・emoji 🧪" },
        { kind: "processExited", expected: false, exitCode: null },
        { kind: "processFailed", message: "same request ID" },
      ]);
    }
  }
  const rawInt = n => JSON.rawJSON(n.toString());
  const min = -(2n ** 63n), max = 2n ** 63n - 1n;
  for (const lang of ["ja", "en"]) for (const last of [min, -1n, 0n, max - 1n, max]) {
    add("i64", lang, state({ lastHookSeq: rawInt(last) }), [
      hook("UserPromptSubmit", rawInt(max)), hook("Stop", rawInt(max - 1n)),
      hook("Stop", rawInt(max)), hook("idle_prompt", null),
      { kind: "processExited", expected: false, exitCode: rawInt(min) },
    ]);
  }
  let randomState = seed;
  function pick(xs) {
    randomState ^= randomState << 13; randomState ^= randomState >>> 17; randomState ^= randomState << 5;
    return xs[(randomState >>> 0) % xs.length];
  }
  const ids = ["tool:a", "tool:b", "process:exit", "process:failed", "stop-failure:p1", "日本語🧪"];
  for (let i = 0; i < 256; i++) {
    const attentions = Array.from({ length: pick([0, 1, 2, 4, 8]) }, () => attention({
      requestId: pick(ids), kind: pick(kinds), state: pick(attentionStates),
      turnId: pick([null, "p1", "p2"]), weak: pick([true, false]),
    }));
    add("seeded", pick(["ja", "en"]), state({ process: pick(processes), activity: pick(activities),
      reason: pick(reasons), source: pick([null, "hook", "synthetic"]), attentions,
      lastHookSeq: pick([null, -1, 0, 5]), currentTurn: pick([null, "p1", "p2"]),
      permissionRequestSeen: pick([true, false]), pendingTools: pick([[], pending]) }),
    Array.from({ length: 12 }, () => pick([
      ...signals, close(pick(ids), pick(outcomes)), hook("Stop", pick([null, -1, 0, 6]), pick([null, "p1", "p2"])),
    ])));
  }
  addApprovalCases({ add, state, attention, hook });
  for (const name of ["UnrecognizedHook", "unrecognized", "Notification:unknown", "Other"]) {
    add("unsupported", "en", state(), [hook("Stop"), hook(name), { kind: "processRunning" }]);
  }
  return { cases, counts };
}

function runBatch(binary, inputs) {
  const output = runChecked(binary, [], { encoding: "utf8", stdio: ["pipe", "pipe", "pipe"],
    input: inputs.map(input => JSON.stringify(input)).join("\n") + "\n", timeout: 60_000,
    maxBuffer: 128 * 1024 * 1024 });
  const lines = output.trim().split("\n");
  assert.equal(lines.length, inputs.length, `${binary}: wrong response count`);
  return lines.map(parseExactJson);
}

function verifyExpected(result, expected, id, runner) {
  for (const [path, value] of Object.entries(expected ?? {})) {
    const actual = path.split(".").reduce((obj, key) => obj?.[key], result);
    assert.deepEqual(actual, value, `${runner}: ${id}: ${path}`);
  }
}

function minimize(input, rust, lean) {
  const differs = candidate => !isDeepStrictEqual(runBatch(rust, [candidate])[0], runBatch(lean, [candidate])[0]);
  let reduced = input;
  for (let i = 0; i < reduced.signals.length;) {
    const candidate = { ...reduced, signals: reduced.signals.filter((_, index) => index !== i) };
    if (differs(candidate)) { reduced = candidate; i = 0; } else i++;
  }
  return reduced;
}

try {
  const args = new Set(process.argv.slice(2));
  for (const arg of args) if (!["--skip-build", "--fixtures-only"].includes(arg) && !arg.startsWith("--case=")) {
    throw new Error(`Unknown option: ${arg}`);
  }
  if (!args.has("--skip-build")) {
    runChecked("lake", ["build"], { cwd: leanRoot });
    runChecked("cargo", ["build", "--locked", "-p", "yoke-core", "--example", "activity_conformance"]);
  }
  const metadata = JSON.parse(runChecked("cargo", ["metadata", "--no-deps", "--format-version", "1"],
    { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }));
  const rust = join(metadata.target_directory, "debug/examples/activity_conformance" + (process.platform === "win32" ? ".exe" : ""));
  const lean = join(leanRoot, ".lake/build/bin/activity-model" + (process.platform === "win32" ? ".exe" : ""));
  const casePath = [...args].find(arg => arg.startsWith("--case="))?.slice(7);
  const generated = args.has("--fixtures-only") || casePath ? { cases: [], counts: {} } : generatedCases();
  const cases = casePath ? [{ input: parseInputJson(readFileSync(resolve(casePath), "utf8")) }] : [...fixtures(), ...generated.cases];
  let steps = 0, unsupported = 0;
  const hookCoverage = {};
  for (let offset = 0; offset < cases.length; offset += 128) {
    const batch = cases.slice(offset, offset + 128), inputs = batch.map(c => c.input);
    const actual = runBatch(rust, inputs), modeled = runBatch(lean, inputs);
    for (let i = 0; i < batch.length; i++) {
      const { input, expect } = batch[i];
      if (!isDeepStrictEqual(actual[i], modeled[i])) {
        const reduced = minimize(input, rust, lean);
        mkdirSync(outputDir, { recursive: true });
        const file = join(outputDir, "activity-counterexample.json");
        writeFileSync(file, JSON.stringify(reduced, null, 2) + "\n");
        throw new Error(`Rust/Lean mismatch: ${input.id}; deletion-minimized signal trace: ${file}`);
      }
      verifyExpected(actual[i], expect, input.id, "Rust");
      verifyExpected(modeled[i], expect, input.id, "Lean");
      steps += actual[i].steps.length;
      actual[i].steps.forEach((step, index) => {
        const signal = input.signals[index];
        if (signal.kind === "hook" && !step.effects.ignoredAsStale) {
          const key = signal.name === "Notification" ? `Notification:${signal.data?.notificationType ?? "<none>"}` : signal.name;
          hookCoverage[key] = (hookCoverage[key] ?? 0) + 1;
        }
      });
      if (actual[i].unsupported !== null) unsupported++;
    }
  }
  if (!args.has("--fixtures-only") && !casePath) {
    for (const name of requiredApprovalCoverage) assert.ok(hookCoverage[name] > 0, `Approval hook never exercised: ${name}`);
  }
  const summary = { cases: cases.length, steps, unsupported, seed, generated: generated.counts, hookCoverage };
  mkdirSync(outputDir, { recursive: true });
  writeFileSync(join(outputDir, "activity-summary.json"), JSON.stringify(summary, null, 2) + "\n");
  console.log(`Activity conformance: ${JSON.stringify(summary)}`);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
