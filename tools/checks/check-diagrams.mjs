import { JSDOM } from "jsdom";
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { diagramConfig, diagramHash, diagramSources } from "../lib/diagrams.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const dom = new JSDOM("<!doctype html><html><body></body></html>");
globalThis.window = dom.window;
globalThis.document = dom.window.document;
globalThis.Element = dom.window.Element;
const { default: mermaid } = await import("mermaid");
const version = JSON.parse(readFileSync(join(root, "node_modules/mermaid/package.json"), "utf8")).version;
mermaid.initialize(diagramConfig);
let failures = 0;
for (const { name, source } of diagramSources(root)) {
  try {
    await mermaid.parse(source);
    const svg = readFileSync(join(root, "docs/diagrams", `${name}.svg`), "utf8");
    if (!svg.includes(`data-source-sha256="${diagramHash(source, version)}"`)) throw new Error("SVG is stale; run npm run docs:diagrams");
    const parsed = new dom.window.DOMParser().parseFromString(svg, "image/svg+xml");
    if (parsed.querySelector("parsererror") || parsed.querySelector("script")) throw new Error("Invalid or executable SVG");
    if (!parsed.documentElement.getAttribute("viewBox")) throw new Error("SVG has no viewBox");
    for (const dimension of ["width", "height"]) {
      if (!/^\d+$/.test(parsed.documentElement.getAttribute(dimension) ?? "")) throw new Error("SVG needs intrinsic dimensions for Markdown images");
    }
  } catch (error) { console.error(`${name}: ${error.message}`); failures++; }
}
dom.window.close();
if (!failures) console.log(`Diagram syntax and SVG source hashes: ${diagramSources(root).length} passed`);
process.exitCode = failures ? 1 : 0;
