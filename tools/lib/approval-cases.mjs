// Deterministic cases for the approval hooks. No CLI, model service, or user data.
export const requiredApprovalCoverage = [
  "SessionStart", "PreToolUse", "PermissionRequest", "PostToolUse", "PostToolUseFailure",
  "PermissionDenied", "StopFailure", "SessionEnd", "Notification:permission_prompt",
  "Notification:elicitation_dialog", "Notification:elicitation_url_dialog",
  "Notification:agent_needs_input", "Notification:idle_prompt",
];

export function addApprovalCases({ add, state, attention, hook }) {
  const event = (name, data = {}, seq = null, prompt = "p1") => ({ ...hook(name, seq, prompt), data });
  const tool = (id, name = "Read", digest = "d1") => ({ toolUseId: id, toolName: name, inputDigest: digest });
  const pre = (id = "a") => event("PreToolUse", tool(id));
  const request = event("PermissionRequest", { toolName: "Read", inputDigest: "d1", summary: "Read synthetic.txt" });
  const notification = (type, message = "synthetic notification") => event("Notification", { notificationType: type, message });
  const types = ["permission_prompt", "elicitation_dialog", "elicitation_url_dialog", "agent_needs_input", "idle_prompt"];
  const completions = ["PostToolUse", "PostToolUseFailure", "PermissionDenied"];
  const extra = [pre(), pre(null), request,
    ...completions.flatMap(name => ["a", "b", null].map(toolUseId => event(name, { toolUseId }))),
    ...types.map(type => notification(type)), event("StopFailure", { message: "synthetic failure" }),
    event("SessionEnd", { reason: "logout" }),
    ...[null, "resume", "clear", "compact", "other"].map(source => event("SessionStart", { source }))];
  const patterns = [[], [attention()], [attention({ kind: "input" })], [
    attention({ requestId: "tool:a", turnId: "p2" }),
    attention({ requestId: "weak:p1", weak: true }),
    attention({ requestId: "weak:p2", weak: true, turnId: "p2" }),
    attention({ requestId: "input:p1", kind: "input", weak: true }),
  ]];
  for (const lang of ["ja", "en"]) for (const process of ["starting", "running", "stopping", "exited", "failed", "lost"]) {
    for (const seq of [null, 4, 5, 6]) for (const attentions of patterns) for (const seen of [false, true]) {
      for (const signal of extra) add("approval-transition", lang, state({ process, activity: "working",
        currentTurn: "p1", lastHookSeq: 5, permissionRequestSeen: seen, attentions,
        pendingTools: [tool("a"), tool("b", "Write", "d2")] }), [{ ...signal, seq }]);
    }
  }
  const pendingPatterns = [[], [tool("old")], [tool("old"), tool("new")],
    [tool("old"), tool("other", "Read", "d2")], [tool("old"), tool("other", "Write")],
    [tool("same"), tool("same"), tool("new")], [tool(""), tool("日本語🧪")],
    [tool("a", "Write", "d2"), tool("b", "Write", "d2")]];
  for (const lang of ["ja", "en"]) for (const pendingTools of pendingPatterns) {
    for (const toolName of ["Read", "Write"]) for (const inputDigest of ["d1", "d2", "missing"]) {
      for (const currentTurn of [null, "p1", "p2"]) add("approval-binding", lang,
        state({ currentTurn, pendingTools }), [event("PermissionRequest", { toolName, inputDigest, summary: "synthetic" }),
          event("PostToolUse", { toolUseId: "new" }), event("PermissionRequest", { toolName, inputDigest, summary: "retry" })]);
    }
  }
  const alphabet = [pre(), request, event("PostToolUse", { toolUseId: "a" }),
    event("PostToolUse", { toolUseId: "b" }), notification("permission_prompt"), hook("Stop")];
  for (const lang of ["ja", "en"]) for (const a of alphabet) for (const b of alphabet) {
    for (const c of alphabet) for (const d of alphabet) add("approval-trace", lang,
      state({ currentTurn: "p1" }), [a, b, c, d]);
  }
  for (const lang of ["ja", "en"]) for (const length of [0, 1, 31, 32, 33, 64]) for (const id of [null, "new"]) {
    add("approval-pending-cap", lang, state({ currentTurn: "p1",
      pendingTools: Array.from({ length }, (_, i) => tool(`t${i}`)) }), [pre(id), request,
      event("PostToolUse", { toolUseId: id }), request]);
  }
  const messages = ["", "ascii", "日本語", "🧪🙂", "null\u0000byte", "CRLF\r\nline", "e\u0301", "\u{10ffff}"];
  for (const lang of ["ja", "en"]) for (const message of messages) for (const currentTurn of [null, "p1", "p2"]) {
    for (const type of types) for (const attentions of patterns) for (const seen of [false, true]) {
      add("approval-notification", lang, state({ currentTurn, attentions, permissionRequestSeen: seen }),
        [notification(type, message), notification(type, message), pre(null), hook("Stop")]);
    }
  }
  for (const lang of ["ja", "en"]) for (const weak of [false, true]) for (const kind of ["approval", "input", "error", "review"]) {
    for (const status of ["open", "resolved", "dismissed", "stale"]) for (const turnId of [null, "p1", "p2"]) {
      for (const toolUseId of [null, "a", "other"]) for (const name of completions) {
        add("approval-weak-turn", lang, state({ currentTurn: "p1", activity: "awaiting_approval",
          attentions: [attention({ weak, kind, state: status, turnId }), attention({ requestId: "tool:b", turnId: "p2" })] }),
        [event(name, { toolUseId })]);
      }
    }
  }
  for (const lang of ["ja", "en"]) for (const length of [63, 64, 65, 70]) for (const closed of [false, true]) {
    add("approval-retention", lang, state({ currentTurn: "p1", attentions: Array.from({ length }, (_, i) =>
      attention({ requestId: `history:${i}`, kind: "review", state: closed ? "resolved" : "open" })) }),
    [request, request, event("PostToolUse", { toolUseId: null }), notification("elicitation_dialog"),
      event("StopFailure"), event("SessionEnd")]);
  }
}
