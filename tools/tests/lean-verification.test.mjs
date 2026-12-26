import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseExactJson, parseInputJson, validateLeanImports } from "../lib/lean-verification.mjs";

test("Lean import check rejects missing, orphaned, and disconnected audit modules", () => {
  const dir = mkdtempSync(join(tmpdir(), "yoke-lean-imports-"));
  try {
    mkdirSync(join(dir, "Yoke"));
    writeFileSync(join(dir, "Yoke.lean"), "import Yoke.AxiomAudit\n");
    writeFileSync(join(dir, "Main.lean"), "import Yoke\n");
    writeFileSync(join(dir, "Yoke/AxiomAudit.lean"), "-- audit\n");
    assert.deepEqual(validateLeanImports(dir), []);
    writeFileSync(join(dir, "Yoke/Orphan.lean"), "-- an unimported proof\n");
    assert.match(validateLeanImports(dir).join("\n"), /Unimported.*Orphan/);
    writeFileSync(join(dir, "Yoke.lean"), "import Yoke.Missing\n");
    const errors = validateLeanImports(dir).join("\n");
    assert.match(errors, /Missing.*Missing/);
    assert.match(errors, /AxiomAudit must be imported/);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test("comparison preserves distinct i64 boundaries rather than rounding to one number", () => {
  const a = parseExactJson('{"seq":9223372036854775807,"small":1}');
  const b = parseExactJson('{"seq":9223372036854775806,"small":1}');
  assert.equal(a.seq, "9223372036854775807");
  assert.equal(a.small, 1);
  assert.notDeepEqual(a, b);
  assert.equal(parseExactJson('-9223372036854775808'), "-9223372036854775808");
  const input = '{"seq":9223372036854775807}';
  assert.equal(JSON.stringify(parseInputJson(input)), input, "saved counterexamples must replay exactly");
});
