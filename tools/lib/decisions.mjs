// 判断記録（docs/adr/DEC-*.md、MADR 形式）の検査と列挙。書き方は docs/13-decisions-and-open-questions.md、形は docs/adr/TEMPLATE.md。
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const KEYS = ["status", "date", "amends", "amended-by", "related", "decision-makers", "consulted", "informed"];
const LIST_KEYS = new Set(["amends", "amended-by", "related"]);
// ID は DEC-YYYYMMDD-短い名前（並行するブランチで重ならない）
export const DECISION_ID = "DEC-\\d{8}(?:-[a-z0-9]+)+";
const ID_ONLY = new RegExp(`^${DECISION_ID}$`);
const FILE = new RegExp(`^${DECISION_ID}\\.md$`);
const TITLE = new RegExp(`^\\s*# (${DECISION_ID})：(.+)$`, "m");
const STATUS = new RegExp(`^(?:proposed|accepted|rejected|deprecated|superseded by (${DECISION_ID}))$`);
// MADR の見出しの順。Context と Decision Outcome は必須
const SECTIONS = ["Context and Problem Statement", "Decision Drivers", "Considered Options", "Decision Outcome", "Pros and Cons of the Options", "More Information"];
const REQUIRED = ["Context and Problem Statement", "Decision Outcome"];

export function parseDecision(id, text) {
  const errors = [];
  const match = text.match(/^---\n([\s\S]*?)\n---\n/);
  if (!match) return { id, meta: {}, errors: [`${id}: front matter (---) がない`] };
  const meta = {};
  for (const line of match[1].split("\n")) {
    const kv = line.match(/^([a-z-]+): (.*)$/);
    if (!kv) { errors.push(`${id}: front matter の行が読めない: ${line}`); continue; }
    const [, key, value] = kv;
    if (!KEYS.includes(key)) errors.push(`${id}: 知らないキー ${key}`);
    if (LIST_KEYS.has(key)) {
      const list = value.match(/^\[(.*)\]$/);
      if (!list) { errors.push(`${id}: ${key} は [DEC-x, DEC-y] の形にする`); continue; }
      meta[key] = list[1].split(",").map((s) => s.trim()).filter(Boolean);
      for (const ref of meta[key]) if (!ID_ONLY.test(ref)) errors.push(`${id}: ${key} に DEC の ID でないもの: ${ref}`);
    } else meta[key] = value;
  }
  if (!STATUS.test(meta.status ?? "")) errors.push(`${id}: status が不正: ${meta.status ?? "(なし)"}（proposed／accepted／rejected／deprecated／superseded by DEC-x）`);
  if (!/^\d{4}-\d\d-\d\d$/.test(meta.date ?? "")) errors.push(`${id}: date は YYYY-MM-DD にする`);
  const body = text.slice(match[0].length);
  const dated = id.match(/^DEC-(\d{4})(\d\d)(\d\d)-/);
  if (dated && meta.date !== dated.slice(1).join("-")) errors.push(`${id}: ID の日付と date が違う`);
  const title = body.match(TITLE);
  if (!title || title[1] !== id) errors.push(`${id}: 題名は「# ${id}：…」にする`);
  const headings = [...body.matchAll(/^## (.+)$/gm)].map((m) => m[1].trim());
  let last = -1;
  for (const heading of headings) {
    const index = SECTIONS.indexOf(heading);
    if (index < 0) errors.push(`${id}: MADR にない見出し: ## ${heading}`);
    else if (index <= last) errors.push(`${id}: 見出しの順が違う: ## ${heading}`);
    else last = index;
  }
  for (const heading of REQUIRED) if (!headings.includes(heading)) errors.push(`${id}: ## ${heading} がない`);
  return { id, meta, title: title?.[2], errors };
}

export function readDecisions(root) {
  const dir = join(root, "docs/adr");
  return readdirSync(dir).filter((f) => FILE.test(f)).map((f) => f.slice(0, -3)).sort()
    .map((id) => { const text = readFileSync(join(dir, `${id}.md`), "utf8"); return { ...parseDecision(id, text), text }; });
}

export function validateDecisions(root) {
  const decisions = new Map(readDecisions(root).map((d) => [d.id, d]));
  const failures = [...decisions.values()].flatMap((d) => d.errors);
  const refs = (d, key) => d.meta[key] ?? [];
  for (const d of decisions.values()) {
    for (const key of ["amends", "amended-by", "related"]) for (const ref of refs(d, key)) if (!decisions.has(ref)) failures.push(`${d.id}: ${key} の ${ref} がない`);
    const superseded = d.meta.status?.match(STATUS)?.[1];
    if (superseded && !decisions.has(superseded)) failures.push(`${d.id}: superseded by の ${superseded} がない`);
    // amends と amended-by は往復でそろえる
    for (const ref of refs(d, "amends")) if (decisions.has(ref) && !refs(decisions.get(ref), "amended-by").includes(d.id)) failures.push(`${ref}: amended-by に ${d.id} を足す（${d.id} の amends にある）`);
    for (const ref of refs(d, "amended-by")) if (decisions.has(ref) && !refs(decisions.get(ref), "amends").includes(d.id)) failures.push(`${ref}: amends に ${d.id} を足す（${d.id} の amended-by にある）`);
  }
  return { count: decisions.size, failures };
}
