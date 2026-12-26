// 英語対応の検査（DEC-20261130-english-support、docs/19-english-plan.md）。
//  1. 画面・本体・yoke-cli に残っている、英語のない日本語の文言を数える。前回（i18n-baseline.json）より増えたら失敗する。
//  2. tr / tr! / trf! / tr_raw! の英語側に日本語が混ざっていたら失敗する。
//  3. TypeScript のモジュールの最上位で tr を呼んでいたら失敗する（言語を切り替えても変わらないため）。
// 対象外：コメント、テスト、ログ（log::）、行か直前の行に i18n-ignore と書いた文言。
// 使い方：node tools/checks/check-i18n.mjs [--update] [--list <パスの一部>]
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseSync } from "vite";
import { sourceFiles } from "../lib/public-source.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "../..");
const BASELINE = join(ROOT, "tools/checks/i18n-baseline.json");
const JA = /[　-ヿ一-鿿！-｠]/;

const lineOf = (src, pos) => src.slice(0, pos).split("\n").length;

/** 見つけたもの：{ kind: "untranslated" | "english" | "toplevel", line, text } */
export function scanTs(file, src) {
  const found = [];
  const r = parseSync(file, src);
  if (r.errors.length) throw new Error(`${file}: ${r.errors[0].message}`);
  const add = (kind, node, text) => found.push({ kind, line: lineOf(src, node.start), text: text.trim().replace(/\s+/g, " ").slice(0, 80) });
  // side: null＝tr の外、"ja"・"en"＝tr の引数の中
  const walk = (node, depth, side) => {
    if (!node || typeof node !== "object") return;
    if (Array.isArray(node)) return node.forEach((n) => walk(n, depth, side));
    if (typeof node.type !== "string") return;
    if (node.type.startsWith("TS") && !node.expression) return;
    const text = node.type === "Literal" && typeof node.value === "string" ? node.value : node.type === "TemplateElement" ? node.value.cooked ?? node.value.raw : node.type === "JSXText" ? node.value : null;
    if (text !== null && JA.test(text)) {
      if (side === null) add("untranslated", node, text);
      else if (side === "en") add("english", node, text);
      return;
    }
    if (node.type === "CallExpression" && node.callee?.type === "Identifier" && node.callee.name === "tr") {
      if (depth === 0) add("toplevel", node, src.slice(node.start, node.end));
      const [ja, en, ...rest] = node.arguments;
      walk(ja, depth, "ja");
      walk(en, depth, "en");
      walk(rest, depth, side);
      return;
    }
    // クラスのフィールドの初期化・メソッドも、生成時・呼び出し時に評価される
    const inner = /Function|MethodDefinition|PropertyDefinition/.test(node.type) ? depth + 1 : depth;
    for (const [k, v] of Object.entries(node)) if (k !== "parent" && v && typeof v === "object") walk(v, inner, side);
  };
  walk(r.program.body, 0, null);
  return found;
}

/** Rustの字句（文字列・語・記号）。コメントは落とす。docComments なら /// の中身も返す */
function lexRust(src) {
  const out = [];
  let i = 0;
  const n = src.length;
  while (i < n) {
    const c = src[i];
    if (src.startsWith("//", i)) {
      const e = src.indexOf("\n", i);
      const end = e < 0 ? n : e;
      if (src.startsWith("///", i)) out.push({ t: "doc", v: src.slice(i + 3, end), pos: i });
      i = end;
    } else if (src.startsWith("/*", i)) {
      let d = 1;
      i += 2;
      while (i < n && d > 0) {
        if (src.startsWith("/*", i)) (d++, (i += 2));
        else if (src.startsWith("*/", i)) (d--, (i += 2));
        else i++;
      }
    } else if (/[A-Za-z_]/.test(c)) {
      const raw = /^(?:b|c)?r(#*)"/.exec(src.slice(i, i + 12));
      if (raw) {
        const close = `"${raw[1]}`;
        const s = i + raw[0].length;
        const e = src.indexOf(close, s);
        out.push({ t: "str", v: src.slice(s, e), pos: i });
        i = e + close.length;
        continue;
      }
      const m = /^\w+/.exec(src.slice(i, i + 200))[0];
      if ((m === "b" || m === "c") && src[i + 1] === '"') {
        i++;
        continue;
      }
      out.push({ t: "id", v: m, pos: i });
      i += m.length;
    } else if (c === '"') {
      const s = i++;
      while (i < n && src[i] !== '"') i += src[i] === "\\" ? 2 : 1;
      out.push({ t: "str", v: src.slice(s + 1, i), pos: s });
      i++;
    } else if (c === "'") {
      const m = /^'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^\\'])'/u.exec(src.slice(i, i + 16));
      if (m) {
        i += m[0].length;
      } else {
        i++;
      }
    } else {
      if (!/\s/.test(c)) out.push({ t: "p", v: c, pos: i });
      i++;
    }
  }
  return out;
}

