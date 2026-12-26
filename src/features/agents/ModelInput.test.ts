import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { ModelInput } from "./ModelInput";

function render(value: string, codex = false) {
  return renderToStaticMarkup(createElement(ModelInput, { value, codex, defaultModel: "agent-custom", onChange: () => {} }));
}

it("候補以外のモデルも保持し、空欄なら既定を表示する", () => {
  expect(render("task-custom")).toContain('value="task-custom"');
  expect(render("")).toContain('value=""');
  expect(render("")).toContain("agent-custom");
  expect(render("")).toContain('value="sonnet"');
});

it("CodexにはClaude Codeの候補が出ない", () => {
  expect(render("codex-custom", true)).not.toContain("datalist");
});
