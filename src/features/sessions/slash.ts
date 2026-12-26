// チャットの入力欄のスラッシュコマンド補完（DEC-20261128-chat-slash-commands）。純粋関数。
// 候補の一覧はyoke（Rust）が作る（session_slash_commands）。ここでは絞り込み・並べ替え・入力への反映だけを行う。

export type SlashKind = "ui" | "output" | "prompt";

export interface SlashCommand {
  name: string;
  description: string;
  argumentHint: string | null;
  aliases: string[];
  kind: SlashKind;
  argsSkipUi: boolean;
  source: string;
  sourceLabel: string;
}

export interface SlashList {
  adapter: string;
  commands: SlashCommand[];
  verifiedVersion: string;
  cliVersion: string | null;
  versionMatches: boolean | null;
  notes: string[];
}

/** 補完の対象の語。先頭が / で、カーソルが最初の語（空白より前）にあるときだけ、/ の後ろの文字列を返す。 */
export function slashQuery(text: string, caret: number): string | null {
  if (!text.startsWith("/")) return null;
  const ws = text.search(/\s/);
  const end = ws === -1 ? text.length : ws;
  if (caret < 1 || caret > end) return null;
  return text.slice(1, end);
}

function score(c: SlashCommand, q: string): number | null {
  if (!q) return 0;
  const name = c.name.toLowerCase();
  if (name.startsWith(q)) return name === q ? 0 : 1;
  if (c.aliases.some((a) => a.toLowerCase().startsWith(q))) return 2;
  // 名前空間付き（plugin:command）は後ろの部分の先頭でも一致させる
  const tail = name.includes(":") ? name.slice(name.lastIndexOf(":") + 1) : null;
  if (tail?.startsWith(q)) return 3;
  if (name.includes(q)) return 4;
  if (q.length >= 2 && c.description.toLowerCase().includes(q)) return 5;
  return null;
}

/** 入力に合う候補を、一致の強い順（同じ強さなら一覧の順＝組み込み→カスタム）に返す。 */
export function rankCommands(list: SlashCommand[], query: string, limit = 60): SlashCommand[] {
  const q = query.toLowerCase();
  return list
    .map((c, i) => ({ c, i, s: score(c, q) }))
    .filter((x): x is { c: SlashCommand; i: number; s: number } => x.s !== null)
    .sort((a, b) => a.s - b.s || a.i - b.i)
    .slice(0, limit)
    .map((x) => x.c);
}

/** 最初の語を選んだコマンドに置き換える（後ろに入力済みの引数は残す）。 */
export function applyCompletion(text: string, cmd: SlashCommand): string {
  const ws = text.search(/\s/);
  const rest = ws === -1 ? "" : text.slice(ws).replace(/^\s+/, "");
  return `/${cmd.name} ${rest}`;
}

/**
 * 候補が開いているときのEnter：
 * - 入力がすでにその名前なら送る
 * - 引数を取らないコマンドなら、補完してそのまま送る（CLIの入力欄と同じ）
 * - 引数を取るものは補完だけして、引数を入力してもらう
 */
export function enterAction(query: string, cmd: SlashCommand): "send" | "complete-send" | "complete" {
  if (query.toLowerCase() === cmd.name.toLowerCase()) return "send";
  return cmd.argumentHint ? "complete" : "complete-send";
}