/** #[cfg(test)] の付いた項目（mod・impl・fn）の字句を落とす */
function dropTests(toks) {
  const out = [];
  const isCfgTest = (k) => ["#", "[", "cfg", "(", "test", ")", "]"].every((v, j) => toks[k + j]?.v === v && toks[k + j].t !== "str");
  for (let k = 0; k < toks.length; k++) {
    if (!isCfgTest(k)) {
      out.push(toks[k]);
      continue;
    }
    let d = 0;
    for (k += 7; k < toks.length; k++) {
      if (toks[k].t !== "p") continue;
      if (toks[k].v === "{") d++;
      else if (toks[k].v === "}" && --d === 0) break;
      else if (toks[k].v === ";" && d === 0) break;
    }
  }
  return out;
}

export function scanRust(file, src) {
  const toks = dropTests(lexRust(src));
  const found = [];
  const add = (kind, tok) => found.push({ kind, line: lineOf(src, tok.pos), text: tok.v.trim().replace(/\s+/g, " ").slice(0, 80) });
  // 開き括弧ごとに、どのマクロの括弧かと、引数の位置を覚える
  const stack = [];
  for (let k = 0; k < toks.length; k++) {
    const t = toks[k];
    if (t.t === "p" && "([{".includes(t.v)) {
      let name = null;
      if (toks[k - 1]?.v === "!" && toks[k - 2]?.t === "id") {
        name = toks[k - 2].v;
        if (toks[k - 3]?.v === ":" && toks[k - 4]?.v === ":" && toks[k - 5]?.v === "log") name = "log";
      }
      if (t.v === "(" && toks[k - 1]?.v === "tr_b") name = "tr_b";
      stack.push({ name, arg: 0 });
    } else if (t.t === "p" && ")]}".includes(t.v)) stack.pop();
    else if (t.t === "p" && t.v === "," && stack.length) stack[stack.length - 1].arg++;
    else if (t.t === "str" && JA.test(t.v)) {
      const top = stack[stack.length - 1];
      if (stack.some((s) => s.name === "log")) continue;
      if (top && (top.name === "tr" || top.name === "trf" || top.name === "tr_raw") && top.arg < 2) {
        if (top.arg === 1) add("english", t);
      } else if (top && top.name === "tr_b" && top.arg < 3) {
        // スラッシュコマンドの表（定数）：tr_b(名前, 日本語, 英語, …)
        if (top.arg === 2) add("english", t);
      } else add("untranslated", t);
    } else if (t.t === "doc" && JA.test(t.v) && /^crates\/yoke-cli\/src\/args(?:\.rs|\/)/.test(file)) {
      // clap の定義がある args.rs・args/ 配下 の /// は --help に出る。内部の関数の説明は // で書く
      add("untranslated", t);
    }
  }
  return found;
}

function scan(file) {
  const src = readFileSync(join(ROOT, file), "utf8");
  const lines = src.split("\n");
  const ignored = (l) => [lines[l - 1], lines[l - 2]].some((s) => s?.includes("i18n-ignore"));
  return (file.endsWith(".rs") ? scanRust(file, src) : scanTs(file, src)).filter((f) => !ignored(f.line));
}

function targets() {
  return sourceFiles(ROOT)
    .filter((f) => /^(?:src\/|src-tauri\/src\/|crates\/)/.test(f))
    .filter((f) => /\.(tsx?|rs)$/.test(f) && existsSync(join(ROOT, f)))
    .filter((f) => !/\.test\.tsx?$|_tests\.rs$|\/e2e_tests\/|\/tests\/|\/examples\/|^crates\/yoke-i18n\//.test(f));
}

function main() {
  const args = process.argv.slice(2);
  const li = args.indexOf("--list");
  const base = existsSync(BASELINE) ? JSON.parse(readFileSync(BASELINE, "utf8")) : {};
  const counts = {};
  let bad = 0;
  for (const f of targets()) {
    const found = scan(f);
    if (li >= 0 && f.includes(args[li + 1] ?? "")) for (const x of found) console.log(`${f}:${x.line} [${x.kind}] ${x.text}`);
    for (const x of found.filter((y) => y.kind !== "untranslated")) {
      bad++;
      console.error(`${f}:${x.line} ${x.kind === "english" ? "英語側に日本語があります" : "モジュールの最上位で tr を呼んでいます"}: ${x.text}`);
    }
    const n = found.filter((x) => x.kind === "untranslated").length;
    if (n) counts[f] = n;
    if (n > (base[f] ?? 0) && !args.includes("--update")) {
      bad++;
      console.error(`${f}: 英語のない文言が ${base[f] ?? 0} → ${n} に増えました（--list ${f} で一覧）`);
    }
  }
  const total = (o) => Object.values(o).reduce((a, b) => a + b, 0);
  if (args.includes("--update")) {
    const keys = Object.keys(counts).sort();
    writeFileSync(BASELINE, `${JSON.stringify(Object.fromEntries(keys.map((k) => [k, counts[k]])), null, 2)}\n`);
  }
  console.log(`英語のない文言: ${total(counts)}件（${Object.keys(counts).length}ファイル）。記録: ${total(base)}件`);
  if (bad) process.exit(1);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
