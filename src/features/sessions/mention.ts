// チャットの入力欄の `@` でサブエージェントを指名する（DEC-20261205-mention-subagents。Claude Code のみ）。純粋関数。
// 候補の一覧は yoke（Rust）が作る（session_subagents）。ここでは入力中の語の判定・絞り込み・入力への反映だけを行う。
// 送る文は `@agent-<名前>`（Claude Code が送信時に指名として解釈する。文の途中・2行目以降でもよい）。

export interface Subagent {
  name: string;
  description: string;
  source: "project" | "user" | "plugin" | "builtin";
  sourceLabel: string;
}

export interface SubagentList {
  adapter: string;
  agents: Subagent[];
  notes: string[];
}

export interface MentionQuery {
  /** `@` の位置 */
  start: number;
  /** 置き換える語の終わり（カーソルの後ろに続く語も含む） */
  end: number;
  /** `@` の後ろ（`agent-` は外す）の、カーソルまでの文字 */
  query: string;
}

const PREFIX = "agent-";
const isSpace = (c: string) => /\s/.test(c);

/**
 * カーソルの直前の `@…` の語。`@` は行頭か空白の直後のときだけ（`a@b` のようなメールアドレスでは出さない）。
 * `@` からカーソルまでに空白があれば語は終わっている。
 */
export function mentionQuery(text: string, caret: number): MentionQuery | null {
  let i = caret - 1;
  while (i >= 0 && text[i] !== "@" && !isSpace(text[i])) i--;
  if (i < 0 || text[i] !== "@") return null;
  if (i > 0 && !isSpace(text[i - 1])) return null;
  let end = caret;
  while (end < text.length && !isSpace(text[end])) end++;
  let query = text.slice(i + 1, caret);
  if (query.toLowerCase().startsWith(PREFIX)) query = query.slice(PREFIX.length);
  return { start: i, end, query };
}

function score(a: Subagent, q: string): number | null {
  if (!q) return 0;
  const name = a.name.toLowerCase();
  if (name.startsWith(q)) return name === q ? 0 : 1;
  // 名前空間付き（plugin:agent）は後ろの部分の先頭でも一致させる
  const tail = name.includes(":") ? name.slice(name.lastIndexOf(":") + 1) : null;
  if (tail?.startsWith(q)) return 2;
  if (name.includes(q)) return 3;
  if (q.length >= 2 && a.description.toLowerCase().includes(q)) return 4;
  return null;
}

/** 入力に合う候補を、一致の強い順（同じ強さなら一覧の順＝プロジェクト→個人→プラグイン→組み込み）に返す。 */
export function rankSubagents(list: Subagent[], query: string, limit = 60): Subagent[] {
  const q = query.toLowerCase();
  return list
    .map((a, i) => ({ a, i, s: score(a, q) }))
    .filter((x): x is { a: Subagent; i: number; s: number } => x.s !== null)
    .sort((x, y) => x.s - y.s || x.i - y.i)
    .slice(0, limit)
    .map((x) => x.a);
}

/** 入力中の語を `@agent-<名前> ` に置き換える。返すのは新しい文と、置き換えた後ろのカーソルの位置。 */
export function applyMention(text: string, m: MentionQuery, name: string): { text: string; caret: number } {
  const inserted = `@${PREFIX}${name} `;
  const rest = text.slice(m.end).replace(/^[ \t]+/, "");
  return { text: text.slice(0, m.start) + inserted + rest, caret: m.start + inserted.length };
}
