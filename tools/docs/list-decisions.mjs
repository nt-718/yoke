// 判断記録の一覧と検索。使い方：npm run decisions -- [--unverified] [語...]
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { readDecisions } from "../lib/decisions.mjs";

const UNVERIFIED = /^### Unverified Points and Constraints\n([\s\S]*?)(?=^##|(?![\s\S]))/m;

export function listDecisions(root, words = [], { unverified = false } = {}) {
  const wanted = words.map((word) => word.toLowerCase());
  return readDecisions(root).flatMap((d) => {
    const haystack = `${d.id}\n${d.text}`.toLowerCase();
    if (!wanted.every((word) => haystack.includes(word))) return [];
    const rest = unverified ? d.text.match(UNVERIFIED)?.[1].trim() : undefined;
    if (unverified && !rest) return [];
    // 後で変わった判断は、読み違えないように行に出す
    const later = d.meta["amended-by"]?.length ? `（後で変更：${d.meta["amended-by"].join(", ")}）` : "";
    const state = d.meta.status === "accepted" ? "" : ` [${d.meta.status}]`;
    const line = `${d.id}  ${d.meta.date}${state}  ${d.title}${later}`;
    return [rest ? `${line}\n${rest}\n` : line];
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
  const args = process.argv.slice(2);
  const found = listDecisions(root, args.filter((a) => a !== "--unverified"), { unverified: args.includes("--unverified") });
  console.log(found.length ? found.join("\n") : "該当する判断記録はありません");
}
