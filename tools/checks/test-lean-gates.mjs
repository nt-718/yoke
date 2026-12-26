import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { spawnSync } from "node:child_process";
import { leanRoot } from "../lib/lean-verification.mjs";

// Each probe must fail for the intended reason, not just with any nonzero exit.
const directory = mkdtempSync(join(tmpdir(), "yoke-lean-gates-"));
try {
  const source = readFileSync(join(leanRoot, "Yoke/AxiomAudit.lean"), "utf8");
  const imports = [...source.matchAll(/^import .*$/gm)].map(m => m[0]).join("\n");
  const audit = source.replace(/^import .*\n/gm, "");
  const probes = [
    ["incomplete", "theorem unfinished : True := by sorry", /declaration uses 'sorry'|unapproved axiom sorryAx/],
    ["extra-axiom", "axiom extra : False\ntheorem forged : False := extra", /unapproved axiom Yoke\.Probe\.extra/],
    ["native-evaluation", "theorem compiledTruth : True := by native_decide", /unapproved axiom .*native_decide\.ax_/],
  ];
  for (const [name, proof, expected] of probes) {
    const file = join(directory, `${name}.lean`);
    writeFileSync(file, `${imports}\nnamespace Yoke.Probe\n${proof}\nend Yoke.Probe\n${audit}`);
    const result = spawnSync("lake", ["env", "lean", "-DwarningAsError=true", file], {
      cwd: leanRoot, encoding: "utf8", timeout: 60_000,
    });
    if (result.error) throw result.error;
    assert.notEqual(result.status, 0, `${name}: invalid proof accepted`);
    assert.match(result.stdout + result.stderr, expected,
      `${name}: failed for an unexpected reason\n${result.stdout}${result.stderr}`);
    console.log(`Lean gate rejected: ${name}`);
  }
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
} finally { rmSync(directory, { recursive: true, force: true }); }
