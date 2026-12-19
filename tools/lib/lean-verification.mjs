import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

export const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
export const leanRoot = join(root, "verification/lean");

// Reject an orphaned proof even if lake's default targets still build successfully.
export function validateLeanImports(directory) {
  const files = new Map();
  function walk(dir) {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      if (entry.name.startsWith(".")) continue;
      const path = join(dir, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (entry.name.endsWith(".lean")) {
        files.set(relative(directory, path).replaceAll("\\", "/").slice(0, -5).replaceAll("/", "."), readFileSync(path, "utf8"));
      }
    }
  }
  walk(directory);
  const visited = new Set(), errors = [];
  function visit(name) {
    if (visited.has(name)) return;
    const source = files.get(name);
    if (source === undefined) { errors.push(`Missing Lean module: ${name}`); return; }
    visited.add(name);
    for (const match of source.matchAll(/^\s*(?:public\s+)?import\s+([^\n]+)/gm)) {
      for (const imported of match[1].split("--")[0].trim().split(/\s+/)) {
        if (files.has(imported) || imported.startsWith("Yoke.")) visit(imported);
      }
    }
  }
  visit("Yoke");
  visit("Main");
  if (!visited.has("Yoke.AxiomAudit")) errors.push("Yoke.AxiomAudit must be imported");
  for (const name of files.keys()) if (!visited.has(name)) errors.push(`Unimported Lean module: ${name}`);
  return errors;
}

export function runChecked(command, args, options = {}) {
  const result = spawnSync(command, args, { cwd: root, stdio: "inherit", timeout: 900_000, ...options });
  if (result.error) throw new Error(`${command}: ${result.error.message}`);
  if (result.status !== 0) {
    const details = typeof result.stderr === "string" ? result.stderr.slice(-4000) : "";
    throw new Error(`${command} ${args.join(" ")} failed (${result.status ?? result.signal})${details ? `\n${details}` : ""}`);
  }
  return result.stdout;
}

// Node's JSON parser must not round a Rust i64 before comparison.
export function parseExactJson(text) {
  return JSON.parse(text, (_key, value, context) => {
    if (typeof value === "number" && !Number.isSafeInteger(value)) {
      if (!/^-?\d+$/.test(context.source)) throw new Error("Expected an exact integer in verification output");
      return BigInt(context.source).toString();
    }
    return value;
  });
}

export function parseInputJson(text) {
  return JSON.parse(text, (_key, value, context) =>
    typeof value === "number" && !Number.isSafeInteger(value) ? JSON.rawJSON(context.source) : value);
}
