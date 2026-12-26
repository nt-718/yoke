import { leanRoot, runChecked, validateLeanImports } from "../lib/lean-verification.mjs";

try {
  const errors = validateLeanImports(leanRoot);
  if (errors.length) throw new Error(errors.join("\n"));
  runChecked("lake", ["build"], { cwd: leanRoot });
  // Run the audit afresh, including when all .olean files came from a build cache.
  runChecked("lake", ["env", "lean", "-DwarningAsError=true", "Yoke/AxiomAudit.lean"], { cwd: leanRoot });
  runChecked("lake", ["env", "leanchecker", "Yoke"], { cwd: leanRoot });
  console.log("Lean: all modules imported, FV-A01–14 checked, axioms audited, kernel replay passed");
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
