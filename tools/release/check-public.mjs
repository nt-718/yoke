import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { sourceFiles, inspectPublicSource, inspectHistory, inspectTrackedPaths } from "../lib/public-source.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const files = sourceFiles(root);
const failures = [...inspectPublicSource(root, files), ...inspectTrackedPaths(root)];
if (process.argv.includes("--history")) failures.push(...inspectHistory(root));
for (const failure of failures) console.error(failure);
if (!failures.length) console.log(`Public source inventory: ${files.length} files passed${process.argv.includes("--history") ? " (including history)" : " (working tree)"}`);
process.exitCode = failures.length ? 1 : 0;
