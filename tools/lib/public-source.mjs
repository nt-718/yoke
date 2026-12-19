import { execFileSync } from "node:child_process";
import { existsSync, lstatSync, readFileSync, readdirSync } from "node:fs";
import { join, relative, resolve, sep } from "node:path";

export const excludedRoots = [".git", ".private", ".public", ".dev-data", ".venv", "node_modules", "target", "dist", "src-tauri/gen", "src-tauri/binaries", "__pycache__"];
export const forbiddenPaths = ["docs/reports/session-logs/", "docs/reports/2026-12-05-project-add-parent-folder.md", "artifacts/promo/", "design/icon-concepts/", "IMPLEMENTATION_PROMPT.md", "PACKAGE_MANIFEST.json", "VALIDATION.md", "memo.md"];
export const isExcluded = (path) => excludedRoots.some((base) => path === base || path.startsWith(base + "/"))
  || path.split("/").some((part) => ["__pycache__", ".pytest_cache", ".lake"].includes(part));
export const isForbidden = (path) => forbiddenPaths.some((base) => base.endsWith("/") ? path.startsWith(base) : path === base)
  || path.split("/").some((part) => [".aws", ".DS_Store"].includes(part) || /^\.env(?:\.|$)/.test(part))
  || /\.(?:sqlite(?:3)?|db|pem|key|log)$/.test(path);

export function sourceFiles(root) {
  root = resolve(root);
  let files;
  try {
    // The export has no .git directory. Do not inherit a parent repository's index.
    if (!existsSync(join(root, ".git"))) throw new Error("snapshot");
    files = execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard", "-z"], { cwd: root, encoding: "utf8" }).split("\0").filter(Boolean);
  } catch {
    files = [];
    const walk = (dir) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const path = join(dir, entry.name), rel = relative(root, path).split(sep).join("/");
        if (isExcluded(rel)) continue;
        if (entry.isDirectory()) walk(path); else files.push(rel);
      }
    };
    walk(root);
  }
  return [...new Set(files)].filter((path) => {
    if (isExcluded(path)) return false;
    try { lstatSync(join(root, path)); return true; } catch (error) {
      if (error.code === "ENOENT") return false;
      throw error;
    }
  }).sort();
}

export function inspectPublicSource(root, files = sourceFiles(root)) {
  const failures = [];
  for (const required of ["LICENSE", "README.md", "README.en.md", "CONTRIBUTING.md", "SECURITY.md", "THIRD_PARTY_NOTICES.md"]) {
    if (!files.includes(required)) failures.push(`${required}: required public documentation is missing`);
  }
  const secret = /\b(?:sk-(?:ant-|proj-)?[A-Za-z0-9_-]{20,}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{50,}|xox[baprs]-[A-Za-z0-9-]{20,}|AKIA[A-Z0-9]{16})\b|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----/;
  for (const path of files) {
    if (isForbidden(path)) { failures.push(`${path}: excluded private or obsolete material`); continue; }
    const info = lstatSync(join(root, path));
    if (!info.isFile() || info.isSymbolicLink()) { failures.push(`${path}: non-regular source file`); continue; }
    if (info.size > 5 * 1024 * 1024) { failures.push(`${path}: file exceeds the 5 MiB source limit`); continue; }
    const content = readFileSync(join(root, path));
    if (content.includes(0)) continue; // Binary images are inspected separately.
    const text = content.toString("utf8");
    if (secret.test(text)) failures.push(`${path}: possible credential or private key (value withheld)`);
    if (/\/Users\/(?:a2023-007|nt718)\//.test(text)) failures.push(`${path}: personal absolute path`);
  }
  return failures;
}

export function inspectTrackedPaths(root) {
  if (!existsSync(join(root, ".git"))) return [];
  const tracked = execFileSync("git", ["ls-files", "-z"], { cwd: root, encoding: "utf8" }).split("\0").filter(Boolean);
  // Deleted paths are intentionally left in the index until this change is committed.
  // An ignored directory that was force-added must still fail the repository check.
  return tracked.filter((path) => (isForbidden(path) || isExcluded(path)) && existsSync(join(root, path)))
    .map((path) => `${path}: private/generated material must not be tracked`);
}

export function inspectHistory(root) {
  if (!existsSync(join(root, ".git"))) return [];
  const paths = execFileSync("git", ["log", "--all", "--name-only", "--pretty=format:", "--"], { cwd: root, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 }).split("\n").filter(Boolean);
  const found = [...new Set(paths.filter((path) => isForbidden(path) || isExcluded(path)))];
  return found.length ? [`Git history contains ${found.length} excluded paths; publish an export from npm run export:public instead of this history`] : [];
}
