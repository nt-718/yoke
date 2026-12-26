import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, copyFileSync, existsSync, mkdtempSync, mkdirSync, readFileSync, rmSync, statSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { anchors, validateMarkdown } from "../checks/check-markdown.mjs";
import { extractCommands } from "../lib/doc-model.mjs";
import { validateDecisions } from "../lib/decisions.mjs";
import { listDecisions } from "../docs/list-decisions.mjs";
import { developmentEnv } from "../../scripts/dev.mjs";
import { inspectPublicSource, isExcluded, isForbidden, sourceFiles } from "../lib/public-source.mjs";

test("Tauri arguments exclude injected state and preserve nested Option/Vec", () => {
  const source = `command!(example(state_id: String, files: Option<Vec<String>>) |core| core.call());
#[tauri::command(async)]
fn native(app: AppHandle, state: State<'_, AppState>, on_output: Channel<InvokeResponseBody>) -> Cmd {}
tauri::generate_handler![example, native]`;
  const commands = extractCommands(source);
  assert.deepEqual(commands[0].args.map((a) => [a.name, a.optional]), [["stateId", false], ["files", true]]);
  assert.deepEqual(commands[1].args.map((a) => a.name), ["onOutput"]);
  assert.throws(() => extractCommands(source.replace("example, native]", "missing]")), /no parsed signature/);
});

test("Tauri registration resolves module paths, source lines and unique command names", () => {
  const registry = "tauri::generate_handler![commands::tabs::open]";
  const source = "\n#[tauri::command(async)]\npub(crate) fn open(tab_id: String) -> Cmd {}";
  const modules = { "commands/tabs.rs": source };
  const [cmd] = extractCommands(registry, modules);
  assert.deepEqual([cmd.name, cmd.file, cmd.line, cmd.args[0].name], ["open", "commands/tabs.rs", 2, "tabId"]);
  assert.throws(() => extractCommands(registry.replace("tabs", "other"), modules), /no parsed signature/);
  assert.throws(() => extractCommands(registry.replace("]", ", open]"), modules), /Duplicate registered/);
  assert.throws(() => extractCommands(registry, { ...modules, "commands/other.rs": source }), /Duplicate Tauri/);
  assert.throws(() => extractCommands("tauri::generate_handler![]", modules), /Unregistered/);
});

test("heading slugs include Japanese, inline code, and duplicate suffixes", () => {
  assert.deepEqual([...anchors("# ER図\n## `run_id` と保存\n## 重複\n## 重複\n")], ["er図", "run_id-と保存", "重複", "重複-1"]);
});

