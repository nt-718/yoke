// コンポーネント設計書（docs/components/、DEC-20261212-component-design-docs・DEC-20261212-keep-component-docs-current）とコードのずれの検査。
//  1. 画面のファイル（src/**/*.tsx）が、設計書のどこかに載っている。
//  2. 設計書に書いたパス・「ファイル › 関数」・IPC の名前が、コードに今もある。
//  3. 要素の表の呼び名（「…」で囲んだ画面の文字）が、コードに今もある。
//  4. 要素の ID が重複せず、ページの頭文字で始まる。ほかの所から参照した ID が実在する。
// 使い方：
//   node tools/checks/check-components.mjs            … 検査（ずれがあれば終了コード 1）
//   node tools/checks/check-components.mjs --changed [<基準>]
//       … 基準（既定 HEAD）から変えたソースのファイルと、直すべき設計書のファイルを出す（終了コードは常に 0）
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { basename, dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "../..");
const DOCS = join(ROOT, "docs/components");
const PREFIXES = ["ui", "app", "dash", "proj", "task", "ws", "pane", "view", "usage", "lib", "agent", "auto", "set", "asst", "dlg", "mb"];
const ID_REF = new RegExp(`^(?:${PREFIXES.join("|")})\\.[A-Za-z0-9.\\-*]+$`);

function walk(dir, exts, out = []) {
  if (!existsSync(dir)) return out;
  for (const name of readdirSync(dir)) {
    if (name === "node_modules" || name === "target" || name.startsWith(".")) continue;
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, exts, out);
    else if (exts.some((e) => name.endsWith(e))) out.push(p);
  }
  return out;
}

const rel = (p) => relative(ROOT, p);
const isTest = (p) => /\.test\.(ts|tsx|mjs)$/.test(p);

/** 設計書のファイル（INDEX を含む）→ 中身 */
export function loadDocs() {
  return readdirSync(DOCS)
    .filter((f) => f.endsWith(".md"))
    .sort()
    .map((f) => ({ file: f, text: readFileSync(join(DOCS, f), "utf-8") }));
}

/** 調べる元のコード */
function loadSources() {
  const ts = walk(join(ROOT, "src"), [".ts", ".tsx", ".css"]).filter((p) => !isTest(p));
  const rs = [...walk(join(ROOT, "crates"), [".rs"]), ...walk(join(ROOT, "src-tauri/src"), [".rs"])];
  const files = [...ts, ...rs];
  const byName = new Map();
  for (const p of files) {
    const b = basename(p);
    if (!byName.has(b)) byName.set(b, []);
    byName.get(b).push(p);
  }
  const tsText = ts.map((p) => readFileSync(p, "utf-8")).join("\n");
  const rsText = rs.map((p) => readFileSync(p, "utf-8")).join("\n");
  return { ts, rs, byName, tsText, rsText };
}

const PATH_HEAD = /^(src|crates|src-tauri|tools|app|shared|features|sessions|mobile|workspace|viewer|projects|context|find|comments|terminal|assistant|control|hints|library|knowledge|skills|agents|tasks|automations|settings|usage|dashboard)\//;
const FILE_EXT = /\.(tsx|ts|rs|css|mjs)$/;

/** パスに見える字句か（CSS のクラス・~/…・設定ファイルの例は除く） */
export function looksLikePath(tok) {
  if (/\s/.test(tok) || tok.startsWith(".") || tok.startsWith("~") || tok.includes("<") || /\*[^/]|\*\*/.test(tok)) return false;
  return PATH_HEAD.test(tok) || /^[\w-]+\.(tsx|ts|rs|mjs)$/.test(tok);
}

/** 字句 → 実在するファイル・フォルダ（なければ null） */
function resolvePath(tok, src) {
  const t = tok.replace(/\/\*$/, "").replace(/\/$/, "");
  const cands = [t, `src/${t}`, `src/features/${t}`];
  for (const c of cands) {
    for (const p of FILE_EXT.test(c) ? [c] : [c, `${c}.tsx`, `${c}.ts`]) {
      const abs = join(ROOT, p);
      if (existsSync(abs)) return abs;
    }
  }
  if (!t.includes("/") && FILE_EXT.test(t)) {
    const hit = src.byName.get(t);
    if (hit && hit.length) return hit[0];
  }
  return null;
}

