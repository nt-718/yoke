import { unified } from "unified";
import remarkParse from "remark-parse";
import GithubSlugger from "github-slugger";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, extname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { extractCommands } from "./lib/doc-model.mjs";
import { validateDecisions } from "./lib/decisions.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const SKIP = new Set([".git", ".private", ".public", ".dev-data", ".venv", ".lake", "node_modules", "target", "dist", "gen", "__pycache__"]);
const parser = unified().use(remarkParse);

export function visit(node, callback) {
  callback(node);
  for (const child of node.children ?? []) visit(child, callback);
}

function plain(node) {
  if (["text", "inlineCode"].includes(node.type)) return node.value;
  if (node.type === "image") return node.alt ?? "";
  return (node.children ?? []).map(plain).join("");
}

export function anchors(text) {
  const found = new Set();
  const slugger = new GithubSlugger();
  visit(parser.parse(text), (node) => {
    if (node.type === "heading") found.add(slugger.slug(plain(node)));
    if (node.type === "html") for (const match of node.value.matchAll(/\b(?:id|name)=["']([^"']+)["']/g)) found.add(match[1]);
  });
  return found;
}

export function markdownFiles(root) {
  const out = [];
  const walk = (dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      if (SKIP.has(entry.name)) continue;
      const path = join(dir, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (entry.isFile() && entry.name.endsWith(".md")) out.push(path);
    }
  };
  walk(root);
  return out;
}

export function validateMarkdown(root) {
  root = resolve(root);
  const failures = [], cache = new Map();
  let links = 0;
  for (const file of markdownFiles(root)) {
    const ast = parser.parse(readFileSync(file, "utf8"));
    const definitions = new Map();
    visit(ast, (node) => { if (node.type === "definition") definitions.set(node.identifier.toLowerCase(), node.url); });
    visit(ast, (node) => {
      let url = node.url;
      if (["linkReference", "imageReference"].includes(node.type)) url = definitions.get(node.identifier.toLowerCase());
      if (!["link", "image", "linkReference", "imageReference"].includes(node.type) || !url) return;
      if (/^(?:https?:|mailto:)/i.test(url)) return;
      const location = `${relative(root, file)}:${node.position.start.line}`;
      try {
        if (/^[a-z][a-z0-9+.-]*:/i.test(url) || url.startsWith("//")) throw new Error(`unsupported local URL: ${url}`);
        const hash = url.indexOf("#");
        const target = decodeURIComponent(hash < 0 ? url : url.slice(0, hash));
        const fragment = hash < 0 ? "" : decodeURIComponent(url.slice(hash + 1));
        const path = target ? resolve(dirname(file), target) : file;
        if (path !== root && !path.startsWith(root + sep)) throw new Error(`link escapes the repository: ${url}`);
        const info = statSync(path);
        if (fragment) {
          if (extname(path).toLowerCase() === ".md") {
            if (!cache.has(path)) cache.set(path, anchors(readFileSync(path, "utf8")));
            if (!cache.get(path).has(fragment)) throw new Error(`heading does not exist: ${url}`);
          } else if (/^L\d+(?:-L\d+)?$/.test(fragment)) {
            const nums = fragment.match(/\d+/g).map(Number);
            const count = readFileSync(path, "utf8").split("\n").length;
            if (nums.some((n) => n < 1 || n > count) || (nums.length > 1 && nums[1] < nums[0])) throw new Error(`source line does not exist: ${url}`);
          } else if (info.isDirectory()) throw new Error(`directory has an unsupported anchor: ${url}`);
        }
        links++;
      } catch (error) { failures.push(`${location}: ${error.message}`); }
    });
  }
  return { links, failures };
}

export function validateIpcDescriptions(root) {
  const commands = new Map(extractCommands(readFileSync(join(root, "src-tauri/src/lib.rs"), "utf8")).map((c) => [c.name, c]));
  const document = readFileSync(join(root, "docs/14-ipc-contract.md"), "utf8").split("## CLI（")[0];
  const failures = [];
  for (const [index, line] of document.split("\n").entries()) {
    const match = line.match(/^\| ([a-z][a-z0-9_]*(?: \/ [a-z][a-z0-9_]*)*) \| ([^|]*) \|/);
    if (!match || match[1] === "command") continue;
    const names = match[1].split(" / ");
    const expected = names.map((name) => {
      const command = commands.get(name);
      if (!command) { failures.push(`docs/14-ipc-contract.md:${index + 1}: unknown Tauri command ${name}`); return ""; }
      return command.args.map((arg) => arg.name + (arg.optional ? "?" : "")).join(", ") || "—";
    }).join(" / ");
    if (match[2].replace(/`/g, "").trim() !== expected) failures.push(`docs/14-ipc-contract.md:${index + 1}: expected arguments: ${expected}`);
  }
  return failures;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const result = validateMarkdown(ROOT);
  result.failures.push(...validateIpcDescriptions(ROOT));
  const decisions = validateDecisions(ROOT);
  result.failures.push(...decisions.failures);
  for (const error of result.failures) console.error(error);
  if (!result.failures.length) console.log(`Markdown references and anchors: ${result.links} passed; IPC descriptions match registered arguments; ${decisions.count} decision records (MADR) match the list`);
  process.exitCode = result.failures.length ? 1 : 0;
}
