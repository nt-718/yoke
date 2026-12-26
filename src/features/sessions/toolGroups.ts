// チャットのツールの札を見やすくする（DEC-20261215-group-tool-calls）。
// ・続けて呼んだツール（間の思考を含む）を1行にまとめる
// ・Bash の札の見出しを、AI が添えた目的の1行（description）にする。ないときは先頭の `cd <作業フォルダ>;` を省く
// ・Bash 以外は「何をしたか」の1文（action。Rust が入力から作る）を見出しにし、まとめた行には中の目的を出す（DEC-20261218-tool-card-headings）
// 表示だけの判断で、会話ログの中身は変えない。

interface ToolLike {
  name: string;
  title: string;
  description?: string | null;
  action?: string | null;
  input: string | null;
  output: string | null;
  isError: boolean;
  done: boolean;
  diff: { text: string }[] | null;
  additions: number;
  deletions: number;
  agent?: unknown;
}

export interface GroupableItem {
  id: string;
  kind: string;
  text: string | null;
  tool: ToolLike | null;
}

/** まとめた表示の1単位：そのままの項目か、まとめた項目の並び。index は会話の中の位置 */
export type ChatEntry<T> = { kind: "item"; item: T; index: number } | { kind: "group"; id: string; items: { item: T; index: number }[] };

/** まとめてよい項目：ツール（サブエージェント・スキルは目立たせたいので除く）と思考 */
function groupable(it: GroupableItem): boolean {
  if (it.kind === "thinking") return true;
  return it.kind === "tool" && !!it.tool && !it.tool.agent && it.tool.name !== "Skill";
}

/** 続けて呼んだツールが2件以上なら1つにまとめる。思考だけ・ツール1件だけの並びはまとめない */
export function groupItems<T extends GroupableItem>(items: T[]): ChatEntry<T>[] {
  const out: ChatEntry<T>[] = [];
  let run: { item: T; index: number }[] = [];
  const flush = () => {
    const tools = run.filter((x) => x.item.kind === "tool").length;
    if (tools >= 2) out.push({ kind: "group", id: `grp:${run[0].item.id}`, items: run });
    else for (const x of run) out.push({ kind: "item", ...x });
    run = [];
  };
  items.forEach((item, index) => {
    if (groupable(item)) run.push({ item, index });
    else {
      flush();
      out.push({ kind: "item", item, index });
    }
  });
  flush();
  return out;
}

export interface GroupSummary {
  /** ツールの名前と回数（最初に出た順） */
  names: { name: string; count: number }[];
  errors: number;
  /** まだ結果のないツールがある（実行中・承認待ち） */
  unfinished: boolean;
  additions: number;
  deletions: number;
}

export function summarize(items: GroupableItem[]): GroupSummary {
  const counts = new Map<string, number>();
  const s: GroupSummary = { names: [], errors: 0, unfinished: false, additions: 0, deletions: 0 };
  for (const it of items) {
    const t = it.kind === "tool" ? it.tool : null;
    if (!t) continue;
    counts.set(t.name, (counts.get(t.name) ?? 0) + 1);
    if (t.isError) s.errors++;
    if (!t.done) s.unfinished = true;
    s.additions += t.additions;
    s.deletions += t.deletions;
  }
  s.names = Array.from(counts, ([name, count]) => ({ name, count }));
  return s;
}

// 先頭の `cd <フォルダ>;`・`cd <フォルダ> &&`（引用符つきも）
const LEADING_CD = /^cd\s+(?:"[^"]*"|'[^']*'|[^\s;&|]+)\s*(?:;|&&)\s*/;

/** 札の見出し：目的の1行、なければ何をしたかの1文、なければ要約（先頭の cd を省く。省くと空になるならそのまま） */
export function toolHeadline(t: Pick<ToolLike, "title" | "description" | "action">): string {
  const d = t.description?.trim() || t.action?.trim();
  if (d) return d;
  const rest = t.title.replace(LEADING_CD, "");
  return rest || t.title;
}

/**
 * まとめた行の見出し（DEC-20261218-tool-card-headings）：中の呼出の目的（Bash の description）を出た順に重ねずに並べる。
 * 目的がひとつもなければ最初の呼出の見出し。ツールがなければ null
 */
export function groupHeadline(items: GroupableItem[]): string | null {
  const tools = items.flatMap((it) => (it.kind === "tool" && it.tool ? [it.tool] : []));
  if (tools.length === 0) return null;
  const purposes = Array.from(new Set(tools.map((t) => t.description?.trim()).filter((d): d is string => !!d)));
  if (purposes.length > 0) return purposes.join(" · ");
  return toolHeadline(tools[0]);
}

/** まとめて閉じている項目の、画面に出ていない文（⌘F の検索。DEC-20261201-chat-terminal-search） */
export function collapsedText(it: GroupableItem): string | null {
  if (it.kind === "thinking") return it.text;
  const t = it.tool;
  if (!t) return it.text;
  const parts = [t.name, toolHeadline(t), t.title, t.input, ...(t.diff ?? []).map((l) => l.text), t.output];
  return parts.filter((s): s is string => !!s).join("\n") || null;
}
