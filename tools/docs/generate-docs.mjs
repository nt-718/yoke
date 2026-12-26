import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { commandDocument, findingsDocument } from "../lib/doc-model.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
let failures = 0;
for (const [file, text] of [
  ["docs/generated/tauri-commands.md", commandDocument(root)],
  ["docs/generated/component-findings.md", findingsDocument(root)],
]) {
  if (process.argv.includes("--check")) {
    let actual;
    try { actual = readFileSync(join(root, file), "utf8"); } catch { actual = ""; }
    if (actual !== text) { console.error(`${file}: run npm run docs:generate`); failures++; }
  } else {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    writeFileSync(join(root, file), text);
    console.log(`Generated ${file}`);
  }
}
process.exitCode = failures ? 1 : 0;
