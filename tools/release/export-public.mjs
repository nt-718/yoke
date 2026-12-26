import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, lstatSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { inspectPublicSource, inspectTrackedPaths, isExcluded, sourceFiles } from "../lib/public-source.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const args = process.argv.slice(2);
if (args.length > 1 || args[0]?.startsWith("-")) throw new Error("Usage: npm run export:public -- [new-output-directory]");
const destination = resolve(args[0] || join(root, ".public/yoke"));
if (existsSync(destination)) throw new Error("Output already exists; choose a new directory (existing output is never overwritten)");
if (root === destination || root.startsWith(destination + sep)) throw new Error("Output cannot be the source or its parent");
if (destination.startsWith(root + sep) && !isExcluded(relative(root, destination).split(sep).join("/"))) throw new Error("Inside this checkout, use .public/ or .private/ for output");
const manifestPath = `${destination}.source-manifest.json`;
const archivePath = `${destination}.tar.gz`;
if (existsSync(manifestPath)) throw new Error("Output manifest already exists; choose a new output directory");
if (existsSync(archivePath)) throw new Error("Output archive already exists; choose a new output directory");
const files = sourceFiles(root).filter((path) => path !== "PUBLIC_SOURCE_MANIFEST.json");
const failures = [...inspectPublicSource(root, files), ...inspectTrackedPaths(root)];
if (failures.length) throw new Error(failures.join("\n"));
mkdirSync(destination, { recursive: true });
const entries = [];
for (const path of files) {
  const target = join(destination, path);
  mkdirSync(dirname(target), { recursive: true });
  copyFileSync(join(root, path), target);
  const mode = lstatSync(join(root, path)).mode & 0o777;
  chmodSync(target, mode);
  entries.push({ path, sha256: createHash("sha256").update(readFileSync(target)).digest("hex"), mode });
}
if (existsSync(join(destination, ".git"))) throw new Error("Unexpected Git metadata in export");
const exported = sourceFiles(destination);
const exportedFailures = inspectPublicSource(destination, exported);
if (exportedFailures.length) throw new Error(exportedFailures.join("\n"));
const archive = spawnSync("tar", ["-czf", archivePath, "-C", destination, "--null", "-T", "-"], {
  input: files.map((path) => `./${path}\0`).join(""), encoding: "utf8",
  // macOS otherwise adds AppleDouble entries with local extended attributes.
  env: { ...process.env, COPYFILE_DISABLE: "1" },
});
if (archive.status !== 0) throw new Error(archive.stderr || archive.error?.message || "Unable to create the source archive");
const archiveSha256 = createHash("sha256").update(readFileSync(archivePath)).digest("hex");
writeFileSync(manifestPath, JSON.stringify({ format: 1, historyIncluded: false, archiveSha256, files: entries }, null, 2) + "\n");
console.log(`Created public source: ${destination}\nArchive: ${archivePath}\n${entries.length} files; manifest: ${manifestPath}\nNo Git history or remotes. Original repository unchanged.`);