const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** 文書がそのファイルに触れているか：ファイル名（拡張子つき）か、拡張子を省いたパス（`sessions/NowLine` など） */
export function mentions(text, fileName) {
  const stem = fileName.replace(/\.(tsx|ts|rs|css)$/, "");
  return text.includes(fileName) || new RegExp(`/${escapeRe(stem)}\``).test(text);
}

/** ファイルの中に、その名前の宣言（関数・定数・型・Rust の fn など）があるか */
export function declares(text, sym) {
  const s = escapeRe(sym);
  return new RegExp(`(?:function\\*?|const|let|var|class|fn|type|interface|enum|struct|mod)\\s+${s}\\b|\\b${s}\\s*[:=]\\s|export\\s*\\{[^}]*\\b${s}\\b`).test(text);
}

/** 呼び名の「…」のうち、件数などの差し込みを含むもの（コードの文字と一致しないので調べない） */
export function isPlaceholderLabel(label) {
  return /(^|[^A-Za-z])[nm]([^A-Za-z]|$)/.test(label) || /…\s|\s…|^…/.test(label) || /\$\{/.test(label);
}

/** 呼び名がコードにあるか。そのままか、空白で分けた各部分がすべてあれば良しとする。
 * 末尾の「…」は長い文を省いた印（「拒否…」のように画面の文字そのものなら、そのままで見つかる） */
export function labelFound(label, corpus) {
  if (corpus.includes(label)) return true;
  if (label.endsWith("…") && label.length > 2) return labelFound(label.slice(0, -1).trimEnd(), corpus);
  const parts = label.split(/\s+/).filter((p) => p.length >= 2 && !isPlaceholderLabel(p));
  return parts.length > 1 && parts.every((p) => corpus.includes(p));
}

/** 表の行を「|」で分ける（コードの中の「|」は分けない） */
function cells(line) {
  const out = [];
  let cur = "";
  let inCode = false;
  for (const ch of line.trim().replace(/^\||\|$/g, "")) {
    if (ch === "`") inCode = !inCode;
    if (ch === "|" && !inCode) {
      out.push(cur.trim());
      cur = "";
    } else cur += ch;
  }
  out.push(cur.trim());
  return out;
}

function check() {
  const docs = loadDocs();
  const src = loadSources();
  const errors = [];
  const err = (file, msg) => errors.push(`${file}: ${msg}`);
  const allText = docs.map((d) => d.text).join("\n");

  // 1. 画面のファイルが載っているか
  for (const p of src.ts.filter((p) => p.endsWith(".tsx") && !p.endsWith("main.tsx"))) {
    const b = basename(p);
    const shown = mentions(allText, b);
    if (!shown) err(rel(p), "設計書のどのファイルにも載っていない（docs/components/ の当たるページに足す）");
  }

  // ID を集める
  const ids = new Map(); // id → file
  const areas = new Set();
  for (const d of docs) {
    if (d.file === "INDEX.md") continue;
    const prefix = /^# .*`([a-z]+)`/m.exec(d.text)?.[1];
    if (!prefix) err(d.file, "見出し（# …）に頭文字（`xx`）がない");
    for (const line of d.text.split("\n")) {
      const head = /^#{2,4} .*/.exec(line);
      if (head) for (const m of line.matchAll(/`([^`]+)`/g)) if (ID_REF.test(m[1])) areas.add(m[1]);
      const row = /^\|\s*`([^`]+)`\s*\|/.exec(line);
      if (!row || !ID_REF.test(row[1])) continue;
      const id = row[1];
      if (prefix && !id.startsWith(`${prefix}.`)) err(d.file, `ID ${id} がページの頭文字 ${prefix} で始まらない`);
      if (ids.has(id)) err(d.file, `ID ${id} が重複している（${ids.get(id)} にもある）`);
      ids.set(id, d.file);
    }
  }
  const known = new Set([...ids.keys(), ...areas]);
  const idExists = (ref) => {
    if (known.has(ref)) return true;
    const base = ref.replace(/\.\*.*$/, "").replace(/\*$/, "");
    return [...known].some((k) => k === base || k.startsWith(`${base}.`));
  };

  for (const d of docs) {
    const lines = d.text.split("\n");
    let inFence = false;
    lines.forEach((line, i) => {
      if (line.startsWith("```")) inFence = !inFence;
      if (inFence) return;
      const at = `${d.file}:${i + 1}`;
      const toks = [...line.matchAll(/`([^`\n]+)`/g)].map((m) => m[1]);
      // 2a. パス
      for (const t of toks) if (looksLikePath(t) && !resolvePath(t, src)) err(at, `パス ${t} が見つからない`);
      // 2b. ファイル › 関数
      for (const m of line.matchAll(/`([^`]+)`\s*›\s*((?:`[^`]+`(?:\s*・\s*)?)+)/g)) {
        const file = looksLikePath(m[1]) ? resolvePath(m[1], src) : null;
        if (!file || statSync(file).isDirectory()) continue;
        const text = readFileSync(file, "utf-8");
        for (const s of m[2].matchAll(/`([^`]+)`/g)) {
          const sym = s[1].replace(/\(.*$/, "").trim();
          if (!/^[A-Za-z_$][\w$]*$/.test(sym)) continue;
          if (!declares(text, sym)) err(at, `${rel(file)} に ${sym} がない`);
        }
      }
      // 2c. IPC などの名前（snake_case。末尾の _* は前方一致）
      for (const t of toks) {
        const wild = /^([a-z][a-z0-9]*(?:_[a-z0-9]+)*)_\*$/.exec(t);
        if (wild) {
          const re = new RegExp(`"${escapeRe(wild[1])}_[a-z0-9_]+"`);
          if (!re.test(src.tsText) && !re.test(src.rsText)) err(at, `${t} に当たる名前がコードにない`);
          continue;
        }
        if (!/^[a-z][a-z0-9]*(?:_[a-z0-9]+)+$/.test(t)) continue;
        if (!src.tsText.includes(`"${t}"`) && !src.rsText.includes(`"${t}"`) && !new RegExp(`\\bfn ${t}\\b`).test(src.rsText)) err(at, `名前 ${t} がコードにない`);
      }
      // 4. ほかの所から参照した ID
      const row = /^\|\s*`([^`]+)`\s*\|/.exec(line)?.[1];
      for (const t of toks) if (t !== row && ID_REF.test(t) && !idExists(t)) err(at, `参照した ID ${t} がない`);
      // 3. 呼び名（要素の表の2列目）
      if (row && ID_REF.test(row) && d.file !== "INDEX.md") {
        const name = cells(line)[1] ?? "";
        for (const m of name.matchAll(/「([^」]+)」/g)) {
          const label = m[1];
          if (isPlaceholderLabel(label)) continue;
          if (!labelFound(label, src.tsText)) err(at, `呼び名「${label}」がコードにない（文言が変わった？）`);
        }
      }
    });
  }

  if (errors.length) {
    console.error(`設計書とコードのずれ: ${errors.length}件`);
    for (const e of errors) console.error(`  ${e}`);
    console.error("直し方：docs/components/INDEX.md §6。コードが正しければ設計書を直す。");
    process.exit(1);
  }
  console.log(`設計書とコードのずれ: 0件（ID ${ids.size}・ファイル ${docs.length}）`);
}

function changed(base) {
  const git = (...args) => execFileSync("git", args, { cwd: ROOT, encoding: "utf-8" }).split("\n").filter(Boolean);
  const files = [...new Set([...git("diff", "--name-only", base), ...git("ls-files", "--others", "--exclude-standard")])];
  const docs = loadDocs();
  const docChanged = new Set(files.filter((f) => f.startsWith("docs/components/")).map((f) => basename(f)));
  const code = files.filter((f) => /^(src|crates|src-tauri)\/.*\.(tsx|ts|rs|css)$/.test(f) && !isTest(f));
  if (code.length === 0) {
    console.log(`${base} から変えたソースのファイルはありません。`);
    return;
  }
  const quiet = [];
  console.log(`${base} から変えたソースのファイルと、見直す設計書：`);
  for (const f of code) {
    const hits = docs.filter((d) => d.file !== "INDEX.md" && mentions(d.text, basename(f))).map((d) => d.file);
    if (hits.length === 0) quiet.push(f);
    else console.log(`  ${f} → ${hits.map((h) => (docChanged.has(h) ? `${h}（変更あり）` : h)).join("・")}`);
  }
  if (quiet.length) console.log(`設計書に出てこないファイル ${quiet.length}件（処理・型・見た目の共通部分。画面に出るものを変えたときだけ確かめる）：\n  ${quiet.join("\n  ")}`);
  console.log("画面の見え方・操作・文言を変えたなら、上の設計書の当たる行を直す。変えていなければそのままでよい。");
}

const args = process.argv.slice(2);
if (args[0] === "--changed") changed(args[1] ?? "HEAD");
else check();