test("links check reference-style URLs, missing headings, paths, and source lines", () => {
  const root = mkdtempSync(join(tmpdir(), "yoke-markdown-test-"));
  try {
    writeFileSync(join(root, "README.md"), "# Page\n[ok][ref]\n[bad](other.md#missing)\n[escape](../outside.md)\n[line](source.rs#L90)\n\n[ref]: other.md#存在\n");
    writeFileSync(join(root, "other.md"), "# 存在\n");
    writeFileSync(join(root, "source.rs"), "fn main() {}\n");
    mkdirSync(join(root, ".private"));
    writeFileSync(join(root, ".private/ignored.md"), "[private](missing.md)");
    const result = validateMarkdown(root);
    assert.equal(result.links, 1);
    assert.equal(result.failures.length, 3);
    assert.ok(result.failures.some((s) => s.includes("heading does not exist")));
    assert.ok(result.failures.some((s) => s.includes("escapes the repository")));
    assert.ok(result.failures.some((s) => s.includes("source line does not exist")));
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test("decision records follow MADR, link amends both ways, and use dated IDs", () => {
  const root = mkdtempSync(join(tmpdir(), "yoke-decisions-test-"));
  const record = (id, meta, headings = ["Context and Problem Statement", "Decision Outcome"]) =>
    `---\n${meta}\n---\n\n# ${id}：題名\n\n${headings.map((h) => `## ${h}\n\n本文\n`).join("\n")}`;
  const [one, two, three] = ["DEC-20261201-one", "DEC-20261202-two", "DEC-20261203-three"];
  const save = (id, text) => writeFileSync(join(root, `docs/adr/${id}.md`), text);
  try {
    mkdirSync(join(root, "docs/adr"), { recursive: true });
    save(one, record(one, `status: accepted\ndate: 2026-12-01\namended-by: [${two}]`));
    save(two, record(two, `status: accepted\ndate: 2026-12-02\namends: [${one}]`) + "\n## More Information\n\n### Unverified Points and Constraints\n\n- 実機は未確認\n");
    assert.deepEqual(validateDecisions(root).failures, []);
    assert.deepEqual(listDecisions(root).map((line) => line.split("  ")[0]), [one, two]);
    assert.deepEqual(listDecisions(root, ["TWO"], { unverified: true }), [`${two}  2026-12-02  題名\n- 実機は未確認\n`]);
    assert.match(listDecisions(root, [one])[0], new RegExp(`後で変更：${two}`));
    save(one, record(one, "status: adopted\ndate: 2026-12-09", ["Decision Outcome", "Context and Problem Statement", "背景"]));
    save(three, record(three, "status: superseded by DEC-20261209-none\ndate: 2026-12-03"));
    const failures = validateDecisions(root).failures.join("\n");
    assert.match(failures, new RegExp(`${one}: status が不正`));
    assert.match(failures, new RegExp(`${one}: ID の日付と date が違う`));
    assert.match(failures, new RegExp(`${one}: 見出しの順が違う`));
    assert.match(failures, new RegExp(`${one}: MADR にない見出し: ## 背景`));
    assert.match(failures, new RegExp(`${one}: amended-by に ${two} を足す`));
    assert.match(failures, new RegExp(`${three}: superseded by の DEC-20261209-none がない`));
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test("development data is isolated and a relative override is rejected", () => {
  assert.equal(developmentEnv("/checkout", {}).YOKE_DATA_DIR, "/checkout/.dev-data");
  assert.equal(developmentEnv("/checkout", { YOKE_DATA_DIR: "/custom/data" }).YOKE_DATA_DIR, "/custom/data");
  assert.throws(() => developmentEnv("/checkout", { YOKE_DATA_DIR: "relative" }), /absolute path/);
});

test("public snapshots reject private exports and credentials without copying private caches", () => {
  const root = mkdtempSync(join(tmpdir(), "yoke-public-test-"));
  try {
    mkdirSync(join(root, ".private"));
    writeFileSync(join(root, ".private/secret.md"), "private");
    mkdirSync(join(root, "tools/__pycache__"), { recursive: true });
    writeFileSync(join(root, "tools/__pycache__/test.pyc"), "cache");
    writeFileSync(join(root, "README.md"), "example credential: " + "sk-" + "a".repeat(32));
    assert.deepEqual(sourceFiles(root), ["README.md"]);
    assert.ok(inspectPublicSource(root).some((s) => s.includes("possible credential")));
    assert.ok(inspectPublicSource(root).some((s) => s.includes("required public documentation")));
    assert.ok(isForbidden("docs/reports/session-logs/raw.jsonl"));
    assert.ok(isForbidden(".env"));
    assert.ok(isForbidden("config/.env.production"));
    assert.ok(isExcluded("tools/__pycache__/cache.pyc"));
    assert.ok(!isForbidden("examples/events.jsonl"));
    writeFileSync(join(root, "settings"), "token=" + "ghp_" + "b".repeat(36));
    assert.ok(inspectPublicSource(root).some((s) => s.startsWith("settings: possible credential")));
    symlinkSync(join(root, "missing-target"), join(root, "dangling-link"));
    assert.ok(sourceFiles(root).includes("dangling-link"));
    assert.ok(inspectPublicSource(root).some((s) => s.includes("non-regular source file")));
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test("public export archives contain exactly the manifest files and preserve executables", () => {
  const root = mkdtempSync(join(tmpdir(), "yoke-export-test-"));
  const tools = join(dirname(fileURLToPath(import.meta.url)), "..");
  try {
    mkdirSync(join(root, "tools/lib"), { recursive: true });
    mkdirSync(join(root, "tools/release"), { recursive: true });
    copyFileSync(join(tools, "release/export-public.mjs"), join(root, "tools/release/export-public.mjs"));
    copyFileSync(join(tools, "lib/public-source.mjs"), join(root, "tools/lib/public-source.mjs"));
    for (const file of ["LICENSE", "README.md", "README.en.md", "CONTRIBUTING.md", "SECURITY.md", "THIRD_PARTY_NOTICES.md"]) writeFileSync(join(root, file), "# Example\n");
    const script = join(root, "example.sh");
    writeFileSync(script, "#!/bin/sh\nexit 0\n");
    chmodSync(script, 0o755);
    if (process.platform === "darwin") execFileSync("xattr", ["-w", "com.yoke.export-test", "private metadata", script]);
    mkdirSync(join(root, ".private"));
    writeFileSync(join(root, ".private/private.txt"), "private\n");
    execFileSync(process.execPath, [join(root, "tools/release/export-public.mjs")], { cwd: root });
    const destination = join(root, ".public/yoke");
    const archive = destination + ".tar.gz";
    const manifest = JSON.parse(readFileSync(destination + ".source-manifest.json", "utf8"));
    // macOS tar can hide AppleDouble metadata while listing. Read the physical
    // members with Python's independent standard-library reader instead.
    const members = JSON.parse(execFileSync("python3", ["-c",
      "import json,sys,tarfile; t=tarfile.open(sys.argv[1]); print(json.dumps([{'path':m.name.removeprefix('./'),'mode':m.mode} for m in t.getmembers()]))", archive], { encoding: "utf8" }));
    const names = members.map((row) => row.path).sort();
    assert.deepEqual(names, manifest.files.map((row) => row.path).sort());
    assert.equal(manifest.historyIncluded, false);
    assert.ok(!existsSync(join(destination, ".git")));
    assert.ok(!names.some((name) => name.startsWith(".private/")));
    assert.equal(statSync(join(destination, "example.sh")).mode & 0o777, 0o755);
    assert.equal(members.find((row) => row.path === "example.sh").mode, 0o755);
    assert.equal(createHash("sha256").update(readFileSync(archive)).digest("hex"), manifest.archiveSha256);
  } finally { rmSync(root, { recursive: true, force: true }); }
});
